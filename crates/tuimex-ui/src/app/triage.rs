//! `:agent triage` (ADR-073): rows of the list are sent, after a question,
//! for one of four words each, and what comes back is shown beside them.
//! Nothing here acts on what the agent said but `y`, which is the user's
//! own archive and flag; the words are kept in this struct and nowhere else.

use tuimex_core::{
    AccountId, Action, AgentAsk, Event, Label, Links, Listed, MessageId, Redacted, Suggestion, TRIAGE_MOST, redact,
    suggestions,
};

use super::{App, Mode};
use crate::glyphs::{AGENT, DOT};
use crate::keymap::{self, Found, Key};
use crate::palette::Tok;
use crate::say::{self, count};
use crate::span::{Line, run};
use crate::{compose, list};

#[cfg(test)]
mod tests;

#[derive(Debug)]
pub(super) struct Triage {
    /// The ask that carried the rows; none until `y` has sent them.
    serial: Option<u64>,
    /// The rows in the order they were numbered, by the message each opens.
    rows: Vec<MessageId>,
    redacted: Redacted,
    /// What was said of each row, once anything was.
    said: Option<Vec<(MessageId, Suggestion)>>,
    /// How many rows could have gone, which is more than went past the cap.
    of: usize,
    /// The tab, the account it was narrowed to and whether a search was
    /// shown: suggestions are for the rows of the place they were asked in.
    place: (usize, Option<AccountId>, bool),
}

impl App {
    fn triage_place(&self) -> (usize, Option<AccountId>, bool) {
        (self.tab(), self.account.clone(), self.search.is_some())
    }

    /// Drops what was asked or suggested, and stops a command still at work.
    pub(super) fn end_triage(&mut self) {
        let working = |triage: Triage| triage.serial.is_some() && triage.said.is_none();
        if self.triage.take().is_some_and(working) {
            self.ask(Action::AgentCancel, Vec::new());
        }
    }

    /// Suggestions do not follow the user to another section, account or
    /// search; a question left unanswered was answered no.
    pub(super) fn triage_kept(&mut self) {
        let asking = matches!(&self.mode, Mode::Confirm(_, Action::Agent(_)));
        if self.triage.as_ref().is_some_and(|t| t.place != self.triage_place() || (t.serial.is_none() && !asking)) {
            self.end_triage();
        }
    }

    /// `:agent triage`, and `g` on the menu `A` opens over the list: the
    /// marked rows, or with none marked the unread ones, as far as the cap.
    /// A draft and a message in the outbox are the user's own words and are
    /// never among them. Nothing is sent here: the question is asked.
    pub(super) fn agent_triage(&mut self) {
        let open = match (self.compose.is_some(), self.reading.id().is_some()) {
            (true, _) => Some("a draft"),
            (_, true) => Some("a message"),
            _ => None,
        };
        if let Some(open) = open {
            return self.say(say::err(format!(":agent triage: {open} is open")).then("Esc closes it"));
        }
        self.end_triage();
        let rows = self.rows();
        let chosen = |row: &&list::Row| match self.marks.is_empty() {
            true => row.unread,
            false => self.marks.contains(&row.msg.envelope.id),
        };
        let received = |m: &&Listed| !m.envelope.flags.draft && m.sending.is_none();
        let all: Vec<&Listed> = rows.iter().filter(chosen).map(|row| row.msg).filter(received).collect();
        let sent = &all[..all.len().min(TRIAGE_MOST)];
        if sent.is_empty() {
            drop(rows);
            let said = say::err(":agent triage: nothing to send");
            return self.say(said.then("it takes the marked rows, or the unread ones here"));
        }
        let me: Vec<_> = self.identities.iter().map(|i| i.address.clone()).collect();
        let names = compose::names(sent, &me);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let redacted = redact(&compose::batch(sent), &names, Links::Withheld);
        let ask = AgentAsk::Triage { messages: redacted.text.clone(), count: sent.len() };
        let question = format!("Send the sender, subject, date and first lines of {}?", count(sent.len(), "message"));
        let triage = Triage {
            serial: None,
            rows: sent.iter().map(|m| m.envelope.id.clone()).collect(),
            redacted,
            said: None,
            of: all.len(),
            place: self.triage_place(),
        };
        drop(rows);
        self.triage = Some(triage);
        self.mode = Mode::Confirm(say::ask(question), Action::Agent(ask));
    }

    /// `y` at the question: the one place the rows leave from.
    pub(super) fn triage_sent(&mut self, ask: Action) {
        let serial = self.ask(ask, Vec::new());
        if let Some(triage) = &mut self.triage {
            triage.serial = Some(serial);
        }
    }

    /// Takes what the agent said of the rows asked about, and hands back
    /// anything else. A failure leaves the list as it was.
    pub(super) fn triage_told(&mut self, event: Event) -> Option<Event> {
        let (triage, text) = match (&mut self.triage, event) {
            (Some(triage), Event::AgentText { serial, text }) if triage.serial == Some(serial) => (triage, text),
            (_, event) => return Some(event),
        };
        match text {
            Ok(text) => {
                let said = suggestions(&text, triage.rows.len(), &triage.redacted);
                triage.said = Some(triage.rows.iter().cloned().zip(said).collect());
            }
            Err(why) => {
                self.triage = None;
                self.say(say::err(format!(":agent triage: {why}")).then("nothing changed"));
            }
        }
        None
    }

    /// What the rows are drawn with.
    pub(super) fn suggested(&self) -> &[(MessageId, Suggestion)] {
        self.triage.as_ref().and_then(|triage| triage.said.as_deref()).unwrap_or_default()
    }

    /// The left of the status line: that nothing has left, that the agent
    /// is asked, or whose words the rows carry and how many of each.
    pub(super) fn triage_left(&self) -> Option<Line> {
        let triage = self.triage.as_ref()?;
        let sent = triage.rows.len();
        let (Some(_), said) = (triage.serial, &triage.said) else {
            let first = format!("the first {sent} of {} rows {DOT} ", triage.of);
            let first = if triage.of > sent { first } else { String::new() };
            return Some(vec![run(format!("{first}nothing goes to the agent until y"), Tok::Dim)]);
        };
        let Some(said) = said else {
            return Some(vec![run(format!("{AGENT} Asking about {}", count(sent, "message")), Tok::Agent)]);
        };
        let of = |label: Label| said.iter().filter(|(_, s)| s.label == label).count();
        let tally: Vec<String> = [Label::Archive, Label::Flag, Label::Answer]
            .into_iter()
            .filter(|label| of(*label) > 0)
            .map(|label| format!("{} {}", of(label), label.word()))
            .collect();
        let tally = if tally.is_empty() { "leave them all".to_string() } else { tally.join(&format!(" {DOT} ")) };
        Some(vec![run(format!("{AGENT} Suggested by an agent"), Tok::Agent), run(format!(" {DOT} {tally}"), Tok::Dim)])
    }

    /// The right of the status line once the rows have left: what was
    /// replaced in them.
    pub(super) fn triage_right(&self) -> Option<Line> {
        let what = self.triage.as_ref().filter(|triage| triage.serial.is_some())?.redacted.replaced();
        (!what.is_empty()).then(|| vec![run("agent saw placeholders for", Tok::Dim), run(format!(" {what}"), Tok::Fg)])
    }

    /// The hint line: the key that stops the agent, or the two of the
    /// suggestions before the list's own.
    pub(super) fn triage_hint(&self) -> Option<Line> {
        let triage = self.triage.as_ref().filter(|triage| triage.serial.is_some())?;
        let keys = ["triage.apply", "triage.dismiss", "list.open", "global.help"].map(keymap::hint);
        Some(list::hint(if triage.said.is_some() { &keys } else { &[("Esc", "cancel")] }))
    }

    /// A key of the suggestions, which are looked up before the list's.
    /// Whether `key` was one.
    pub(super) fn triage_key(&mut self, key: Key) -> bool {
        let told = match &self.triage {
            Some(triage) if triage.serial.is_some() => triage.said.is_some(),
            _ => return false,
        };
        match keymap::find(&["triage"], &[key]) {
            Found::Bound(binding, _) if binding.id == "triage.apply" && told => self.triage_apply(),
            Found::Bound(binding, _) if binding.id == "triage.dismiss" && told => self.triage = None,
            Found::Bound(binding, _) if binding.id == "triage.dismiss" => {
                self.end_triage();
                self.say(say::plain("Agent stopped").then("nothing changed"));
            }
            _ => return false,
        }
        true
    }

    /// `y`: the rows said to be archived are archived and the rows said to
    /// be flagged are flagged, each as the user's own action on those rows
    /// (ADR-040) and the two as one to `u`. A row already flagged is not
    /// flagged again, a row no longer in sight is not touched, and `answer`
    /// and `leave` were only ever words.
    fn triage_apply(&mut self) {
        let Some(triage) = self.triage.take() else { return };
        let said = triage.said.as_deref().unwrap_or_default();
        let rows = self.rows();
        let ids = |label: Label| {
            let is = |row: &&list::Row| {
                let said = said.iter().any(|(id, s)| *id == row.msg.envelope.id && s.label == label);
                said && (label != Label::Flag || !row.flagged)
            };
            rows.iter().filter(is).flat_map(|row| row.ids.iter().copied().cloned()).collect::<Vec<_>>()
        };
        let (archive, flag) = (ids(Label::Archive), ids(Label::Flag));
        let at = self.selected.min(rows.len().saturating_sub(1));
        let cursor = rows.get(at).map(|row| row.msg.envelope.id.clone());
        let above = rows[..at].iter().filter(|row| !archive.contains(&row.msg.envelope.id)).count();
        drop(rows);
        let Some(cursor) = cursor.filter(|_| !archive.is_empty() || !flag.is_empty()) else {
            self.triage = Some(triage);
            return self.say(say::err("y: nothing to archive or flag").then("Esc dismisses the suggestions"));
        };
        let (moved, flagged) = (self.places(archive.iter()), self.places(flag.iter()));
        let mut filed = Vec::new();
        for &place in &moved {
            let mut now = self.mailbox.mail[place].clone();
            match self.destination(&Action::Archive, &now.envelope.id.account) {
                Ok(folder) => now.envelope.folder = folder,
                // An account with no Archive is asked about by `e`; here
                // nothing is done and the suggestions stay.
                Err(said) => {
                    self.triage = Some(triage);
                    return self.say(said);
                }
            }
            filed.push(now);
        }
        let starred = flagged.iter().map(|&place| {
            let mut now = self.mailbox.mail[place].clone();
            now.envelope.flags.flagged = true;
            now
        });
        let starred: Vec<Listed> = starred.collect();
        let mut done = Vec::new();
        let mut with = None;
        if !archive.is_empty() {
            done.push(format!("Archived {}", archive.len()));
            with = Some(self.carry(Action::Archive, &moved, filed, archive, &cursor, None));
        }
        if !flag.is_empty() {
            done.push(format!("{}lagged {}", if done.is_empty() { 'F' } else { 'f' }, flag.len()));
            self.carry(Action::Flag(true), &flagged, starred, flag, &cursor, with);
        }
        self.selected = self.row_of(&cursor).unwrap_or(above);
        self.say(say::ok(done.join(", ")).key("u to undo"));
    }
}
