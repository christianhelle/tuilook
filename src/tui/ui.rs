//! Renders [`AppState`] into a frame. Pure: no IO, no state changes.

use crate::model::{Appointment, ComposeKind, Invite, Message, folder_depths};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Margin, Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{
        Block, BorderType, Clear, List, ListItem, ListState, Paragraph, Scrollbar,
        ScrollbarOrientation, ScrollbarState, Wrap,
    },
};

use crate::tui::{
    account_manager::{AccountManager, Field as LoginField, Mode as AccountsMode},
    agenda::{Agenda, CalendarView, Row as AgendaRow},
    app::{AppState, Confirm, Hit, Job, PACE_WINDOW, Pane, Status, Viewport},
    appointment_form::{AppointmentForm, Field as AppointmentField},
    attachments::{AttachmentPicker, human_size},
    calendar_grid,
    compose::{Compose, Field},
    dialog::Dialog,
    editor::{Editor, Pos},
    files::FilePicker,
    folder_edit::NamePrompt,
    groups::MessageRow,
    help,
    input::TextInput,
    mover::MovePicker,
    numbers,
    rows::Row,
    screen::Screen,
    signature::SignatureEditor,
    vim::VimMode,
    wrap::Wrapped,
};

/// Mail text made safe to draw. Mail is full of characters that take no room
/// (zero-width joiners, soft hyphens, variation selectors), often hundreds
/// of them padding a newsletter's preview. Ratatui counts them as no width,
/// but some terminals (WezTerm, for one) give them a cell, so every row they
/// are on pushes past its pane. Ratatui drops tabs, so they become spaces.
pub fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\t' => out.push_str("    "),
            '\n' => out.push(c),
            c if c.is_control() || takes_no_room(c) => {}
            c => out.push(c),
        }
    }
    out
}

/// Unicode's default-ignorable characters: drawn as nothing at all.
fn takes_no_room(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// Each message takes this many rows in the message list.
const MESSAGE_ROWS: usize = 2;

/// Where each pane goes. A pane that is not shown gets an empty area.
#[derive(Debug, Default)]
struct Panes {
    /// The favorites, above the accounts' folders.
    favorites: Rect,
    /// The folders with unread mail, between the favorites and the
    /// accounts' folders.
    unread: Rect,
    folders: Rect,
    messages: Rect,
    reader: Rect,
    /// The message or signature being written, which takes the place of
    /// the panes.
    compose: Rect,
    status: Rect,
}

/// Lays out the screen. Drawing, paging and mouse clicks all use this, so
/// they agree on where everything is.
fn panes(area: Rect, app: &AppState) -> Panes {
    let [main, status] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    let mut panes = Panes {
        status,
        ..Default::default()
    };
    if !matches!(app.screen, Screen::Panes) {
        panes.compose = main;
        return panes;
    }
    match app.zoomed_pane() {
        Some(Pane::Folders) => panes.folders = main,
        Some(Pane::Messages) => panes.messages = main,
        Some(Pane::Reader) => panes.reader = main,
        None if app.reader_below => {
            let mail = if app.folders_hidden {
                main
            } else {
                let [folders, mail] =
                    Layout::horizontal([Constraint::Percentage(20), Constraint::Percentage(80)])
                        .areas(main);
                panes.folders = folders;
                mail
            };
            [panes.messages, panes.reader] =
                Layout::vertical([Constraint::Percentage(40), Constraint::Percentage(60)])
                    .areas(mail);
        }
        None if app.folders_hidden => {
            [panes.messages, panes.reader] =
                Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                    .areas(main);
        }
        None => {
            [panes.folders, panes.messages, panes.reader] = Layout::horizontal([
                Constraint::Percentage(20),
                Constraint::Percentage(40),
                Constraint::Percentage(40),
            ])
            .areas(main);
        }
    }
    if !panes.folders.is_empty() {
        [panes.favorites, panes.unread, panes.folders] = split_folders(panes.folders, app);
    }
    panes
}

/// Splits the folder pane into the favorites and the unread section, each
/// as tall as it needs up to a third of the pane, and the accounts' folders
/// below them.
fn split_folders(area: Rect, app: &AppState) -> [Rect; 3] {
    // An empty box still has a row, for its hint.
    let height = |rows: usize| {
        let rows = u16::try_from(rows.max(1)).unwrap_or(u16::MAX);
        rows.saturating_add(2).min(area.height / 3)
    };
    Layout::vertical([
        Constraint::Length(height(app.folder_pane.favorite_count())),
        Constraint::Length(height(app.folder_pane.unread_rows_shown())),
        Constraint::Fill(1),
    ])
    .areas(area)
}

pub fn draw(frame: &mut Frame, app: &AppState) {
    let Panes {
        favorites,
        unread,
        folders,
        messages,
        reader,
        compose,
        status,
    } = panes(frame.area(), app);

    if !folders.is_empty() {
        draw_folders(frame, app, [favorites, unread, folders]);
    }
    if !messages.is_empty() {
        draw_messages(frame, app, messages);
    }
    if !reader.is_empty() {
        draw_reader(frame, app, reader);
    }
    match &app.screen {
        Screen::Panes => {}
        Screen::Compose(message) => draw_compose(frame, app, message, compose),
        Screen::Signature(editor) => draw_signature(frame, app, editor, compose),
        Screen::Agenda {
            form: Some(form), ..
        } => draw_appointment(frame, form, compose),
        Screen::Agenda { agenda, form: None } => {
            draw_agenda(frame, agenda, app.accounts.len(), compose);
        }
    }
    let (line, cursor) = status_line(app, status.width);
    frame.render_widget(line, status);
    if let Some(column) = cursor {
        let x = status.x.saturating_add(column);
        frame.set_cursor_position((x.min(status.right().saturating_sub(1)), status.y));
    }

    match &app.dialog {
        Some(Dialog::Help) => {
            draw_help(frame, help::table(&app.screen));
        }
        Some(Dialog::Blocked(said)) => draw_blocked(frame, said),
        Some(Dialog::Confirm(confirm)) => draw_confirm(frame, confirm),
        Some(Dialog::Name(prompt)) => draw_name_prompt(frame, prompt),
        Some(Dialog::Move(mover)) => draw_move_picker(frame, mover),
        Some(Dialog::Attachments(picker)) => draw_attachment_picker(frame, picker),
        Some(Dialog::Files(picker)) => draw_file_picker(frame, picker),
        Some(Dialog::Accounts(manager)) => draw_accounts(frame, manager),
        Some(Dialog::Invite {
            subject, invite, ..
        }) => draw_invite_prompt(frame, subject, invite),
        None => {}
    }
}

fn draw_confirm(frame: &mut Frame, confirm: &Confirm) {
    match confirm {
        Confirm::Delete { ids, permanent } => {
            let messages = match ids.len() {
                1 => "1 message".to_owned(),
                n => format!("{n} messages"),
            };
            draw_confirm_delete(frame, &messages, *permanent);
        }
        Confirm::DeleteFolder {
            name, permanent, ..
        } => {
            let folder = format!("{} and everything in it", shown(name));
            draw_confirm_delete(frame, &folder, *permanent);
        }
        Confirm::Discard => draw_confirm_discard(
            frame,
            "Discard message",
            "Close the message and lose what you wrote?",
        ),
        Confirm::DiscardSignature => draw_confirm_discard(
            frame,
            "Discard signature",
            "Close the signature and lose your changes?",
        ),
        Confirm::SendAnyway { sent_lately, .. } => draw_confirm_burst(frame, *sent_lately),
        Confirm::DeleteAppointment { subject, .. } => {
            draw_confirm_delete(frame, &shown(subject), false);
        }
        Confirm::DiscardAppointment => draw_confirm_discard(
            frame,
            "Discard appointment",
            "Close the appointment and lose your changes?",
        ),
        Confirm::Update { version } => draw_confirm_update(frame, version.as_ref()),
        Confirm::RemoveAccount { address } => draw_confirm_remove_account(frame, address),
    }
}

/// Asks whether to sign out of `address` and delete its cached mail.
fn draw_confirm_remove_account(frame: &mut Frame, address: &str) {
    let lines = vec![
        Line::raw(format!("Sign out of {}?", shown(address))),
        Line::raw("Its cached mail is deleted; the mail on the server stays."),
        Line::raw(""),
        Line::from(vec![
            Span::styled("y / Enter", Style::new().fg(Color::Red)),
            Span::raw(" remove   "),
            Span::styled("Esc", Style::new().fg(Color::Cyan)),
            Span::raw(" or any other key cancel"),
        ]),
    ];
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    let widest = lines.iter().map(Line::width).max().unwrap_or(0);
    let width = u16::try_from(widest + 4).unwrap_or(u16::MAX).max(52);
    let area = frame
        .area()
        .centered(Constraint::Length(width), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .title("Remove account")
                .border_style(Style::new().fg(Color::Red)),
        ),
        area,
    );
}

/// Width of the accounts dialog, borders included.
const ACCOUNTS_WIDTH: u16 = 64;

/// The label before each field of the sign-in form.
const LOGIN_LABELS: [&str; 2] = ["Tenant:    ", "Client ID: "];

/// The accounts, what to sign one in with, or how to sign in.
fn draw_accounts(frame: &mut Frame, manager: &AccountManager) {
    let key = |k: &'static str| Span::styled(k, Style::new().fg(Color::Yellow));
    let mut cursor = None;
    let (title, lines) = match &manager.mode {
        AccountsMode::List => {
            let mut lines = Vec::new();
            if manager.accounts.is_empty() {
                lines.push(Line::styled(
                    "No accounts; press a to add one",
                    Style::new().fg(Color::DarkGray),
                ));
            }
            // Borders and the keys take 4 lines.
            let fits = usize::from(frame.area().height).saturating_sub(4).max(1);
            let visible = manager.accounts.len().clamp(1, MOVE_ROWS).min(fits);
            let first = list_offset(manager.selected, visible);
            for (row, (address, login)) in manager
                .accounts
                .iter()
                .enumerate()
                .skip(first)
                .take(visible)
            {
                let picked = row == manager.selected;
                let text = format!(
                    "{}{}  ({})",
                    if picked { "> " } else { "  " },
                    shown(address),
                    shown(&login.tenant)
                );
                let style = if picked {
                    Style::new().add_modifier(Modifier::REVERSED)
                } else {
                    Style::new()
                };
                lines.push(Line::styled(text, style));
            }
            lines.push(Line::from(vec![
                key("a"),
                Span::raw(" add  "),
                key("e"),
                Span::raw(" change sign-in  "),
                key("r"),
                Span::raw(" sign in again  "),
                key("d"),
                Span::raw(" remove"),
            ]));
            lines.push(Line::from(vec![
                key("s"),
                Span::raw(" signature  "),
                key("J K"),
                Span::raw(" move  "),
                Span::styled("j k", Style::new().fg(Color::Cyan)),
                Span::raw(" pick  "),
                Span::styled("Esc", Style::new().fg(Color::Cyan)),
                Span::raw(" close"),
            ]));
            (" Accounts ".to_owned(), lines)
        }
        AccountsMode::Form {
            editing,
            tenant,
            client_id,
            field,
        } => {
            let room = usize::from(ACCOUNTS_WIDTH - 3).saturating_sub(LOGIN_LABELS[0].len());
            let mut lines = Vec::new();
            for (row, (label, input)) in LOGIN_LABELS.iter().zip([tenant, client_id]).enumerate() {
                let (text, column) = typed(input, room);
                let here = matches!(
                    (row, field),
                    (0, LoginField::Tenant) | (1, LoginField::ClientId)
                );
                if here {
                    cursor = Some((label.len() + usize::from(column), row));
                }
                lines.push(Line::raw(format!("{label}{text}")));
            }
            lines.push(Line::raw(""));
            lines.push(Line::from(vec![
                key("Enter"),
                Span::raw(" sign in   "),
                Span::styled("Tab", Style::new().fg(Color::Cyan)),
                Span::raw(" next field   "),
                Span::styled("Esc", Style::new().fg(Color::Cyan)),
                Span::raw(" back"),
            ]));
            let title = match editing {
                Some(address) => format!(" Sign in {} ", shown(address)),
                None => " Add account ".to_owned(),
            };
            (title, lines)
        }
        AccountsMode::Waiting(message) => {
            let lines = vec![
                Line::raw(shown(message)),
                Line::raw(""),
                Line::from(vec![
                    Span::styled("Esc", Style::new().fg(Color::Cyan)),
                    Span::raw(" cancel"),
                ]),
            ];
            (" Sign in ".to_owned(), lines)
        }
    };
    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: false });
    let rows = paragraph.line_count(ACCOUNTS_WIDTH - 2);
    let height = u16::try_from(rows).unwrap_or(u16::MAX) + 2;
    let area = frame.area().centered(
        Constraint::Length(ACCOUNTS_WIDTH),
        Constraint::Length(height),
    );
    frame.render_widget(Clear, area);
    frame.render_widget(
        paragraph.block(
            Block::bordered()
                .title(title)
                .border_style(Style::new().fg(Color::Yellow)),
        ),
        area,
    );
    if let Some((column, row)) = cursor {
        let column = u16::try_from(column).unwrap_or(u16::MAX);
        let row = u16::try_from(row).unwrap_or(u16::MAX);
        let x = area.x.saturating_add(1).saturating_add(column);
        let y = area.y.saturating_add(1).saturating_add(row);
        frame.set_cursor_position((x.min(area.right().saturating_sub(2)), y));
    }
}

/// Asks whether to replace tuilook with `version`, or with whatever GitHub
/// has when no check has found one.
fn draw_confirm_update(frame: &mut Frame, version: Option<&semver::Version>) {
    let question = match version {
        Some(version) => format!("Download tuilook {version} and install it?"),
        None => "Download tuilook's latest release and install it?".to_owned(),
    };
    let lines = vec![
        Line::raw(question),
        Line::raw("It runs from the next time you start otlk."),
        Line::raw(""),
        Line::from(vec![
            Span::styled("y / Enter", Style::new().fg(Color::Yellow)),
            Span::raw(" update   "),
            Span::styled("Esc", Style::new().fg(Color::Cyan)),
            Span::raw(" or any other key cancel"),
        ]),
    ];
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    let area = frame
        .area()
        .centered(Constraint::Length(60), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .title("Update tuilook")
                .border_style(Style::new().fg(Color::Yellow)),
        ),
        area,
    );
}

/// Folders the move dialog lists at most at once.
const MOVE_ROWS: usize = 12;

/// A dialog picking the folder to move mail to: the filter typed, then the
/// folders it leaves, in a tree.
fn draw_move_picker(frame: &mut Frame, mover: &MovePicker) {
    let choices = mover.choices();
    // Borders, the filter, the gap below it and the keys take 5 lines.
    let fits = usize::from(frame.area().height).saturating_sub(5);
    let visible = choices.len().clamp(1, MOVE_ROWS).min(fits.max(1));
    let first = list_offset(mover.list.selected, visible);
    // Room for the filter and the cursor after it, inside the borders.
    let room = usize::from(PROMPT_WIDTH - 3).saturating_sub(FILTER_LABEL.len());
    let (filter, column) = typed(&mover.list.filter, room);
    let mut lines = vec![Line::raw(format!("{FILTER_LABEL}{filter}")), Line::raw("")];
    if choices.is_empty() {
        lines.push(Line::styled(
            "No folder matches",
            Style::new().fg(Color::DarkGray),
        ));
    }
    for (row, &index) in choices.iter().enumerate().skip(first).take(visible) {
        let (folder, depth) = &mover.folders[index];
        let picked = row == mover.list.selected;
        let text = format!(
            "{}{}{}",
            if picked { "> " } else { "  " },
            "  ".repeat(*depth),
            shown(&folder.name)
        );
        let style = if picked {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        lines.push(Line::styled(text, style));
    }
    lines.push(Line::from(vec![
        Span::styled("Enter", Style::new().fg(Color::Yellow)),
        Span::raw(" move   "),
        Span::styled("↑ ↓", Style::new().fg(Color::Cyan)),
        Span::raw(" pick   "),
        Span::styled("Esc", Style::new().fg(Color::Cyan)),
        Span::raw(" cancel"),
    ]));
    let cursor = FILTER_LABEL.len() + usize::from(column);
    show_picker(frame, lines, PROMPT_WIDTH, mover.title(), (cursor, 0));
}

/// Draws a picker's `lines` in a dialog `width` wide, with the cursor at
/// `cursor`, a column and a line from the top left inside the border.
fn show_picker(
    frame: &mut Frame,
    lines: Vec<Line>,
    width: u16,
    title: String,
    cursor: (usize, u16),
) {
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    let area = frame
        .area()
        .centered(Constraint::Length(width), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .title(title)
                .border_style(Style::new().fg(Color::Yellow)),
        ),
        area,
    );
    let (column, line) = cursor;
    let column = u16::try_from(column).unwrap_or(u16::MAX);
    let x = area.x.saturating_add(1).saturating_add(column);
    let y = area.y.saturating_add(1).saturating_add(line);
    frame.set_cursor_position((x.min(area.right().saturating_sub(2)), y));
}

/// The attached files to pick from to save.
fn draw_attachment_picker(frame: &mut Frame, picker: &AttachmentPicker) {
    // Borders and the keys take 3 lines.
    let fits = usize::from(frame.area().height).saturating_sub(3).max(1);
    let visible = picker.attachments.len().clamp(1, MOVE_ROWS).min(fits);
    let first = list_offset(picker.selected, visible);
    let mut lines = Vec::new();
    for (row, a) in picker
        .attachments
        .iter()
        .enumerate()
        .skip(first)
        .take(visible)
    {
        let picked = row == picker.selected;
        let text = format!(
            "{}{} ({})",
            if picked { "> " } else { "  " },
            shown(&a.name),
            human_size(a.size)
        );
        let style = if picked {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        lines.push(Line::styled(text, style));
    }
    lines.push(Line::from(vec![
        Span::styled("Enter", Style::new().fg(Color::Yellow)),
        Span::raw(" save   "),
        Span::styled("a", Style::new().fg(Color::Yellow)),
        Span::raw(" save all   "),
        Span::styled("Esc", Style::new().fg(Color::Cyan)),
        Span::raw(" cancel"),
    ]));
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    let area = frame
        .area()
        .centered(Constraint::Length(PROMPT_WIDTH), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .title(" Save to Downloads ")
                .border_style(Style::new().fg(Color::Yellow)),
        ),
        area,
    );
}

/// Width of the dialog picking a file to attach, borders included.
const FILES_WIDTH: u16 = 60;

/// The folder being looked in, the filter typed, then the folders and files
/// it leaves.
fn draw_file_picker(frame: &mut Frame, picker: &FilePicker) {
    let choices = picker.choices();
    // Borders, the folder, the filter, the gap and the keys take 6 lines.
    let fits = usize::from(frame.area().height).saturating_sub(6).max(1);
    let visible = choices.len().clamp(1, MOVE_ROWS).min(fits);
    let first = list_offset(picker.list.selected, visible);
    let inside = usize::from(FILES_WIDTH - 2);
    let dir = picker.dir.display().to_string();
    // A long folder keeps its end, which says most about where it is.
    let skip = dir.chars().count().saturating_sub(inside);
    let dir: String = dir.chars().skip(skip).collect();
    let room = inside.saturating_sub(1 + NAME_LABEL.len());
    let (filter, column) = typed(&picker.list.filter, room);
    let dim = Style::new().fg(Color::DarkGray);
    let mut lines = vec![
        Line::styled(dir, dim),
        Line::raw(format!("{NAME_LABEL}{filter}")),
        Line::raw(""),
    ];
    if let Some(error) = &picker.error {
        lines.push(Line::styled(error.clone(), Style::new().fg(Color::Red)));
    } else if choices.is_empty() {
        lines.push(Line::styled("Nothing here matches", dim));
    }
    for (row, &index) in choices.iter().enumerate().skip(first).take(visible) {
        let entry = &picker.entries[index];
        let picked = row == picker.list.selected;
        let name = format!(
            "{}{}",
            if picked { "> " } else { "  " },
            shown(&entry.label())
        );
        let size = if entry.folder {
            String::new()
        } else {
            human_size(entry.size)
        };
        let gap = inside.saturating_sub(name.chars().count() + size.len() + 1);
        let style = if picked {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        lines.push(Line::styled(
            format!("{name}{}{size} ", " ".repeat(gap)),
            style,
        ));
    }
    lines.push(Line::from(vec![
        Span::styled("Enter", Style::new().fg(Color::Yellow)),
        Span::raw(" open / attach   "),
        Span::styled("Backspace", Style::new().fg(Color::Cyan)),
        Span::raw(" up   "),
        Span::styled("Esc", Style::new().fg(Color::Cyan)),
        Span::raw(" cancel"),
    ]));
    let cursor = NAME_LABEL.len() + usize::from(column);
    let title = " Attach a file ".to_owned();
    show_picker(frame, lines, FILES_WIDTH, title, (cursor, 1));
}

/// What the file dialog's filter is labelled with.
const NAME_LABEL: &str = "Name: ";

/// What the move dialog's filter is labelled with.
const FILTER_LABEL: &str = "Folder: ";

/// Width of the dialog asking a folder's name, borders included.
const PROMPT_WIDTH: u16 = 52;

/// A dialog asking the name of a folder to make, or a folder's new name.
fn draw_name_prompt(frame: &mut Frame, prompt: &NamePrompt) {
    // Room for the name and the cursor after it, inside the borders.
    let room = usize::from(PROMPT_WIDTH - 3);
    let (typed, column) = typed(&prompt.name, room);
    let lines = vec![
        Line::raw(typed),
        Line::raw(""),
        Line::from(vec![
            Span::styled("Enter", Style::new().fg(Color::Yellow)),
            Span::raw(" save   "),
            Span::styled("Esc", Style::new().fg(Color::Cyan)),
            Span::raw(" cancel"),
        ]),
    ];
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    let area = frame
        .area()
        .centered(Constraint::Length(PROMPT_WIDTH), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .title(shown(&prompt.title()))
                .border_style(Style::new().fg(Color::Yellow)),
        ),
        area,
    );
    let x = area.x.saturating_add(1).saturating_add(column);
    frame.set_cursor_position((x.min(area.right().saturating_sub(2)), area.y + 1));
}

/// The part of `input` shown in `room` characters, made safe to draw, and
/// the column of its cursor.
fn typed(input: &TextInput, room: usize) -> (String, u16) {
    let (text, cursor) = input.view(room);
    let before: String = text.chars().take(cursor).collect();
    let column = u16::try_from(Line::raw(shown(&before)).width()).unwrap_or(u16::MAX);
    (shown(&text), column)
}

/// A dialog asking whether to send one more message in a burst of them.
fn draw_confirm_burst(frame: &mut Frame, sent: usize) {
    let lines = vec![
        Line::raw(format!(
            "You have sent {sent} messages in the last {} minutes.",
            PACE_WINDOW.as_secs() / 60
        )),
        Line::raw("Outlook.com may block accounts that send in bursts."),
        Line::raw(""),
        Line::from(vec![
            Span::styled("y / Enter", Style::new().fg(Color::Yellow)),
            Span::raw(" send anyway   "),
            Span::styled("Esc", Style::new().fg(Color::Cyan)),
            Span::raw(" or any other key wait"),
        ]),
    ];
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    let area = frame
        .area()
        .centered(Constraint::Length(60), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .title("Send another?")
                .border_style(Style::new().fg(Color::Yellow)),
        ),
        area,
    );
}

/// A dialog saying Outlook.com refuses to send for now, and what to do.
fn draw_blocked(frame: &mut Frame, said: &str) {
    let lines = vec![
        Line::raw("Outlook.com has blocked sending from this account,"),
        Line::raw("usually because recent mail looked like spam to it."),
        Line::raw("Nothing was sent; your message is still open."),
        Line::raw(""),
        Line::from(vec![
            Span::raw("Unblock it at "),
            Span::styled("https://account.live.com", Style::new().fg(Color::Cyan)),
            Span::raw(","),
        ]),
        Line::raw("then wait a little and press Ctrl-S to try again."),
        Line::raw(""),
        Line::styled(
            format!("Outlook said: {said}"),
            Style::new().fg(Color::DarkGray),
        ),
        Line::raw(""),
        Line::styled("Press any key to close", Style::new().fg(Color::DarkGray)),
    ];
    let width = frame.area().width.saturating_sub(4).min(64);
    let inner = usize::from(width.saturating_sub(2)).max(1);
    // Rows the lines take wrapped, with room for words moved to the next row.
    let rows: usize = lines
        .iter()
        .map(|line| line.width().div_ceil(inner).max(1) + usize::from(line.width() > inner))
        .sum();
    let height = u16::try_from(rows).unwrap_or(u16::MAX) + 2;
    let area = frame
        .area()
        .centered(Constraint::Length(width), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::bordered()
                .title("Sending blocked")
                .border_style(Style::new().fg(Color::Red)),
        ),
        area,
    );
}

/// The status line `width` columns wide, and the column of the cursor in it
/// while a search is typed.
fn status_line(app: &AppState, width: u16) -> (Line<'static>, Option<u16>) {
    let mut spans = Vec::new();
    // First, as key hints are cut off on narrow terminals and statuses come
    // and go.
    if let Some(version) = &app.installed {
        let badge = Style::new().fg(Color::Black).bg(Color::Green);
        spans.push(Span::styled(format!(" restart for {version} "), badge));
    } else if let Some(version) = &app.update {
        let badge = Style::new().fg(Color::Black).bg(Color::Yellow);
        spans.push(Span::styled(format!(" update {version} "), badge));
    }
    let editing = match &app.screen {
        Screen::Compose(compose) if compose.field == Field::Body => Some(&compose.body),
        Screen::Compose(compose) if compose.field == Field::Original => {
            Some(compose.original_pane.viewer.editor())
        }
        Screen::Signature(editor) => Some(&editor.body),
        Screen::Agenda {
            form: Some(form), ..
        } if form.field == AppointmentField::Notes => Some(&form.notes),
        _ => None,
    };
    let picking = app.reader.viewer.mode() != VimMode::Normal;
    let mode = match editing {
        Some(body) => Some(body.vim.mode),
        None => (picking || app.focus == Pane::Reader).then(|| app.reader.viewer.mode()),
    };
    if let Some(mode) = mode {
        let color = match mode {
            VimMode::Normal => Color::Blue,
            VimMode::Insert => Color::Green,
            VimMode::Visual | VimMode::VisualLine => Color::Magenta,
        };
        let badge = Style::new().fg(Color::Black).bg(color);
        spans.push(Span::styled(format!(" {} ", mode.label()), badge));
    }
    if let Some(search) = app.search.as_ref().filter(|_| app.typing_search()) {
        spans.push(Span::styled(" /", Style::new().fg(Color::Cyan)));
        let used = Line::from(spans.clone()).width();
        let (query, column) = typed(&search.query, usize::from(width).saturating_sub(used));
        spans.push(Span::raw(query));
        let used = u16::try_from(used).unwrap_or(u16::MAX);
        return (Line::from(spans), Some(used.saturating_add(column)));
    }
    spans.push(match &app.status {
        Some(Status::Error(error)) => {
            Span::styled(format!(" {error}"), Style::new().fg(Color::Red))
        }
        Some(status) => Span::raw(format!(" {}", status.text())),
        None => Span::raw(help::key_hints(app, picking)),
    });
    (Line::from(spans), None)
}

/// Where each part of the message being written goes.
struct ComposeAreas {
    /// The account it is sent from, when there are several.
    from: Rect,
    to: Rect,
    cc: Rect,
    subject: Rect,
    /// The files attached, once there are any.
    attachments: Rect,
    rule: Rect,
    /// The body being written, and the original beside or below it.
    body: Rect,
    original: Rect,
}

/// Inside this many columns the reply and the original sit one above the
/// other rather than side by side, so neither is too narrow to read.
const ORIGINAL_BESIDE_MIN: u16 = 100;

fn compose_areas(area: Rect, compose: &Compose) -> ComposeAreas {
    let inner = Block::bordered().inner(area);
    let from = u16::from(compose.from().is_some());
    let attachments = u16::from(!compose.attachments.is_empty());
    let [from, to, cc, subject, attachments, rule, text] = Layout::vertical([
        Constraint::Length(from),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(attachments),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(inner);
    let [body, original] = match compose.shows_original() {
        true if text.width >= ORIGINAL_BESIDE_MIN => {
            Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(text)
        }
        true => {
            Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(text)
        }
        false => [text, Rect::default()],
    };
    ComposeAreas {
        from,
        to,
        cc,
        subject,
        attachments,
        rule,
        body,
        original,
    }
}

/// Width of the labels in front of the header fields.
const LABEL_WIDTH: u16 = 9;

fn draw_compose(frame: &mut Frame, app: &AppState, compose: &Compose, area: Rect) {
    let title = match compose.kind {
        ComposeKind::New => "New message",
        ComposeKind::Reply(_) => "Reply",
        ComposeKind::ReplyAll(_) => "Reply all",
        ComposeKind::Forward(_) => "Forward",
    };
    frame.render_widget(
        Block::bordered()
            .border_type(BorderType::Thick)
            .title(format!(" {title} ")),
        area,
    );
    let areas = compose_areas(area, compose);
    if let Some(from) = compose.from() {
        let focused = compose.field == Field::From;
        let label = format!("{:<width$}", "From:", width = usize::from(LABEL_WIDTH));
        let label_style = if focused {
            Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(Color::DarkGray)
        };
        // While picked, arrows either side say the sender can be changed.
        let arrows = Style::new().fg(Color::DarkGray);
        let line = if focused {
            Line::from(vec![
                Span::styled(label, label_style),
                Span::styled("‹ ", arrows),
                Span::raw(from.to_owned()),
                Span::styled(" ›", arrows),
            ])
        } else {
            Line::from(vec![
                Span::styled(label, label_style),
                Span::raw(from.to_owned()),
            ])
        };
        frame.render_widget(line, areas.from);
        if focused {
            let row = areas.from;
            frame.set_cursor_position((row.x + LABEL_WIDTH + 2, row.y));
        }
    }
    let fields = [
        (Field::To, "To:", &compose.to, areas.to),
        (Field::Cc, "Cc:", &compose.cc, areas.cc),
        (Field::Subject, "Subject:", &compose.subject, areas.subject),
    ];
    for (field, label, input, row) in fields {
        let focused = compose.field == field;
        let label_style = if focused {
            Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(Color::DarkGray)
        };
        // Long text scrolls so the cursor stays in view.
        let width = usize::from(row.width.saturating_sub(LABEL_WIDTH)).max(1);
        let (text, column) = if focused {
            input.view(width)
        } else {
            (input.text().to_owned(), 0)
        };
        let line = Line::from(vec![
            Span::styled(
                format!("{label:<width$}", width = usize::from(LABEL_WIDTH)),
                label_style,
            ),
            Span::raw(text),
        ]);
        frame.render_widget(line, row);
        if focused {
            let column = u16::try_from(column).unwrap_or(u16::MAX);
            frame.set_cursor_position((row.x + LABEL_WIDTH + column, row.y));
        }
    }
    if !areas.attachments.is_empty() {
        draw_attached(frame, compose, areas.attachments);
    }
    let rule = "─".repeat(usize::from(areas.rule.width));
    frame.render_widget(
        Line::styled(rule, Style::new().fg(Color::DarkGray)),
        areas.rule,
    );
    if !areas.original.is_empty() {
        draw_original(frame, app, compose, areas.original);
    }
    draw_body(
        frame,
        &compose.body,
        compose.field == Field::Body,
        areas.body,
    );
}

/// The message being answered, greyed out beside the reply so it can be
/// read and copied from without leaving the message being written.
fn draw_original(frame: &mut Frame, app: &AppState, compose: &Compose, area: Rect) {
    let Some(original) = &compose.original else {
        return;
    };
    let zone = app.now().time_zone().clone();
    let focused = compose.field == Field::Original;
    let block = section_block(
        focused,
        &compose.original_pane.title(&compose.kind, original, &zone),
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let lines = app.reader.text(original, &zone);
    let dim = Style::new().fg(Color::DarkGray);
    let numbers = numbers::gutter_width(lines.len());
    let [gutter, text] =
        Layout::horizontal([Constraint::Length(numbers), Constraint::Fill(1)]).areas(inner);
    let (cursor, _) = compose.original_pane.viewer.cursor();
    let selection = compose.original_pane.viewer.selection();
    // A line wrapped over several rows is numbered on its first, as the
    // reading pane numbers its own.
    let width = text.width.max(1);
    let wrapped = Wrapped::new(&lines, usize::from(width));
    let height = usize::from(text.height);
    let top = compose
        .original_pane
        .viewer
        .scroll(height, usize::from(width));
    let mut labels = Vec::with_capacity(height);
    let mut body = Vec::with_capacity(height);
    let mut at = 0;
    for (index, _) in lines.iter().enumerate() {
        for (nth, row) in wrapped.line_rows(index).iter().enumerate() {
            if at >= top && at < top + height {
                labels.push(match nth {
                    0 => Line::styled(numbers::label(index, cursor, numbers), dim),
                    _ => Line::raw(""),
                });
                body.push(picked_row(&row.text, index, row.start, selection));
            }
            at += 1;
        }
        if at >= top + height {
            break;
        }
    }
    frame.render_widget(Paragraph::new(labels), gutter);
    frame.render_widget(Paragraph::new(body).style(dim), text);
}

/// The files attached to a message being written, the one picked shown
/// picked while the row has the keys.
fn draw_attached(frame: &mut Frame, compose: &Compose, row: Rect) {
    let focused = compose.field == Field::Attachments;
    let label_style = if focused {
        Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(Color::DarkGray)
    };
    let label = format!("{:<width$}", "Attach:", width = usize::from(LABEL_WIDTH));
    let mut spans = vec![Span::styled(label, label_style)];
    for (index, file) in compose.attachments.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw(", "));
        }
        let name = file.file_name().map_or_else(
            || file.display().to_string(),
            |n| n.to_string_lossy().into(),
        );
        let style = if focused && index == compose.picked_attachment {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        spans.push(Span::styled(shown(&name), style));
    }
    frame.render_widget(Line::from(spans), row);
}

/// The agenda: each day's heading, then its appointments, with the
/// selected appointment in full beside them while asked for. With several
/// `accounts`, the title says which it is and how to show another's.
fn draw_agenda(frame: &mut Frame, agenda: &Agenda, accounts: usize, area: Rect) {
    let period = calendar_grid::period(agenda).map_or(String::new(), |p| format!(" · {p}"));
    let title = match agenda.address.as_str() {
        "" => format!(" Calendar{period} "),
        address if accounts > 1 => format!(
            " Calendar — {address} ({} of {accounts}){period} · Tab next account ",
            agenda.account + 1
        ),
        address => format!(" Calendar — {address}{period} "),
    };
    frame.render_widget(
        Block::bordered()
            .border_type(BorderType::Thick)
            .title(title),
        area,
    );
    let inner = Block::bordered().inner(area);
    match agenda.view() {
        CalendarView::Week => return calendar_grid::draw_week(frame, agenda, inner),
        CalendarView::Month => return calendar_grid::draw_month(frame, agenda, inner),
        CalendarView::Agenda => {}
    }
    let [list, details] = if agenda.details {
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(inner)
    } else {
        [inner, Rect::default()]
    };
    if agenda.appointments().is_empty() {
        frame.render_widget(
            Paragraph::new(
                "Nothing in the calendar from a week ago to three months ahead. \
                 Press c to write an appointment, or w or m to see the week or the month.",
            )
            .style(Style::new().fg(Color::DarkGray))
            .wrap(Wrap { trim: true }),
            list,
        );
        return;
    }
    let rows = agenda.rows();
    let selected = agenda.selected_row(&rows);
    let items: Vec<ListItem> = rows
        .iter()
        .map(|row| match *row {
            AgendaRow::Day(day) => {
                let mut heading = day.strftime("%a %-d %b").to_string();
                if day == agenda.today() {
                    heading.push_str(" · today");
                }
                ListItem::new(Line::styled(
                    heading,
                    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                ))
            }
            AgendaRow::Appointment(index) => {
                let appointment = &agenda.appointments()[index];
                let mut spans = vec![
                    Span::styled(
                        format!("  {:<13}", when(agenda, appointment)),
                        Style::new().fg(Color::DarkGray),
                    ),
                    Span::raw(shown(&appointment.subject)),
                ];
                if !appointment.location.is_empty() {
                    spans.push(Span::styled(
                        format!(" · {}", shown(&appointment.location)),
                        Style::new().fg(Color::DarkGray),
                    ));
                }
                ListItem::new(Line::from(spans))
            }
        })
        .collect();
    let highlight = Style::new().add_modifier(Modifier::REVERSED);
    let mut state = ListState::default().with_selected(Some(selected));
    frame.render_stateful_widget(
        List::new(items).highlight_style(highlight),
        list,
        &mut state,
    );
    if let Some(appointment) = agenda.selected().filter(|_| agenda.details) {
        draw_appointment_details(frame, agenda, appointment, details);
    }
}

/// When an appointment is on its day: its times, or all day.
pub(crate) fn when(agenda: &Agenda, appointment: &Appointment) -> String {
    if appointment.all_day {
        return "All day".to_owned();
    }
    let zone = agenda.time_zone().clone();
    let start = appointment.start.to_zoned(zone.clone());
    let end = appointment.end.to_zoned(zone);
    let end = if end.date() == start.date() {
        end.strftime("%H:%M").to_string()
    } else {
        end.strftime("%a %H:%M").to_string()
    };
    format!("{}–{end}", start.strftime("%H:%M"))
}

pub(crate) fn draw_appointment_details(
    frame: &mut Frame,
    agenda: &Agenda,
    appointment: &Appointment,
    area: Rect,
) {
    let label = |text: &str| {
        Span::styled(
            format!(
                "{text:<LABEL_WIDTH$}",
                LABEL_WIDTH = usize::from(LABEL_WIDTH)
            ),
            Style::new().fg(Color::DarkGray),
        )
    };
    let day = agenda.day_of(appointment).strftime("%a %-d %b %Y");
    let mut lines = vec![
        Line::styled(
            shown(&appointment.subject),
            Style::new().add_modifier(Modifier::BOLD),
        ),
        Line::from(vec![
            label("When:"),
            Span::raw(format!("{day}, {}", when(agenda, appointment))),
        ]),
    ];
    if !appointment.location.is_empty() {
        lines.push(Line::from(vec![
            label("Where:"),
            Span::raw(shown(&appointment.location)),
        ]));
    }
    let organizer = if appointment.is_organizer {
        "You".to_owned()
    } else {
        shown(&appointment.organizer)
    };
    if !organizer.is_empty() {
        lines.push(Line::from(vec![label("By:"), Span::raw(organizer)]));
    }
    for (i, attendee) in appointment.attendees.iter().enumerate() {
        let shown_label = if i == 0 { "Invited:" } else { "" };
        lines.push(Line::from(vec![
            label(shown_label),
            Span::raw(shown(attendee)),
        ]));
    }
    if !appointment.preview.is_empty() {
        lines.push(Line::raw(""));
        lines.extend(
            shown(&appointment.preview)
                .lines()
                .map(|l| Line::raw(l.to_owned())),
        );
    }
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::new()
                .borders(ratatui::widgets::Borders::LEFT)
                .border_style(Style::new().fg(Color::DarkGray))
                .padding(ratatui::widgets::Padding::left(1)),
        ),
        area,
    );
}

/// Where each part of the appointment being written goes.
struct AppointmentAreas {
    /// Each field above the notes, in the order of [`APPOINTMENT_FIELDS`].
    fields: [Rect; 7],
    rule: Rect,
    /// Says what the notes shown are, when changing an appointment.
    note: Rect,
    notes: Rect,
}

/// The fields above the notes, with their labels.
const APPOINTMENT_FIELDS: [(AppointmentField, &str); 7] = [
    (AppointmentField::Subject, "Subject:"),
    (AppointmentField::Date, "Date:"),
    (AppointmentField::Start, "Start:"),
    (AppointmentField::End, "End:"),
    (AppointmentField::AllDay, "All day:"),
    (AppointmentField::Location, "Where:"),
    (AppointmentField::Attendees, "Invite:"),
];

fn appointment_areas(area: Rect, form: &AppointmentForm) -> AppointmentAreas {
    let inner = Block::bordered().inner(area);
    let mut constraints: Vec<Constraint> = APPOINTMENT_FIELDS
        .iter()
        .map(|(field, _)| Constraint::Length(u16::from(form.shows(*field))))
        .collect();
    constraints.push(Constraint::Length(1));
    constraints.push(Constraint::Length(u16::from(form.editing.is_some())));
    constraints.push(Constraint::Fill(1));
    let areas = Layout::vertical(constraints).split(inner);
    AppointmentAreas {
        fields: std::array::from_fn(|i| areas[i]),
        rule: areas[7],
        note: areas[8],
        notes: areas[9],
    }
}

fn draw_appointment(frame: &mut Frame, form: &AppointmentForm, area: Rect) {
    let title = if form.editing.is_some() {
        " Change appointment "
    } else {
        " New appointment "
    };
    frame.render_widget(
        Block::bordered()
            .border_type(BorderType::Thick)
            .title(title),
        area,
    );
    let areas = appointment_areas(area, form);
    for ((field, label), row) in APPOINTMENT_FIELDS.iter().zip(areas.fields) {
        if row.is_empty() {
            continue;
        }
        let focused = form.field == *field;
        let label_style = if focused {
            Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(Color::DarkGray)
        };
        let label = Span::styled(
            format!("{label:<width$}", width = usize::from(LABEL_WIDTH)),
            label_style,
        );
        let input = match field {
            AppointmentField::Subject => &form.subject,
            AppointmentField::Date => &form.date,
            AppointmentField::Start => &form.start,
            AppointmentField::End => &form.end,
            AppointmentField::Location => &form.location,
            AppointmentField::Attendees => &form.attendees,
            AppointmentField::AllDay | AppointmentField::Notes => {
                let mark = if form.all_day { "[x]" } else { "[ ]" };
                frame.render_widget(Line::from(vec![label, Span::raw(mark)]), row);
                if focused {
                    frame.set_cursor_position((row.x + LABEL_WIDTH + 1, row.y));
                }
                continue;
            }
        };
        // Long text scrolls so the cursor stays in view.
        let width = usize::from(row.width.saturating_sub(LABEL_WIDTH)).max(1);
        let (text, column) = if focused {
            input.view(width)
        } else {
            (input.text().to_owned(), 0)
        };
        frame.render_widget(Line::from(vec![label, Span::raw(text)]), row);
        if focused {
            let column = u16::try_from(column).unwrap_or(u16::MAX);
            frame.set_cursor_position((row.x + LABEL_WIDTH + column, row.y));
        }
    }
    let rule = "─".repeat(usize::from(areas.rule.width));
    frame.render_widget(
        Line::styled(rule, Style::new().fg(Color::DarkGray)),
        areas.rule,
    );
    if !areas.note.is_empty() {
        let note = Style::new()
            .fg(Color::DarkGray)
            .add_modifier(Modifier::ITALIC);
        frame.render_widget(
            Line::styled(
                "The notes shown are a preview; they change only if you edit them",
                note,
            ),
            areas.note,
        );
    }
    draw_body(
        frame,
        &form.notes,
        form.field == AppointmentField::Notes,
        areas.notes,
    );
}

/// Where the note and the text of the signature being written go.
fn signature_areas(area: Rect) -> [Rect; 2] {
    let inner = Block::bordered().inner(area);
    Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(inner)
}

fn draw_signature(frame: &mut Frame, app: &AppState, editor: &SignatureEditor, area: Rect) {
    let address = app.accounts.get(editor.account).map_or("", String::as_str);
    let title = match address {
        "" => " Signature ".to_owned(),
        address => format!(" Signature — {address} "),
    };
    frame.render_widget(
        Block::bordered()
            .border_type(BorderType::Thick)
            .title(title),
        area,
    );
    let [note, body] = signature_areas(area);
    frame.render_widget(
        Line::styled(
            "Put below each message you write from this account",
            Style::new().fg(Color::DarkGray),
        ),
        note,
    );
    draw_body(frame, &editor.body, true, body);
}

/// One wrapped row of line `index`, its characters at `start` in the line,
/// with the characters in a visual mode's `selection` reversed.
fn picked_row(
    text: &str,
    index: usize,
    start: usize,
    selection: Option<(Pos, Pos)>,
) -> Line<'static> {
    let picked = Style::new().add_modifier(Modifier::REVERSED);
    let selected =
        |at| selection.is_some_and(|(first, last)| first <= (index, at) && (index, at) <= last);
    let spans: Vec<Span> = text
        .chars()
        .enumerate()
        .map(|(nth, c)| match selected(start + nth) {
            true => Span::styled(c.to_string(), picked),
            false => Span::raw(c.to_string()),
        })
        .collect();
    Line::from(spans)
}

/// Text being written, wrapped to the pane and scrolled so the cursor is in
/// view. The cursor shows when `focused`.
fn draw_body(frame: &mut Frame, editor: &Editor, focused: bool, area: Rect) {
    let numbers = numbers::gutter_width(editor.lines().len());
    let [gutter, area] =
        Layout::horizontal([Constraint::Length(numbers), Constraint::Fill(1)]).areas(area);
    let height = usize::from(area.height);
    let width = usize::from(area.width).max(1);
    let (row, column) = editor.cursor();
    let wrapped = Wrapped::new(editor.lines(), width);
    // The first row shown, and where the cursor is among all the rows.
    let top = editor.scroll(height, width);
    let (cursor_row, cursor_column) = wrapped.place(row, column);
    let selection = editor.vim.selection((row, column));
    let mut labels = Vec::with_capacity(height);
    let mut lines = Vec::with_capacity(height);
    let mut at = 0;
    for (index, _) in editor.lines().iter().enumerate() {
        for (nth, wrapped_row) in wrapped.line_rows(index).iter().enumerate() {
            if at >= top && at < top + height {
                // Only the first row of a line is numbered.
                labels.push(match nth {
                    0 => number_line(index, row, numbers),
                    _ => Line::raw(""),
                });
                let text = &wrapped_row.text;
                lines.push(picked_row(text, index, wrapped_row.start, selection));
            }
            at += 1;
        }
        if at >= top + height {
            break;
        }
    }
    frame.render_widget(Paragraph::new(labels), gutter);
    frame.render_widget(Paragraph::new(lines), area);
    if focused {
        let x = u16::try_from(cursor_column).unwrap_or(u16::MAX);
        let y = u16::try_from(cursor_row.saturating_sub(top)).unwrap_or(u16::MAX);
        frame.set_cursor_position((area.x + x.min(area.width.saturating_sub(1)), area.y + y));
    }
}

/// The number beside line `index`, `width` columns wide, the cursor's line
/// standing out from the others.
fn number_line(index: usize, cursor: usize, width: u16) -> Line<'static> {
    let style = if index == cursor {
        Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(Color::DarkGray)
    };
    Line::styled(numbers::label(index, cursor, width), style)
}

/// Line `index` from its character `left` on, with the characters in a
/// visual mode's `selection` reversed. An empty line in it shows one
/// reversed cell.
fn picked_line(
    line: &str,
    index: usize,
    left: usize,
    selection: Option<(Pos, Pos)>,
) -> Line<'static> {
    let chars = line.chars().enumerate().skip(left);
    if selection.is_none_or(|(first, last)| index < first.0 || last.0 < index) {
        return Line::raw(chars.map(|(_, c)| c).collect::<String>());
    }
    let picked = Style::new().add_modifier(Modifier::REVERSED);
    let selected =
        |at| selection.is_some_and(|(first, last)| first <= (index, at) && (index, at) <= last);
    if line.is_empty() && selected(0) {
        return Line::styled(" ", picked);
    }
    let spans = chars.map(|(at, c)| {
        if selected(at) {
            Span::styled(c.to_string(), picked)
        } else {
            Span::raw(c.to_string())
        }
    });
    Line::from(spans.collect::<Vec<_>>())
}

/// A dialog asking whether to close the message or signature being written.
fn draw_confirm_discard(frame: &mut Frame, title: &str, question: &str) {
    let lines = vec![
        Line::raw(question.to_owned()),
        Line::raw(""),
        Line::from(vec![
            Span::styled("y / Enter", Style::new().fg(Color::Red)),
            Span::raw(" discard   "),
            Span::styled("Esc", Style::new().fg(Color::Cyan)),
            Span::raw(" or any other key keep writing"),
        ]),
    ];
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    let area = frame
        .area()
        .centered(Constraint::Length(60), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .title(title.to_owned())
                .border_style(Style::new().fg(Color::Red)),
        ),
        area,
    );
}

/// Width of the key column in the help.
const HELP_KEYS: usize = 25;

/// Width of the help dialog, borders included.
pub const HELP_WIDTH: u16 = 76;

fn draw_help(frame: &mut Frame, help: &[(&str, &str)]) {
    let lines: Vec<Line> = help
        .iter()
        .map(|(keys, action)| {
            Line::from(vec![
                Span::styled(format!("{keys:<HELP_KEYS$}"), Style::new().fg(Color::Cyan)),
                Span::raw(*action),
            ])
        })
        .collect();
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    let area = frame
        .area()
        .centered(Constraint::Length(HELP_WIDTH), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(Block::bordered().title("Keys")),
        area,
    );
}

/// Characters the longest help line takes, to check it fits.
pub fn help_line_width(help: &[(&str, &str)]) -> usize {
    help.iter()
        .map(|(_, action)| HELP_KEYS + action.chars().count())
        .max()
        .unwrap_or(0)
}

/// A dialog asking whether to delete `what`: messages, or a folder.
fn draw_invite_prompt(frame: &mut Frame, subject: &str, invite: &Invite) {
    let key = |key| Span::styled(key, Style::new().fg(Color::Cyan));
    let lines = vec![
        Line::raw(shown(subject)),
        Line::raw(format!("from {}", shown(&invite.organizer))),
        Line::raw(""),
        Line::from(vec![
            key("a"),
            Span::raw(" accept   "),
            key("t"),
            Span::raw(" tentative   "),
            key("d"),
            Span::raw(" decline   "),
            key("Esc"),
            Span::raw(" cancel"),
        ]),
    ];
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    // Wide enough for a long subject, borders and a space each side.
    let widest = lines.iter().map(Line::width).max().unwrap_or(0);
    let width = u16::try_from(widest + 4).unwrap_or(u16::MAX);
    let area = frame
        .area()
        .centered(Constraint::Length(width), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .title("Respond to invite")
                .border_style(Style::new().fg(Color::Cyan)),
        ),
        area,
    );
}

fn draw_confirm_delete(frame: &mut Frame, what: &str, permanent: bool) {
    let mut lines = if permanent {
        vec![
            Line::raw(format!("Permanently delete {what}?")),
            Line::raw("This cannot be undone."),
        ]
    } else {
        vec![Line::raw(format!("Move {what} to Deleted Items?"))]
    };
    lines.push(Line::raw(""));
    lines.push(Line::from(vec![
        Span::styled("y / Enter", Style::new().fg(Color::Red)),
        Span::raw(" delete   "),
        Span::styled("Esc", Style::new().fg(Color::Cyan)),
        Span::raw(" or any other key cancel"),
    ]));
    let title = if permanent {
        "Delete permanently"
    } else {
        "Delete"
    };
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    // Wide enough for a long folder name, borders and a space each side.
    let widest = lines.iter().map(Line::width).max().unwrap_or(0);
    let width = u16::try_from(widest + 4).unwrap_or(u16::MAX).max(52);
    let area = frame
        .area()
        .centered(Constraint::Length(width), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .title(title)
                .border_style(Style::new().fg(Color::Red)),
        ),
        area,
    );
}

fn pane_block(app: &AppState, pane: Pane, title: &str) -> Block<'static> {
    section_block(app.focus == pane, title)
}

fn section_block(focused: bool, title: &str) -> Block<'static> {
    let colour = if focused {
        Color::Cyan
    } else {
        Color::DarkGray
    };
    Block::bordered()
        .border_style(Style::new().fg(colour))
        .title(format!(" {title} "))
}

/// The rows shown in the favorites, in the unread section and below them,
/// as indexes into `folders`.
fn folder_sections(app: &AppState) -> [Vec<usize>; 3] {
    let favorites = app.folder_pane.favorite_count();
    let unread = favorites + app.folder_pane.unread_count();
    let mut sections: [Vec<usize>; 3] = Default::default();
    for i in app.folder_pane.visible_folders() {
        let section = if i < favorites {
            0
        } else if i < unread {
            1
        } else {
            2
        };
        sections[section].push(i);
    }
    sections
}

/// Draws the favorites, the unread section and the accounts' folders in
/// the areas given, in that order.
fn draw_folders(frame: &mut Frame, app: &AppState, areas: [Rect; 3]) {
    let depths = folder_depths(&app.folder_pane.folders);
    let favorites = app.folder_pane.favorite_count();
    let unread = favorites + app.folder_pane.unread_count();
    let selected = app.folder_pane.selected;
    let section = if selected < favorites {
        0
    } else if selected < unread {
        1
    } else {
        2
    };
    let focused = app.focus == Pane::Folders;
    let accounts = match (app.accounts.len() > 1, app.sync.running) {
        (true, true) => "Accounts ⟳",
        (true, false) => "Accounts",
        (false, true) => "Folders ⟳",
        (false, false) => "Folders",
    };
    let titles = ["Favorites", "Unread", accounts];
    let hints = ["* adds the selected folder", "No unread mail", ""];
    for (index, rows) in folder_sections(app).iter().enumerate() {
        let block = section_block(focused && section == index, titles[index]);
        if rows.is_empty() && index < 2 {
            let hint = Line::styled(hints[index], Style::new().fg(Color::DarkGray));
            frame.render_widget(Paragraph::new(hint).block(block), areas[index]);
        } else {
            draw_folder_rows(frame, app, &depths, rows, block, areas[index]);
        }
    }
}

fn draw_folder_rows(
    frame: &mut Frame,
    app: &AppState,
    depths: &[usize],
    rows: &[usize],
    block: Block<'static>,
    area: Rect,
) {
    let items = rows.iter().map(|&index| {
        let folder = &app.folder_pane.folders[index];
        let marker = match (
            app.folder_pane.has_subfolders(index),
            app.folder_pane.is_expanded(index),
        ) {
            (false, _) => "  ",
            (true, true) => "▾ ",
            (true, false) => "▸ ",
        };
        let mut spans = vec![
            Span::raw("  ".repeat(depths[index])),
            Span::styled(marker, Style::new().fg(Color::DarkGray)),
            if app.folder_pane.folder_row(index) == Some(Row::Account) {
                Span::styled(
                    shown(&folder.name),
                    Style::new().add_modifier(Modifier::BOLD),
                )
            } else {
                Span::raw(shown(&folder.name))
            },
        ];
        let unread = app.folder_pane.unread_shown(index);
        if unread > 0 {
            spans.push(Span::raw(format!(" ({unread})")));
        }
        ListItem::new(Line::from(spans))
    });
    let list = List::new(items).block(block).highlight_symbol("> ");
    let selected = rows.iter().position(|&i| i == app.folder_pane.selected);
    let mut state = ListState::default().with_selected(selected);
    frame.render_stateful_widget(list, area, &mut state);
    draw_scrollbar(
        frame,
        area.inner(Margin::new(0, 1)),
        rows.len(),
        state.offset(),
    );
}

/// Draws a scrollbar thumb on the right border of `area`, the rows that show
/// `total` lines from `offset` on, when they do not all fit.
fn draw_scrollbar(frame: &mut Frame, area: Rect, total: usize, offset: usize) {
    let viewport = usize::from(area.height);
    if total <= viewport {
        return;
    }
    // One position for each offset the rows can scroll to.
    let mut scrollbar = ScrollbarState::new(total - viewport + 1)
        .position(offset)
        .viewport_content_length(viewport);
    let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(None)
        .thumb_symbol("▐");
    frame.render_stateful_widget(bar, area, &mut scrollbar);
}

fn draw_messages(frame: &mut Frame, app: &AppState, area: Rect) {
    let query = app.results_query();
    let title = match query {
        Some(query) => format!("Search: {} ({})", shown(query), app.mail.messages.len()),
        None => "Messages".to_owned(),
    };
    let title = match app.mail.marked.len() {
        0 => title,
        marked => format!("{title} ({marked} marked)"),
    };
    let block = pane_block(app, Pane::Messages, &title);
    if app.mail.messages.is_empty() {
        let empty = if query.is_some() {
            "Nothing found"
        } else if app.loading_older.is_some() {
            Job::LoadOlder.says()
        } else {
            "No messages"
        };
        frame.render_widget(Paragraph::new(empty).block(block), area);
        return;
    }
    let rows = app.message_rows();
    let items = rows.iter().map(|row| {
        let m = match *row {
            MessageRow::Header {
                group,
                count,
                collapsed,
            } => {
                let fold = if collapsed { "▸" } else { "▾" };
                let style = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
                let title = format!("{fold} {} ({count})", group.title());
                return ListItem::new(Line::styled(title, style));
            }
            MessageRow::Message(index) => &app.mail.messages[index],
        };
        let style = if m.is_read {
            Style::new().fg(Color::DarkGray)
        } else {
            Style::new().add_modifier(Modifier::BOLD)
        };
        let mark = if app.mail.marked.contains(&m.id) {
            Span::styled("● ", Style::new().fg(Color::Yellow))
        } else {
            Span::raw("")
        };
        let flag = if m.flagged {
            Span::styled(" ⚑", Style::new().fg(Color::Red))
        } else {
            Span::raw("")
        };
        let pin = Span::raw(if m.pinned { " 📌" } else { "" });
        let mut second = vec![Span::raw("  ")];
        if query.is_some() {
            let place = Style::new().fg(Color::DarkGray);
            second.push(Span::styled(format!("{} · ", found_in(app, m)), place));
        }
        second.push(Span::styled(shown(&m.subject), style));
        ListItem::new(vec![
            Line::from(vec![
                mark,
                Span::styled(shown(&m.from_name), style),
                flag,
                pin,
            ]),
            Line::from(second),
        ])
    });
    let list = List::new(items).block(block).highlight_symbol("> ");
    let mut state = ListState::default().with_selected(app.selected_row(&rows));
    frame.render_stateful_widget(list, area, &mut state);
    draw_scrollbar(
        frame,
        area.inner(Margin::new(0, 1)),
        rows.len(),
        state.offset(),
    );
}

/// Where a search result is: its folder, and its account when there are
/// several.
fn found_in(app: &AppState, message: &Message) -> String {
    let folder = app
        .folder_pane
        .real_folder(&message.folder_id)
        .map_or("?", |f| f.name.as_str());
    let account = app
        .accounts
        .get(app.message_account(&message.id))
        .filter(|_| app.accounts.len() > 1);
    match account {
        Some(address) => format!("{}, {address}", shown(folder)),
        None => shown(folder),
    }
}

fn draw_reader(frame: &mut Frame, app: &AppState, area: Rect) {
    let block = pane_block(app, Pane::Reader, "Reading");
    let [gutter, body] = reader_areas(block.inner(area), app);
    frame.render_widget(block, area);
    let Some(text) = reader_paragraph(app) else {
        return;
    };
    let scroll = (app.reader.scroll.try_into().unwrap_or(u16::MAX), 0);
    frame.render_widget(reader_numbers(app, body.width).scroll(scroll), gutter);
    frame.render_widget(text.scroll(scroll), body);
    let total = app.reader_rows_at(body.width).iter().sum();
    draw_scrollbar(
        frame,
        area.inner(Margin::new(0, 1)),
        total,
        app.reader.scroll,
    );
}

/// Where the line numbers and the text go inside the reading pane's border.
fn reader_areas(inner: Rect, app: &AppState) -> [Rect; 2] {
    let lines = app.reader_text().map_or(0, |text| text.len());
    let numbers = numbers::gutter_width(lines);
    Layout::horizontal([Constraint::Length(numbers), Constraint::Fill(1)]).areas(inner)
}

/// The reading pane's line numbers, beside text wrapped to `width`. A
/// wrapped line is numbered on its first row only.
fn reader_numbers(app: &AppState, width: u16) -> Paragraph<'static> {
    let rows = app.reader_rows_at(width);
    let numbers = numbers::gutter_width(rows.len());
    let (cursor, _) = app.reader.viewer.cursor();
    let lines: Vec<Line> = rows
        .iter()
        .enumerate()
        .flat_map(|(index, &rows)| {
            let label = number_line(index, cursor, numbers);
            std::iter::once(label).chain(std::iter::repeat_n(Line::raw(""), rows.saturating_sub(1)))
        })
        .collect();
    Paragraph::new(lines)
}

/// The selected message's headers and body, wrapped to the pane.
fn reader_paragraph(app: &AppState) -> Option<Paragraph<'static>> {
    // The cursor shows as a selection of its own character.
    let cursor = app.reader.viewer.cursor();
    let focused = app.focus == Pane::Reader;
    let selection = app
        .reader
        .viewer
        .selection()
        .or_else(|| focused.then_some((cursor, cursor)));
    let text: Vec<Line> = app
        .reader_text()?
        .iter()
        .enumerate()
        .map(|(index, line)| picked_line(line, index, 0, selection))
        .collect();
    Some(Paragraph::new(text).wrap(Wrap { trim: false }))
}

/// The pane at a point of `area`, and the folder or message row there.
pub fn hit(area: Rect, app: &AppState, column: u16, row: u16) -> Option<Hit> {
    let panes = panes(area, app);
    let at = Position::new(column, row);
    let (pane, rect) = [
        (Pane::Folders, panes.favorites),
        (Pane::Folders, panes.unread),
        (Pane::Folders, panes.folders),
        (Pane::Messages, panes.messages),
        (Pane::Reader, panes.reader),
    ]
    .into_iter()
    .find(|(_, rect)| rect.contains(at))?;
    let inner = Block::bordered().inner(rect);
    let line = inner.contains(at).then(|| usize::from(at.y - inner.y));
    let rows = usize::from(inner.height);
    let item = match pane {
        Pane::Folders => line.and_then(|line| {
            // Rows are the folders shown; the hit is the folder's index.
            let [favorites, unread, folders] = folder_sections(app);
            let section = if rect == panes.favorites {
                favorites
            } else if rect == panes.unread {
                unread
            } else {
                folders
            };
            // A section without the selection shows its first rows.
            let selected = section.iter().position(|&i| i == app.folder_pane.selected);
            let offset = selected.map_or(0, |selected| list_offset(selected, rows));
            section.get(offset + line).copied()
        }),
        Pane::Messages => line.and_then(|line| {
            // Rows are the headers and messages shown; the hit is the row's index.
            let shown = app.message_rows();
            let heights: Vec<usize> = shown.iter().map(row_height).collect();
            let selected = app.selected_row(&shown).unwrap_or(0);
            row_at(&heights, rows_offset(&heights, selected, rows), line)
        }),
        Pane::Reader => None,
    };
    Some(Hit { pane, item })
}

/// The first row a list shows. Lists are drawn from a fresh state each time,
/// so ratatui scrolls only as far as it takes to show the selected row.
fn list_offset(selected: usize, visible: usize) -> usize {
    selected.saturating_sub(visible.saturating_sub(1))
}

/// Lines a row of the message list takes.
fn row_height(row: &MessageRow) -> usize {
    match row {
        MessageRow::Header { .. } => 1,
        MessageRow::Message(_) => MESSAGE_ROWS,
    }
}

/// The first row a list of rows `heights` tall shows in `height` lines,
/// drawn from a fresh state: as many rows as fit, ending with the selected.
fn rows_offset(heights: &[usize], selected: usize, height: usize) -> usize {
    let Some(&tallest) = heights.get(selected) else {
        return 0;
    };
    let mut first = selected;
    let mut used = tallest;
    while first > 0 && used + heights[first - 1] <= height {
        first -= 1;
        used += heights[first];
    }
    first
}

/// The row at `line` of a list of rows `heights` tall showing from `first`.
fn row_at(heights: &[usize], first: usize, line: usize) -> Option<usize> {
    let mut top = 0;
    for (row, &height) in heights.iter().enumerate().skip(first) {
        if line < top + height {
            return Some(row);
        }
        top += height;
    }
    None
}

/// What each pane can show in `area`, for paging and scroll limits.
pub fn viewport(area: Rect, app: &AppState) -> Viewport {
    let panes = panes(area, app);
    // Every pane has a one-cell border all round.
    let inner = |r: Rect| {
        (
            r.width.saturating_sub(2),
            usize::from(r.height.saturating_sub(2)),
        )
    };
    let (_, folders) = inner(panes.folders);
    let (_, messages) = inner(panes.messages);
    let (_, reader) = inner(panes.reader);
    let [_, reader_text] = reader_areas(Block::bordered().inner(panes.reader), app);
    let reader_width = reader_text.width;
    Viewport {
        folders,
        messages: messages / MESSAGE_ROWS,
        reader,
        reader_lines: app.reader_rows_at(reader_width).iter().sum(),
        reader_width,
        compose: match &app.screen {
            Screen::Compose(compose) => {
                usize::from(compose_areas(panes.compose, compose).body.height)
            }
            Screen::Signature(_) => usize::from(signature_areas(panes.compose)[1].height),
            Screen::Agenda {
                form: Some(form), ..
            } => usize::from(appointment_areas(panes.compose, form).notes.height),
            Screen::Panes | Screen::Agenda { form: None, .. } => 0,
        },
        compose_width: match &app.screen {
            Screen::Compose(compose) => {
                body_width(compose_areas(panes.compose, compose).body, &compose.body)
            }
            Screen::Signature(editor) => {
                body_width(signature_areas(panes.compose)[1], &editor.body)
            }
            Screen::Agenda {
                form: Some(form), ..
            } => body_width(appointment_areas(panes.compose, form).notes, &form.notes),
            Screen::Panes | Screen::Agenda { form: None, .. } => 0,
        },
        original_width: match &app.screen {
            Screen::Compose(compose) => original_size(panes.compose, compose, app).0,
            _ => 0,
        },
        original_rows: match &app.screen {
            Screen::Compose(compose) => original_size(panes.compose, compose, app).1,
            _ => 0,
        },
    }
}

/// The columns and rows the original message's text has inside its border.
fn original_size(area: Rect, compose: &Compose, app: &AppState) -> (u16, usize) {
    let Some(original) = &compose.original else {
        return (0, 0);
    };
    let rect = compose_areas(area, compose).original;
    if rect.is_empty() {
        return (0, 0);
    }
    let inner = Block::bordered().inner(rect);
    let lines = app.reader.text(original, &app.now().time_zone().clone());
    let numbers = numbers::gutter_width(lines.len());
    (
        inner.width.saturating_sub(numbers).max(1),
        usize::from(inner.height),
    )
}

/// Columns text is wrapped to in `area`, past the line numbers.
fn body_width(area: Rect, editor: &Editor) -> u16 {
    let numbers = numbers::gutter_width(editor.lines().len());
    area.width.saturating_sub(numbers).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_show_from_the_top_while_the_selected_one_fits() {
        assert_eq!(rows_offset(&[1, 2, 2, 1, 2], 2, 6), 0);
    }

    #[test]
    fn rows_scroll_until_the_selected_one_is_at_the_bottom() {
        // A header then messages: the fourth row ends on line 7.
        assert_eq!(rows_offset(&[1, 2, 2, 2], 3, 4), 2);
        assert_eq!(rows_offset(&[1, 2, 2, 1, 2], 4, 5), 2);
    }

    #[test]
    fn a_line_hits_the_row_drawn_on_it() {
        let heights = [1, 2, 2];
        assert_eq!(row_at(&heights, 0, 0), Some(0), "the header");
        assert_eq!(row_at(&heights, 0, 1), Some(1));
        assert_eq!(row_at(&heights, 0, 2), Some(1));
        assert_eq!(row_at(&heights, 0, 3), Some(2));
        assert_eq!(row_at(&heights, 0, 5), None, "below the last row");
        assert_eq!(row_at(&heights, 1, 2), Some(2), "scrolled past the header");
    }
}
