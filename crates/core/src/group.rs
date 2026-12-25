//! Group chats: several figures in one chat, each with a voice of its own.
//!
//! The prompt follows the same layout as a chat with one figure (see [`crate::prompt`]): a static
//! head, a history that only grows, and the per-reply content at its very end. Three things keep
//! the model from speaking for several figures at once and the model server's cache warm:
//!
//! - the head holds every member and is the same whoever writes; who writes now stands only in
//!   the last user message ([`tail`]),
//! - every contribution in the history starts with its writer's name ([`line`]), and one model
//!   turn is one figure: between two figures stands a short fixed user turn ([`turns`]),
//! - the stop strings end a reply where another figure's (or the user's) line would begin.

use crate::card::Card;
use crate::prompt::{lay_out, length_note, notes, resolve, ChatMsg, Extras, Language, Role, Turn, UserFigure};

/// The smallest and the largest group.
pub const MIN_MEMBERS: usize = 2;
pub const MAX_MEMBERS: usize = 8;

/// How many figures answer one message at most when the text names them.
pub const MAX_MENTIONED: usize = 3;

/// The user turn between two figures and before a figure that speaks without a new message.
pub const CUE: &str = "(Weiter.)";

const BASE: &str = "\
Du schreibst ein fiktives Rollenspiel mit mehreren Figuren: {{members}}. Jede Antwort spielt genau eine von ihnen; welche, steht am Ende der letzten Nachricht. Der Nutzer spielt {{user}}.

Regeln:
- Schreibe nur Handlungen, Gedanken und wörtliche Rede der Figur, die gerade dran ist, nie für {{user}} und nie für eine der anderen Figuren.
- Jede Figur behält ihre eigene Stimme, ihr eigenes Wissen und ihre eigenen Ziele. Reagiere auf das, was die anderen zuletzt gesagt und getan haben.
- Jeder Beitrag im Verlauf beginnt mit dem Namen dessen, der ihn schreibt, und einem Doppelpunkt.
- Zeigen statt erzählen: Handlung, Sinneseindrücke und wörtliche Rede statt Zusammenfassung.
- Treibe die Szene voran und wiederhole dich nicht. Kein Kommentar außerhalb der Geschichte.
- Wörtliche Rede in Anführungszeichen, Gedanken *kursiv*, Erzählung als Fließtext.
- {{language_rule}}
";

// ---------------------------------------------------------------- who answers

/// Who answers a message of the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// The figures the text names, else the one that has been silent longest.
    #[default]
    Auto,
    /// Every figure once, in the order of the members.
    Order,
    /// Nobody, until the user picks a figure.
    Manual,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "auto" => Some(Mode::Auto),
            "order" => Some(Mode::Order),
            "manual" => Some(Mode::Manual),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Auto => "auto",
            Mode::Order => "order",
            Mode::Manual => "manual",
        }
    }
}

/// One member as the choice of the speakers sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: i64,
    pub name: String,
    pub muted: bool,
}

/// The figures that answer `text`, in this order. `members` in the order of the group, `spoken`
/// holds who wrote the contributions so far, oldest first.
pub fn speakers(mode: Mode, members: &[Member], text: &str, spoken: &[i64]) -> Vec<i64> {
    let open: Vec<&Member> = members.iter().filter(|m| !m.muted).collect();
    match mode {
        Mode::Manual => vec![],
        Mode::Order => open.iter().map(|m| m.id).collect(),
        Mode::Auto => {
            let named = mentioned(text, &open);
            if !named.is_empty() {
                return named;
            }
            // Never spoken (None) sorts first; ties keep the order of the members.
            open.iter().min_by_key(|m| spoken.iter().rposition(|id| *id == m.id)).map(|m| m.id).into_iter().collect()
        }
    }
}

/// Titles and articles that do not count as a figure's name on their own.
const TITLES: [&str; 26] = [
    "der", "die", "das", "ein", "eine", "the", "a", "an", "herr", "frau", "fräulein", "mr", "mrs", "ms", "miss", "dr", "prof", "professor", "doktor", "sir", "lady",
    "lord", "könig", "königin", "prinz", "prinzessin",
];

/// Ranks and trades in front of a name ("Kapitän Ilse Brandt"). The name behind them is the call name,
/// but unlike a title they name the figure on their own too, if no other member bears them.
const RANKS: [&str; 50] = [
    "kapitän", "kapitänin", "captain", "käptn", "capitán", "kommandant", "kommandantin", "commander", "general", "admiral", "major", "oberst", "colonel",
    "leutnant", "lieutenant", "hauptmann", "sergeant", "sheriff", "kommissar", "kommissarin", "inspektor", "inspector", "detective", "agent", "agentin",
    "meister", "meisterin", "master", "schwester", "bruder", "sister", "brother", "vater", "mutter", "father", "mother", "onkel", "tante", "uncle", "aunt",
    "graf", "gräfin", "baron", "baronin", "ritter", "king", "queen", "prince", "princess", "doctor",
];

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

/// The name a figure is called by: its first word that is neither a title nor a rank ("Frau Keller"
/// -> "keller", "Kapitän Ilse Brandt" -> "ilse"); a rank only if there is nothing else ("Der Kapitän").
fn call_name(name: &[String]) -> Option<&String> {
    let named = || name.iter().filter(|w| !TITLES.contains(&w.as_str()) && w.chars().count() > 1);
    named().find(|w| !RANKS.contains(&w.as_str())).or_else(|| named().next())
}

/// The rank in a figure's name, if no other of the `members` has it.
fn own_rank<'a>(name: &'a [String], members: &[&Member]) -> Option<&'a String> {
    let rank = name.iter().find(|w| RANKS.contains(&w.as_str()))?;
    (members.iter().filter(|m| words(&m.name).contains(rank)).count() == 1).then_some(rank)
}

/// The members the text names (whole words, any case, full name, call name or a rank of
/// their own, also with a genitive s), in the order they are named, at most [`MAX_MENTIONED`].
fn mentioned(text: &str, members: &[&Member]) -> Vec<i64> {
    let text = words(text);
    let same = |word: &String, name: &String| word == name || word.strip_suffix('s') == Some(name);
    let mut found: Vec<(usize, i64)> = members
        .iter()
        .filter_map(|m| {
            let name = words(&m.name);
            if name.is_empty() {
                return None;
            }
            let full = text.windows(name.len()).position(|w| w.iter().zip(&name).all(|(w, n)| same(w, n)));
            let short = call_name(&name).and_then(|n| text.iter().position(|w| same(w, n)));
            let rank = own_rank(&name, members).and_then(|n| text.iter().position(|w| same(w, n)));
            full.into_iter().chain(short).chain(rank).min().map(|at| (at, m.id))
        })
        .collect();
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().take(MAX_MENTIONED).map(|(_, id)| id).collect()
}

// ---------------------------------------------------------------- prompt

/// A contribution as it stands in the history: its writer's name in front.
pub fn line(name: &str, text: &str) -> String {
    format!("{} {text}", label(name))
}

/// What a contribution starts with. The prompt of a reply ends with it, so the model writes on
/// as this figure and the reply later stands in the history exactly as it was written.
pub fn label(name: &str) -> String {
    format!("{name}:")
}

/// The turns of a history, given as (role, writer's name, text). Between two figures, and at the
/// end if no message of the user stands there, goes [`CUE`]: one model turn is one figure, and
/// the history always ends with a user turn that can carry the per-reply content.
pub fn turns<'a>(history: impl IntoIterator<Item = (Role, &'a str, &'a str)>) -> Vec<Turn> {
    let cue = || Turn { role: Role::User, content: CUE.into() };
    let mut out: Vec<Turn> = vec![];
    for (role, name, text) in history {
        if role == Role::Assistant && out.last().is_some_and(|t| t.role == Role::Assistant) {
            out.push(cue());
        }
        out.push(Turn { role, content: line(name, text) });
    }
    if out.last().is_none_or(|t| t.role == Role::Assistant) {
        out.push(cue());
    }
    out
}

/// The turn stands for no message ([`CUE`]; a contribution always starts with a name).
pub fn is_cue(turn: &Turn) -> bool {
    turn.role == Role::User && turn.content == CUE
}

/// Names in a row, as the prompt writes them.
pub fn listed<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    names.into_iter().collect::<Vec<_>>().join(", ")
}

/// The static head: rules, every member's card with its own name for `{{char}}`, the user's
/// figure. The same for every speaker.
pub fn head(lang: Language, cards: &[Card], user_name: &str, persona: &UserFigure) -> String {
    let names = listed(cards.iter().map(|c| c.name.as_str()));
    let base = BASE.replacen("{{language_rule}}", lang.rule(), 1).replacen("{{members}}", &names, 1);
    let mut parts = vec![resolve(&base, &names, user_name)];
    for card in cards {
        let r = |t: &str| resolve(t, &card.name, user_name);
        let mut figure = format!("# Figur: {}", card.name);
        let fields = [("", &card.system_prompt), ("", &card.description), ("Persönlichkeit: ", &card.personality), ("Szenario: ", &card.scenario)];
        for (label, text) in fields {
            if !text.is_empty() {
                figure.push_str(&format!("\n\n{label}{}", r(text)));
            }
        }
        if !card.mes_example.is_empty() {
            let examples = r(&card.mes_example).replace("<START>", "---").replace("<start>", "---");
            figure.push_str(&format!("\n\nBeispieldialoge von {} (nur Stil, nicht Teil der Geschichte)\n\n{examples}", card.name));
        }
        parts.push(figure);
    }
    if !persona.every_turn {
        if let Some(block) = persona.block(user_name, |t| resolve(t, &names, user_name)) {
            parts.push(block);
        }
    }
    parts.join("\n\n")
}

/// The per-reply instructions: those of the speaker's card, who writes now, language and length.
fn tail(lang: Language, cards: &[Card], speaker: &Card, user_name: &str, length: i64) -> String {
    let others = listed(cards.iter().map(|c| c.name.as_str()).filter(|n| *n != speaker.name).chain([user_name]));
    let turn = format!("Jetzt schreibt nur {}. Schreibe nichts für {others}.", speaker.name);
    let rest = match lang.note() {
        Some(note) => format!("{turn}\n{note}"),
        None => turn,
    };
    notes(Some(&rest), length_note(lang, length).as_deref(), speaker, user_name)
}

/// The full message list for one reply of `speaker`. `history` comes from [`turns`] (or a cut of
/// it) and ends with a user turn. The per-reply content is that of a chat with one figure
/// ([`crate::prompt::lay_out`]); `{{char}}` in the memory means all members.
#[allow(clippy::too_many_arguments)]
pub fn build_reply(
    lang: Language,
    cards: &[Card],
    speaker: &Card,
    user_name: &str,
    persona: &UserFigure,
    history: &[Turn],
    length: i64,
    extras: &Extras,
) -> Vec<ChatMsg> {
    let names = listed(cards.iter().map(|c| c.name.as_str()));
    let tail = tail(lang, cards, speaker, user_name, length);
    lay_out(head(lang, cards, user_name, persona), history, &names, user_name, persona, extras, tail)
}

/// The history without any turn, for measuring what every prompt costs besides its turns (see
/// [`crate::prompt::frame`]).
pub fn frame(lang: Language, cards: &[Card], speaker: &Card, user_name: &str, persona: &UserFigure, length: i64, extras: &Extras) -> Vec<ChatMsg> {
    let empty = [Turn { role: Role::Assistant, content: String::new() }, Turn { role: Role::User, content: String::new() }];
    build_reply(lang, cards, speaker, user_name, persona, &empty, length, extras)
}

/// Strings at which the model must stop: a line that begins with the name of anyone but the
/// speaker (`others`: the other figures, also former ones that still stand in the history).
pub fn stop_strings<'a>(speaker: &str, others: impl IntoIterator<Item = &'a str>, user_name: &'a str) -> Vec<String> {
    let mut names: Vec<&str> = vec![];
    for name in others.into_iter().chain([user_name]) {
        if !name.is_empty() && name != speaker && !names.contains(&name) {
            names.push(name);
        }
    }
    let plain = names.iter().map(|n| format!("\n{n}:"));
    let bold = names.iter().map(|n| format!("\n**{n}:"));
    plain.chain(bold).collect()
}

// ---------------------------------------------------------------- repeated name

/// Takes the speaker's own `Name:` off the start of a streamed reply. Text is held back only as
/// long as it may still become the name; blanks at the start go too.
pub struct NameStrip {
    labels: Vec<String>,
    held: String,
    open: bool,
}

impl NameStrip {
    pub fn new(name: &str) -> NameStrip {
        let first = name.split_whitespace().next().unwrap_or(name);
        let mut labels = vec![];
        for n in [name, first] {
            for label in [format!("{n}:"), format!("**{n}:**"), format!("**{n}**:"), format!("[{n}]:"), format!("[{n}:]")] {
                if !n.is_empty() && !labels.contains(&label) {
                    labels.push(label);
                }
            }
        }
        NameStrip { labels, held: String::new(), open: true }
    }

    /// The part of the text that can be shown now (may be empty).
    pub fn push(&mut self, text: &str) -> String {
        if !self.open {
            return text.to_string();
        }
        self.held.push_str(text);
        loop {
            let rest = self.held.trim_start();
            if rest.is_empty() {
                self.held.clear();
                return String::new();
            }
            if let Some(after) = self.labels.iter().find_map(|l| rest.strip_prefix(l.as_str())) {
                self.held = after.to_string();
                continue;
            }
            if self.labels.iter().any(|l| l.starts_with(rest)) {
                return String::new();
            }
            self.open = false;
            let out = rest.to_string();
            self.held.clear();
            return out;
        }
    }

    /// The reply ended: what is still held back was text after all.
    pub fn finish(&mut self) -> String {
        self.open = false;
        std::mem::take(&mut self.held).trim_start().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt::OPENER;

    fn card(name: &str) -> Card {
        Card {
            name: name.into(),
            description: format!("{{{{char}}}} ({name}) kennt {{{{user}}}}."),
            mes_example: "<START>\n{{char}}: \"Hm.\"".into(),
            post_history_instructions: "{{char}} bleibt ruhig.".into(),
            ..Card::default()
        }
    }

    fn cards() -> Vec<Card> {
        vec![card("Mira"), card("Tom"), card("Frau Keller")]
    }

    fn member(id: i64, name: &str, muted: bool) -> Member {
        Member { id, name: name.into(), muted }
    }

    fn group() -> Vec<Member> {
        vec![member(1, "Mira Sommer", false), member(2, "Tom", false), member(3, "Frau Keller", false), member(4, "Der Wirt", true)]
    }

    fn written(history: &[(Role, &str, &str)], speaker: usize) -> Vec<ChatMsg> {
        let cards = cards();
        build_reply(Language::De, &cards, &cards[speaker], "Nick", &UserFigure::plain("Reisender mit {{char}}."), &turns(history.iter().copied()), 300, &Extras::default())
    }

    #[test]
    fn the_head_is_the_same_for_every_speaker_and_holds_all_members() {
        let history = [(Role::User, "Nick", "Hallo.")];
        let (a, b) = (written(&history, 0), written(&history, 1));
        assert_eq!(a[0], b[0]);
        let head = &a[0].content;
        for name in ["Mira", "Tom", "Frau Keller"] {
            assert!(head.contains(&format!("# Figur: {name}\n\n{name} ({name}) kennt Nick.")), "{head}");
            assert!(head.contains(&format!("---\n{name}: \"Hm.\"")), "{head}");
        }
        assert!(head.contains("mit mehreren Figuren: Mira, Tom, Frau Keller."));
        assert!(head.contains("Reisender mit Mira, Tom, Frau Keller."));
        assert!(!head.contains("{{"), "{head}");
    }

    #[test]
    fn only_the_end_says_who_writes() {
        let history = [(Role::User, "Nick", "Hallo.")];
        let (a, b) = (written(&history, 0), written(&history, 1));
        assert!(a[1].content.starts_with("Nick: Hallo.\n\n[Anweisung für diese Antwort: Mira bleibt ruhig.\nJetzt schreibt nur Mira. Schreibe nichts für Tom, Frau Keller, Nick.\n"));
        assert!(b[1].content.starts_with("Nick: Hallo.\n\n[Anweisung für diese Antwort: Tom bleibt ruhig.\nJetzt schreibt nur Tom. Schreibe nichts für Mira, Frau Keller, Nick.\n"));
    }

    #[test]
    fn turns_alternate_and_each_figure_has_its_own() {
        let history = [
            (Role::Assistant, "Mira", "Komm rein."),
            (Role::User, "Nick", "Danke."),
            (Role::User, "Nick", "Schön hier."),
            (Role::Assistant, "Mira", "Setz dich."),
            (Role::Assistant, "Tom", "Moin."),
        ];
        let msgs = written(&history, 2);
        let roles: Vec<&str> = msgs.iter().map(|m| m.role).collect();
        assert_eq!(roles, ["system", "user", "assistant", "user", "assistant", "user", "assistant", "user"]);
        assert_eq!(msgs[1].content, OPENER);
        assert_eq!(msgs[2].content, "Mira: Komm rein.");
        assert_eq!(msgs[3].content, "Nick: Danke.\n\nNick: Schön hier.");
        assert_eq!(msgs[5].content, CUE);
        assert_eq!(msgs[6].content, "Tom: Moin.");
        assert!(msgs[7].content.starts_with("(Weiter.)\n\n[Anweisung"));
        assert!(msgs[7].content.contains("Jetzt schreibt nur Frau Keller."));
    }

    #[test]
    fn an_empty_history_starts_with_the_cue() {
        let msgs = written(&[], 0);
        assert_eq!(msgs.len(), 2);
        assert!(msgs[1].content.starts_with(CUE));
    }

    /// The next prompt repeats the last one up to its per-reply content.
    #[test]
    fn the_history_only_grows() {
        let mut history = vec![(Role::User, "Nick", "Hallo.")];
        let first = written(&history, 0);
        history.push((Role::Assistant, "Mira", "Hey."));
        let second = written(&history, 1);
        history.push((Role::Assistant, "Tom", "Moin."));
        let third = written(&history, 2);
        assert_eq!(first[0], second[0]);
        assert!(first[1].content.starts_with(&second[1].content));
        assert_eq!(second[..3], third[..3]);
        assert!(second[3].content.starts_with(&third[3].content));
    }

    #[test]
    fn the_frame_holds_everything_but_the_turns() {
        let cards = cards();
        let persona = UserFigure { every_turn: true, ..UserFigure::plain("Reisender.") };
        let frame = frame(Language::De, &cards, &cards[1], "Nick", &persona, 300, &Extras::default());
        assert_eq!(frame[0].content, head(Language::De, &cards, "Nick", &persona));
        assert!(!frame[0].content.contains("Reisender."));
        let last = &frame.last().unwrap().content;
        assert!(last.contains("[# Nutzerfigur: Nick") && last.contains("Jetzt schreibt nur Tom."));
    }

    #[test]
    fn stops_at_every_name_but_the_speakers() {
        assert_eq!(stop_strings("Mira", ["Tom", "Mira", "Tom", "Eva"], "Nick"), ["\nTom:", "\nEva:", "\nNick:", "\n**Tom:", "\n**Eva:", "\n**Nick:"]);
    }

    #[test]
    fn a_repeated_name_is_taken_off() {
        let all = |pieces: &[&str]| {
            let mut s = NameStrip::new("Mira Sommer");
            let mut out: String = pieces.iter().map(|p| s.push(p)).collect();
            out.push_str(&s.finish());
            out
        };
        assert_eq!(all(&[" Mi", "ra Som", "mer", ": ", "\"Hey.\" Mira: x"]), "\"Hey.\" Mira: x");
        assert_eq!(all(&["**Mira:**", " Hey."]), "Hey.");
        assert_eq!(all(&["Mira: Mira: Hey."]), "Hey.");
        assert_eq!(all(&["Mira", " lacht."]), "Mira lacht.");
        assert_eq!(all(&["Mira"]), "Mira");
        assert_eq!(all(&["\n", " *Sie", " nickt.*"]), "*Sie nickt.*");
        assert_eq!(all(&["Mira:"]), "");
    }

    #[test]
    fn auto_answers_the_named_figures_in_the_order_they_are_named() {
        let g = group();
        let auto = |text: &str, spoken: &[i64]| speakers(Mode::Auto, &g, text, spoken);
        assert_eq!(auto("Tom, was sagt mira dazu?", &[]), [2, 1]);
        assert_eq!(auto("Das ist Miras Idee, KELLER!", &[]), [1, 3]);
        assert_eq!(auto("Mira Sommer und Frau Keller und Tom", &[]), [1, 3, 2]);
        // Part of a word, a title or a muted figure names nobody: the longest silent one answers.
        assert_eq!(auto("Tomaten für die Frau vom Wirt", &[1, 2]), [3]);
        assert_eq!(auto("Und jetzt?", &[]), [1]);
        assert_eq!(auto("Und jetzt?", &[1, 2, 3, 1]), [2]);
        let mut open = g.clone();
        open[3].muted = false;
        assert_eq!(speakers(Mode::Auto, &open, "Wirt, Tom, Mira, Keller", &[]), [4, 2, 1]);
    }

    #[test]
    fn a_rank_in_front_does_not_hide_the_name() {
        let g = [member(1, "Mara Voss", false), member(2, "Kapitän Ilse Brandt", false), member(3, "Der Admiral", false)];
        let auto = |text: &str| speakers(Mode::Auto, &g, text, &[]);
        assert_eq!(auto("Ilse, wie viele Stufen hat der Turm?"), [2]);
        assert_eq!(auto("Kapitän, wohin fahren wir?"), [2]);
        assert_eq!(auto("Was meint der Admiral, Ilse?"), [3, 2]);
        // Two of the same rank: the rank alone names neither, the longest silent one answers.
        let two = [member(1, "Mara", false), member(2, "Kapitän Ilse", false), member(3, "Kapitän Jon", false)];
        assert_eq!(speakers(Mode::Auto, &two, "Kapitän?", &[]), [1]);
        assert_eq!(speakers(Mode::Auto, &two, "Jon?", &[]), [3]);
    }

    #[test]
    fn order_takes_everyone_and_manual_nobody() {
        let g = group();
        assert_eq!(speakers(Mode::Order, &g, "Mira?", &[2]), [1, 2, 3]);
        assert!(speakers(Mode::Manual, &g, "Mira?", &[]).is_empty());
        let muted: Vec<Member> = g.into_iter().map(|m| Member { muted: true, ..m }).collect();
        assert!(speakers(Mode::Auto, &muted, "Mira?", &[]).is_empty());
        for mode in [Mode::Auto, Mode::Order, Mode::Manual] {
            assert_eq!(Mode::parse(mode.as_str()), Some(mode));
        }
        assert_eq!(Mode::parse("x"), None);
    }
}
