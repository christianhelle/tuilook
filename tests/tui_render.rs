use ratatui::{
    Terminal,
    backend::TestBackend,
    crossterm::event::{KeyCode, KeyEvent},
};
use tuilook::model::{
    Action, Appointment, AppointmentId, Attachment, AttachmentId, AttachmentKind, Folder, FolderId,
    Invite, Message, MessageId, WellKnown, sort_folders,
};
use tuilook::tui::{
    app::{AppState, Pane},
    demo,
    dialog::Dialog,
    files::{Entry, FilePicker},
    filter_list::FilterList,
    groups::MessageRow,
    help, ui,
};

fn folder(id: &str, name: &str, well_known: Option<WellKnown>, unread: u32) -> Folder {
    Folder {
        name: name.to_owned(),
        well_known,
        unread,
        total: 10,
        ..tuilook::core::fake::folder(id)
    }
}

fn message(id: &str, from: &str, subject: &str, preview: &str) -> Message {
    Message {
        subject: subject.to_owned(),
        from_name: from.to_owned(),
        from_addr: format!("{}@example.com", from.to_lowercase()),
        preview: preview.to_owned(),
        ..tuilook::core::fake::message(id)
    }
}

fn sample_app() -> AppState {
    let mut app = AppState::default();
    app.folder_pane.folders = vec![
        folder("inbox", "Inbox", Some(WellKnown::Inbox), 2),
        folder("sent", "Sent Items", Some(WellKnown::SentItems), 0),
        folder("proj", "Projects", None, 0),
    ];
    app.set_messages(vec![
        message("m1", "Ada", "Analytical engine", "Notes on the engine"),
        message("m2", "Grace", "Compiler draft", "First pass attached"),
    ]);
    // Dates show in the local time zone, which differs between machines.
    app.clock = Some("2026-11-03T09:00:00+00:00[UTC]".parse().unwrap());
    app
}

fn render(app: &AppState) -> String {
    let mut terminal = Terminal::new(TestBackend::new(90, 12)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();
    terminal.backend().to_string()
}

#[test]
fn shows_folders_messages_and_reading_pane() {
    insta::assert_snapshot!(render(&sample_app()));
}

fn invite() -> Invite {
    Invite {
        event: AppointmentId("e1".to_owned()),
        start: "2026-11-10T13:00:00Z".parse().unwrap(),
        end: "2026-11-10T14:00:00Z".parse().unwrap(),
        all_day: false,
        location: "Room 4".to_owned(),
        organizer: "Ada Lovelace".to_owned(),
        answer: None,
        response_requested: true,
    }
}

/// The sample app, in Copenhagen, reading an invite.
fn app_with_invite() -> AppState {
    let mut app = sample_app();
    app.clock = Some(
        "2026-11-03T09:00:00+01:00[Europe/Copenhagen]"
            .parse()
            .unwrap(),
    );
    app.invite_loaded(MessageId("m1".to_owned()), invite());
    app
}

#[test]
fn the_reader_shows_an_invite() {
    insta::assert_snapshot!(render(&app_with_invite()));
}

#[test]
fn the_invite_prompt_offers_the_answers() {
    let mut app = app_with_invite();
    app.update(Action::RespondToInvite);

    insta::assert_snapshot!(render(&app));
}

#[test]
fn a_newer_release_shows_in_the_status_line() {
    let mut app = sample_app();
    app.update = Some(semver::Version::new(0, 2, 0));

    insta::assert_snapshot!(render(&app));
}

#[test]
fn an_installed_release_asks_for_a_restart_in_the_status_line() {
    let mut app = sample_app();
    app.installed = Some(semver::Version::new(0, 2, 0));

    let screen = render(&app);

    assert!(screen.contains(" restart for 0.2.0 "), "{screen}");
}

#[test]
fn pinned_mail_sits_above_the_date_groups() {
    let mut app = sample_app();
    let mut pinned = message("m3", "Linus", "Release checklist", "Tag it on Friday");
    pinned.pinned = true;
    let mut messages = app.mail.messages.clone();
    messages.insert(0, pinned);
    app.set_messages(messages);

    insta::assert_snapshot!(render(&app));
}

#[test]
fn flagged_mail_shows_a_flag_after_the_sender() {
    let mut app = sample_app();
    app.mail.messages[1].flagged = true;

    insta::assert_snapshot!(render(&app));
}

#[test]
fn pinned_mail_shows_a_pin_right_of_its_flag() {
    let mut app = sample_app();
    let mut pinned = message("m3", "Linus", "Release checklist", "Tag it on Friday");
    pinned.pinned = true;
    pinned.flagged = true;
    let mut messages = app.mail.messages.clone();
    messages.insert(0, pinned);
    app.set_messages(messages);

    insta::assert_snapshot!(render(&app));
}

#[test]
fn focused_pane_has_a_thin_border() {
    let mut app = sample_app();
    app.focus = Pane::Messages;
    app.update(tuilook::model::Action::SelectNext);

    insta::assert_snapshot!(render(&app));
}

#[test]
fn the_focused_pane_border_is_coloured() {
    let mut app = sample_app();
    app.focus = Pane::Messages;
    app.update(tuilook::model::Action::SelectNext);
    let mut terminal = Terminal::new(TestBackend::new(90, 12)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    let buffer = terminal.backend().buffer();

    let focused = &buffer[(18, 0)];
    assert_eq!(focused.symbol(), "┌");
    assert_eq!(focused.fg, ratatui::style::Color::Cyan);
    let unfocused = &buffer[(0, 0)];
    assert_eq!(unfocused.symbol(), "┌");
    assert_eq!(unfocused.fg, ratatui::style::Color::DarkGray);
}

#[test]
fn empty_folder_says_so() {
    let mut app = sample_app();
    app.set_messages(vec![]);

    insta::assert_snapshot!(render(&app));
}

#[test]
fn reading_pane_shows_the_loaded_body() {
    let mut app = sample_app();
    app.body_loaded(
        MessageId("m1".to_owned()),
        "Dear Charles,\n\nThe engine weaves algebraic patterns.\n\n[1]: https://example.com"
            .to_owned(),
        vec![],
    );

    insta::assert_snapshot!(render(&app));
}

fn attachment(id: &str, name: &str, size: u64) -> Attachment {
    Attachment {
        id: AttachmentId(id.to_owned()),
        name: name.to_owned(),
        content_type: String::new(),
        size,
        kind: AttachmentKind::File,
    }
}

#[test]
fn reading_pane_lists_the_attached_files() {
    let mut app = sample_app();
    app.body_loaded(
        MessageId("m1".to_owned()),
        "Dear Charles,".to_owned(),
        vec![
            attachment("a1", "report.pdf", 1_258_291),
            attachment("a2", "notes.txt", 2_048),
        ],
    );

    insta::assert_snapshot!(render(&app));
}

#[test]
fn the_help_bar_ends_saying_how_to_save_the_attached_files() {
    let mut app = sample_app();
    app.body_loaded(
        MessageId("m1".to_owned()),
        "Dear Charles,".to_owned(),
        vec![attachment("a1", "report.pdf", 1_258_291)],
    );
    // The hint comes last, so it takes a terminal this wide to show it.
    let mut terminal = Terminal::new(TestBackend::new(120, 12)).unwrap();
    let mut help_bar = |app: &AppState| {
        terminal.draw(|frame| ui::draw(frame, app)).unwrap();
        let screen = terminal.backend().to_string();
        screen.lines().last().unwrap_or_default().to_owned()
    };

    let in_the_messages = help_bar(&app);
    app.focus = Pane::Reader;
    let in_the_reader = help_bar(&app);

    insta::assert_snapshot!(format!("{in_the_messages}\n{in_the_reader}"));
}

#[test]
fn status_bar_shows_the_last_error() {
    let mut app = sample_app();
    app.show_error("Graph returned 503 Service Unavailable".to_owned());

    insta::assert_snapshot!(render(&app));
}

/// Inbox > Receipts > 2026, then Projects.
fn with_subfolders() -> AppState {
    let mut receipts = folder("receipts", "Receipts", None, 1);
    receipts.parent_id = Some(FolderId("inbox".to_owned()));
    let mut year = folder("2026", "2026", None, 0);
    year.parent_id = Some(FolderId("receipts".to_owned()));
    let mut app = sample_app();
    app.folder_pane.folders = vec![
        folder("inbox", "Inbox", Some(WellKnown::Inbox), 2),
        receipts,
        year,
        folder("proj", "Projects", None, 0),
    ];
    app
}

#[test]
fn subfolders_are_indented_under_their_parent() {
    let mut app = with_subfolders();
    app.update(tuilook::model::Action::Expand);
    app.update(tuilook::model::Action::Expand);
    app.update(tuilook::model::Action::Expand);

    insta::assert_snapshot!(render(&app));
}

#[test]
fn a_collapsed_folder_counts_the_unread_mail_inside_it() {
    insta::assert_snapshot!(render(&with_subfolders()));
}

#[test]
fn a_click_finds_the_folder_drawn_under_it_past_collapsed_ones() {
    let mut app = with_subfolders();
    let area = ratatui::layout::Rect::new(0, 0, 90, 12);

    // The empty favorites and unread section take the first six rows.
    let hit = ui::hit(area, &app, 4, 8).unwrap();
    assert_eq!(hit.item, Some(3), "Projects, below the collapsed Inbox");

    app.update(tuilook::model::Action::Expand);
    assert_eq!(ui::hit(area, &app, 4, 8).unwrap().item, Some(1), "Receipts");
}

#[test]
fn a_scrolled_reading_pane_starts_further_down() {
    let mut app = sample_app();
    let body: Vec<String> = (1..=20).map(|i| format!("Line {i}")).collect();
    app.body_loaded(MessageId("m1".to_owned()), body.join("\n"), vec![]);
    app.reader.scroll = 5;

    insta::assert_snapshot!(render(&app));
}

/// Whether a scrollbar's thumb is drawn in `column` of the rendered screen.
/// Each line is quoted, so the column is one further in.
fn shows_thumb(screen: &str, column: usize) -> bool {
    screen
        .lines()
        .any(|line| line.chars().nth(column + 1) == Some('▐'))
}

#[test]
fn more_folders_than_fit_show_a_scrollbar_on_the_folder_border() {
    let mut app = sample_app();
    app.folder_pane.folders = (0..40)
        .map(|i| folder(&format!("f{i}"), &format!("Folder {i}"), None, 0))
        .collect();

    let screen = render(&app);

    assert!(shows_thumb(&screen, 17), "{screen}");
}

#[test]
fn folders_that_fit_show_no_scrollbar() {
    let screen = render(&sample_app());

    assert!(!shows_thumb(&screen, 17), "{screen}");
}

#[test]
fn more_messages_than_fit_show_a_scrollbar_on_the_message_border() {
    let mut app = sample_app();
    let messages = (0..40)
        .map(|i| message(&format!("m{i}"), "Ada", "Subject", ""))
        .collect();
    app.set_messages(messages);

    let screen = render(&app);

    assert!(shows_thumb(&screen, 53), "{screen}");
}

#[test]
fn messages_that_fit_show_no_scrollbar() {
    let screen = render(&sample_app());

    assert!(!shows_thumb(&screen, 53), "{screen}");
}

#[test]
fn a_long_body_shows_a_scrollbar_on_the_reading_border() {
    let mut app = sample_app();
    let body: Vec<String> = (1..=40).map(|i| format!("Line {i}")).collect();
    app.body_loaded(MessageId("m1".to_owned()), body.join("\n"), vec![]);

    let screen = render(&app);

    assert!(shows_thumb(&screen, 89), "{screen}");
}

#[test]
fn a_body_that_fits_shows_no_scrollbar() {
    let screen = render(&sample_app());

    assert!(!shows_thumb(&screen, 89), "{screen}");
}

#[test]
fn viewport_measures_what_each_pane_can_show() {
    let mut app = sample_app();
    let long_line = "word ".repeat(20); // 100 columns: four rows at 30 wide
    app.body_loaded(
        MessageId("m1".to_owned()),
        format!("Hi\n{long_line}"),
        vec![],
    );

    let viewport = ui::viewport(ratatui::layout::Rect::new(0, 0, 90, 12), &app);

    assert_eq!(
        viewport,
        tuilook::tui::app::Viewport {
            folders: 3,
            messages: 4,
            reader: 9,
            // From, Subject, Date, blank, "Hi", then the long line wrapped in four
            reader_lines: 9,
            // The line numbers take four of the 34 columns inside the border
            reader_width: 30,
            compose: 0,
            compose_width: 0,
            original_width: 0,
            original_rows: 0,
        }
    );
}

#[test]
fn a_zoomed_pane_fills_the_screen() {
    let mut app = sample_app();
    app.focus = Pane::Reader;
    app.zoomed = true;

    insta::assert_snapshot!(render(&app));
}

#[test]
fn hidden_folders_leave_the_messages_and_reading_pane() {
    let mut app = sample_app();
    app.folders_hidden = true;
    app.focus = Pane::Messages;

    insta::assert_snapshot!(render(&app));
}

#[test]
fn paging_a_zoomed_pane_moves_by_the_whole_screen() {
    let mut app = sample_app();
    app.focus = Pane::Messages;
    app.zoomed = true;

    let viewport = ui::viewport(ratatui::layout::Rect::new(0, 0, 90, 12), &app);

    assert_eq!(viewport.messages, 4);
    assert_eq!(viewport.folders, 0);
    assert_eq!(viewport.reader, 0);
}

#[test]
fn marked_messages_show_a_dot_and_a_count() {
    let mut app = sample_app();
    app.focus = Pane::Messages;
    app.update(tuilook::model::Action::ToggleMark);

    insta::assert_snapshot!(render(&app));
}

#[test]
fn deleting_asks_first() {
    let mut app = sample_app();
    app.focus = Pane::Messages;
    app.update(tuilook::model::Action::Delete);

    insta::assert_snapshot!(render(&app));
}

#[test]
fn deleting_for_good_warns_it_cannot_be_undone() {
    let mut app = sample_app();
    app.focus = Pane::Messages;
    app.update(tuilook::model::Action::MarkAll);
    app.update(tuilook::model::Action::DeletePermanently);

    insta::assert_snapshot!(render(&app));
}

#[test]
fn question_mark_shows_the_keys() {
    let mut app = sample_app();
    app.update(tuilook::model::Action::Help);
    let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();

    insta::assert_snapshot!(terminal.backend().to_string());
}

#[test]
fn the_help_is_wide_enough_for_its_longest_line() {
    let inside = usize::from(ui::HELP_WIDTH) - 2;

    assert!(ui::help_line_width(&help::HELP) <= inside);
}

fn press(app: &mut AppState, keys: &str) {
    let mut keymap = tuilook::tui::keymap::Keymap::default();
    for c in keys.chars() {
        let code = match c {
            '⎋' => KeyCode::Esc,
            '⇥' => KeyCode::Tab,
            '⇤' => KeyCode::BackTab,
            '⏎' => KeyCode::Enter,
            c => KeyCode::Char(c),
        };
        // As the event loop does, measure the screen before each key.
        app.viewport = ui::viewport(ratatui::layout::Rect::new(0, 0, 90, 16), app);
        app.on_key(KeyEvent::from(code), &mut keymap);
    }
}

fn render_tall(app: &AppState) -> String {
    let mut terminal = Terminal::new(TestBackend::new(90, 16)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();
    terminal.backend().to_string()
}

#[test]
fn the_message_being_written_numbers_its_lines_from_the_cursor() {
    let mut app = sample_app();
    press(&mut app, "c⇥⇥⇥iFirst⏎Second⏎Third");

    let screen = render_tall(&app);
    assert!(screen.contains("  2 First"), "{screen}");
    assert!(screen.contains("  1 Second"), "{screen}");
    assert!(screen.contains("3   Third"), "{screen}");
}

#[test]
fn a_new_message_takes_over_the_screen() {
    let mut app = sample_app();
    press(&mut app, "cada@example.com⇥⇥Lunch⇥iShall we?⏎Friday works");

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn attached_files_show_under_the_subject() {
    let mut app = sample_app();
    press(&mut app, "cada@example.com⇥⇥Lunch⇥");
    let compose = app.screen.compose_mut().unwrap();
    compose.attach(std::path::PathBuf::from("menu.pdf"));
    compose.attach(std::path::PathBuf::from("map.png"));

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn ctrl_a_picks_a_file_to_attach() {
    let mut app = sample_app();
    press(&mut app, "c");
    let entry = |name: &str, folder, size| Entry {
        name: name.to_owned(),
        folder,
        size,
    };
    app.dialog = Some(Dialog::Files(FilePicker {
        dir: std::path::PathBuf::from("/home/ada/Documents"),
        entries: vec![
            entry("..", true, 0),
            entry("reports", true, 0),
            entry("menu.pdf", false, 1_258_291),
            entry("notes.txt", false, 2_048),
        ],
        list: FilterList {
            selected: 2,
            ..Default::default()
        },
        error: None,
    }));

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn a_reply_shows_the_original_and_the_vim_mode() {
    let mut app = sample_app();
    press(&mut app, "rAgreed⎋");

    insta::assert_snapshot!(render_tall(&app));
}

/// A screen 140 columns wide and 20 tall, wide enough for the reply and the
/// original side by side.
fn render_wide(app: &AppState) -> String {
    let mut terminal = Terminal::new(TestBackend::new(140, 20)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();
    terminal.backend().to_string()
}

/// A reply to `m1`, whose body is loaded, ready to send.
fn replying() -> AppState {
    let mut app = sample_app();
    app.body_loaded(
        MessageId("m1".to_owned()),
        "Dear Charles,\n\nThe engine weaves algebraic patterns.".to_owned(),
        vec![],
    );
    press(&mut app, "rAgreed⎋");
    app
}

#[test]
fn a_reply_shows_the_message_it_answers() {
    let screen = render_wide(&replying());

    assert!(screen.contains("Replying to"), "{screen}");
    assert!(screen.contains("Ada"), "who sent it");
    assert!(screen.contains("The engine weaves"), "and what it said");
    assert!(screen.contains("Agreed"), "beside what is being written");
}

#[test]
fn a_reply_names_forwarding_and_replying_to_all_differently() {
    for (keys, said) in [("f", "Forwarding"), ("R", "Replying to all")] {
        let mut app = sample_app();
        app.body_loaded(MessageId("m1".to_owned()), "Dear".to_owned(), vec![]);
        press(&mut app, keys);

        let screen = render_wide(&app);

        assert!(screen.contains(said), "{keys}: {screen}");
    }
}

#[test]
fn a_new_message_shows_no_original() {
    let mut app = sample_app();
    press(&mut app, "cada@example.com⇥⇥Lunch⇥iShall we?");

    let screen = render_wide(&app);

    assert!(!screen.contains("Replying to"), "{screen}");
    assert!(!screen.contains("Original"), "{screen}");
}

#[test]
fn the_original_can_be_hidden_and_shown_again() {
    let mut app = replying();
    assert!(render_wide(&app).contains("The engine weaves"));

    app.screen.compose_mut().unwrap().original_pane.toggle();

    let screen = render_wide(&app);
    assert!(!screen.contains("The engine weaves"), "hidden: {screen}");
    assert!(screen.contains("Agreed"), "the reply stays");
}

#[test]
fn the_original_shows_the_preview_until_its_body_arrives() {
    let mut app = sample_app();
    // Replying before the body has loaded.
    press(&mut app, "rAgreed⎋");

    let preview = render_wide(&app);
    assert!(preview.contains("Notes on the engine"), "{preview}");

    app.body_loaded(
        MessageId("m1".to_owned()),
        "The engine weaves algebraic patterns.".to_owned(),
        vec![],
    );

    let loaded = render_wide(&app);
    assert!(loaded.contains("The engine weaves"), "{loaded}");
    assert!(!loaded.contains("Notes on the engine"), "the preview went");
}

#[test]
fn the_original_scrolls_as_its_cursor_moves() {
    let mut app = sample_app();
    let body: Vec<String> = (1..=40)
        .map(|i| format!("Line {i} of the original"))
        .collect();
    app.body_loaded(MessageId("m1".to_owned()), body.join("\n"), vec![]);
    press(&mut app, "rAgreed⎋");
    // Tab from the body to the original.
    press(&mut app, "⇥");
    let top = render_wide(&app);
    assert!(top.contains("From: Ada"), "starts at the headers");

    let mut keymap = tuilook::tui::keymap::Keymap::default();
    for _ in 0..2 {
        app.viewport = ui::viewport(ratatui::layout::Rect::new(0, 0, 140, 20), &app);
        app.on_key(KeyEvent::from(KeyCode::PageDown), &mut keymap);
    }

    let scrolled = render_wide(&app);
    assert_ne!(scrolled, top, "the original scrolled");
    assert!(!scrolled.contains("From: Ada"), "past the headers");
    assert!(scrolled.contains("of the original"), "{scrolled}");
}

#[test]
fn a_long_line_in_the_original_wraps_instead_of_repeating() {
    let mut app = sample_app();
    app.body_loaded(
        MessageId("m1".to_owned()),
        "alpha bravo charlie delta echo foxtrot golf hotel india juliett kilo lima mike november oscar papa quebec romeo sierra tango uniform victor whiskey xray yankee zulu".to_owned(),
        vec![],
    );
    press(&mut app, "rAgreed⎋");
    let screen = render_wide(&app);

    assert!(screen.contains("zulu"), "{screen}");
    assert_eq!(screen.matches("alpha").count(), 1, "{screen}");
}

#[test]
fn a_narrow_screen_puts_the_original_under_the_reply() {
    let mut terminal = Terminal::new(TestBackend::new(90, 30)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &replying())).unwrap();
    let screen = terminal.backend().to_string();

    let body = screen.lines().position(|l| l.contains("Agreed")).unwrap();
    let original = screen
        .lines()
        .position(|l| l.contains("The engine weaves"))
        .unwrap();
    assert!(
        body < original,
        "the reply is above the original:\n{screen}"
    );
    assert!(screen.contains("Replying to"), "{screen}");
}

#[test]
fn closing_a_written_message_asks_first() {
    let mut app = sample_app();
    press(&mut app, "rAgreed⎋⎋");

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn question_mark_while_writing_shows_the_writing_keys() {
    let mut app = sample_app();
    press(&mut app, "r⎋?");

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn ctrl_backspace_deletes_a_word_in_the_body() {
    use ratatui::crossterm::event::KeyModifiers;

    let mut app = sample_app();
    press(&mut app, "cada@example.com⇥⇥Lunch⇥iHi there!");
    let mut keymap = tuilook::tui::keymap::Keymap::default();
    let ctrl = |code| KeyEvent::new(code, KeyModifiers::CONTROL);

    app.viewport = ui::viewport(ratatui::layout::Rect::new(0, 0, 90, 16), &app);
    app.on_key(ctrl(KeyCode::Backspace), &mut keymap);

    let compose = app.screen.compose().unwrap();
    assert_eq!(compose.body.text(), "Hi there");

    app.on_key(ctrl(KeyCode::Left), &mut keymap);
    assert_eq!(app.screen.compose().unwrap().body.cursor(), (0, 3));
}

#[test]
fn ctrl_backspace_deletes_a_word_in_the_to_field() {
    use ratatui::crossterm::event::KeyModifiers;

    let mut app = sample_app();
    press(&mut app, "cada@example.com grace@example.com");
    let mut keymap = tuilook::tui::keymap::Keymap::default();

    app.viewport = ui::viewport(ratatui::layout::Rect::new(0, 0, 90, 16), &app);
    app.on_key(
        KeyEvent::new(KeyCode::Backspace, KeyModifiers::CONTROL),
        &mut keymap,
    );

    let to = &app.screen.compose().unwrap().to;
    assert_eq!(to.text(), "ada@example.com grace@example.", "`.com` went");
}

#[test]
fn the_writing_help_names_the_word_keys() {
    for table in [
        &help::COMPOSE_HELP[..],
        &help::SIGNATURE_HELP[..],
        &help::APPOINTMENT_HELP[..],
    ] {
        let names_a_word_key = table
            .iter()
            .any(|(keys, _)| keys.contains("Ctrl-←") && keys.contains("Ctrl-Backspace"));

        assert!(names_a_word_key, "one row names both word keys: {table:?}");
    }
}

#[test]
fn the_writing_help_fits_too() {
    let inside = usize::from(ui::HELP_WIDTH) - 2;

    assert!(ui::help_line_width(&help::COMPOSE_HELP) <= inside);
    assert!(ui::help_line_width(&help::SIGNATURE_HELP) <= inside);
}

#[test]
fn the_calendar_help_fits_too() {
    let inside = usize::from(ui::HELP_WIDTH) - 2;

    assert!(ui::help_line_width(&help::AGENDA_HELP) <= inside);
    assert!(ui::help_line_width(&help::APPOINTMENT_HELP) <= inside);
}

#[test]
fn a_click_finds_the_message_drawn_under_it_in_a_scrolled_list() {
    let mut app = sample_app();
    let names: Vec<String> = (0..10).map(|i| format!("Sender{i}")).collect();
    app.set_messages(
        names
            .iter()
            .enumerate()
            .map(|(i, name)| message(&format!("m{i}"), name, "Subject", ""))
            .collect(),
    );
    app.focus = Pane::Messages;
    for _ in 0..7 {
        app.update(tuilook::model::Action::SelectNext);
    }
    let area = ratatui::layout::Rect::new(0, 0, 90, 12);
    let screen = render(&app);
    // The message pane starts at column 17; its first message row is screen row 1.
    let first_row = screen.lines().nth(1).unwrap();

    let hit = ui::hit(area, &app, 30, 1).unwrap();

    assert_eq!(hit.pane, Pane::Messages);
    // The hit is a row of the list, which starts with the date header.
    let item = hit.item.unwrap();
    let MessageRow::Message(index) = app.message_rows()[item] else {
        panic!("row {item} is a message");
    };
    assert!(
        first_row.contains(&names[index]),
        "{first_row} shows Sender{index}"
    );
    assert_eq!(
        ui::hit(area, &app, 30, 2).unwrap().item,
        Some(item),
        "its subject line"
    );
    assert_eq!(ui::hit(area, &app, 30, 3).unwrap().item, Some(item + 1));
}

#[test]
fn a_click_on_a_border_or_past_the_last_row_hits_no_row() {
    let app = sample_app();
    let area = ratatui::layout::Rect::new(0, 0, 90, 12);

    assert_eq!(ui::hit(area, &app, 30, 0).unwrap().item, None, "the border");
    assert_eq!(
        ui::hit(area, &app, 30, 8).unwrap().item,
        None,
        "no message there"
    );
    assert_eq!(
        ui::hit(area, &app, 2, 8).unwrap().item,
        Some(1),
        "Sent Items"
    );
    assert_eq!(
        ui::hit(area, &app, 2, 1).unwrap().item,
        None,
        "the hint in the empty favorites"
    );
    assert_eq!(ui::hit(area, &app, 60, 3).unwrap().pane, Pane::Reader);
    assert_eq!(ui::hit(area, &app, 30, 11), None, "the status bar");
}

#[test]
fn a_zoomed_pane_takes_every_click() {
    let mut app = sample_app();
    app.focus = Pane::Reader;
    app.zoomed = true;
    let area = ratatui::layout::Rect::new(0, 0, 90, 12);

    assert_eq!(ui::hit(area, &app, 2, 2).unwrap().pane, Pane::Reader);
}

#[test]
fn a_blocked_send_says_what_to_do() {
    let mut app = sample_app();
    press(&mut app, "rThanks");
    app.send_blocked("ErrorMessageSubmissionBlocked: Message submission blocked".to_owned());

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn a_burst_of_sends_asks_before_the_next() {
    let mut app = sample_app();
    for _ in 0..tuilook::tui::app::PACE_LIMIT {
        app.mail_sent(std::time::Instant::now());
    }
    press(&mut app, "rThanks");
    let ctrl_s = KeyEvent::new(
        KeyCode::Char('s'),
        ratatui::crossterm::event::KeyModifiers::CONTROL,
    );
    app.on_key(ctrl_s, &mut tuilook::tui::keymap::Keymap::default());

    insta::assert_snapshot!(render_tall(&app));
}

fn two_accounts() -> AppState {
    let mut app = AppState {
        accounts: vec!["me@outlook.com".to_owned(), "me@work.example".to_owned()],
        clock: Some("2026-11-03T09:00:00+00:00[UTC]".parse().unwrap()),
        ..Default::default()
    };
    app.set_account_folders(
        0,
        vec![
            folder("inbox", "Inbox", Some(WellKnown::Inbox), 2),
            folder("sent", "Sent Items", Some(WellKnown::SentItems), 0),
        ],
    );
    app.set_account_folders(1, vec![folder("work", "Inbox", Some(WellKnown::Inbox), 5)]);
    app.set_messages(vec![message("m1", "Ada", "Analytical engine", "Notes")]);
    app
}

#[test]
fn each_account_heads_its_own_folders() {
    insta::assert_snapshot!(render(&two_accounts()));
}

#[test]
fn a_message_says_which_account_it_is_sent_from() {
    let mut app = two_accounts();
    app.folder_pane.selected = app
        .folder_pane
        .folders
        .iter()
        .position(|f| f.id.0 == "work")
        .unwrap();
    press(&mut app, "c");

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn the_sender_is_picked_in_from() {
    let mut app = two_accounts();
    press(&mut app, "c⇤");

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn shift_s_writes_the_accounts_signature() {
    let mut app = two_accounts();
    app.folder_pane.selected = app
        .folder_pane
        .folders
        .iter()
        .position(|f| f.id.0 == "work")
        .unwrap();
    press(&mut app, "SAda Lovelace⏎Analytical Engines");

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn a_new_message_starts_with_the_signature() {
    let mut app = two_accounts();
    app.signatures = vec![
        String::new(),
        "Ada Lovelace
Analytical Engines"
            .to_owned(),
    ];
    app.folder_pane.selected = app
        .folder_pane
        .folders
        .iter()
        .position(|f| f.id.0 == "work")
        .unwrap();
    press(&mut app, "c");

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn the_demo_has_several_accounts_with_nested_folders() {
    let mut app = AppState {
        accounts: demo::accounts().into_iter().map(|(a, _)| a).collect(),
        ..Default::default()
    };
    for (account, (_, backend)) in demo::accounts().into_iter().enumerate() {
        let mut folders = backend.folders;
        sort_folders(&mut folders);
        app.set_account_folders(account, folders);
    }
    let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();

    insta::assert_snapshot!(terminal.backend().to_string());
}

/// Both inboxes and Sent Items in the favorites, with the work inbox selected.
fn with_favorites() -> AppState {
    let mut app = two_accounts();
    app.focus = Pane::Folders;
    for id in ["inbox", "work", "sent"] {
        app.folder_pane.selected = app
            .folder_pane
            .folders
            .iter()
            .position(|f| f.id.0 == id)
            .unwrap();
        app.update(tuilook::model::Action::ToggleFavorite);
    }
    app.folder_pane.selected = 1;
    app.status = None;
    app
}

#[test]
fn favorites_name_the_account_when_names_clash() {
    let mut terminal = Terminal::new(TestBackend::new(90, 16)).unwrap();
    terminal
        .draw(|frame| ui::draw(frame, &with_favorites()))
        .unwrap();

    insta::assert_snapshot!(terminal.backend().to_string());
}

#[test]
fn a_click_in_the_favorites_selects_the_favorite() {
    let mut app = with_favorites();
    let area = ratatui::layout::Rect::new(0, 0, 90, 16);

    let hit = ui::hit(area, &app, 4, 1).unwrap();
    assert_eq!(hit.item, Some(0));
    app.on_mouse(tuilook::tui::app::Mouse::Click, Some(hit));

    assert_eq!(app.shown_folder(), Some(FolderId("inbox".to_owned())));
    let first_account = app
        .folder_pane
        .folders
        .iter()
        .position(|f| f.id.0 == "account:me@outlook.com");
    assert_eq!(
        ui::hit(area, &app, 4, 11).unwrap().item,
        first_account,
        "the first account, below the favorites and the unread section"
    );
}

#[test]
fn mail_text_draws_nothing_a_terminal_could_count_differently() {
    let mut app = sample_app();
    let padding = "\u{034F}\u{00AD}\u{200C}\u{FEFF}".repeat(50);
    app.set_messages(vec![message(
        "m1",
        "Ada\u{200B}",
        "⚠\u{FE0F} Engine\r\nnotes",
        &format!("Notes{padding}\tend"),
    )]);
    let mut terminal = Terminal::new(TestBackend::new(90, 12)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    let cells = terminal.backend().buffer().content();

    assert!(
        cells
            .iter()
            .all(|cell| cell.symbol() == ui::shown(cell.symbol()))
    );
    assert!(terminal.backend().to_string().contains("Notes    end"));
}

#[test]
fn typing_a_search_shows_the_query() {
    let mut app = sample_app();

    press(&mut app, "/eng");

    insta::assert_snapshot!(render(&app));
}

#[test]
fn search_results_say_where_each_message_is() {
    let mut app = two_accounts();
    press(&mut app, "/ada⏎");
    let mut sent = message("m2", "Ada", "Re: Analytical engine", "Thanks");
    sent.folder_id = FolderId("sent".to_owned());
    let mut work = message("m3", "Ada", "Engine budget", "Numbers");
    work.folder_id = FolderId("work".to_owned());
    app.search_results(vec![
        (0, message("m1", "Ada", "Analytical engine", "Notes")),
        (0, sent),
        (1, work),
    ]);
    app.focus = Pane::Messages;

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn a_search_that_finds_nothing_says_so() {
    let mut app = sample_app();
    press(&mut app, "/zzz");
    app.search_results(vec![]);

    insta::assert_snapshot!(render(&app));
}

/// The leftmost place `text` is drawn, which is in the message list when the
/// reading pane shows it too.
fn leftmost(terminal: &Terminal<TestBackend>, text: &str) -> ratatui::style::Style {
    let buffer = terminal.backend().buffer();
    let width = buffer.area.width as usize;
    let rows: Vec<String> = buffer
        .content()
        .chunks(width)
        .map(|row| row.iter().map(|cell| cell.symbol()).collect())
        .collect();
    let (x, y) = rows
        .iter()
        .enumerate()
        .filter_map(|(y, row)| row.find(text).map(|x| (row[..x].chars().count(), y)))
        .min()
        .unwrap_or_else(|| panic!("{text} is not drawn"));
    buffer.content()[y * width + x].style()
}

#[test]
fn read_mail_is_dimmed_and_unread_mail_is_bold() {
    use ratatui::style::{Color, Modifier};
    let mut app = sample_app();
    let mut read = message("m2", "Grace", "Compiler draft", "First pass attached");
    read.is_read = true;
    app.set_messages(vec![
        message("m1", "Ada", "Analytical engine", "Notes on the engine"),
        read,
    ]);
    let mut terminal = Terminal::new(TestBackend::new(90, 12)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();

    for unread in ["Ada", "Analytical engine"] {
        let style = leftmost(&terminal, unread);
        assert!(style.add_modifier.contains(Modifier::BOLD), "{unread}");
    }
    for read in ["Grace", "Compiler draft"] {
        let style = leftmost(&terminal, read);
        assert_eq!(style.fg, Some(Color::DarkGray), "{read}");
        assert!(!style.add_modifier.contains(Modifier::BOLD), "{read}");
    }
}

#[test]
fn the_unread_section_lists_folders_with_unread_mail() {
    let mut app = two_accounts();
    app.focus = Pane::Folders;
    app.folder_pane.selected = app
        .folder_pane
        .folders
        .iter()
        .position(|f| f.id.0 == "unread:work")
        .unwrap();
    let mut terminal = Terminal::new(TestBackend::new(90, 16)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();

    insta::assert_snapshot!(terminal.backend().to_string());
}

#[test]
fn picked_text_in_the_reader_is_highlighted() {
    use ratatui::style::Modifier;
    let mut app = sample_app();
    app.body_loaded(
        MessageId("m1".to_owned()),
        "Dear Charles,".to_owned(),
        vec![],
    );
    app.focus = Pane::Reader;
    press(&mut app, "vj");
    let mut terminal = Terminal::new(TestBackend::new(90, 12)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();

    let reversed = |text| {
        leftmost(&terminal, text)
            .add_modifier
            .contains(Modifier::REVERSED)
    };
    assert!(reversed("From: Ada"), "the first line is picked");
    assert!(reversed("Subject:"), "up to the cursor");
    assert!(!reversed("ubject:"), "but not past it");
    assert!(!reversed("Dear"));
}

#[test]
fn picking_in_the_reader_shows_the_mode_and_how_to_copy() {
    let mut app = sample_app();
    app.focus = Pane::Reader;
    press(&mut app, "V");

    insta::assert_snapshot!(render(&app));
}

#[test]
fn the_focused_reader_shows_its_cursor() {
    use ratatui::style::Modifier;
    let mut app = sample_app();
    let mut terminal = Terminal::new(TestBackend::new(90, 12)).unwrap();
    let reversed = |terminal: &Terminal<TestBackend>, text| {
        leftmost(terminal, text)
            .add_modifier
            .contains(Modifier::REVERSED)
    };

    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    assert!(!reversed(&terminal, "From: Ada"), "only while focused");

    app.focus = Pane::Reader;
    press(&mut app, "jjj");
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    let cursor = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .filter(|c| c.style().add_modifier.contains(Modifier::REVERSED));
    assert_eq!(
        cursor.count(),
        1,
        "the cursor is one cell, on the empty line"
    );
    assert!(!reversed(&terminal, "From: Ada"));

    press(&mut app, "kk");
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    assert!(reversed(&terminal, "Subject:"));
    assert!(!reversed(&terminal, "ubject:"));
}

#[test]
fn the_reader_numbers_its_lines_from_the_cursor() {
    let mut app = sample_app();
    app.focus = Pane::Reader;
    press(&mut app, "jjj");

    let screen = render(&app);
    assert!(screen.contains("  3 From: Ada"), "{screen}");
    assert!(screen.contains("  2 Subject:"), "{screen}");
    assert!(screen.contains("  1 Date:"), "{screen}");
    assert!(screen.contains("  1 Notes on the engine"), "{screen}");
}

#[test]
fn a_wrapped_line_in_the_reader_is_numbered_once() {
    let mut app = sample_app();
    let long = "The engine weaves algebraic patterns as the loom weaves flowers and leaves";
    app.body_loaded(
        MessageId("m1".to_owned()),
        format!(
            "{long}
Yours, Ada"
        ),
        vec![],
    );
    app.focus = Pane::Reader;
    press(&mut app, "G");

    insta::assert_snapshot!(render(&app));
}

#[test]
fn the_focused_reader_shows_normal_mode() {
    let mut app = sample_app();
    app.focus = Pane::Reader;

    insta::assert_snapshot!(render(&app));
}

#[test]
fn a_new_folder_asks_its_name() {
    let mut app = sample_app();
    app.folder_pane.selected = 2;
    app.update(tuilook::model::Action::AddFolder);
    let mut keymap = tuilook::tui::keymap::Keymap::default();
    for c in "2026".chars() {
        let key =
            ratatui::crossterm::event::KeyEvent::from(ratatui::crossterm::event::KeyCode::Char(c));
        app.on_key(key, &mut keymap);
    }

    insta::assert_snapshot!(render(&app));
}

#[test]
fn moving_mail_picks_a_folder() {
    let mut app = sample_app();
    let folders = app.folder_pane.folders.clone();
    app.set_account_folders(0, folders);
    app.focus = Pane::Messages;
    app.update(tuilook::model::Action::Move);

    insta::assert_snapshot!(render(&app));
}

#[test]
fn saving_several_attachments_picks_which() {
    let mut app = sample_app();
    app.body_loaded(
        MessageId("m1".to_owned()),
        "Dear Charles,".to_owned(),
        vec![
            attachment("a1", "report.pdf", 1_258_291),
            attachment("a2", "notes.txt", 2_048),
        ],
    );
    app.update(Action::SaveAttachments);

    insta::assert_snapshot!(render(&app));
}

fn appointment(id: &str, subject: &str, start: &str, minutes: i64) -> Appointment {
    let start: jiff::Timestamp = start.parse().unwrap();
    Appointment {
        id: AppointmentId(id.to_owned()),
        subject: subject.to_owned(),
        start,
        end: start + jiff::SignedDuration::from_mins(minutes),
        all_day: false,
        location: String::new(),
        organizer: "Ada Lovelace".to_owned(),
        attendees: vec![],
        preview: String::new(),
        is_organizer: false,
    }
}

/// The agenda open on Monday 2 November 2026 in UTC.
fn in_agenda(appointments: Vec<Appointment>) -> AppState {
    let mut app = AppState {
        accounts: vec!["me@outlook.com".to_owned()],
        clock: Some(
            "2026-11-02T08:00:00Z"
                .parse::<jiff::Timestamp>()
                .unwrap()
                .to_zoned(jiff::tz::TimeZone::UTC),
        ),
        ..Default::default()
    };
    app.update(Action::Calendar);
    app.appointments_loaded(0, appointments);
    app
}

fn week() -> Vec<Appointment> {
    let mut holiday = appointment("a1", "Holiday", "2026-11-02T00:00:00Z", 24 * 60);
    holiday.all_day = true;
    let mut standup = appointment("a2", "Standup", "2026-11-02T09:00:00Z", 15);
    standup.location = "Room 4".to_owned();
    let mut review = appointment("a3", "Design review", "2026-11-03T14:00:00Z", 90);
    review.attendees = vec![
        "grace@example.com".to_owned(),
        "alan@example.com".to_owned(),
    ];
    review.location = "Teams".to_owned();
    review.preview = "Bring the numbers for the engine".to_owned();
    vec![holiday, standup, review]
}

#[test]
fn the_agenda_lists_appointments_under_their_days() {
    let app = in_agenda(week());

    insta::assert_snapshot!(render(&app));
}

#[test]
fn an_empty_agenda_says_how_to_write_an_appointment() {
    let app = in_agenda(vec![]);

    insta::assert_snapshot!(render(&app));
}

#[test]
fn enter_shows_the_appointment_in_full_beside_the_agenda() {
    let mut app = in_agenda(week());
    press(&mut app, "G⏎");

    insta::assert_snapshot!(render(&app));
}

#[test]
fn a_new_appointment_takes_over_the_agenda() {
    let mut app = in_agenda(week());
    press(&mut app, "cPlanning");

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn an_all_day_appointment_has_no_times_to_fill_in() {
    let mut app = in_agenda(week());
    press(&mut app, "c⇥⇥⇥⇥ ");

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn changing_an_appointment_says_the_notes_shown_are_a_preview() {
    let mut app = in_agenda(week());
    press(&mut app, "Ge");

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn deleting_an_appointment_asks_first() {
    let mut app = in_agenda(week());
    press(&mut app, "d");

    insta::assert_snapshot!(render(&app));
}

#[test]
fn question_mark_in_the_agenda_shows_its_keys() {
    let mut app = in_agenda(week());
    press(&mut app, "?");

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn the_week_lays_out_its_days_side_by_side() {
    let mut app = in_agenda(week());
    press(&mut app, "w");

    insta::assert_snapshot!(render(&app));
    insta::assert_snapshot!("the_week_on_a_tall_screen", render_tall(&app));
}

#[test]
fn enter_shows_the_appointment_in_full_beside_the_week() {
    let mut app = in_agenda(week());
    press(&mut app, "w⏎");

    insta::assert_snapshot!(render(&app));
}

#[test]
fn the_month_lays_out_its_weeks_with_the_selected_days_appointments_beside_them() {
    let mut app = in_agenda(week());
    press(&mut app, "m");

    insta::assert_snapshot!(render(&app));
    insta::assert_snapshot!("the_month_on_a_tall_screen", render_tall(&app));
}

#[test]
fn an_empty_day_of_the_month_says_how_to_write_an_appointment() {
    let mut app = in_agenda(week());
    press(&mut app, "mG");

    insta::assert_snapshot!(render(&app));
}

#[test]
fn enter_shows_the_appointment_in_full_beside_the_month() {
    let mut app = in_agenda(week());
    press(&mut app, "m⏎");

    insta::assert_snapshot!(render(&app));
}

#[test]
fn the_calendars_views_fit_a_tiny_screen_without_breaking() {
    for keys in ["a", "w", "m", "w⏎", "m⏎"] {
        let mut app = in_agenda(week());
        press(&mut app, keys);

        for (width, height) in [(20, 5), (1, 1), (9, 3)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        }
    }
}

#[test]
fn with_several_accounts_the_agenda_says_which_and_how_to_switch() {
    let mut app = in_agenda(week());
    app.accounts.push("me@work.example".to_owned());
    app.update(Action::Calendar);
    app.appointments_loaded(0, week());

    insta::assert_snapshot!(render(&app));
}

/// The pane at a point of a screen 100 wide and 41 tall. Without the status
/// bar that leaves 40 rows: the folders take the first 20 columns, and in the
/// other 80 the messages take the top 16 rows above the reader's 24.
fn pane_at(app: &AppState, column: u16, row: u16) -> Option<Pane> {
    let area = ratatui::layout::Rect::new(0, 0, 100, 41);
    ui::hit(area, app, column, row).map(|hit| hit.pane)
}

#[test]
fn the_reader_can_sit_below_the_messages() {
    let mut app = sample_app();
    app.reader_below = true;

    assert_eq!(pane_at(&app, 50, 15), Some(Pane::Messages));
    assert_eq!(pane_at(&app, 50, 16), Some(Pane::Reader));
    assert_eq!(pane_at(&app, 5, 30), Some(Pane::Folders));
    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn with_hidden_folders_the_reader_below_takes_the_full_width() {
    let mut app = sample_app();
    app.reader_below = true;
    app.folders_hidden = true;
    app.focus = Pane::Messages;

    assert_eq!(pane_at(&app, 0, 15), Some(Pane::Messages));
    assert_eq!(pane_at(&app, 0, 16), Some(Pane::Reader));
    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn shift_l_moves_the_reader_and_back() {
    let mut app = sample_app();

    press(&mut app, "L");
    assert_eq!(pane_at(&app, 50, 20), Some(Pane::Reader));

    press(&mut app, "L");
    assert_eq!(pane_at(&app, 50, 20), Some(Pane::Messages));
    assert_eq!(pane_at(&app, 70, 5), Some(Pane::Reader));
}

#[test]
fn shift_l_works_from_the_reading_pane() {
    let mut app = sample_app();
    app.body_loaded(
        MessageId("m1".to_owned()),
        "Dear Charles".to_owned(),
        vec![],
    );
    app.focus = Pane::Reader;

    press(&mut app, "L");

    assert_eq!(pane_at(&app, 50, 20), Some(Pane::Reader));
    assert_eq!(app.focus, Pane::Reader);
}

#[test]
fn a_zoomed_pane_ignores_where_the_reader_sits() {
    let mut app = sample_app();
    app.focus = Pane::Reader;
    app.zoomed = true;
    let beside = render(&app);

    app.reader_below = true;

    assert_eq!(render(&app), beside);
}

#[test]
fn the_readers_place_is_remembered() {
    let mut app = sample_app();
    press(&mut app, "L");
    let snapshot = tuilook::tui::session::Snapshot::of(&app);

    let mut restarted = sample_app();
    restarted.restore(&snapshot);

    assert_eq!(pane_at(&restarted, 50, 20), Some(Pane::Reader));
}

fn with_two_accounts() -> AppState {
    use tuilook::tui::account_manager::Login;
    let login = |tenant: &str| Login {
        tenant: tenant.to_owned(),
        client_id: "5de297ab-80a5-4cfc-bdea-38e33b917993".to_owned(),
    };
    AppState {
        accounts: vec!["me@outlook.com".to_owned(), "me@work.example".to_owned()],
        signatures: vec![String::new(), String::new()],
        logins: vec![login("consumers"), login("organizations")],
        default_login: login("consumers"),
        ..sample_app()
    }
}

#[test]
fn the_accounts_dialog_lists_each_account_and_its_tenant() {
    let mut app = with_two_accounts();
    app.update(Action::ManageAccounts);

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn adding_an_account_asks_what_to_sign_in_with() {
    let mut app = with_two_accounts();
    app.update(Action::ManageAccounts);
    press(&mut app, "a");

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn signing_in_shows_what_microsoft_says_to_do() {
    let mut app = with_two_accounts();
    app.update(Action::ManageAccounts);
    press(&mut app, "r");
    app.sign_in_code(
        "To sign in, use a web browser to open the page https://microsoft.com/devicelogin \
         and enter the code ABCD1234 to authenticate."
            .to_owned(),
    );

    insta::assert_snapshot!(render_tall(&app));
}

#[test]
fn removing_an_account_asks_first() {
    let mut app = with_two_accounts();
    app.update(Action::ManageAccounts);
    press(&mut app, "jd");

    insta::assert_snapshot!(render_tall(&app));
}
