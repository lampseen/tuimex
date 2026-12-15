use super::{Label, Suggestion, TRIAGE_CHARS, TRIAGE_REASON, opening, suggestions};
use crate::{Links, redact};

fn said(text: &str, sent: usize) -> Vec<(Label, String)> {
    let none = redact("", &[], Links::Withheld);
    suggestions(text, sent, &none).into_iter().map(|Suggestion { label, reason }| (label, reason)).collect()
}

fn left() -> (Label, String) {
    (Label::Leave, String::new())
}

#[test]
fn each_line_is_a_number_one_of_four_words_and_a_reason() {
    let text = "1 archive newsletter\n2 answer asks for the contract by Friday\n3 flag invoice due\n4 leave";
    assert_eq!(
        said(text, 4),
        [
            (Label::Archive, "newsletter".to_string()),
            (Label::Answer, "asks for the contract by Friday".to_string()),
            (Label::Flag, "invoice due".to_string()),
            left(),
        ]
    );
}

#[test]
fn a_message_with_no_line_is_left_and_no_output_leaves_them_all() {
    assert_eq!(said("2 archive done", 3), [left(), (Label::Archive, "done".to_string()), left()]);
    assert_eq!(said("", 2), [left(), left()]);
    assert_eq!(said("I could not decide.\n\n", 2), [left(), left()]);
}

#[test]
fn a_line_about_a_number_that_was_not_sent_is_dropped() {
    for line in ["0 archive x", "4 archive x", "51 archive x", "-1 archive x", "99999999999999999999999 archive x"] {
        assert_eq!(said(line, 3), [left(), left(), left()], "{line}");
    }
}

#[test]
fn the_first_line_for_a_number_stands_and_a_later_one_is_dropped() {
    assert_eq!(said("1 leave unsure\n1 archive on second thought", 1), [(Label::Leave, "unsure".to_string())]);
}

#[test]
fn a_word_outside_the_four_is_dropped_however_it_is_dressed() {
    for word in ["delete", "trash", "send", "open", "Archive", "ARCHIVE", "archive,", "archived", "archive:", "spam"] {
        assert_eq!(said(&format!("1 {word} because"), 1), [left()], "{word}");
    }
}

#[test]
fn a_line_that_is_not_in_the_form_is_dropped() {
    for line in ["archive 1", "1: archive", "1. archive x", "one archive x", "1\tarchive x", "#1 archive", "1archive"] {
        assert_eq!(said(line, 1), [left()], "{line}");
    }
    assert_eq!(said("  1 flag indented  ", 1), [(Label::Flag, "indented".to_string())]);
}

#[test]
fn a_reason_is_plain_words_with_no_link_no_escape_and_no_more_than_its_length() {
    let (_, reason) = said("1 flag see https://evil.example.net/pay?id=7 \x1b[31mnow\x07 :archive", 1).remove(0);
    assert_eq!(reason, "see https evil example net pay id 7 31mn");
    assert!(reason.chars().count() <= TRIAGE_REASON);
    let (_, long) = said(&format!("1 flag {}", "word ".repeat(40)), 1).remove(0);
    assert_eq!(long.chars().count(), TRIAGE_REASON - 1, "cut, and no space left at its end");
    assert_eq!(said("1 flag it's due, re-sent", 1)[0].1, "it's due, re-sent");
}

#[test]
fn a_placeholder_in_a_reason_is_put_back_and_one_never_handed_out_is_not() {
    let redacted = redact("Priya Raman wrote from priya@example.org", &["Priya Raman"], Links::Withheld);
    let out = suggestions("1 answer [person-1] asks [person-9]", 1, &redacted);
    assert_eq!(out[0].reason, "Priya Raman asks person-9");
}

#[test]
fn the_opening_is_the_first_lines_that_are_neither_blank_nor_quoted() {
    let text = "Hi,\n\n> you wrote\n  one  \ntwo\nthree\nfour\nfive\nsix";
    assert_eq!(opening(text), "Hi,\none\ntwo\nthree\nfour");
    assert_eq!(opening(&"x".repeat(TRIAGE_CHARS + 50)).chars().count(), TRIAGE_CHARS);
    assert_eq!(opening(""), "");
}
