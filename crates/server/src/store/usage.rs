//! The statistics page: how much was played, with whom, when, and how fast each model writes.
//! Only living messages count (`LIVE_MESSAGES`), days and hours are those of the PC's time zone.

use std::collections::{HashMap, HashSet};

use rusqlite::params;
use serde::Serialize;

use super::stats::LIVE_MESSAGES;
use super::{now, Res, Store, Timings};

/// Every time zone's offset is a multiple of this, so all messages of one such block share their
/// local day and hour, and the time zone is asked once per block instead of once per message.
const BLOCK: i64 = 15 * 60;

#[derive(Debug, Default, Serialize)]
pub struct Usage {
    pub totals: Totals,
    /// Every day of the range, also those without a message.
    pub days: Vec<Day>,
    /// Most messages first.
    pub characters: Vec<CharacterUsage>,
    /// Most replies first; `name` None: replies from before the model was noted.
    pub models: Vec<ModelUsage>,
    /// Messages per hour of the day.
    pub hours: [u64; 24],
    /// Only days with a measured reply.
    pub speed: Vec<DaySpeed>,
    pub longest: Option<Longest>,
}

#[derive(Debug, Default, Serialize)]
pub struct Totals {
    pub messages: u64,
    pub yours: u64,
    pub replies: u64,
    pub words: u64,
    pub chats: u64,
    pub characters: u64,
    pub days_active: u64,
    /// Days in a row up to today (or yesterday, while today has no message yet), whatever the range.
    pub streak: u64,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Day {
    pub day: String,
    pub messages: u64,
    pub words: u64,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct CharacterUsage {
    pub id: i64,
    pub name: String,
    pub messages: u64,
    pub words: u64,
    pub last_at: i64,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct ModelUsage {
    pub name: Option<String>,
    pub replies: u64,
    pub tok_s_median: Option<f64>,
    /// Share of the prompt tokens that came from the cache.
    pub cache_pct: Option<f64>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct DaySpeed {
    pub day: String,
    pub tok_s_median: f64,
}

/// The chat with the most messages in the range; without a title it goes by its character's name.
#[derive(Debug, PartialEq, Serialize)]
pub struct Longest {
    pub chat_id: i64,
    pub title: String,
    pub messages: u64,
}

/// What one chat (then: one character) adds up to.
#[derive(Default)]
struct ChatSum {
    character: i64,
    messages: u64,
    words: u64,
    last_at: i64,
}

#[derive(Default)]
struct ModelSum {
    replies: u64,
    speeds: Vec<f64>,
    cached: u64,
    processed: u64,
}

/// Local day (Julian day number) and hour of moments.
struct Clock<'c> {
    ask: rusqlite::CachedStatement<'c>,
    seen: HashMap<i64, (i64, usize)>,
}

impl Clock<'_> {
    fn at(&mut self, ts: i64) -> Res<(i64, usize)> {
        let block = ts.div_euclid(BLOCK);
        if let Some(&hit) = self.seen.get(&block) {
            return Ok(hit);
        }
        let hit = self.ask.query_row(params![block * BLOCK], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))?;
        self.seen.insert(block, hit);
        Ok(hit)
    }
}

impl Store {
    /// The last `days` local days up to today, 0: everything.
    pub fn usage(&self, days: u32) -> Res<Usage> {
        self.usage_at(days, now())
    }

    fn usage_at(&self, days: u32, now: i64) -> Res<Usage> {
        let mut clock = Clock {
            ask: self.conn.prepare_cached(
                "SELECT CAST(julianday(date(?1, 'unixepoch', 'localtime')) + 0.5 AS INTEGER), CAST(strftime('%H', ?1, 'unixepoch', 'localtime') AS INTEGER)",
            )?,
            seen: HashMap::new(),
        };
        let today = clock.at(now)?.0;
        let from: i64 = match days {
            0 => i64::MIN,
            n => self.conn.query_row(
                "SELECT CAST(strftime('%s', date(?1, 'unixepoch', 'localtime', ?2), 'utc') AS INTEGER)",
                params![now, format!("-{} days", n - 1)],
                |r| r.get(0),
            )?,
        };

        let mut out = Usage::default();
        let mut per_day: HashMap<i64, (u64, u64)> = HashMap::new();
        let mut day_speeds: HashMap<i64, Vec<f64>> = HashMap::new();
        // The living chats are read once instead of being joined to every message, which is what
        // took most of the time. The same messages as LIVE_MESSAGES, see the tests.
        let mut chats: HashMap<i64, ChatSum> = self
            .conn
            .prepare_cached("SELECT ch.id, c.id FROM chats ch JOIN characters c ON c.id = ch.character_id WHERE ch.deleted_at IS NULL AND c.deleted_at IS NULL")?
            .query_map([], |r| Ok((r.get(0)?, ChatSum { character: r.get(1)?, ..Default::default() })))?
            .collect::<Result<_, _>>()?;
        // In a group every reply counts for the figure that wrote it, and yours for nobody. A figure
        // that is gone for good has no name any more (a negative id): its replies count in the totals.
        let ids = |sql: &str| -> Res<HashSet<i64>> { Ok(self.conn.prepare_cached(sql)?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?) };
        let groups = ids("SELECT DISTINCT chat_id FROM chat_members")?;
        let living = ids("SELECT id FROM characters WHERE deleted_at IS NULL")?;
        let mut chars: HashMap<i64, ChatSum> = HashMap::new();
        let mut models: HashMap<Option<String>, ModelSum> = HashMap::new();
        let mut rows = self.conn.prepare_cached(
            "SELECT chat_id, role = 'user', created_at, content, timings, character_id FROM messages
             WHERE deleted_at IS NULL AND created_at >= ?1 AND created_at <= ?2",
        )?;
        let mut rows = rows.query(params![from, now])?;
        while let Some(r) = rows.next()? {
            let chat_id: i64 = r.get(0)?;
            let Some(c) = chats.get_mut(&chat_id) else { continue };
            let (yours, at): (bool, i64) = (r.get(1)?, r.get(2)?);
            let words = words(r.get_ref(3)?.as_bytes()?);
            let (day, hour) = clock.at(at)?;
            out.totals.messages += 1;
            out.totals.words += words;
            out.hours[hour] += 1;
            let d = per_day.entry(day).or_default();
            d.0 += 1;
            d.1 += words;
            c.messages += 1;
            c.words += words;
            c.last_at = c.last_at.max(at);
            let who = match (yours, groups.contains(&chat_id)) {
                (_, false) => Some(c.character),
                (true, true) => None,
                (false, true) => Some(r.get::<_, Option<i64>>(5)?.unwrap_or(c.character)),
            };
            if let Some(who) = who.filter(|id| living.contains(id)) {
                let sum = chars.entry(who).or_default();
                sum.messages += 1;
                sum.words += words;
                sum.last_at = sum.last_at.max(at);
            }
            if yours {
                out.totals.yours += 1;
                continue;
            }
            out.totals.replies += 1;
            // A greeting or an imported reply has no measurement; an unreadable one counts as none.
            let Some(t) = r.get_ref(4)?.as_bytes_or_null()?.and_then(|t| serde_json::from_slice::<Timings>(t).ok()) else { continue };
            let sum = models.entry(t.model).or_default();
            sum.replies += 1;
            sum.cached += t.cached;
            sum.processed += t.processed;
            if t.tok_s > 0.0 {
                sum.speeds.push(t.tok_s);
                day_speeds.entry(day).or_default().push(t.tok_s);
            }
        }
        chats.retain(|_, chat| chat.messages > 0);
        out.totals.chats = chats.len() as u64;
        out.totals.characters = chars.len() as u64;
        out.totals.days_active = per_day.len() as u64;
        let mut name_of_day = self.conn.prepare_cached("SELECT date(?1 - 0.5)")?;
        let first = match days {
            0 => per_day.keys().min().copied().unwrap_or(today + 1),
            n => today - i64::from(n) + 1,
        };
        out.totals.streak = streak(today, |day| per_day.contains_key(&day));
        // It may go on before the range: only then every message is asked for its day.
        if days > 0 && today - out.totals.streak as i64 <= first {
            let played = self.days_played(&mut clock, now)?;
            out.totals.streak = streak(today, |day| played.contains(&day));
        }
        for number in first..=today {
            let day: String = name_of_day.query_row(params![number], |r| r.get(0))?;
            if let Some(tok_s_median) = day_speeds.get_mut(&number).and_then(|v| median(v)) {
                out.speed.push(DaySpeed { day: day.clone(), tok_s_median });
            }
            let (messages, words) = per_day.get(&number).copied().unwrap_or_default();
            out.days.push(Day { day, messages, words });
        }

        let mut name_of = self.conn.prepare_cached("SELECT name FROM characters WHERE id = ?1")?;
        for (id, ChatSum { messages, words, last_at, .. }) in chars {
            out.characters.push(CharacterUsage { id, name: name_of.query_row(params![id], |r| r.get(0))?, messages, words, last_at });
        }
        out.characters.sort_by(|a, b| b.messages.cmp(&a.messages).then(b.words.cmp(&a.words)).then(a.id.cmp(&b.id)));

        out.models = models
            .into_iter()
            .map(|(name, mut m)| {
                let prompt = m.cached + m.processed;
                let cache_pct = (prompt > 0).then(|| tenth(m.cached as f64 / prompt as f64 * 100.0));
                ModelUsage { name, replies: m.replies, tok_s_median: median(&mut m.speeds), cache_pct }
            })
            .collect();
        out.models.sort_by(|a, b| b.replies.cmp(&a.replies).then(a.name.cmp(&b.name)));

        // The newer chat wins a draw.
        if let Some((chat_id, messages)) = chats.into_iter().map(|(id, c)| (id, c.messages)).max_by_key(|&(id, n)| (n, id)) {
            let title = self.conn.query_row(
                "SELECT COALESCE(NULLIF(trim(ch.title), ''), c.name) FROM chats ch JOIN characters c ON c.id = ch.character_id WHERE ch.id = ?1",
                params![chat_id],
                |r| r.get(0),
            )?;
            out.longest = Some(Longest { chat_id, title, messages });
        }
        Ok(out)
    }

    fn days_played(&self, clock: &mut Clock, now: i64) -> Res<HashSet<i64>> {
        let sql = format!("SELECT DISTINCT m.created_at / {BLOCK} FROM {LIVE_MESSAGES} AND m.created_at <= ?1");
        let mut played = HashSet::new();
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = stmt.query(params![now])?;
        while let Some(r) = rows.next()? {
            played.insert(clock.at(r.get::<_, i64>(0)? * BLOCK)?.0);
        }
        Ok(played)
    }
}

/// Days in a row up to today, or up to yesterday while today is still open.
fn streak(today: i64, played: impl Fn(i64) -> bool) -> u64 {
    let last = if played(today) { today } else { today - 1 };
    (0..).take_while(|back| played(last - back)).count() as u64
}

/// Pieces of text between white space. This runs over every message of the range, so it looks at
/// sixteen bytes at a time: everything up to the space character parts words, all bytes of longer
/// UTF-8 characters belong to one.
fn words(mut text: &[u8]) -> u64 {
    const HIGH: u128 = 0x8080_8080_8080_8080_8080_8080_8080_8080;
    const ABOVE_SPACE: u128 = 0x5f5f_5f5f_5f5f_5f5f_5f5f_5f5f_5f5f_5f5f;
    // The high bit of every byte above 0x20.
    let ink = |bytes: [u8; 16]| {
        let v = u128::from_le_bytes(bytes);
        (((v & !HIGH) + ABOVE_SPACE) | v) & HIGH
    };
    // A word starts where the byte before is not part of one.
    let mut n = 0;
    let mut before = 0;
    while let Some((bytes, rest)) = text.split_first_chunk() {
        let now = ink(*bytes);
        n += (now & !(now << 8 | before)).count_ones();
        before = now >> 120;
        text = rest;
    }
    let mut last = [b' '; 16];
    last[..text.len()].copy_from_slice(text);
    let now = ink(last);
    u64::from(n + (now & !(now << 8 | before)).count_ones())
}

fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    Some(tenth(if values.len() % 2 == 1 { values[mid] } else { (values[mid - 1] + values[mid]) / 2.0 }))
}

fn tenth(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::super::tests::{sample, temp_store};
    use super::*;

    /// Noon of the local day `back` days before today, so no test depends on the time it runs at.
    fn noon(s: &Store, back: i64) -> i64 {
        s.conn
            .query_row("SELECT CAST(strftime('%s', date('now', 'localtime', ?1), '+12 hours', 'utc') AS INTEGER)", params![format!("-{back} days")], |r| r.get(0))
            .unwrap()
    }

    fn put(s: &Store, chat: i64, role: &str, text: &str, at: i64, timings: Option<&str>) {
        s.conn
            .execute(
                "INSERT INTO messages (chat_id, role, content, created_at, timings) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![chat, role, text, at, timings],
            )
            .unwrap();
    }

    /// A chat without its greeting.
    fn chat(s: &mut Store, name: &str) -> (i64, i64) {
        let id = s.add_character(&sample(&format!(r#"{{"name":"{name}"}}"#)), None).unwrap().id;
        (id, s.create_chat(id, None).unwrap())
    }

    #[test]
    fn words_are_what_stands_between_white_space() {
        for text in ["", "   ", "a", " a ", "eins zwei", "Größe  über\n\n*Straße*\tSchluß", "„So!“ — »Ja«", "12345678 12345678", "1234567 1234567 1", "éééé éééé ü", "sechzehn Zeichen und mehr als das", "genau 16 Zeichen x"] {
            assert_eq!(words(text.as_bytes()), text.split_whitespace().count() as u64, "{text:?}");
        }
    }

    #[test]
    fn an_empty_database_has_empty_figures() {
        let (s, dir) = temp_store();
        let all = s.usage(0).unwrap();
        assert_eq!((all.totals.messages, all.totals.streak, all.days.len()), (0, 0, 0));
        assert!(all.characters.is_empty() && all.models.is_empty() && all.speed.is_empty() && all.longest.is_none());
        // A range has its days even so.
        let week = s.usage(7).unwrap();
        assert_eq!(week.days.len(), 7);
        assert!(week.days.iter().all(|d| d.messages == 0));
        drop(s);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn figures_per_day_character_and_model() {
        let (mut s, dir) = temp_store();
        let (a, ca) = chat(&mut s, "Ada");
        let (b, cb) = chat(&mut s, "Bo");
        let now = noon(&s, 0);
        put(&s, ca, "user", "Guten Morgen,\n  Ada", now, None);
        put(&s, ca, "assistant", "Hallo du", now, Some(r#"{"tok_s":10.0,"processed":10,"cached":90,"predicted":5,"model":"Klein"}"#));
        put(&s, ca, "assistant", "Hallo", now - 60, Some(r#"{"tok_s":30.0,"processed":50,"cached":50,"predicted":5,"model":"Klein"}"#));
        put(&s, cb, "assistant", "Na", noon(&s, 2), Some(r#"{"tok_s":50.0,"processed":0,"cached":0,"predicted":5}"#));
        put(&s, cb, "assistant", "kaputt", noon(&s, 2), Some("{"));
        let u = s.usage_at(7, now).unwrap();
        let t = &u.totals;
        assert_eq!((t.messages, t.yours, t.replies, t.words, t.chats, t.characters, t.days_active), (5, 1, 4, 8, 2, 2, 2));
        assert_eq!(u.days.iter().map(|d| (d.messages, d.words)).collect::<Vec<_>>(), [(0, 0), (0, 0), (0, 0), (0, 0), (2, 2), (0, 0), (3, 6)]);
        let today: String = s.conn.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0)).unwrap();
        assert_eq!(u.days[6].day, today);
        assert_eq!(u.characters[0], CharacterUsage { id: a, name: "Ada".into(), messages: 3, words: 6, last_at: now });
        assert_eq!(u.characters[1].id, b);
        assert_eq!(u.models[0], ModelUsage { name: Some("Klein".into()), replies: 2, tok_s_median: Some(20.0), cache_pct: Some(70.0) });
        assert_eq!(u.models[1], ModelUsage { name: None, replies: 1, tok_s_median: Some(50.0), cache_pct: None });
        assert_eq!(u.speed.iter().map(|d| d.tok_s_median).collect::<Vec<_>>(), [50.0, 20.0]);
        assert_eq!((u.hours[12], u.hours[11]), (4, 1));
        // Without a title the chat goes by its character's name.
        assert_eq!(u.longest, Some(Longest { chat_id: ca, title: "Ada".into(), messages: 3 }));
        drop(s);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A group's replies belong to who wrote them (no id: the first member), your lines to nobody.
    #[test]
    fn replies_in_a_group_count_for_the_figure_that_wrote_them() {
        let (mut s, dir) = temp_store();
        let (mara, _) = chat(&mut s, "Mara");
        let (ilse, _) = chat(&mut s, "Ilse");
        let group = s.create_group(&[mara, ilse], "", "order", &[]).unwrap();
        for (role, who) in [("user", None), ("assistant", None), ("assistant", Some(ilse)), ("assistant", Some(ilse)), ("assistant", Some(-1))] {
            s.conn
                .execute(
                    "INSERT INTO messages (chat_id, role, content, created_at, character_id) VALUES (?1, ?2, 'ein Wort', ?3, ?4)",
                    params![group, role, noon(&s, 1), who],
                )
                .unwrap();
        }
        let u = s.usage_at(30, noon(&s, 0)).unwrap();
        assert_eq!((u.totals.messages, u.totals.yours, u.totals.characters), (5, 1, 2));
        let each: Vec<_> = u.characters.iter().map(|c| (c.id, c.messages)).collect();
        assert_eq!(each, [(ilse, 2), (mara, 1)]);
        drop(s);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn deleted_messages_chats_and_characters_do_not_count() {
        let (mut s, dir) = temp_store();
        let (_, kept) = chat(&mut s, "Ada");
        let gone_chat = s.create_chat(s.chat_character(kept).unwrap().unwrap(), None).unwrap();
        let (gone_char, orphan) = chat(&mut s, "Bo");
        let now = noon(&s, 0);
        for c in [kept, gone_chat, gone_chat, orphan, orphan, orphan] {
            put(&s, c, "user", "eins zwei", now, None);
        }
        put(&s, kept, "user", "weg", now, None);
        s.conn.execute("UPDATE messages SET deleted_at = 1 WHERE content = 'weg'", []).unwrap();
        s.set_chat_deleted(gone_chat, true).unwrap();
        s.set_deleted(gone_char, true).unwrap();
        let u = s.usage_at(0, now).unwrap();
        assert_eq!((u.totals.messages, u.totals.words, u.totals.chats, u.totals.characters), (1, 2, 1, 1));
        assert_eq!(u.longest.unwrap().chat_id, kept);
        drop(s);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_range_starts_at_local_midnight() {
        let (mut s, dir) = temp_store();
        let (_, c) = chat(&mut s, "Ada");
        let now = noon(&s, 0);
        let midnight: i64 =
            s.conn.query_row("SELECT CAST(strftime('%s', date('now', 'localtime', '-6 days'), 'utc') AS INTEGER)", [], |r| r.get(0)).unwrap();
        put(&s, c, "user", "davor", midnight - 1, None);
        put(&s, c, "user", "drin", midnight, None);
        put(&s, c, "user", "morgen", now + 1, None);
        let week = s.usage_at(7, now).unwrap();
        assert_eq!((week.totals.messages, week.days.len(), week.days[0].messages, week.hours[0]), (1, 7, 1, 1));
        let all = s.usage_at(0, now).unwrap();
        assert_eq!((all.totals.messages, all.days.len(), all.days[0].messages, all.hours[23]), (2, 8, 1, 1));
        drop(s);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_streak_ends_today_or_yesterday() {
        let (mut s, dir) = temp_store();
        let (_, c) = chat(&mut s, "Ada");
        let now = noon(&s, 0);
        for back in [2, 3, 4, 6] {
            put(&s, c, "user", "x", noon(&s, back), None);
        }
        assert_eq!(s.usage_at(7, now).unwrap().totals.streak, 0);
        put(&s, c, "user", "x", noon(&s, 1), None);
        assert_eq!(s.usage_at(7, now).unwrap().totals.streak, 4);
        put(&s, c, "user", "x", now, None);
        assert_eq!(s.usage_at(7, now).unwrap().totals.streak, 5);
        // Longer than the range: the streak still counts all of it.
        for back in 5..20 {
            put(&s, c, "user", "x", noon(&s, back), None);
        }
        assert_eq!(s.usage_at(7, now).unwrap().totals.streak, 20);
        drop(s);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn twenty_thousand_messages_are_counted_quickly() {
        let (mut s, dir) = temp_store();
        let chats: Vec<i64> = (0..6).map(|i| chat(&mut s, &format!("Figur {i}")).1).collect();
        let now = noon(&s, 0);
        let text = "Der Regen trommelt auf das Dach der alten Werkstatt. ".repeat(5);
        s.conn.execute_batch("BEGIN").unwrap();
        for i in 0..20_000i64 {
            let timings = (i % 2 == 1).then(|| format!(r#"{{"tok_s":{}.5,"processed":120,"cached":3000,"predicted":200,"model":"M{}"}}"#, 20 + i % 30, i % 3));
            put(&s, chats[(i % 6) as usize], if i % 2 == 0 { "user" } else { "assistant" }, &text, now - i * 360, timings.as_deref());
        }
        s.conn.execute_batch("COMMIT").unwrap();
        // The PC may be busy with something else (the other tests, a build): the best run counts.
        let mut best = std::time::Duration::MAX;
        for _ in 0..40 {
            let start = std::time::Instant::now();
            assert_eq!(s.usage_at(0, now).unwrap().totals.messages, 20_000);
            best = best.min(start.elapsed());
            if best.as_millis() < 600 {
                break;
            }
        }
        println!("usage of 20000 messages: {best:?}");
        assert!(best.as_millis() < 600, "took {best:?}");
        drop(s);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
