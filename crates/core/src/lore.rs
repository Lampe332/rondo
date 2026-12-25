//! Lorebooks: entries with keywords whose text joins the prompt once a keyword is mentioned.
//!
//! Reads a card's `character_book` (V2/V3) and SillyTavern World Info, writes World Info, and picks
//! what the next reply gets ([`Book::select`]). Pure and deterministic: the same book and the same
//! history always give the same entries, so a variant or a continued reply sees what the first one
//! saw. The text goes into the prompt's tail only (layout B, `docs/cache.md`), never into the head.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

pub const DEFAULT_SCAN_DEPTH: usize = 4;
pub const DEFAULT_BUDGET: usize = 800;
const DEFAULT_ORDER: i64 = 100;
const DEFAULT_PRIORITY: i64 = 10;

/// Limits of one book, so a file cannot fill the database or slow down every reply.
pub const MAX_ENTRIES: usize = 5_000;
pub const MAX_CONTENT_CHARS: usize = 32_000;
pub const MAX_KEYS: usize = 200;
/// Keywords of all entries together.
pub const MAX_ALL_KEYS: usize = 20_000;
pub const MAX_KEY_CHARS: usize = 1_000;
pub const MAX_TITLE_CHARS: usize = 300;
pub const MAX_NAME_CHARS: usize = 200;
pub const MAX_DESCRIPTION_CHARS: usize = 10_000;
pub const MAX_SCAN_DEPTH: usize = 50;
pub const MAX_BUDGET: usize = 16_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// Unique within its book.
    pub id: String,
    pub title: String,
    /// One of them must be mentioned. Regular expressions (`/…/i`) are kept but read as text.
    pub keys: Vec<String>,
    /// Not empty: one of these must be mentioned as well.
    pub secondary: Vec<String>,
    pub content: String,
    pub enabled: bool,
    /// Always included, whatever is mentioned.
    pub constant: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
    /// Place in the prompt: lower comes first.
    pub order: i64,
    /// Who stays when the budget is too small: higher wins, then higher `order`.
    pub priority: i64,
}

impl Default for Entry {
    fn default() -> Entry {
        Entry {
            id: String::new(),
            title: String::new(),
            keys: vec![],
            secondary: vec![],
            content: String::new(),
            enabled: true,
            constant: false,
            case_sensitive: false,
            whole_word: true,
            order: DEFAULT_ORDER,
            priority: DEFAULT_PRIORITY,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub name: String,
    pub description: String,
    /// How many of the newest messages are searched.
    pub scan_depth: usize,
    /// Most tokens (estimated) the book may add to a prompt.
    pub budget: usize,
    /// Entries mentioned in the text of found entries are found too (one round).
    pub recursive: bool,
    pub entries: Vec<Entry>,
}

impl Default for Book {
    fn default() -> Book {
        Book {
            name: String::new(),
            description: String::new(),
            scan_depth: DEFAULT_SCAN_DEPTH,
            budget: DEFAULT_BUDGET,
            recursive: false,
            entries: vec![],
        }
    }
}

/// An entry that goes into the prompt.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// The book it comes from ([`Book::name`]).
    pub book: String,
    pub id: String,
    /// The entry's title, else its first keyword.
    pub title: String,
    /// The keyword that was mentioned; empty for a constant entry.
    pub by: String,
    /// The text with `{{char}}`/`{{user}}` resolved.
    pub content: String,
    constant: bool,
    order: i64,
    priority: i64,
}

/// Rough token count of a text, on the high side (as the server's own estimate).
fn estimate(text: &str) -> usize {
    text.len().div_ceil(3)
}

impl Hit {
    fn cost(&self) -> usize {
        estimate(&self.content) + 1
    }

    /// Sort key: what stays first when there is not room for everything.
    fn rank(&self) -> impl Ord {
        std::cmp::Reverse((self.constant, self.priority, self.order))
    }
}

/// Keeps the most important hits that fit into `budget` tokens, in their given order. One that is
/// too long leaves its room to the next.
pub fn within(hits: Vec<Hit>, budget: usize) -> Vec<Hit> {
    let mut by_rank: Vec<usize> = (0..hits.len()).collect();
    by_rank.sort_by_key(|&i| hits[i].rank());
    let mut used = 0;
    let mut keep = HashSet::new();
    for i in by_rank {
        let cost = hits[i].cost();
        if used + cost <= budget {
            used += cost;
            keep.insert(i);
        }
    }
    hits.into_iter().enumerate().filter(|(i, _)| keep.contains(i)).map(|(_, h)| h).collect()
}

/// The hits of several books in the order of the prompt, lower `order` first; the same text from
/// two books (a card's book and its copy) only once.
pub fn merge(mut hits: Vec<Hit>) -> Vec<Hit> {
    hits.sort_by_key(|h| h.order);
    let mut seen = HashSet::new();
    hits.retain(|h| seen.insert(h.content.clone()));
    hits
}

/// The text of the prompt's lore block. Empty without hits.
pub fn text(hits: &[Hit]) -> String {
    hits.iter().map(|h| h.content.as_str()).collect::<Vec<_>>().join("\n\n")
}

/// One character as keywords are compared: any white space is a space, typographic apostrophes
/// are plain ones.
fn plain(c: char) -> char {
    match c {
        '’' | '‘' | 'ʼ' => '\'',
        c if c.is_whitespace() => ' ',
        c => c,
    }
}

/// Scripts written without spaces between words: "whole word" means nothing there.
fn unspaced(c: char) -> bool {
    matches!(u32::from(c),
        0x0E00..=0x0EFF | 0x1000..=0x109F | 0x1780..=0x17FF // Thai, Lao, Burmese, Khmer
        | 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF) // kana, Han
}

/// Whether two neighbouring characters belong to the same word.
fn joined(a: char, b: char) -> bool {
    let word = |c: char| (c.is_alphanumeric() || c == '_') && !unspaced(c);
    word(a) && word(b)
}

/// A text to search, with the places of each character, so that thousands of keywords do not each
/// walk through all of it.
struct Haystack {
    chars: Vec<char>,
    at: HashMap<char, Vec<usize>>,
}

impl Haystack {
    fn new(texts: &[&str], fold: bool) -> Haystack {
        let mut chars = vec![];
        for t in texts {
            // Between two texts: a character no keyword holds, so none is found across them.
            chars.push('\0');
            chars.extend(needle(t, fold));
        }
        let mut at: HashMap<char, Vec<usize>> = HashMap::new();
        for (i, &c) in chars.iter().enumerate() {
            at.entry(c).or_default().push(i);
        }
        Haystack { chars, at }
    }

    fn has(&self, key: &[char], whole_word: bool) -> bool {
        let (Some(first), Some(&last)) = (key.first(), key.last()) else { return false };
        self.at.get(first).is_some_and(|places| {
            places.iter().any(|&i| {
                let end = i + key.len();
                self.chars.get(i..end) == Some(key)
                    && !(whole_word
                        && (i > 0 && joined(self.chars[i - 1], *first) || self.chars.get(end).is_some_and(|&next| joined(last, next))))
            })
        })
    }
}

fn needle(text: &str, fold: bool) -> Vec<char> {
    let chars = text.chars().map(plain);
    if fold {
        chars.flat_map(char::to_lowercase).collect()
    } else {
        chars.collect()
    }
}

/// The searched texts, folded and as written (the latter only once an entry asks for it).
struct Scan<'a> {
    texts: Vec<&'a str>,
    folded: Haystack,
    exact: Option<Haystack>,
}

impl<'a> Scan<'a> {
    fn new(texts: Vec<&'a str>) -> Scan<'a> {
        Scan { folded: Haystack::new(&texts, true), exact: None, texts }
    }

    /// The first of `keys` that is mentioned.
    fn find<'k>(&mut self, e: &Entry, keys: &'k [String], resolve: &impl Fn(&str) -> String) -> Option<&'k String> {
        let texts = &self.texts;
        let hay = if e.case_sensitive { self.exact.get_or_insert_with(|| Haystack::new(texts, false)) } else { &self.folded };
        keys.iter().find(|k| {
            let key = if k.contains(['{', '<']) { needle(resolve(k).trim(), !e.case_sensitive) } else { needle(k.trim(), !e.case_sensitive) };
            hay.has(&key, e.whole_word)
        })
    }

    /// The keyword that brings the entry in, if its keywords are mentioned.
    fn hit(&mut self, e: &Entry, resolve: &impl Fn(&str) -> String) -> Option<String> {
        let by = self.find(e, &e.keys, resolve)?;
        if !e.secondary.is_empty() {
            self.find(e, &e.secondary, resolve)?;
        }
        Some(by.clone())
    }
}

impl Book {
    /// What the next reply gets from this book: `history` are the chat's messages, oldest first,
    /// ending with the newest; `resolve` fills in `{{char}}` and `{{user}}`. In the book's order.
    pub fn select(&self, history: &[&str], resolve: impl Fn(&str) -> String) -> Vec<Hit> {
        let usable = |e: &&Entry| e.enabled && !e.content.trim().is_empty();
        if !self.entries.iter().any(|e| usable(&e)) {
            return vec![];
        }
        let mut scan = Scan::new(history[history.len().saturating_sub(self.scan_depth)..].to_vec());
        let mut found: Vec<Option<Hit>> = self
            .entries
            .iter()
            .map(|e| {
                let by = if !usable(&e) {
                    None
                } else if e.constant {
                    Some(String::new())
                } else {
                    scan.hit(e, &resolve)
                };
                by.map(|by| self.hit(e, by, &resolve))
            })
            .collect();
        if self.recursive {
            let texts: Vec<String> = found.iter().flatten().map(|h| h.content.clone()).collect();
            let mut scan = Scan::new(texts.iter().map(String::as_str).collect());
            for (e, slot) in self.entries.iter().zip(&mut found) {
                if slot.is_none() && usable(&e) {
                    *slot = scan.hit(e, &resolve).map(|by| self.hit(e, by, &resolve));
                }
            }
        }
        within(found.into_iter().flatten().collect(), self.budget)
    }

    fn hit(&self, e: &Entry, by: String, resolve: &impl Fn(&str) -> String) -> Hit {
        let title = if e.title.trim().is_empty() { e.keys.first().cloned().unwrap_or_default() } else { e.title.clone() };
        Hit {
            book: self.name.clone(),
            id: e.id.clone(),
            title,
            by,
            content: resolve(e.content.trim()),
            constant: e.constant,
            order: e.order,
            priority: e.priority,
        }
    }

    /// How many keywords are regular expressions, which are only compared as text.
    pub fn regex_keys(&self) -> usize {
        self.entries.iter().flat_map(|e| e.keys.iter().chain(&e.secondary)).filter(|k| is_regex(k)).count()
    }

    /// Trims keywords, drops empty ones, keeps the settings in their range and gives every entry an
    /// id of its own (existing ones stay).
    pub fn tidy(&mut self) {
        self.name = self.name.trim().to_string();
        self.scan_depth = self.scan_depth.clamp(1, MAX_SCAN_DEPTH);
        self.budget = self.budget.min(MAX_BUDGET);
        let mut taken: HashSet<String> = self.entries.iter().map(|e| e.id.clone()).collect();
        let mut seen = HashSet::new();
        let mut next = 0usize;
        for e in &mut self.entries {
            for keys in [&mut e.keys, &mut e.secondary] {
                keys.iter_mut().for_each(|k| *k = k.trim().to_string());
                keys.retain(|k| !k.is_empty());
            }
            if e.id.is_empty() || e.id.len() > 100 || seen.contains(&e.id) {
                while taken.contains(&next.to_string()) {
                    next += 1;
                }
                e.id = next.to_string();
                taken.insert(e.id.clone());
            }
            seen.insert(e.id.clone());
        }
    }

    /// Whether the entries are within the limits above.
    pub fn fits_limits(&self) -> bool {
        let short = |s: &str, max: usize| s.len() <= max || s.chars().count() <= max;
        self.entries.len() <= MAX_ENTRIES
            && self.entries.iter().map(|e| e.keys.len() + e.secondary.len()).sum::<usize>() <= MAX_ALL_KEYS
            && short(&self.name, MAX_NAME_CHARS)
            && short(&self.description, MAX_DESCRIPTION_CHARS)
            && self.entries.iter().all(|e| {
                short(&e.content, MAX_CONTENT_CHARS)
                    && short(&e.title, MAX_TITLE_CHARS)
                    && [&e.keys, &e.secondary].iter().all(|keys| keys.len() <= MAX_KEYS && keys.iter().all(|k| short(k, MAX_KEY_CHARS)))
            })
    }

    /// Leaves out what is over the number of entries and keywords (a card's own book is not
    /// checked when the card is taken in).
    pub fn clip(&mut self) {
        self.entries.truncate(MAX_ENTRIES);
        let mut left = MAX_ALL_KEYS;
        self.entries.retain(|e| {
            let keys = e.keys.len() + e.secondary.len();
            let fits = keys <= left;
            left -= if fits { keys } else { 0 };
            fits
        });
    }

    /// The book as a SillyTavern World Info file. `priority` and the book's settings are extra
    /// fields SillyTavern does not know; [`read`] takes them back.
    pub fn to_world_info(&self) -> Value {
        let entries: Map<String, Value> = self
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let entry = json!({
                    "uid": i, "key": e.keys, "keysecondary": e.secondary, "comment": e.title, "content": e.content,
                    "constant": e.constant, "vectorized": false, "selective": !e.secondary.is_empty(), "selectiveLogic": 0,
                    "addMemo": true, "order": e.order, "priority": e.priority, "position": 0, "disable": !e.enabled,
                    "excludeRecursion": false, "preventRecursion": false, "delayUntilRecursion": false,
                    "probability": 100, "useProbability": true, "depth": 4, "group": "", "groupOverride": false,
                    "groupWeight": 100, "scanDepth": null, "caseSensitive": e.case_sensitive, "matchWholeWords": e.whole_word,
                    "useGroupScoring": null, "automationId": "", "role": null, "sticky": 0, "cooldown": 0, "delay": 0,
                    "displayIndex": i,
                });
                (i.to_string(), entry)
            })
            .collect();
        json!({
            "name": self.name, "description": self.description, "scan_depth": self.scan_depth,
            "token_budget": self.budget, "recursive_scanning": self.recursive, "entries": entries,
        })
    }
}

/// A keyword written as a regular expression the way SillyTavern does: `/…/` with flags.
pub fn is_regex(key: &str) -> bool {
    key.trim()
        .strip_prefix('/')
        .and_then(|rest| rest.rsplit_once('/'))
        .is_some_and(|(body, flags)| !body.is_empty() && flags.chars().all(|c| "dgimsuvy".contains(c)))
}

/// The book inside a card's raw JSON (V2/V3 under `data`, some tools at the top). None: no book.
pub fn card_book(raw: &Value) -> Option<Book> {
    [raw.pointer("/data/character_book"), raw.get("character_book")].into_iter().flatten().find_map(read_book)
}

/// Reads a lorebook file: SillyTavern World Info, a bare `character_book`, a V3 `lorebook_v3`
/// file, or a card with a book. None: none of these.
pub fn read(v: &Value) -> Option<Book> {
    read_book(v).or_else(|| card_book(v)).or_else(|| v.get("data").and_then(read_book))
}

fn read_book(v: &Value) -> Option<Book> {
    let raw: Vec<(Option<&String>, &Value)> = match v.get("entries")? {
        Value::Object(map) => map.iter().map(|(k, e)| (Some(k), e)).collect(),
        Value::Array(list) => list.iter().map(|e| (None, e)).collect(),
        _ => return None,
    };
    let any = !raw.is_empty();
    let mut entries: Vec<(i64, Entry)> = raw.into_iter().filter_map(|(k, e)| read_entry(k, e)).collect();
    if any && entries.is_empty() {
        return None;
    }
    // A JSON object has no order of its own: World Info is listed by `displayIndex`, else `uid`.
    entries.sort_by_key(|(place, _)| *place);
    let text = |key: &str, max: usize| v.get(key).and_then(Value::as_str).unwrap_or_default().trim().chars().take(max).collect::<String>();
    let mut book = Book {
        name: text("name", MAX_NAME_CHARS),
        description: text("description", MAX_DESCRIPTION_CHARS),
        scan_depth: count(v.get("scan_depth")).unwrap_or(DEFAULT_SCAN_DEPTH),
        budget: count(v.get("token_budget")).unwrap_or(DEFAULT_BUDGET),
        recursive: v.get("recursive_scanning").and_then(Value::as_bool).unwrap_or(false),
        entries: entries.into_iter().map(|(_, e)| e).collect(),
    };
    book.tidy();
    Some(book)
}

/// A number that may be written as 4, 4.0 or "4".
fn number(v: Option<&Value>) -> Option<i64> {
    let v = v?;
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str()?.trim().parse().ok())
}

fn count(v: Option<&Value>) -> Option<usize> {
    number(v).and_then(|n| usize::try_from(n).ok())
}

/// Keywords as a list, or as one text with commas (older files).
fn keys(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).map(String::from).collect(),
        Some(Value::String(s)) if is_regex(s) => vec![s.clone()],
        Some(Value::String(s)) => s.split(',').map(String::from).collect(),
        _ => vec![],
    }
}

/// One entry of either format, with its place in the list. None: not an entry.
fn read_entry(map_key: Option<&String>, v: &Value) -> Option<(i64, Entry)> {
    let first = |names: &[&str]| names.iter().find_map(|n| v.get(*n).filter(|x| !x.is_null()));
    let extension = |name: &str| v.get("extensions").and_then(|x| x.get(name)).filter(|x| !x.is_null());
    let flag = |names: &[&str]| first(names).and_then(Value::as_bool);
    let keyed = first(&["keys", "key"]);
    let content = first(&["content"]).and_then(Value::as_str);
    if keyed.is_none() && content.is_none() {
        return None;
    }
    let id = match first(&["id", "uid"]) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => map_key.cloned().unwrap_or_default(),
    };
    let title = ["name", "comment"].iter().filter_map(|k| v.get(*k)?.as_str()).map(str::trim).find(|t| !t.is_empty()).unwrap_or_default();
    // Secondary keywords only count with `selective`. "Not any" and "not all" (`selectiveLogic` 1
    // and 2) are not supported: read as "one of them", they would mean the opposite, so the
    // entry then goes by its first keywords alone.
    let logic = number(first(&["selectiveLogic"]).or_else(|| extension("selectiveLogic"))).unwrap_or(0);
    let selective = flag(&["selective"]).unwrap_or(false) && !matches!(logic, 1 | 2);
    let place = map_key.map_or(0, |k| {
        number(first(&["displayIndex"])).or_else(|| number(first(&["uid"]))).or_else(|| k.parse().ok()).unwrap_or(i64::MAX)
    });
    let entry = Entry {
        id,
        title: title.chars().take(MAX_TITLE_CHARS).collect(),
        keys: keys(keyed),
        secondary: if selective { keys(first(&["secondary_keys", "keysecondary"])) } else { vec![] },
        content: content.unwrap_or_default().to_string(),
        enabled: flag(&["enabled"]).unwrap_or(true) && !flag(&["disable"]).unwrap_or(false),
        constant: flag(&["constant"]).unwrap_or(false),
        case_sensitive: flag(&["case_sensitive", "caseSensitive"])
            .or_else(|| extension("case_sensitive").and_then(Value::as_bool))
            .unwrap_or(false),
        whole_word: flag(&["whole_word", "matchWholeWords"])
            .or_else(|| extension("match_whole_words").and_then(Value::as_bool))
            .unwrap_or(true),
        order: number(first(&["insertion_order", "order"])).unwrap_or(DEFAULT_ORDER),
        priority: number(first(&["priority"])).unwrap_or(DEFAULT_PRIORITY),
    };
    Some((place, entry))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str, keys: &[&str], content: &str) -> Entry {
        Entry { title: title.into(), keys: keys.iter().map(|k| k.to_string()).collect(), content: content.into(), ..Entry::default() }
    }

    fn book(entries: Vec<Entry>) -> Book {
        let mut b = Book { entries, ..Book::default() };
        b.tidy();
        b
    }

    fn names(t: &str) -> String {
        crate::prompt::resolve(t, "Mara", "Lukas")
    }

    /// Titles of what `history` brings in.
    fn titles(b: &Book, history: &[&str]) -> Vec<String> {
        b.select(history, names).into_iter().map(|h| h.title).collect()
    }

    fn finds(key: &str, whole_word: bool, case_sensitive: bool, text: &str) -> bool {
        let e = Entry { whole_word, case_sensitive, ..entry("x", &[key], "text") };
        !book(vec![e]).select(&[text], names).is_empty()
    }

    #[test]
    fn keywords_umlauts_cyrillic_words_and_case() {
        assert!(finds("Fähre", true, false, "die FÄHRE legt ab"));
        assert!(finds("ÖL", true, false, "kein öl mehr."));
        assert!(!finds("Öl", true, false, "Köln im Regen, Ölfass"));
        assert!(finds("Öl", false, false, "Köln und ein Ölfass"));
        assert!(!finds("Tür", true, false, "Türme"), "the end of the word counts too");
        assert!(finds("маяк", true, false, "Старый МАЯК горит."));
        assert!(!finds("маяк", true, false, "у маяка"));
        assert!(finds("маяк", false, false, "у маяка"));
        assert!(finds("Rose", true, true, "Rose lacht") && !finds("Rose", true, true, "eine rose"));
        assert!(finds("old mill", true, false, "the Old\nMill burns"));
        assert!(finds("Mara's lamp", true, false, "Mara’s lamp"));
        assert!(finds("灯台", true, false, "古い灯台が見える"), "no spaces between words there");
        assert!(finds("{{user}}", true, false, "Hello, Lukas!"));
        assert!(finds("C++", true, false, "writes C++ code") && finds("ILSE", true, false, "Ilse"));
        assert!(!finds("", false, false, "anything") && !finds("  ", false, false, "a  b"));
        assert!(finds("aa", true, false, "aaa aa"), "a later place counts when the first is inside a word");
    }

    #[test]
    fn a_keyword_is_not_found_across_two_messages() {
        let b = book(vec![entry("mill", &["old mill"], "It burned.")]);
        assert!(titles(&b, &["so old", "mill"]).is_empty());
    }

    #[test]
    fn secondary_constant_disabled_and_empty() {
        let b = book(vec![
            Entry { secondary: vec!["storm".into(), "Nebel".into()], ..entry("both", &["lamp"], "a") },
            Entry { constant: true, ..entry("always", &[], "b") },
            Entry { enabled: false, constant: true, ..entry("off", &["lamp"], "c") },
            entry("empty", &["lamp"], "  "),
        ]);
        assert_eq!(titles(&b, &["the lamp"]), ["always"]);
        assert_eq!(titles(&b, &["Nebel", "the lamp"]), ["both", "always"]);
        assert_eq!(titles(&b, &[]), ["always"]);
        let hits = b.select(&["Nebel um die Lamp"], names);
        assert_eq!((hits[0].by.as_str(), hits[1].by.as_str()), ("lamp", ""));
    }

    #[test]
    fn only_the_last_messages_are_searched() {
        let mut b = book(vec![entry("lamp", &["lamp"], "a")]);
        assert_eq!(titles(&b, &["lamp", "2", "3", "4"]).len(), 1);
        assert!(titles(&b, &["lamp", "2", "3", "4", "5"]).is_empty());
        b.scan_depth = 5;
        assert_eq!(titles(&b, &["lamp", "2", "3", "4", "5"]).len(), 1);
    }

    #[test]
    fn overflow_keeps_priority_then_order() {
        let long = "x".repeat(290); // 98 tokens with its separator
        let e = |title: &str, priority, order| Entry { priority, order, ..entry(title, &["k"], &format!("{title}{long}")) };
        let mut b = book(vec![e("a", 1, 900), e("b", 5, 10), e("c", 5, 20), e("d", 9, 1)]);
        b.budget = 200;
        assert_eq!(titles(&b, &["k"]), ["c", "d"], "priority 9, then of the two with 5 the higher order");
        b.budget = 100;
        assert_eq!(titles(&b, &["k"]), ["d"]);
        b.entries[0].constant = true;
        assert_eq!(titles(&b, &["k"]), ["a"], "constant entries come before any priority");
        b.budget = 0;
        assert!(titles(&b, &["k"]).is_empty());
        // One that is too long on its own does not block the others.
        let mut b = book(vec![Entry { priority: 99, ..entry("huge", &["k"], &"y".repeat(5000)) }, entry("small", &["k"], "z")]);
        b.budget = 100;
        assert_eq!(titles(&b, &["k"]), ["small"]);
    }

    #[test]
    fn recursion_is_one_round() {
        let mut b = book(vec![
            entry("third", &["cellar"], "The end."),
            entry("second", &["keeper"], "The keeper hides in the cellar."),
            entry("first", &["lamp"], "The keeper lit it."),
        ]);
        assert_eq!(titles(&b, &["lamp"]), ["first"]);
        b.recursive = true;
        assert_eq!(titles(&b, &["lamp"]), ["second", "first"], "the cellar would be a second round");
    }

    #[test]
    fn text_is_in_order_resolved_and_without_doubles() {
        let b = book(vec![
            Entry { order: 200, ..entry("late", &["k"], "{{char}} waits for {{user}}.") },
            Entry { order: 5, ..entry("early", &["k"], " First. ") },
            Entry { order: 7, ..entry("again", &["k"], "First.") },
        ]);
        let hits = b.select(&["k"], names);
        assert_eq!(text(&merge(hits)), "First.\n\nMara waits for Lukas.");
        assert_eq!(text(&[]), "");
    }

    #[test]
    fn reads_a_character_book() {
        let card = json!({ "spec": "chara_card_v2", "data": { "name": "Mara", "character_book": {
            "name": "Coast", "scan_depth": 6, "token_budget": 300, "recursive_scanning": true, "extensions": {},
            "entries": [
                { "id": 7, "keys": ["lamp", " "], "secondary_keys": ["storm"], "selective": true, "content": "Old.", "comment": "Lamp",
                  "enabled": true, "insertion_order": 3, "priority": 4, "case_sensitive": true, "extensions": { "match_whole_words": false } },
                { "keys": ["pier"], "secondary_keys": ["fog"], "selective": false, "content": "Wood.", "enabled": false, "insertion_order": 1 },
            ],
        }}});
        let b = card_book(&card).unwrap();
        assert_eq!(read(&card).as_ref(), Some(&b));
        assert_eq!((b.name.as_str(), b.scan_depth, b.budget, b.recursive), ("Coast", 6, 300, true));
        let e = &b.entries[0];
        assert_eq!((e.id.as_str(), e.title.as_str(), &e.keys, &e.secondary), ("7", "Lamp", &vec!["lamp".to_string()], &vec!["storm".to_string()]));
        assert_eq!((e.order, e.priority, e.case_sensitive, e.whole_word), (3, 4, true, false));
        let e = &b.entries[1];
        assert!(e.secondary.is_empty() && !e.enabled && e.whole_word && !e.id.is_empty());
        assert!(card_book(&json!({ "data": { "name": "Mara", "character_book": null } })).is_none());
    }

    #[test]
    fn reads_world_info_and_counts_regex() {
        let file = json!({ "entries": {
            "10": { "uid": 10, "key": ["/drag(on|ons)/i", "wyrm"], "keysecondary": [], "comment": "Dragons", "content": "Big.", "selective": true, "order": 50, "disable": false, "caseSensitive": null, "matchWholeWords": null },
            "2": { "uid": 2, "key": "harbour, pier", "keysecondary": ["night"], "comment": "", "content": "Wet.", "constant": true, "selective": true, "selectiveLogic": 2, "disable": true },
        }});
        let b = read(&file).unwrap();
        assert_eq!(b.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["2", "10"]);
        assert_eq!(b.entries[0].keys, ["harbour", "pier"]);
        assert!(b.entries[0].constant && !b.entries[0].enabled && b.entries[0].secondary.is_empty());
        assert_eq!((b.regex_keys(), b.entries[1].keys[0].as_str(), b.entries[1].order), (1, "/drag(on|ons)/i", 50));
        assert!(titles(&b, &["dragons"]).is_empty(), "a regular expression is only text");
        assert_eq!(titles(&b, &["it says /DRAG(on|ons)/i here"]), ["Dragons"]);
        assert!(!is_regex("and/or") && !is_regex("/") && !is_regex("//") && !is_regex("/home/user"));
    }

    #[test]
    fn world_info_round_trip() {
        let mut b = book(vec![
            Entry { secondary: vec!["Sturm".into()], case_sensitive: true, whole_word: false, order: -3, priority: 77, ..entry("Fähre", &["Fähre", "/x/i"], "Ein Boot.") },
            Entry { enabled: false, constant: true, ..entry("Маяк", &[], "Свет.") },
        ]);
        (b.name, b.description, b.scan_depth, b.budget, b.recursive) = ("Küste".into(), "Nord".into(), 9, 1234, true);
        let text = b.to_world_info().to_string();
        assert_eq!(read(&serde_json::from_str(&text).unwrap()), Some(b));
    }

    #[test]
    fn other_files_are_no_lorebook() {
        for v in [json!({}), json!([]), json!("x"), json!({ "entries": 3 }), json!({ "entries": [1, "a"] }), json!({ "entries": [{ "date": 1 }] }), json!({ "name": "Mara", "description": "x" })] {
            assert_eq!(read(&v), None, "{v}");
        }
        assert_eq!(read(&json!({ "entries": {} })).map(|b| b.entries.len()), Some(0));
        assert_eq!(read(&json!({ "spec": "lorebook_v3", "data": { "entries": [{ "keys": ["a"], "content": "b" }] } })).map(|b| b.entries.len()), Some(1));
    }

    #[test]
    fn ids_stay_unique_and_limits_hold() {
        let with = |id: &str| Entry { id: id.into(), ..entry("t", &["k"], "c") };
        let mut b = book(vec![with("1"), with(""), with("1"), with("0"), with("x")]);
        let ids: HashSet<&str> = b.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids.len(), 5);
        assert_eq!((b.entries[0].id.as_str(), b.entries[3].id.as_str(), b.entries[4].id.as_str()), ("1", "0", "x"));
        assert!(b.fits_limits());
        b.entries[0].content = "ä".repeat(MAX_CONTENT_CHARS);
        assert!(b.fits_limits(), "characters, not bytes");
        b.entries[0].content.push('x');
        assert!(!b.fits_limits());
        b.entries[0].content.clear();
        let many = |n: usize| Entry { keys: vec!["k".into(); n], ..entry("t", &[], "c") };
        b.entries = vec![many(MAX_KEYS); MAX_ALL_KEYS / MAX_KEYS];
        assert!(b.fits_limits());
        b.entries.push(many(1));
        assert!(!b.fits_limits());
        b.clip();
        assert!(b.fits_limits() && b.entries.len() == MAX_ALL_KEYS / MAX_KEYS);
    }

    /// Thousands of entries against long messages stay quick (this runs with every message).
    #[test]
    fn a_big_book_is_quick() {
        let entries = (0..MAX_ENTRIES).map(|i| entry(&format!("e{i}"), &[&format!("name{i}"), &format!("place{i}")], "text")).collect();
        let long = "Der Wind geht über die Insel, und name4999 wartet. ".repeat(1000);
        let started = std::time::Instant::now();
        assert_eq!(titles(&book(entries), &[&long, &long, &long, &long]), ["e4999"]);
        assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
    }
}
