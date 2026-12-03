# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- A thin scrollbar on the right border of the folder panes, the message list and
  the reading pane shows how far through the content you are, and how much is
  left, whenever it does not all fit.

### Changed

- The focused pane is marked by a coloured border rather than a thicker one, so
  it stands out less.

## [0.1.9] - 2026-12-02

### Fixed

- The reading pane no longer shows only a message's preview for a long time
  while a sync runs or after moving quickly through the list. The selected
  message's body now loads ahead of other work, and between folders of a sync.
- A message whose body fails to load says so under its preview, and the body is
  tried again when the next sync finishes.

## [0.1.8] - 2026-11-28

### Added

- Moving and deleting by words, as in any Windows app: `Ctrl-←` and `Ctrl-→` move
  a word at a time, and `Ctrl-Backspace` and `Ctrl-Delete` delete the word before
  or after the cursor. They work in every field tuilook lets you type into,
  including the body, the signature and an appointment's notes. A word is what
  Vim's `w` and `b` move over, so punctuation counts on its own. Most terminals
  cannot send `Ctrl-Backspace`, so `Ctrl-H` and `Ctrl-W` do the same thing; in
  Vim's normal mode these keys still do nothing.

### Fixed

- Long lines in the original message beside a reply wrap instead of repeating
  their start.

## [0.1.7] - 2026-11-22

### Added

- `g x` in the reading pane opens the web address under the cursor in the
  default browser. HTML mail's links are shown as numbered footnotes, and `g x`
  on a `[1]` reference opens the address it names too.
- A reply, reply to all or forward shows the message it answers beside the
  body, greyed out under a title naming who sent it and when, so it can be
  read without leaving the message being written. `Tab` reaches it, where
  `j` `k`, `PgUp` `PgDn`, `Ctrl-D` `Ctrl-U` and `gg` `G` scroll it, and `v`
  `V` with `y` copy from it, into the reply too with `p`. `Ctrl-O` hides it
  and shows it again. On a screen narrower than 100 columns it sits below the
  body instead of beside it.

### Changed

- Long lines in the body, the signature and an appointment's notes wrap at
  spaces to fit the pane, so a line is written in one piece and folds on
  screen. A wrapped line is numbered on its first row.
- A new application icon, showing mail and a calendar, on `otlk.exe`.

## [0.1.6] - 2026-11-17

### Added

- tuilook updates itself. Press `U` in the mail client, or run `otlk update`, to
  download the latest release for your system, check its digest and put it in
  place of the running `otlk`; it runs from the next start. A tuilook installed
  with Cargo is left to `cargo install tuilook --locked`.
- Accounts are managed from the mail client. `M` lists them, to add one, sign
  one in again or with another tenant or client ID, write its signature, move
  it up or down, or remove it with its cached mail, without `otlk login` or
  `otlk logout`.

### Changed

- `Enter` on a message opens it zoomed, the reading pane filling the screen,
  rather than only moving to the reading pane. `z` or `Esc` goes back to the
  panes; `Esc` clears marks first, if any.
- Internal restructuring, with no change in behaviour: one account registry
  now handles signing in, forgetting and caching for both the command line and
  the mail client. The calendar works out what to load and fetch by the app's
  own clock. The status line waits for jobs by kind rather than by their text.
  The reading pane and the message list each live in a module of their own,
  with tests of their own.

## [0.1.5] - 2026-11-06

### Added

- `L` moves the reading pane below the messages, for screens taller than they
  are wide, and back right of them. tuilook remembers where it was when you
  quit.
- tuilook tells you when a newer release is out. The status line shows it after
  a check at start, at most once a day, and `otlk check-update` asks at any
  time. Pass `--no-update-check` or set `TUILOOK_NO_UPDATE_CHECK` to stop the
  check at start.
- Meeting invites can be answered. Opening one shows when and where the meeting
  is and how you have answered, and `i` then `a`, `t` or `d` accepts, answers
  tentatively or declines it.
- The reading pane shows the date and time a mail arrived, in your own time
  zone, under its subject.
- The calendar can show the week or the month as well as the agenda: press `w`,
  `m` or `a`. These two views reach any date, fetching what is not cached yet,
  and the calendar opens in the view you last used.

### Fixed

- The calendar's help lists `Home` and `End`, which it has always taken.
- Spaces typed around a name in the file picker no longer hide what matches,
  as in the move dialog.
- Saving attached files always saves from the mail the picker was opened on,
  even when a sync removes that mail while you pick.
- Mail you could not pin, flag or mark as read goes back to how it was at once,
  instead of looking changed until the next sync.
- tuilook can no longer freeze when it is handed many commands while a slow sync
  is reporting back.
- An error from a sync no longer lets you press save again on an appointment
  that is still being saved.

## [0.1.4] - 2026-11-01

### Added

- Attachments: the files attached to a message are listed under its subject.
  `s`, which the help bar then shows, saves them to your Downloads folder,
  asking which when there are several, without overwriting files already
  there. While writing, `Ctrl-A` picks a file to attach in a file picker; `Tab`
  to the attached files and `d` takes one off. Files of up to 150 MB can be
  sent.

## [0.1.3] - 2026-10-31

### Added

- Calendar: `C` shows the calendar of the account you are looking at, day by
  day from a week ago to three months ahead. It opens on today and works
  offline from its cache. `Enter` shows an appointment in full. `c` writes a
  new one, `e` changes one and `d` deletes one, inviting or telling anyone
  invited. With several accounts, `Tab` and `Shift-Tab` show the next or
  previous account's calendar. The calendar syncs with your mail. Sign in
  again with `otlk login` to allow calendar access.

## [0.1.2] - 2026-10-30

### Added

- Changing the sender: with several accounts, `Shift-Tab` from `To:` reaches
  `From:` on a new message, where `←` `→` (or `Space`) pick the account it is
  sent from. A signature still at the end of the message changes with it.
- Line numbers in the reading pane and in the body of a message or signature
  being written, as Vim's hybrid line numbers: the cursor's line shows its
  number and the others how far they are from it, to read counts such as `5j`
  off.
- Pinned mail: `p` pins the marked (or selected) messages, or unpins them.
  Pinned mail sits in its own group above Today, however old it is, shows a
  📌 after the sender, and pins sync with Outlook.com both ways.
- Flagged mail: `F` or `Insert` flags the marked (or selected) messages for
  follow-up, or clears their flags. Flagged mail shows a red ⚑ after the
  sender, left of any pin, and flags sync with Outlook.com both ways.

### Changed

- Typing a folder's name, the folder to move mail to or a search moves a
  cursor with `←` `→` `Home` `End`, and `Delete` deletes under it, as in the
  fields of a message being written.

### Fixed

- Typing a folder's name or the folder to move mail to shows the same bar
  cursor as typing a search.
- `otlk --demo` has long folders to scroll through: forty newsletters in the
  personal inbox and a hundred spam mails in Junk Email.

## [0.1.1] - 2026-10-29

### Added

- Folders: `a` in the folder pane makes a new folder inside the selected one,
  `A` makes a top-level one, and `F2` renames the selected folder.
- Moving mail: `m` moves the marked (or selected) messages to another folder
  of the same account, picked from a list that narrows as you type.
- The reading pane has a Vim normal mode: a cursor, shown while the pane is
  focused, moves with `h` `j` `k` `l` `w` `b` `e` `0` `$` `gg` `G` and the
  paging keys, and the pane scrolls to follow it.
- Copying from a message: `v` in the reading pane picks text from the cursor
  with Vim's visual mode, `V` picks whole lines, and `y` copies them to the
  clipboard through the terminal (OSC 52). `yy`, `yw` and `y$` copy without
  picking first. What is copied is put with `p` or `P` while writing a
  message or a signature, and text yanked while writing is kept for the next
  message too.
- Install scripts: `curl -fsSL https://christianhelle.com/tuilook/install | bash`
  on macOS and Linux, and `irm https://christianhelle.com/tuilook/install.ps1 | iex`
  on Windows. Both install the latest release, or the one `VERSION` / `-Version`
  pins.
- Release builds for Linux and Windows on ARM64.
- An application icon, shown on `otlk.exe` on Windows and atop the README.
- Search: `/` searches every folder of every account as you type, matching
  subject, sender, preview and the text of messages opened before. Results
  show the folder each message is in, and can be read, answered and deleted
  like any folder's.
- Signatures: `S` writes a signature for the account being looked at. New
  messages, replies and forwards from that account start with it, ready to
  edit before sending.
- An Unread section in the folder pane, between Favorites and the accounts. It
  lists each account's folders that have unread mail, leaving out Junk Email
  and Deleted Items, and picking one shows only its unread messages. Mail read
  there stays in the list until the folder is picked again or `F5` is pressed.
- Deleting folders: `d` in the folder pane moves the selected folder and
  everything in it to Deleted Items, and `D` deletes it for good, after asking.
  Outlook's own folders cannot be deleted.
- Date groups in the message list, as in Outlook: Today, Yesterday, This Week,
  Last Week, This Month, Last Month and Older, each under a header with its
  count. `←` folds a group, `→`, `Enter` or a click on its header unfolds it,
  and folded groups stay folded in every folder and across restarts.
- `→` and `←` in the reading pane show the next or previous mail, zoomed or
  not, past date headers and folded groups.

### Changed

- Read mail is dimmed and unread subjects are bold, so unread mail stands out
  in the message list.

### Fixed

- `gg` moves to the top in visual mode while writing, instead of doing
  nothing.
- Mail older than 90 days can be read. Sync still reaches back 90 days, but
  moving to the end of the message list, or picking a folder that shows
  nothing, fetches the next page of older mail while the folder holds more. A
  folder in the Unread section whose unread mail is all older, which showed an
  empty list, now shows it.
- Accounts folded in the folder pane, in either section, stay folded the next
  time tuilook starts, just as expanded and collapsed folders do.
- A message read, flagged or otherwise changed outside tuilook no longer loses
  its subject, sender and date on the next sync and drops to the bottom of
  its folder. Messages it already blanked are dropped from the cache and
  fetched again on the next sync.

## [0.1.0] - 2026-10-27

### Added

- Terminal mail client for Outlook.com and Microsoft 365, with folder, message
  list and reading panes.
- `otlk login` signs in with a device code and keeps the refresh token in the
  OS keychain; `otlk logout` forgets it. Signs in to personal accounts
  (`consumers`) with tuilook's own app registration by default; `--tenant` and
  `--client-id` (or `TUILOOK_TENANT` and `TUILOOK_CLIENT_ID`) override them.
- `otlk sync` syncs every folder once without the UI, and `otlk --demo`
  browses a built-in sample mailbox without signing in.
- Offline cache in SQLite: the UI shows cached mail at once while folders sync
  in the background with Graph delta queries. Folders deleted on the server
  are dropped from the cache with their messages on the next sync.
- HTML bodies are shown as text, with links as numbered footnotes and images,
  table borders and runs of blank lines left out.
- A message is marked read, in Outlook too, once the reading pane shows it,
  and its folder's unread count goes down.
- Vim-style navigation: `j`/`k`, `gg`/`G`, Home/End, PageUp/PageDown and
  `Ctrl-F`/`Ctrl-B`/`Ctrl-D`/`Ctrl-U`, paging by what fits on screen.
- Folder tree with subfolders collapsed and expanded by `h`/`l` or `←`/`→`.
  Collapsed folders count the unread mail inside them.
- Favorites above the accounts in the folder pane: `*` adds the selected
  folder or takes it out. Favorites with the same name from different accounts
  also show the account, such as `Inbox - me@outlook.com`. Favorites are kept
  between runs.
- `z` zooms the focused pane, and `b` hides or shows the folder pane.
- `?` shows the keys, both while browsing and while writing a message.
- Mark messages with Space, all of them with `Ctrl-A`, and clear the marks
  with Esc.
- `d` moves the marked or selected messages to Deleted Items, and `D` deletes
  them for good, each after asking.
- Write (`c`), reply (`r`), reply to all (`R`) and forward (`f`) in a compose
  screen with To, Cc and Subject fields and a body edited vim style, sent
  with `Ctrl-S`. Replies and forwards quote the original the way Outlook
  does, and characters typed with AltGr work in every field.
- Mail is checked every minute, and again shortly after sending so the sent
  message shows up. `--sync-every <seconds>` (or `TUILOOK_SYNC_EVERY`)
  changes how often, and `0` turns it off. F5 or `Ctrl-R` syncs at once and
  says when mail is up to date.
- Mouse support: click to focus a pane and select a folder or message, and
  scroll with the wheel.
- Picks up where the last session left off: the selected folder and message,
  the focused pane, zoom, hidden folders and expanded folders.
- Status bar messages make way for the key hints again after a few seconds.
- Safeguards against Outlook.com blocking an account for sending in bursts:
  tuilook asks before sending a fourth message within ten minutes, and if
  Outlook.com does block sending, explains how to unblock the account and
  keeps the message open to send later.
- Every request names tuilook in its User-Agent.
- A README on installing, signing in and using tuilook, with step-by-step
  instructions and links to Microsoft's documentation for registering an app
  and finding the client ID and tenant ID for work or school accounts.
- Several accounts side by side: run `otlk login` again to add one. Each
  account heads its own folders in the folder pane, every account syncs in the
  background, and a message is sent from the account whose folder is open,
  shown on a From line while writing. `otlk accounts` lists the accounts,
  `otlk logout <address>` signs out of one, and `otlk sync` syncs them
  all. Each account remembers its tenant and client ID, and a sign-in from
  before this is moved over on first start.
- Sign-ins too long for one keychain entry, as work and school accounts'
  often are on Windows, are split over several entries.
- `otlk --demo` shows three sample accounts (personal, work and
  university) with dozens of messages in nested folders, and starts on the
  first account's Inbox.

### Changed

- The command is now `otlk`, which is quicker to type; the project is still
  tuilook, so `cargo install` installs it under that name. Sign-ins, the mail
  cache and the `TUILOOK_*` environment variables are unchanged.

### Fixed

- Panes no longer smear across each other in terminals such as WezTerm: mail
  is drawn without the invisible characters (zero-width joiners, soft hyphens,
  variation selectors) that newsletters pad their previews with, and tabs
  show as spaces.

[Unreleased]: https://github.com/christianhelle/tuilook/compare/v0.1.9...HEAD
[0.1.9]: https://github.com/christianhelle/tuilook/compare/v0.1.8...v0.1.9
[0.1.8]: https://github.com/christianhelle/tuilook/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/christianhelle/tuilook/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/christianhelle/tuilook/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/christianhelle/tuilook/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/christianhelle/tuilook/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/christianhelle/tuilook/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/christianhelle/tuilook/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/christianhelle/tuilook/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/christianhelle/tuilook/releases/tag/v0.1.0
