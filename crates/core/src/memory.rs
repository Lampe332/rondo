//! What a long chat remembers: a running summary of the messages that no longer fit into the
//! context, facts the user pinned, and a director's note. All of it goes to the end of the last
//! user message (layout B, `docs/cache.md`), so head and history stay the same and the cache
//! holds. Also the two side requests of a chat: writing that summary and proposing the user's
//! next reply.

use crate::prompt::{ChatMsg, Language, resolve};

/// Longest summary the model may write, in tokens. A prompt keeps this much room for it.
pub const SUMMARY_TOKENS: usize = 500;

/// Longest summary in characters, written by the model or by hand.
pub const SUMMARY_CHARS: usize = 4000;

/// Longest single suggestion in characters.
const SUGGESTION_CHARS: usize = 600;

/// The turn that stands for the user while the model proposes what the user could write.
pub(crate) const PAUSE: &str = "(Kurze Pause im Rollenspiel.)";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Memory {
    /// Empty unless messages were left out of the prompt.
    pub summary: String,
    pub facts: Vec<String>,
    pub note: String,
}

impl Memory {
    /// What was: the summary, then the facts, each only when it says something.
    pub(crate) fn past(&self, char_name: &str, user_name: &str) -> Vec<String> {
        let text = |t: &str| resolve(t.trim(), char_name, user_name);
        let mut parts = vec![];
        if !self.summary.trim().is_empty() {
            parts.push(format!("[Was bisher geschah: {}]", text(&self.summary)));
        }
        let facts: Vec<String> =
            self.facts.iter().filter(|f| !f.trim().is_empty()).map(|f| format!("- {}", text(f))).collect();
        if !facts.is_empty() {
            parts.push(format!("[Gemerkte Fakten:\n{}]", facts.join("\n")));
        }
        parts
    }

    /// What applies now: the director's note.
    pub(crate) fn direction(&self, char_name: &str, user_name: &str) -> Option<String> {
        let note = self.note.trim();
        (!note.is_empty()).then(|| format!("[Regie-Notiz: {}]", resolve(note, char_name, user_name)))
    }
}

/// The request for a summary: the old summary and the passage that follows it become the new
/// one. `passage` is made of [`line`]s.
pub fn summary_request(lang: Language, char_name: &str, user_name: &str, old: &str, passage: &str) -> Vec<ChatMsg> {
    let w = summary_words(lang);
    let names = |t: &str| t.replace("{char}", char_name).replace("{user}", user_name);
    let old = if old.trim().is_empty() { w.none } else { old.trim() };
    vec![
        ChatMsg { role: "system", content: names(w.system) },
        ChatMsg {
            role: "user",
            content: format!("{}\n{old}\n\n{}\n{}\n\n{}", w.old, w.passage, passage.trim(), names(w.order)),
        },
    ]
}

/// One message as a line of a summary's passage.
pub fn line(name: &str, text: &str) -> String {
    format!("{name}: {}", text.trim())
}

struct SummaryWords {
    system: &'static str,
    old: &'static str,
    none: &'static str,
    passage: &'static str,
    order: &'static str,
}

/// The words of the summary request in the language of the chat. German is the default of the
/// app and also stands for "no language chosen", so it asks for the language of the story.
fn summary_words(lang: Language) -> SummaryWords {
    match lang {
        Language::De => SummaryWords {
            system: "Du führst das Gedächtnis einer Geschichte zwischen {char} und {user}. Du fasst nüchtern zusammen, was geschehen ist. Du bewertest nichts, erfindest nichts und schreibst die Geschichte nicht weiter.",
            old: "Bisherige Zusammenfassung:",
            none: "(Noch keine.)",
            passage: "Neuer Abschnitt der Geschichte:",
            order: "Schreibe eine neue Zusammenfassung, die die bisherige und den neuen Abschnitt vereint. Halte fest: Namen und Beziehungen, Orte, wichtige Ereignisse in ihrer Reihenfolge, Versprechen und Abmachungen, offene Fäden und die Lage am Ende. Wichtiges aus der bisherigen Zusammenfassung bleibt erhalten, Nebensachen fallen weg. Höchstens 300 Wörter, in der dritten Person, in der Sprache der Geschichte, als Fließtext ohne Überschrift. Gib nur die Zusammenfassung aus.",
        },
        Language::En => SummaryWords {
            system: "You keep the memory of a story between {char} and {user}. You sum up soberly what happened. You judge nothing, invent nothing and do not continue the story.",
            old: "Summary so far:",
            none: "(None yet.)",
            passage: "New passage of the story:",
            order: "Write a new summary that unites the summary so far and the new passage. Record: names and relationships, places, important events in their order, promises and agreements, open threads and the situation at the end. Keep what matters from the summary so far, drop side details. At most 300 words, in the third person, in English, as plain prose without a heading. Output only the summary.",
        },
        Language::Es => SummaryWords {
            system: "Llevas la memoria de una historia entre {char} y {user}. Resumes con sobriedad lo que ha pasado. No juzgas nada, no inventas nada y no continúas la historia.",
            old: "Resumen hasta ahora:",
            none: "(Todavía ninguno.)",
            passage: "Nuevo pasaje de la historia:",
            order: "Escribe un nuevo resumen que una el resumen hasta ahora y el nuevo pasaje. Recoge: nombres y relaciones, lugares, hechos importantes en su orden, promesas y acuerdos, hilos abiertos y la situación al final. Conserva lo importante del resumen anterior y deja fuera los detalles menores. Como máximo 300 palabras, en tercera persona, en español, en prosa sin título. Devuelve solo el resumen.",
        },
        Language::Ru => SummaryWords {
            system: "Ты ведёшь память истории между {char} и {user}. Ты сдержанно пересказываешь, что произошло. Ты ничего не оцениваешь, ничего не выдумываешь и не продолжаешь историю.",
            old: "Краткое содержание до этого момента:",
            none: "(Пока нет.)",
            passage: "Новый отрывок истории:",
            order: "Напиши новое краткое содержание, которое объединяет прежнее и новый отрывок. Отметь: имена и отношения, места, важные события по порядку, обещания и договорённости, незавершённые линии и положение в конце. Важное из прежнего содержания сохрани, мелочи опусти. Не более 300 слов, в третьем лице, на русском языке, сплошным текстом без заголовка. Выведи только краткое содержание.",
        },
    }
}

/// The summary out of what the model wrote, without thoughts, headings and preambles. `cut` says
/// that the model ran into its token limit; the half sentence at the end then goes away.
pub fn clean_summary(raw: &str, cut: bool) -> Option<String> {
    let text = plain(raw);
    let mut lines: Vec<&str> = text.lines().map(str::trim).collect();
    while let Some(first) = lines.first() {
        let bare = first.trim_matches(|c: char| "#*_: ".contains(c)).to_lowercase();
        let heading = HEADINGS.contains(&bare.as_str());
        let preamble = first.trim_end_matches('*').ends_with(':') && bare.chars().count() < 100;
        if first.is_empty() || (lines.len() > 1 && (heading || preamble)) {
            lines.remove(0);
        } else {
            break;
        }
    }
    let mut text = lines.join("\n").replace("**", "").trim().to_string();
    let labelled = text.split_once(':').filter(|(label, _)| HEADINGS.contains(&label.trim().to_lowercase().as_str()));
    if let Some((_, rest)) = labelled {
        text = rest.trim().to_string();
    }
    if cut || text.chars().count() > SUMMARY_CHARS {
        text = whole_sentences(&clip(&text, SUMMARY_CHARS));
    }
    text.chars().any(char::is_alphanumeric).then_some(text)
}

const HEADINGS: [&str; 12] = [
    "zusammenfassung",
    "neue zusammenfassung",
    "bisherige zusammenfassung",
    "summary",
    "new summary",
    "summary so far",
    "resumen",
    "nuevo resumen",
    "resumen hasta ahora",
    "краткое содержание",
    "новое краткое содержание",
    "резюме",
];

/// The text in pieces of at most `max` characters, cut at a line, a sentence or a word where
/// there is one. For a message that alone is longer than a summary request may be.
pub fn split_text(text: &str, max: usize) -> Vec<String> {
    let max = max.max(1);
    let mut rest = text.trim();
    let mut parts = Vec::new();
    while rest.chars().count() > max {
        let limit = rest.char_indices().nth(max).map_or(rest.len(), |(i, _)| i);
        let window = &rest[..limit];
        let good = |i: usize| i > limit / 2;
        let at = window
            .rfind('\n')
            .filter(|i| good(*i))
            .or_else(|| window.rfind(". ").map(|i| i + 1).filter(|i| good(*i)))
            .or_else(|| window.rfind(' ').filter(|i| good(*i)))
            .unwrap_or(limit);
        parts.push(rest[..at].trim().to_string());
        rest = rest[at..].trim_start();
    }
    if !rest.is_empty() {
        parts.push(rest.to_string());
    }
    parts.retain(|p| !p.is_empty());
    parts
}

/// What the user wants proposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SuggestKind {
    /// Finished replies in the voice of the user's figure.
    Reply,
    /// Short directions the story could take.
    Idea,
}

impl SuggestKind {
    /// Tokens the model may write for `n` suggestions.
    pub fn tokens(self, n: usize) -> i64 {
        let each = match self {
            Self::Reply => 120,
            Self::Idea => 60,
        };
        i64::try_from(each * n + 40).unwrap_or(i64::MAX)
    }
}

/// The per-reply order for `n` suggestions, in the language of the chat.
pub fn suggest_order(
    lang: Language,
    kind: SuggestKind,
    n: usize,
    hint: &str,
    char_name: &str,
    user_name: &str,
) -> String {
    let (order, wish) = match (lang, kind) {
        (Language::De, SuggestKind::Reply) => (
            "Schreibe jetzt nicht als {char}. Schlage {n} verschiedene kurze Antworten vor, die {user} als Nächstes schreiben könnte. Schreibe sie aus der Sicht von {user}, im Stil und in der Sprache, in der {user} bisher geschrieben hat, je ein bis zwei Sätze. Gib nur eine nummerierte Liste aus, ohne Einleitung und ohne Erklärung.",
            "Wunsch dazu:",
        ),
        (Language::De, SuggestKind::Idea) => (
            "Schreibe jetzt nicht als {char}. Nenne {n} verschiedene Ideen, wie {user} die Geschichte weiterführen könnte. Je eine Idee in einem kurzen Satz, in der Sprache der Geschichte. Gib nur eine nummerierte Liste aus, ohne Einleitung und ohne Erklärung.",
            "Wunsch dazu:",
        ),
        (Language::En, SuggestKind::Reply) => (
            "Do not write as {char} now. Propose {n} different short replies that {user} could write next. Write them from the point of view of {user}, in English and in the style {user} has written in so far, one or two sentences each. Output only a numbered list, without an introduction or an explanation.",
            "A wish for them:",
        ),
        (Language::En, SuggestKind::Idea) => (
            "Do not write as {char} now. Name {n} different ideas how {user} could take the story further. One idea per item in one short sentence, in English. Output only a numbered list, without an introduction or an explanation.",
            "A wish for them:",
        ),
        (Language::Es, SuggestKind::Reply) => (
            "Ahora no escribas como {char}. Propón {n} respuestas breves y distintas que {user} podría escribir a continuación. Escríbelas desde el punto de vista de {user}, en español y con el estilo que {user} ha usado hasta ahora, de una o dos frases cada una. Devuelve solo una lista numerada, sin introducción ni explicación.",
            "Un deseo para ellas:",
        ),
        (Language::Es, SuggestKind::Idea) => (
            "Ahora no escribas como {char}. Nombra {n} ideas distintas de cómo {user} podría continuar la historia. Una idea por punto en una frase breve, en español. Devuelve solo una lista numerada, sin introducción ni explicación.",
            "Un deseo para ellas:",
        ),
        (Language::Ru, SuggestKind::Reply) => (
            "Сейчас не пиши за {char}. Предложи {n} разных коротких ответа, которые {user} может написать дальше. Пиши от лица {user}, на русском языке и в том стиле, в котором {user} писал до сих пор, по одному-два предложения. Выведи только нумерованный список, без вступления и пояснений.",
            "Пожелание к ним:",
        ),
        (Language::Ru, SuggestKind::Idea) => (
            "Сейчас не пиши за {char}. Назови {n} разных идеи, как {user} может продолжить историю. Каждая идея в одном коротком предложении, на русском языке. Выведи только нумерованный список, без вступления и пояснений.",
            "Пожелание к ним:",
        ),
    };
    let mut text = order.replace("{char}", char_name).replace("{user}", user_name).replace("{n}", &n.to_string());
    let hint = hint.split_whitespace().collect::<Vec<_>>().join(" ");
    if !hint.is_empty() {
        text.push_str(&format!(" {wish} {hint}"));
    }
    text
}

/// The suggestions out of what the model wrote: a numbered list, a list with dashes, a JSON
/// array or plain lines, with or without a preamble. At most `n`, without repeats. `cut` says
/// that the model ran into its token limit; a half item at the end then goes away.
pub fn parse_suggestions(raw: &str, n: usize, user_name: &str, cut: bool) -> Vec<String> {
    let text = plain(raw);
    let mut items = json_items(&text)
        .or_else(|| listed(&text, numbered).map(split_inline))
        .or_else(|| listed(&text, bulleted))
        .unwrap_or_else(|| lines(&text));
    if cut && items.len() > 1 {
        items.pop();
    }
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let Some(item) = clean_suggestion(&item, user_name) else { continue };
        if !out.iter().any(|o| o.to_lowercase() == item.to_lowercase()) {
            out.push(item);
        }
    }
    out.truncate(n);
    out
}

/// The output without thoughts and without the fence of a code block.
fn plain(raw: &str) -> String {
    let text = match raw.rfind("</think>") {
        Some(i) => &raw[i + "</think>".len()..],
        None if raw.trim_start().starts_with("<think>") => "",
        None => raw,
    };
    text.lines().filter(|l| !l.trim_start().starts_with("```")).collect::<Vec<_>>().join("\n").trim().to_string()
}

fn json_items(text: &str) -> Option<Vec<String>> {
    let (from, to) = (text.find('[')?, text.rfind(']')?);
    let values: Vec<serde_json::Value> = serde_json::from_str(text.get(from..=to)?).ok()?;
    let items: Vec<String> = values
        .iter()
        .filter_map(|v| {
            v.as_str().or_else(|| v.as_object()?.values().find_map(|x| x.as_str())).map(str::to_string)
        })
        .collect();
    (!items.is_empty()).then_some(items)
}

/// The items of a list whose items start with `marker`. A line without one continues the item
/// before it; text behind the last item, after an empty line, is the model talking to the user.
fn listed(text: &str, marker: fn(&str) -> Option<&str>) -> Option<Vec<String>> {
    let mut items: Vec<String> = Vec::new();
    let mut behind = String::new();
    let mut gap = false;
    for line in text.lines() {
        if let Some(rest) = marker(line) {
            if let Some(last) = items.last_mut() {
                last.push_str(&std::mem::take(&mut behind));
            }
            items.push(rest.trim().to_string());
            gap = false;
        } else if line.trim().is_empty() {
            gap = true;
        } else if let Some(last) = items.last_mut() {
            if last.is_empty() {
                last.push_str(line.trim());
                gap = false;
            } else if gap {
                behind.push('\n');
                behind.push_str(line.trim());
            } else {
                last.push('\n');
                last.push_str(line.trim());
            }
        }
    }
    (!items.is_empty()).then_some(items)
}

/// Words a model puts before the number: "Option 2:".
const LABELS: [&str; 14] = [
    "vorschlag", "option", "antwort", "idee", "suggestion", "reply", "response", "idea", "opción", "sugerencia",
    "respuesta", "вариант", "ответ", "идея",
];

/// The rest of a line behind its number: `1.`, `2)`, `(3)`, `**4.**`, `Option 5:`.
fn numbered(line: &str) -> Option<&str> {
    let line = line.trim_start().trim_start_matches(['*', '#', ' ', '(', '[', '_']);
    let word = line.split_whitespace().next().unwrap_or_default();
    let label = LABELS.contains(&word.to_lowercase().as_str());
    let line = if label { line[word.len()..].trim_start() } else { line };
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if !(1..=2).contains(&digits) {
        return None;
    }
    let rest = line[digits..].trim_start_matches('*');
    match rest.chars().next() {
        Some('.' | ')' | ':' | ']') => {
            let rest = &rest[1..];
            // "1.5 Liter" and "3:30 Uhr" are no list items.
            if rest.starts_with(|c: char| c.is_ascii_digit()) {
                return None;
            }
            Some(rest.trim_start_matches(['.', ')', ':']).trim_start_matches("**"))
        }
        None if label => Some(""),
        Some(' ') if label => Some(rest.trim_start_matches([' ', '-', '–', '—', ':'])),
        _ => None,
    }
}

fn bulleted(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let rest = line.strip_prefix(['-', '*', '•', '–', '—', '+', '·'])?;
    (rest.starts_with([' ', '\t']) || line.starts_with('•')).then_some(rest)
}

/// "1. A 2. B 3. C" on one line: the numbers inside the only item start items of their own.
fn split_inline(items: Vec<String>) -> Vec<String> {
    let [only] = items.as_slice() else { return items };
    let mut rest = only.as_str();
    let mut out = Vec::new();
    for k in 2..=9 {
        let found = [format!(" {k}. "), format!(" {k}) "), format!(" ({k}) ")]
            .iter()
            .filter_map(|m| rest.find(m.as_str()).map(|i| (i, m.len())))
            .min();
        let Some((at, len)) = found else { break };
        out.push(rest[..at].to_string());
        rest = &rest[at + len..];
    }
    out.push(rest.to_string());
    out
}

/// Output without any list marks: paragraphs if there are several, otherwise lines.
fn lines(text: &str) -> Vec<String> {
    let mut text = text;
    if let Some((first, rest)) = text.split_once('\n') {
        if first.trim_end().trim_end_matches('*').ends_with(':') && !rest.trim().is_empty() {
            text = rest.trim();
        }
    }
    let mut parts: Vec<String> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            open = false;
            continue;
        }
        match parts.last_mut() {
            Some(last) if open => {
                last.push('\n');
                last.push_str(line.trim());
            }
            _ => parts.push(line.trim().to_string()),
        }
        open = true;
    }
    match parts.as_slice() {
        [only] => only.lines().map(str::to_string).collect(),
        _ => parts,
    }
}

fn clean_suggestion(item: &str, user_name: &str) -> Option<String> {
    let bare = item.replace("**", "");
    let mut text = unquote(bare.trim().trim_end_matches(','));
    if let Some((speaker, rest)) = text.split_once(':') {
        if !user_name.is_empty() && speaker.trim().to_lowercase() == user_name.to_lowercase() {
            text = unquote(rest.trim());
        }
    }
    let text = if text.chars().count() > SUGGESTION_CHARS {
        whole_sentences(&clip(text, SUGGESTION_CHARS))
    } else {
        text.to_string()
    };
    text.chars().any(char::is_alphanumeric).then_some(text)
}

/// The text without quotation marks around the whole of it. Marks inside mean that only a part
/// is spoken ("Hallo", sage ich, "da bin ich"), so then they stay.
fn unquote(text: &str) -> &str {
    let text = text.trim();
    for (open, close) in [('"', '"'), ('„', '“'), ('„', '”'), ('“', '”'), ('«', '»'), ('»', '«'), ('‚', '‘'), ('\'', '\'')] {
        let inner = text.strip_prefix(open).and_then(|t| t.strip_suffix(close));
        if let Some(inner) = inner.filter(|t| !t.contains([open, close])) {
            return inner.trim();
        }
    }
    text
}

fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// The text up to the end of its last whole sentence, or all of it if that would lose more than
/// half.
fn whole_sentences(text: &str) -> String {
    let end = text
        .char_indices()
        .rfind(|(i, c)| {
            matches!(c, '.' | '!' | '?' | '…') && text[i + c.len_utf8()..].chars().next().is_none_or(|n| !n.is_alphanumeric())
        })
        .map(|(i, c)| i + c.len_utf8());
    match end {
        Some(end) if end * 2 >= text.len() => {
            let close = text[end..].chars().next().filter(|c| "\"“”»«*".contains(*c)).map_or(0, char::len_utf8);
            text[..end + close].to_string()
        }
        _ => text.trim().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::Card;
    use crate::prompt::{self, Extras, Role, Turn, UserFigure};

    fn card() -> Card {
        Card {
            name: "Mira".into(),
            description: "Leuchtturmwärterin, 34.".into(),
            first_mes: "Hallo {{user}}.".into(),
            post_history_instructions: "Bleib knapp.".into(),
            ..Card::default()
        }
    }

    fn turns() -> Vec<Turn> {
        [(Role::Assistant, "Hallo Nico."), (Role::User, "Guten Abend."), (Role::Assistant, "Komm rein."), (Role::User, "Danke.")]
            .map(|(role, t)| Turn { role, content: t.into() })
            .to_vec()
    }

    fn full() -> Memory {
        Memory {
            summary: "{{user}} hat {{char}} das Boot versprochen.".into(),
            facts: vec!["Der Hund heißt Pixel.".into(), "  ".into(), "{{char}} mag Tee.".into()],
            note: "Heute stürmt es.".into(),
        }
    }

    fn remember(memory: Memory) -> Extras {
        Extras { memory, ..Extras::default() }
    }

    #[test]
    fn empty_memory_leaves_every_prompt_byte_identical() {
        let (card, who) = (card(), UserFigure::default());
        for lang in [Language::De, Language::En, Language::Es, Language::Ru] {
            for upto in 1..=turns().len() {
                let h = &turns()[..upto];
                let blank = remember(Memory { summary: " ".into(), facts: vec!["\n".into()], note: " ".into() });
                let with = prompt::build_reply(lang, &card, "Nico", &who, h, 300, &blank);
                assert_eq!(with, prompt::build_reply(lang, &card, "Nico", &who, h, 300, &Extras::default()));
            }
        }
        // And the text itself is still the one from before there was a memory.
        let last = prompt::build(Language::De, &card, "Nico", &who, &turns()).pop().unwrap();
        let tail = prompt::tail(Language::De, &card, "Nico");
        assert_eq!(last.content, format!("Danke.\n\n[Anweisung für diese Antwort: {tail}]"));
    }

    #[test]
    fn memory_stands_at_the_end_in_its_order_and_changes_nothing_before() {
        let (card, who) = (card(), UserFigure::default());
        let without = prompt::build_reply(Language::De, &card, "Nico", &who, &turns(), 300, &Extras::default());
        let with = prompt::build_reply(Language::De, &card, "Nico", &who, &turns(), 300, &remember(full()));
        assert_eq!(with[..with.len() - 1], without[..without.len() - 1], "head and history stay");
        let last = &with[with.len() - 1].content;
        assert!(last.starts_with(
            "Danke.\n\n[Was bisher geschah: Nico hat Mira das Boot versprochen.]\n\n[Gemerkte Fakten:\n- Der Hund heißt Pixel.\n- Mira mag Tee.]\n\n[Regie-Notiz: Heute stürmt es.]\n\n[Anweisung für diese Antwort:"
        ), "{last}");
    }

    #[test]
    fn memory_frame_counts_in_an_empty_history() {
        let msgs = prompt::frame(Language::De, &card(), "Nico", &UserFigure::default(), 300, &remember(full()));
        assert!(msgs.last().unwrap().content.contains("Regie-Notiz"));
    }

    #[test]
    fn suggest_prompt_shares_head_and_history() {
        let (card, who) = (card(), UserFigure::default());
        let h = &turns()[..3];
        let order = suggest_order(Language::De, SuggestKind::Reply, 3, " frech\nbitte ", "Mira", "Nico");
        assert!(order.contains("3 verschiedene") && order.ends_with("Wunsch dazu: frech bitte"), "{order}");
        let ask = |memory: Memory| Extras { order: Some(order.clone()), ..remember(memory) };
        let msgs = prompt::build_reply(Language::De, &card, "Nico", &who, h, 300, &ask(full()));
        let reply = prompt::build(Language::De, &card, "Nico", &who, h);
        assert_eq!(msgs[..msgs.len() - 1], reply[..]);
        let last = msgs.last().unwrap();
        assert_eq!(last.role, "user");
        assert!(last.content.starts_with(PAUSE) && last.content.contains("Regie-Notiz") && last.content.contains(&order));
        assert!(!last.content.contains("Bleib knapp."), "the order stands alone");
        // A chat that ends with the user's message gets the order at its end.
        let msgs = prompt::build_reply(Language::De, &card, "Nico", &who, &turns(), 300, &ask(Memory::default()));
        assert!(msgs.last().unwrap().content.starts_with("Danke."));
        for lang in [Language::De, Language::En, Language::Es, Language::Ru] {
            for kind in [SuggestKind::Reply, SuggestKind::Idea] {
                let o = suggest_order(lang, kind, 2, "", "Mira", "Nico");
                assert!(o.contains("Mira") && o.contains("Nico") && o.contains('2') && !o.contains('{'), "{o}");
            }
        }
    }

    #[test]
    fn summary_request_carries_the_old_summary_and_the_passage() {
        for (lang, word) in
            [(Language::De, "Versprechen"), (Language::En, "promises"), (Language::Es, "promesas"), (Language::Ru, "обещания")]
        {
            let m = summary_request(lang, "Mira", "Nico", "Sie trafen sich am Hafen.", &line("Nico", " Ich komme. "));
            assert_eq!((m.len(), m[0].role, m[1].role), (2, "system", "user"));
            assert!(m[0].content.contains("Mira") && m[0].content.contains("Nico"));
            assert!(m[1].content.contains("Sie trafen sich am Hafen.") && m[1].content.contains("Nico: Ich komme."));
            assert!(m[1].content.contains(word), "{}", m[1].content);
            let first = summary_request(lang, "Mira", "Nico", " ", "x");
            assert!(first[1].content.contains(summary_words(lang).none));
        }
    }

    #[test]
    fn a_written_summary_is_cleaned() {
        let ok = |raw: &str, cut: bool| clean_summary(raw, cut);
        assert_eq!(ok("<think>hm</think>\n\n## Zusammenfassung\n\nMira traf Nico.", false).unwrap(), "Mira traf Nico.");
        assert_eq!(ok("Hier ist die neue Zusammenfassung:\n\n**Mira** traf Nico.", false).unwrap(), "Mira traf Nico.");
        assert_eq!(ok("Summary: Mira met Nico.", false).unwrap(), "Mira met Nico.");
        assert_eq!(ok("Mira traf Nico. Sie gingen zum Hafen. Dann wollte", true).unwrap(), "Mira traf Nico. Sie gingen zum Hafen.");
        assert_eq!(ok("Mira traf Nico. Dann wollte", false).unwrap(), "Mira traf Nico. Dann wollte");
        assert_eq!(ok("<think>ohne Ende", true), None);
        assert_eq!(ok(" \n ", false), None);
        assert!(ok(&"Ein Satz. ".repeat(1000), false).unwrap().chars().count() <= SUMMARY_CHARS);
    }

    #[test]
    fn long_text_is_split_without_losing_a_word() {
        let text = "Der Wind dreht. Das Meer wird grau und schwer. ".repeat(40);
        let parts = split_text(&text, 200);
        assert!(parts.len() > 5 && parts.iter().all(|p| p.chars().count() <= 200));
        assert_eq!(parts.join(" ").split_whitespace().collect::<Vec<_>>(), text.split_whitespace().collect::<Vec<_>>());
        assert_eq!(split_text("ёжик".repeat(100).as_str(), 50).concat(), "ёжик".repeat(100));
        assert_eq!(split_text("kurz", 50), ["kurz"]);
        assert!(split_text("  ", 50).is_empty());
    }

    #[test]
    fn crooked_suggestion_lists_are_read() {
        let p = |raw: &str| parse_suggestions(raw, 3, "Nico", false);
        let abc = ["Komm mit.", "Ich bleibe.", "Wer bist du?"];
        assert_eq!(p("1. Komm mit.\n2. Ich bleibe.\n3. Wer bist du?"), abc);
        assert_eq!(p("Klar, hier sind drei Vorschläge:\n\n1) \"Komm mit.\"\n\n2) „Ich bleibe.“\n\n3) »Wer bist du?«\n\nSag Bescheid!"), abc);
        assert_eq!(p("**1.** Komm mit.\n**2.** Ich bleibe.\n**3.** Wer bist du?"), abc);
        assert_eq!(p("**Option 1:** Komm mit.\n**Option 2:** Ich bleibe.\n**Option 3:** Wer bist du?"), abc);
        assert_eq!(p("Vorschlag 1\nKomm mit.\n\nVorschlag 2\nIch bleibe.\n\nVorschlag 3\nWer bist du?"), abc);
        assert_eq!(p("- Komm mit.\n- Ich bleibe.\n– Wer bist du?"), abc);
        assert_eq!(p("Hier:\n* Komm mit.\n* Ich bleibe.\n* Wer bist du?"), abc);
        assert_eq!(p("Gern:\nKomm mit.\nIch bleibe.\nWer bist du?\nViel Spaß!"), abc);
        assert_eq!(p("Komm mit.\n\nIch bleibe.\n\nWer bist du?"), abc);
        assert_eq!(p("1. Komm mit. 2. Ich bleibe. 3. Wer bist du?"), abc);
        assert_eq!(p("```json\n[\"Komm mit.\", \"Ich bleibe.\", \"Wer bist du?\"]\n```"), abc);
        assert_eq!(p("{\"suggestions\":[{\"text\":\"Komm mit.\"},{\"text\":\"Ich bleibe.\"},{\"text\":\"Wer bist du?\"}]}"), abc);
        assert_eq!(p("<think>1. nein</think>1. Nico: Komm mit.\n2. Nico: \"Ich bleibe.\"\n3. Wer bist du?\n4. Zu viel."), abc);
    }

    #[test]
    fn suggestion_text_keeps_its_own_marks() {
        let p = |raw: &str| parse_suggestions(raw, 3, "Nico", false);
        assert_eq!(p("1. *Ich lache.* \"Ach was.\"\n2. \"Ja\", sage ich, \"gern.\""), ["*Ich lache.* \"Ach was.\"", "\"Ja\", sage ich, \"gern.\""]);
        assert_eq!(p("1. Ich gehe los.\n\n\"Bis gleich!\"\n\n2. Ich warte bis\n3:30 Uhr."), ["Ich gehe los.\n\"Bis gleich!\"", "Ich warte bis\n3:30 Uhr."]);
        assert_eq!(p("1. Gleich.\n2. gleich.\n3. Anders."), ["Gleich.", "Anders."]);
        assert_eq!(p("1. ---\n2. Doch."), ["Doch."]);
        assert!(p("").is_empty() && p("<think>noch dabei").is_empty() && p("...").is_empty());
        assert_eq!(parse_suggestions("1. Komm mit.\n2. Ich blei", 3, "Nico", true), ["Komm mit."]);
        assert_eq!(parse_suggestions("1. Komm mit und", 3, "Nico", true), ["Komm mit und"]);
        assert!(p(&format!("1. {}", "Ein Satz. ".repeat(200)))[0].chars().count() <= SUGGESTION_CHARS);
    }
}
