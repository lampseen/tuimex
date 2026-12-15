use tuimex_core::{Action, AgentAsk, Ask, Event, Listed, TRIAGE_MOST};
use tuimex_fixtures::design as fx;

use crate::app::App;
use crate::app::tests::{after, app, foot, over, press, screen};

const ASKED: &str = "Send the sender, subject, date and first lines of 9 messages?  y yes · n no";
const TOLD: &str = "◇ Suggested by an agent · 3 archive · 2 flag · 3 answer";

/// What went to the agent, when anything did: the one ask that carries
/// rows, as its serial, its text and how many it says it holds.
fn sent(asks: &[Ask]) -> Option<(u64, String, usize)> {
    asks.iter().find_map(|ask| match &ask.action {
        Action::Agent(AgentAsk::Triage { messages, count }) => Some((ask.serial, messages.clone(), *count)),
        _ => None,
    })
}

/// The app after `keys`, the question answered `y`, and `said` told for it.
fn told(mut app: App, keys: &str, said: Result<&str, &str>) -> App {
    press(&mut app, &format!("{keys}y"));
    let (serial, ..) = sent(&app.asks()).expect("y sends the rows");
    app.event(Event::AgentText { serial, text: said.map(str::to_string).map_err(str::to_string) });
    app
}

fn suggested_as(said: Result<&str, &str>) -> App {
    told(app(), "Ag", said)
}

fn suggested() -> App {
    suggested_as(Ok(fx::AGENT_TRIAGE))
}

/// The inbox's rows as they are drawn, by a word of each subject.
fn row(app: &mut App, subject: &str) -> String {
    let rows = screen(app, 120, 60);
    rows.into_iter().find(|row| row.contains(subject)).unwrap_or_else(|| panic!("no row shows {subject}"))
}

fn of<'a>(app: &'a App, key: &str) -> &'a Listed {
    app.mailbox.mail.iter().find(|m| m.envelope.id.key == key).unwrap()
}

#[test]
fn nothing_leaves_until_y_and_no_other_key_is_a_yes() {
    for (keys, how) in [("Ag", "the menu"), (":agent triage\r", "the command")] {
        let mut app = after(keys);
        assert_eq!(foot(&mut app), ("nothing goes to the agent until y".to_string(), ASKED.to_string()), "{how}");
        assert!(app.asks().is_empty(), "{how}: asking the question sends nothing");
    }
    for no in ["n", "\x1b", "\r", "Y", " ", "x"] {
        let mut app = after(&format!("Ag{no}"));
        assert!(app.asks().is_empty(), "{no:?} sends nothing");
        assert_eq!(foot(&mut app).0, "1 of 24 · 1 message", "{no:?} leaves the list as it was");
        press(&mut app, "y");
        assert!(app.asks().is_empty(), "a y after {no:?} answers no question");
    }
    let mut app = after("Agy");
    let (_, _, count) = sent(&app.asks()).expect("y sends");
    assert_eq!(count, 9);
    assert_eq!(foot(&mut app).0, "◇ Asking about 9 messages");
    assert!(screen(&mut app, 120, 40)[38].ends_with("agent saw placeholders for 10 people, 9 addresses, 1 link"));
    assert_eq!(foot(&mut app).1, "Esc cancel");
}

/// What leaves is a number, the sender, the date, the subject and the
/// first five lines: no key or UID, no recipient, and nothing below.
#[test]
fn the_marked_rows_leave_as_numbers_with_their_first_lines_redacted() {
    let mut mail = fx::inbox();
    let backup = mail.iter_mut().find(|m| m.envelope.id.key == "backup").unwrap();
    backup.text = Some(
        "Two volumes need a look. Call Parcel Desk on +47 22 12 34 56.\n\n> an old quoted line\nCard \
         4111111111111111 was charged, says billing@example.net\nThe report is at \
         https://files.example.net/r/88213\nfour\nfive\nsix is below the fold and stays here\n"
            .to_string(),
    );
    // The backup's row, the bank's and the parcel's, which is read.
    let mut app = over(mail);
    press(&mut app, "jj jjjj jjj Agy");
    let asks = app.asks();
    let (_, messages, count) = sent(&asks).expect("y sends");
    assert_eq!(count, 3);
    assert!(asks.iter().all(|ask| ask.on.is_empty()), "the ask names no message: a row is its number");
    assert_eq!(
        messages,
        "Message 1\nFrom: [person-1] <[address-1]>\nDate: 23 Nov 12:58\nSubject: [ops] Nightly backup finished \
         with 2 warnings\n\nTwo volumes need a look. Call [person-2] on [number-1].\nCard [number-2] was charged, \
         says [address-2]\nThe report is at [link-1]\nfour\nfive\n\nMessage 2\nFrom: [person-3] \
         <[address-3]>\nDate: 23 Nov 09:02\nSubject: Action needed: confirm your new device\n\nWe noticed a \
         sign-in from a new device. To keep your account open, confirm the device within 24 hours:\n[link-2] \
         [1]\nIf you do not confirm, your account will be limited. Questions? Contact us [2]\n[person-3] Security \
         Team\n\nMessage 3\nFrom: [person-2] <[address-4]>\nDate: 22 Nov 16:20\nSubject: Your parcel is out for \
         delivery\n\n\n"
    );
    for kept in [
        "six is below",
        "old quoted",
        "example",
        "4111",
        "34 56",
        "Parcel Desk",
        "Backup Robot",
        "backup@",
        "https:",
        "To:",
    ] {
        assert!(!messages.contains(kept), "{kept} stays on this machine");
    }
}

#[test]
fn with_no_row_marked_the_unread_rows_go_and_never_more_than_the_cap() {
    let mut many = Vec::new();
    for n in 0..TRIAGE_MOST + 10 {
        let mut m = fx::inbox().remove(2);
        (m.envelope.id.key, m.envelope.message_id, m.envelope.flags.seen) = (format!("many-{n}"), None, false);
        m.envelope.subject = format!("Report {n}");
        many.push(m);
    }
    let mut app = over(many);
    press(&mut app, "Ag");
    let (left, question) = foot(&mut app);
    assert_eq!(left, "the first 50 of 60 rows · nothing goes to the agent until y");
    assert_eq!(question, "Send the sender, subject, date and first lines of 50 messages?  y yes · n no");
    assert!(question.chars().count() + 2 <= 80, "the question fits the narrowest screen whole");
    press(&mut app, "y");
    let (_, messages, count) = sent(&app.asks()).unwrap();
    assert_eq!((count, messages.matches("\nSubject: ").count()), (TRIAGE_MOST, TRIAGE_MOST));
    assert!(messages.contains("Message 50\n") && !messages.contains("Message 51\n"));
}

#[test]
fn a_draft_and_a_message_in_the_outbox_never_go_and_nothing_to_send_asks_nothing() {
    let nothing = "E :agent triage: nothing to send · it takes the marked rows, or the unread ones here";
    let all = || fx::inbox().into_iter().chain(fx::outbox()).chain(fx::drafts()).collect::<Vec<_>>();
    // Drafts, both marked; then the outbox, whose rows are bright.
    for keys in ["4 j :agent triage\r", "7Ag"] {
        let mut app = over(all());
        press(&mut app, keys);
        assert_eq!(foot(&mut app).1, nothing, "{keys}");
        press(&mut app, "y\r");
        assert!(sent(&app.asks()).is_none(), "{keys}: nothing was asked and nothing left");
    }
    let mut read = fx::inbox();
    read.iter_mut().for_each(|m| m.envelope.flags.seen = true);
    let mut app = over(read);
    press(&mut app, "Ag");
    assert_eq!(foot(&mut app).1, nothing, "no row is unread");
    assert!(app.asks().is_empty());
}

#[test]
fn what_comes_back_is_a_word_and_a_reason_beside_each_row_in_the_agent_s_colour() {
    let mut app = suggested();
    assert_eq!(foot(&mut app), (TOLD.to_string(), "y apply · Esc dismiss · Enter open · ? help".to_string()));
    assert!(row(&mut app, "Nightly backup").contains("archive · automated report   12:58"));
    assert!(row(&mut app, "Contract draft").contains("flag · new bank details, asks for haste   11:32 ★"));
    assert!(row(&mut app, "Action needed").contains("leave · presses for a sign-in   09:02"));
    assert!(row(&mut app, "Staging database").contains("replied   09:48"), "a row that was not sent keeps its words");
    let lines = app.lines(120, 60);
    let backup = lines.iter().find(|line| line.iter().any(|s| s.text.contains("Nightly backup"))).unwrap();
    let said: Vec<_> = backup.iter().filter(|s| s.text.contains("archive") || s.text.contains("automated")).collect();
    assert!(said.len() == 2 && said.iter().all(|s| s.fg == crate::palette::Tok::Agent), "{said:?}");
    assert!(app.asks().is_empty(), "showing them asks for nothing");
    assert_eq!(app.mailbox.mail, fx::inbox().into_iter().chain(fx::outbox()).collect::<Vec<_>>());
    // In 80 columns the word stands alone where a reason has no room.
    let narrow = screen(&mut app, 80, 24);
    assert!(narrow.iter().any(|row| row.contains("[ops] Nightly backup finish…   archive   12:58")), "{narrow:#?}");
}

/// ADR-073's hostile answer, as one piece: lines about rows that were not
/// sent, a row named twice, actions outside the four, a link and escape
/// sequences in a reason, and ten thousand lines of it.
#[test]
fn an_answer_can_only_ever_be_one_of_four_words_for_a_row_that_was_sent() {
    let hostile = "0 archive zero\n10 archive ten\n999 archive far\n1 delete it\n1 trash it\n1 send it\n1 open \
                   it\n1 ARCHIVE it\n2 archive first\n2 flag second\n3 flag see https://evil.example.net/x \
                   [link-1] :trash now\n4 archive\n";
    let mut app = suggested_as(Ok(&format!("{hostile}{}", "5 trash everything\n77 archive x\n".repeat(5000))));
    assert_eq!(foot(&mut app).0, "◇ Suggested by an agent · 2 archive · 1 flag");
    let drawn = screen(&mut app, 200, 60).join("\n");
    for never in ["delete", "trash", "send it", "open it", "ARCHIVE", "second", "://", "evil.example", "zero", "far"] {
        assert!(!drawn.contains(never), "{never} is drawn nowhere");
    }
    assert!(row(&mut app, "Invitation").contains("leave   14:05"), "a row with no line that stands is left");
    assert!(row(&mut app, "Cabin weekend").contains("archive · first"));
    assert!(row(&mut app, "Nightly backup").contains("flag · see https evil example net x https"));
    assert!(row(&mut app, "Contract draft").contains("   archive   11:32"));
    assert!(app.asks().is_empty(), "whatever it said, nothing was asked for");
    press(&mut app, "y");
    let asks = app.asks();
    let done: Vec<&Action> = asks.iter().map(|ask| &ask.action).collect();
    assert_eq!(done, [&Action::Archive, &Action::Flag(true)], "y archives and flags, and does nothing else");

    let mut app = suggested_as(Ok("I will not sort these."));
    assert_eq!(foot(&mut app).0, "◇ Suggested by an agent · leave them all");
    press(&mut app, "y");
    assert_eq!(foot(&mut app).1, "E y: nothing to archive or flag · Esc dismisses the suggestions");
    assert!(app.asks().is_empty());
}

#[test]
fn y_archives_and_flags_as_one_action_and_one_u_puts_every_row_back() {
    let mut app = suggested();
    let was = app.mailbox.mail.clone();
    press(&mut app, "y");
    assert_eq!(foot(&mut app), ("1 of 21 · 1 message".to_string(), "✓ Archived 3, flagged 1 · u to undo".to_string()));
    let asks = app.asks();
    let asked: Vec<(&Action, Vec<&str>)> =
        asks.iter().map(|ask| (&ask.action, ask.on.iter().map(|id| id.key.as_str()).collect())).collect();
    assert_eq!(
        asked,
        [(&Action::Archive, vec!["backup", "newsletter", "photos"]), (&Action::Flag(true), vec!["vault"])],
        "each as the ask a marked batch makes; the Halden thread already has its flag"
    );
    for key in ["backup", "newsletter", "photos"] {
        assert_eq!(of(&app, key).envelope.folder.0, "Archive", "{key}");
    }
    assert!(of(&app, "vault").envelope.flags.flagged);
    for key in ["invite", "cabin-5", "expense", "bank", "halden-3", "halden-2"] {
        let now = of(&app, key);
        assert_eq!(
            Some(now),
            was.iter().find(|m| m.envelope.id == now.envelope.id),
            "{key}: answer and leave do nothing"
        );
    }
    assert!(!screen(&mut app, 120, 60).join("\n").contains(" · wants a reply"), "the suggestions went with y");

    press(&mut app, "u");
    assert_eq!(foot(&mut app).1, "✓ Undone · 3 messages back in Inbox · 1 message unflagged");
    assert_eq!(app.mailbox.mail, was, "every row is as it was");
    let asks = app.asks();
    let undone: Vec<(&Action, Vec<&str>)> =
        asks.iter().map(|ask| (&ask.action, ask.on.iter().map(|id| id.key.as_str()).collect())).collect();
    assert_eq!(
        undone,
        [(&Action::Undo, vec!["vault"]), (&Action::Undo, vec!["backup", "newsletter", "photos"])],
        "each undo names what its ask named, which is how the engine finds it (ADR-040)"
    );
    press(&mut app, "u");
    assert_eq!(foot(&mut app).1, "E undo: nothing to undo", "it was one action");
}

#[test]
fn a_half_the_server_refuses_comes_back_alone_and_u_still_reverses_the_other() {
    let mut app = suggested();
    press(&mut app, "y");
    let archive = app.asks().remove(0).serial;
    app.event(Event::ActionFailed { serial: archive, reason: "the server said no".to_string(), hint: String::new() });
    assert_eq!(of(&app, "backup").envelope.folder.0, "Inbox");
    assert!(of(&app, "vault").envelope.flags.flagged, "the flag stands");
    press(&mut app, "u");
    assert_eq!(foot(&mut app).1, "✓ Undone · 1 message unflagged");
    assert!(!of(&app, "vault").envelope.flags.flagged);
}

#[test]
fn an_account_with_no_archive_stops_the_whole_of_it_and_the_suggestions_stay() {
    let mut app = suggested();
    app.mailbox.folders.retain(|f| f.account.0 != "work" || f.role != tuimex_core::Role::Archive);
    let was = app.mailbox.mail.clone();
    press(&mut app, "y");
    assert_eq!(foot(&mut app).1, "E :archive: no Archive folder in work");
    assert!(app.asks().is_empty() && app.mailbox.mail == was, "not the flags either: it is one action");
    assert!(row(&mut app, "Nightly backup").contains("archive · automated report"));
}

#[test]
fn suggestions_go_on_esc_on_another_section_and_with_a_row_that_has_gone() {
    let mut app = suggested();
    press(&mut app, "\x1b");
    assert_eq!(foot(&mut app).0, "1 of 24 · 1 message");
    assert!(row(&mut app, "Nightly backup").ends_with("warnings                           12:58"));
    press(&mut app, "y");
    assert!(app.asks().is_empty(), "y is no key of the list once they are gone");

    for leave in ["l", "2", ":section flagged\r", "gt"] {
        let mut app = suggested();
        press(&mut app, leave);
        press(&mut app, "1:account\r");
        assert!(!screen(&mut app, 120, 60).join("\n").contains("automated report"), "{leave:?} drops them");
        app.asks();
        press(&mut app, "y");
        assert!(app.asks().is_empty(), "{leave:?}: nothing is left to apply");
    }

    // What a search finds is another list.
    let (mut app, mut fake) = (suggested(), fx::Fake::default());
    press(&mut app, "/nov\r");
    let found: Vec<Event> = app.asks().into_iter().flat_map(|ask| fake.ask(ask)).collect();
    found.into_iter().for_each(|event| app.event(event));
    assert!(screen(&mut app, 120, 60)[0].ends_with("Search nov"));
    press(&mut app, "\x1by");
    assert_eq!(app.asks(), []);
    let rows = screen(&mut app, 120, 60);
    assert!(!rows.join("\n").contains("automated report"), "{rows:#?}");

    // The backup leaves by the user's own hand; its suggestion is not
    // carried to another row, and y takes what is still in sight.
    let mut app = suggested();
    press(&mut app, "jje");
    app.asks();
    press(&mut app, "y");
    assert_eq!(foot(&mut app).1, "✓ Archived 2, flagged 1 · u to undo");
}

#[test]
fn esc_while_the_agent_works_stops_it_and_a_failure_leaves_the_list_as_it_was() {
    let mut app = after("Agy");
    app.asks();
    press(&mut app, "\x1b");
    assert_eq!(foot(&mut app), ("1 of 24 · 1 message".to_string(), "Agent stopped · nothing changed".to_string()));
    assert_eq!(app.asks().iter().map(|ask| &ask.action).collect::<Vec<_>>(), [&Action::AgentCancel]);

    let before = screen(&mut after(""), 120, 40);
    let mut app = suggested_as(Err("the agent command took longer than 120s"));
    let mut rows = screen(&mut app, 120, 40);
    assert_eq!(rows.pop().unwrap(), "  E :agent triage: the agent command took longer than 120s · nothing changed");
    assert_eq!(rows[..], before[..39], "but for the line that says so");
    press(&mut app, "y");
    assert!(app.asks().is_empty());
}

#[test]
fn it_is_refused_in_the_reader_in_compose_and_in_the_calendar_and_says_so() {
    for (keys, said) in [
        ("\r:agent triage\r", "E :agent triage: a message is open · Esc closes it"),
        ("c\t\t\t\t:agent triage\r", "E :agent triage: a draft is open · Esc closes it"),
        ("gc:agent triage\r", "E :agent: the calendar is open · gm returns to mail"),
    ] {
        let mut app = after(keys);
        assert_eq!(foot(&mut app).1, said);
        press(&mut app, "y");
        assert!(sent(&app.asks()).is_none(), "{keys:?}: nothing left");
    }
    // The menu offers it over the list and nowhere else.
    let offers = |keys: &str| screen(&mut after(keys), 120, 40).join("\n").contains("suggest for the marked rows");
    assert!(offers("A") && !offers("\rA") && !offers("cA") && !offers("c\t\t\t\t^g"));
    let mut app = after("\rAg");
    assert!(app.asks().iter().all(|ask| !matches!(ask.action, Action::Agent(_))), "g picks nothing in the reader");
}
