//! `:agent triage` (ADR-073): how much of a row leaves, and the only things
//! an agent's answer about a batch of rows can mean. Whatever the command
//! printed, what comes out of `suggestions` is one of four words and a few
//! plain words for a number that was sent.

use crate::Redacted;

#[cfg(test)]
mod tests;

/// The most rows one request carries. A screen or two of a list is what a
/// person triages at a sitting, and the question says the number.
pub const TRIAGE_MOST: usize = 50;
/// The most lines of a message's text that leave, and the most characters
/// of them: what a person reads of a message to sort it, and under 30 KB
/// for a full batch.
pub const TRIAGE_LINES: usize = 5;
pub const TRIAGE_CHARS: usize = 400;
/// The most characters of a reason that are kept: a row has room for no
/// more beside its subject.
pub const TRIAGE_REASON: usize = 40;

/// The closed set. Only `Archive` and `Flag` are ever applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Label {
    Archive,
    Answer,
    Flag,
    Leave,
}

impl Label {
    pub const ALL: [Label; 4] = [Label::Archive, Label::Answer, Label::Flag, Label::Leave];

    pub fn word(self) -> &'static str {
        match self {
            Label::Archive => "archive",
            Label::Answer => "answer",
            Label::Flag => "flag",
            Label::Leave => "leave",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub label: Label,
    pub reason: String,
}

/// The part of a message's text that leaves: its first `TRIAGE_LINES`
/// lines that are neither blank nor quoted, cut at `TRIAGE_CHARS`.
pub fn opening(text: &str) -> String {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('>'));
    let opening = lines.take(TRIAGE_LINES).collect::<Vec<_>>().join("\n");
    opening.chars().take(TRIAGE_CHARS).collect()
}

/// A reason as a row shows it: letters, digits, spaces, commas, hyphens
/// and apostrophes, so that nothing in it is an address a terminal would
/// make a link of, an escape sequence or a line of its own.
fn plain(reason: &str) -> String {
    let kept = |c: char| if c.is_alphanumeric() || ",-'".contains(c) { c } else { ' ' };
    let words: String = reason.chars().map(kept).collect();
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    words.chars().take(TRIAGE_REASON).collect::<String>().trim_end().to_string()
}

/// What the agent said of messages 1 to `sent`, one suggestion for each in
/// order. A line counts only as `<number> <word> [reason]` with a number
/// that was sent, not yet spoken for, and one of the four words exactly;
/// every other line is dropped, and a message with no line is left alone.
/// A placeholder in a reason is put back before the reason is made plain.
pub fn suggestions(said: &str, sent: usize, redacted: &Redacted) -> Vec<Suggestion> {
    let mut out: Vec<Option<Suggestion>> = vec![None; sent];
    for line in said.lines() {
        let mut parts = line.trim().splitn(3, ' ');
        let (number, word, reason) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next());
        let all_digits = !number.is_empty() && number.len() <= 4 && number.bytes().all(|b| b.is_ascii_digit());
        let at = number.parse::<usize>().ok().filter(|n| all_digits && (1..=sent).contains(n));
        let label = Label::ALL.into_iter().find(|label| label.word() == word);
        if let (Some(at), Some(label)) = (at, label)
            && out[at - 1].is_none()
        {
            out[at - 1] = Some(Suggestion { label, reason: plain(&redacted.restore(reason.unwrap_or(""))) });
        }
    }
    let left = Suggestion { label: Label::Leave, reason: String::new() };
    out.into_iter().map(|said| said.unwrap_or_else(|| left.clone())).collect()
}
