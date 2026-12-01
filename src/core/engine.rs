use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
};

use crate::model::{
    AppointmentDraft, AppointmentId, Attachment, BackendError, Draft, Event, FolderId, MailBackend,
    MessageId, Rsvp, WellKnown,
};
use crate::store::Store;
use jiff::Timestamp;
use tokio::sync::mpsc;

use crate::core::{
    attachments::save_attachments,
    calendar::{sync_calendar, sync_calendar_between},
    changes::{Change, Removal, change_messages, move_messages, remove_messages},
    load_body, load_invite, sync_folders, sync_messages,
};

/// What the UI asks core to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Refresh the folder tree, then every folder's messages.
    SyncAll,
    LoadBody(MessageId),
    /// Fetch a page of a folder's mail received at or before `before`, which
    /// sync does not reach, and only unread mail when `unread_only`.
    LoadOlder {
        folder: FolderId,
        before: Timestamp,
        unread_only: bool,
    },
    /// Delete a folder: to Deleted Items, or for good when `permanent`.
    DeleteFolder {
        folder: FolderId,
        permanent: bool,
    },
    /// Make a folder called `name` inside `parent`, or at the top level.
    CreateFolder {
        parent: Option<FolderId>,
        name: String,
    },
    /// Give a folder a new name.
    RenameFolder {
        folder: FolderId,
        name: String,
    },
    /// Delete messages: to Deleted Items, or for good when `permanent`.
    Delete {
        ids: Vec<MessageId>,
        permanent: bool,
    },
    /// Move messages into another folder.
    Move {
        ids: Vec<MessageId>,
        to: FolderId,
    },
    /// Mark a message read, as it is being shown.
    MarkRead(MessageId),
    /// Pin messages to the top of their folders, or unpin them.
    SetPinned {
        ids: Vec<MessageId>,
        pinned: bool,
    },
    /// Flag messages for follow-up, or clear their flags.
    SetFlagged {
        ids: Vec<MessageId>,
        flagged: bool,
    },
    /// Save `attachments` of `message` as files in `dir`.
    SaveAttachments {
        message: MessageId,
        attachments: Vec<Attachment>,
        dir: PathBuf,
    },
    Send(Draft),
    /// Refresh the appointments around today.
    SyncCalendar,
    /// Refresh the appointments from `from` to `to`, wherever that is.
    SyncCalendarBetween {
        from: Timestamp,
        to: Timestamp,
    },
    CreateAppointment(AppointmentDraft),
    /// Change an appointment to be as `draft` has it.
    UpdateAppointment {
        id: AppointmentId,
        draft: AppointmentDraft,
    },
    DeleteAppointment(AppointmentId),
    /// Answer the invite in `message` to the meeting `event`, telling the
    /// organizer when `notify`.
    Respond {
        message: MessageId,
        event: AppointmentId,
        rsvp: Rsvp,
        notify: bool,
    },
}

/// Runs until the UI drops its command sender. Owns every write to `store`.
pub async fn run_engine(
    backend: impl MailBackend,
    mut store: Store,
    commands: mpsc::UnboundedReceiver<Command>,
    events: mpsc::Sender<Event>,
) {
    let mut inbox = Inbox {
        commands,
        waiting: VecDeque::new(),
    };
    while let Some(command) = inbox.next().await {
        let sent = match command {
            Command::SyncAll => match sync_all(&backend, &mut store, &mut inbox, &events).await {
                Ok(()) => events.send(Event::SyncFinished).await,
                gone => gone,
            },
            Command::LoadBody(message) => serve_body(&backend, &mut store, message, &events).await,
            Command::LoadOlder {
                folder,
                before,
                unread_only,
            } => load_older(&backend, &mut store, folder, before, unread_only, &events).await,
            Command::DeleteFolder { folder, permanent } => {
                delete_folder(&backend, &mut store, folder, permanent, &events).await
            }
            Command::CreateFolder { parent, name } => {
                let created = backend.create_folder(parent.as_ref(), &name).await;
                let done = created
                    .map(|()| Event::FolderCreated(name))
                    .map_err(|e| format!("could not create the folder: {e}"));
                folder_changed(&backend, &mut store, done, &events).await
            }
            Command::RenameFolder { folder, name } => {
                let renamed = backend.rename_folder(&folder, &name).await;
                let done = renamed
                    .map(|()| Event::FolderRenamed { folder, name })
                    .map_err(|e| format!("could not rename the folder: {e}"));
                folder_changed(&backend, &mut store, done, &events).await
            }
            Command::Delete { ids, permanent } => {
                let removal = Removal::Delete { permanent };
                remove_messages(&backend, &mut store, &ids, removal, &events)
                    .await
                    .map(|_| ())
            }
            Command::Move { ids, to } => {
                move_messages(&backend, &mut store, &ids, to, &events).await
            }
            Command::MarkRead(message) => {
                let ids = [message];
                change_messages(&backend, &mut store, &ids, Change::Read, &events).await
            }
            Command::SetPinned { ids, pinned } => {
                let change = Change::Pinned(pinned);
                change_messages(&backend, &mut store, &ids, change, &events).await
            }
            Command::SetFlagged { ids, flagged } => {
                let change = Change::Flagged(flagged);
                change_messages(&backend, &mut store, &ids, change, &events).await
            }
            Command::SaveAttachments {
                message,
                attachments,
                dir,
            } => save_attachments(&backend, &message, &attachments, &dir, &events).await,
            Command::Send(draft) => send(&backend, &mut store, &draft, &events).await,
            Command::SyncCalendar => {
                let event = match sync_calendar(&backend, &mut store).await {
                    Ok(()) => Event::CalendarSynced,
                    Err(e) => Event::Error(format!("could not sync the calendar: {e}")),
                };
                events.send(event).await
            }
            Command::SyncCalendarBetween { from, to } => {
                let event = match sync_calendar_between(&backend, &mut store, from, to).await {
                    Ok(()) => Event::CalendarSynced,
                    Err(e) => Event::Error(format!("could not sync the calendar: {e}")),
                };
                events.send(event).await
            }
            Command::CreateAppointment(draft) => {
                let saved = backend.create_appointment(&draft).await;
                appointment_saved(&backend, &mut store, saved, &events).await
            }
            Command::UpdateAppointment { id, draft } => {
                let saved = backend.update_appointment(&id, &draft).await;
                appointment_saved(&backend, &mut store, saved, &events).await
            }
            Command::DeleteAppointment(id) => {
                let deleted = match backend.delete_appointment(&id).await {
                    Ok(()) => store.remove_appointment(&id).map_err(|e| e.to_string()),
                    Err(e) => Err(e.to_string()),
                };
                let event = match deleted {
                    Ok(()) => Event::AppointmentDeleted(id),
                    Err(e) => Event::Error(format!("could not delete the appointment: {e}")),
                };
                events.send(event).await
            }
            Command::Respond {
                message,
                event,
                rsvp,
                notify,
            } => respond(&backend, &mut store, message, &event, rsvp, notify, &events).await,
        };
        if sent.is_err() {
            return; // The UI has gone away.
        }
    }
}

/// The UI's commands, in the order sent, except that a body to show goes
/// first: the reading pane shows only a preview until it comes. Only the
/// latest body asked for is loaded, as the UI shows no other.
struct Inbox {
    commands: mpsc::UnboundedReceiver<Command>,
    /// Commands received but not yet carried out, bodies aside.
    waiting: VecDeque<Command>,
}

impl Inbox {
    /// The next command to carry out, or `None` once the UI has gone.
    async fn next(&mut self) -> Option<Command> {
        if self.waiting.is_empty() {
            let command = self.commands.recv().await?;
            self.waiting.push_back(command);
        }
        match self.body_wanted() {
            Some(message) => Some(Command::LoadBody(message)),
            None => self.waiting.pop_front(),
        }
    }

    /// The latest body asked for and not loaded yet, if any. Takes in what
    /// the UI has sent so far, without waiting for more.
    fn body_wanted(&mut self) -> Option<MessageId> {
        while let Ok(command) = self.commands.try_recv() {
            self.waiting.push_back(command);
        }
        let mut wanted = None;
        self.waiting.retain(|command| match command {
            Command::LoadBody(message) => {
                wanted = Some(message.clone());
                false
            }
            _ => true,
        });
        wanted
    }
}

/// Loads and reports a message's body, then its invite, if it is one.
async fn serve_body(
    backend: &impl MailBackend,
    store: &mut Store,
    message: MessageId,
    events: &mpsc::Sender<Event>,
) -> Result<(), mpsc::error::SendError<Event>> {
    let event = match load_body(backend, store, &message).await {
        Ok((text, attachments)) => Event::BodyLoaded {
            message: message.clone(),
            text,
            attachments,
        },
        Err(e) => Event::BodyFailed {
            message: message.clone(),
            error: e.to_string(),
        },
    };
    events.send(event).await?;
    invite_loaded(backend, store, message, events).await
}

/// Reports the invite `message` is, if it is one. Not knowing is no failure:
/// the message has been shown either way.
async fn invite_loaded(
    backend: &impl MailBackend,
    store: &mut Store,
    message: MessageId,
    events: &mpsc::Sender<Event>,
) -> Result<(), mpsc::error::SendError<Event>> {
    match load_invite(backend, store, &message).await {
        Some(invite) => {
            events
                .send(Event::InviteLoaded {
                    message,
                    invite: Box::new(invite),
                })
                .await
        }
        None => Ok(()),
    }
}

/// Answers an invite and, once the server has it, remembers the answer and
/// syncs the calendar, which the answer may have changed.
async fn respond(
    backend: &impl MailBackend,
    store: &mut Store,
    message: MessageId,
    event: &AppointmentId,
    answer: Rsvp,
    notify: bool,
    events: &mpsc::Sender<Event>,
) -> Result<(), mpsc::error::SendError<Event>> {
    let answered = match backend.respond(event, answer, notify).await {
        Ok(()) => store
            .set_invite_answer(&message, answer)
            .map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    if let Err(e) = answered {
        let error = format!("could not answer the invite: {e}");
        return events.send(Event::Error(error)).await;
    }
    events
        .send(Event::InviteAnswered { message, answer })
        .await?;
    let event = match sync_calendar(backend, store).await {
        Ok(()) => Event::CalendarSynced,
        Err(e) => Event::Error(format!("could not sync the calendar: {e}")),
    };
    events.send(event).await
}

/// Reports a saved appointment, or why it was not, then syncs the calendar
/// so the change shows.
async fn appointment_saved(
    backend: &impl MailBackend,
    store: &mut Store,
    saved: Result<(), BackendError>,
    events: &mpsc::Sender<Event>,
) -> Result<(), mpsc::error::SendError<Event>> {
    if let Err(e) = saved {
        return events.send(Event::AppointmentNotSaved(e.to_string())).await;
    }
    events.send(Event::AppointmentSaved).await?;
    let event = match sync_calendar(backend, store).await {
        Ok(()) => Event::CalendarSynced,
        Err(e) => Event::Error(format!("could not sync the calendar: {e}")),
    };
    events.send(event).await
}

/// Caches a page of a folder's older mail. There is more to fetch only
/// while pages bring mail not cached yet, so a page of mail already cached
/// cannot have the UI ask for the same page forever.
async fn load_older(
    backend: &impl MailBackend,
    store: &mut Store,
    folder: FolderId,
    before: Timestamp,
    unread_only: bool,
    events: &mpsc::Sender<Event>,
) -> Result<(), mpsc::error::SendError<Event>> {
    let fetched = backend.older_messages(&folder, before, unread_only).await;
    let cached = store
        .messages_in(&folder)
        .map(|messages| messages.into_iter().map(|m| m.id).collect::<HashSet<_>>());
    let more = match (fetched, cached) {
        (Ok(page), Ok(cached)) => {
            let new = page.messages.iter().any(|m| !cached.contains(&m.id));
            match store.upsert_messages(&page.messages) {
                Ok(()) => page.more && new,
                Err(e) => {
                    events.send(Event::Error(e.to_string())).await?;
                    false
                }
            }
        }
        (Err(e), _) => {
            let error = format!("could not load older mail: {e}");
            events.send(Event::Error(error)).await?;
            false
        }
        (_, Err(e)) => {
            events.send(Event::Error(e.to_string())).await?;
            false
        }
    };
    events
        .send(Event::OlderLoaded {
            folder,
            unread_only,
            more,
        })
        .await
}

/// Deletes a folder, then refreshes the folder tree so it leaves it, or
/// shows up again under Deleted Items.
async fn delete_folder(
    backend: &impl MailBackend,
    store: &mut Store,
    folder: FolderId,
    permanent: bool,
    events: &mpsc::Sender<Event>,
) -> Result<(), mpsc::error::SendError<Event>> {
    if let Err(e) = backend.delete_folder(&folder, permanent).await {
        let error = format!("could not delete the folder: {e}");
        return events.send(Event::Error(error)).await;
    }
    events.send(Event::FolderDeleted(folder)).await?;
    match sync_folders(backend, store).await {
        Ok(()) => events.send(Event::FoldersSynced).await,
        Err(e) => events.send(Event::Error(e.to_string())).await,
    }
}

/// Reports a change to the folder tree, or why it failed, then refreshes
/// the tree so the change shows.
async fn folder_changed(
    backend: &impl MailBackend,
    store: &mut Store,
    done: Result<Event, String>,
    events: &mpsc::Sender<Event>,
) -> Result<(), mpsc::error::SendError<Event>> {
    match done {
        Ok(event) => events.send(event).await?,
        Err(error) => return events.send(Event::Error(error)).await,
    }
    match sync_folders(backend, store).await {
        Ok(()) => events.send(Event::FoldersSynced).await,
        Err(e) => events.send(Event::Error(e.to_string())).await,
    }
}

/// Sends a message, then syncs Sent Items so it shows there.
async fn send(
    backend: &impl MailBackend,
    store: &mut Store,
    draft: &Draft,
    events: &mpsc::Sender<Event>,
) -> Result<(), mpsc::error::SendError<Event>> {
    match backend.send(draft).await {
        Ok(()) => {}
        Err(BackendError::SendingBlocked(said)) => {
            return events.send(Event::SendBlocked(said)).await;
        }
        Err(e) => return events.send(Event::SendFailed(e.to_string())).await,
    }
    events.send(Event::Sent).await?;
    let sent_items = match store.folders() {
        Ok(folders) => folders
            .into_iter()
            .find(|f| f.well_known == Some(WellKnown::SentItems)),
        Err(e) => return events.send(Event::Error(e.to_string())).await,
    };
    if let Some(folder) = sent_items {
        let event = match sync_messages(backend, store, &folder.id).await {
            Ok(()) => Event::FolderSynced(folder.id),
            Err(e) => Event::Error(e.to_string()),
        };
        events.send(event).await?;
    }
    Ok(())
}

/// Syncs the folder tree, then each folder, loading any body the UI asks
/// for in between so it does not wait for the whole sync.
async fn sync_all(
    backend: &impl MailBackend,
    store: &mut Store,
    inbox: &mut Inbox,
    events: &mpsc::Sender<Event>,
) -> Result<(), mpsc::error::SendError<Event>> {
    if let Err(e) = sync_folders(backend, store).await {
        return events.send(Event::Error(e.to_string())).await;
    }
    events.send(Event::FoldersSynced).await?;
    let folders = match store.folders() {
        Ok(folders) => folders,
        Err(e) => return events.send(Event::Error(e.to_string())).await,
    };
    for folder in folders {
        if let Some(message) = inbox.body_wanted() {
            serve_body(backend, store, message, events).await?;
        }
        let event = match sync_messages(backend, store, &folder.id).await {
            Ok(()) => Event::FolderSynced(folder.id),
            Err(e) => Event::Error(e.to_string()),
        };
        events.send(event).await?;
    }
    Ok(())
}
