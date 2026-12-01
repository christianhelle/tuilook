use std::path::PathBuf;

use crate::model::{AppointmentId, Attachment, FolderId, Invite, MessageId, Rsvp};

/// Something the user asked for. The UI applies it to its own state and
/// forwards anything that needs IO to core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    FocusNextPane,
    FocusPrevPane,
    SelectNext,
    SelectPrev,
    PageDown,
    PageUp,
    HalfPageDown,
    HalfPageUp,
    Top,
    Bottom,
    Open,
    /// Open the web address under the reading pane's cursor in a browser.
    OpenUrl,
    /// Show the selected folder's subfolders, or go into them.
    Expand,
    /// Hide the selected folder's subfolders, or go up to its parent.
    Collapse,
    /// Add the selected folder to the favorites, or take it out.
    ToggleFavorite,
    Quit,
    /// Fill the screen with the focused pane, or show every pane again.
    ToggleZoom,
    /// Hide or show the folder pane.
    ToggleFolders,
    /// Put the reading pane below the message list, or back right of it.
    ToggleReaderPlace,
    /// Mark or unmark the selected message, then move down.
    ToggleMark,
    MarkAll,
    ClearMarks,
    /// Pin the marked or selected messages to the top of the list, or unpin
    /// them when they all are.
    TogglePin,
    /// Flag the marked or selected messages for follow-up, or clear their
    /// flags when they all are flagged.
    ToggleFlag,
    /// Move the marked or selected messages, or in the folder pane the
    /// selected folder, to Deleted Items, after asking.
    Delete,
    /// Delete the marked or selected messages, or the selected folder, for
    /// good, after asking.
    DeletePermanently,
    /// Make a folder inside the selected one, after asking its name.
    AddFolder,
    /// Make a top-level folder in the selected folder's account, after
    /// asking its name.
    AddTopFolder,
    /// Give the selected folder a new name.
    RenameFolder,
    /// Move the marked or selected messages to a folder picked next.
    Move,
    /// Sync every folder now.
    Refresh,
    /// Show the keys until the next key press.
    Help,
    /// Write a new message.
    Compose,
    /// Write the signature of the account being looked at.
    EditSignature,
    /// Replace tuilook with its latest release, after asking.
    Update,
    /// Answer the selected message's sender.
    Reply,
    /// Answer the sender and everyone else on the selected message.
    ReplyAll,
    Forward,
    /// Save the selected message's attached files, asking which when
    /// there are several.
    SaveAttachments,
    /// Answer the invite in the selected message, asking how.
    RespondToInvite,
    /// Search every cached folder.
    Search,
    /// Show the calendar of the account being looked at.
    Calendar,
    /// Add, sign in again, move or remove accounts.
    ManageAccounts,
}

/// Something core tells the UI happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The folder tree in the store changed.
    FoldersSynced,
    /// A folder's messages in the store changed.
    FolderSynced(FolderId),
    /// A sync of every folder is done, whether or not each folder made it.
    SyncFinished,
    BodyLoaded {
        message: MessageId,
        text: String,
        attachments: Vec<Attachment>,
    },
    /// The body of `message` could not be loaded, and why.
    BodyFailed {
        message: MessageId,
        error: String,
    },
    /// The message whose body was just loaded is this invite.
    InviteLoaded {
        message: MessageId,
        invite: Box<Invite>,
    },
    /// The invite in this message was answered. The calendar is synced right
    /// after.
    InviteAnswered {
        message: MessageId,
        answer: Rsvp,
    },
    /// A page of a folder's older mail is in the store; `more` says whether
    /// there is older mail still to fetch.
    OlderLoaded {
        folder: FolderId,
        unread_only: bool,
        more: bool,
    },
    /// The folder was deleted. The folder tree is synced right after.
    FolderDeleted(FolderId),
    /// A folder called this was made. The folder tree is synced right after.
    FolderCreated(String),
    /// The folder was given a new name. The folder tree is synced right
    /// after.
    FolderRenamed {
        folder: FolderId,
        name: String,
    },
    /// These messages were deleted and are gone from the store.
    MessagesDeleted(Vec<MessageId>),
    /// These messages were moved to the folder and are gone from the store
    /// until it syncs, which follows.
    MessagesMoved {
        ids: Vec<MessageId>,
        to: FolderId,
    },
    /// An attached file was saved here.
    AttachmentSaved(PathBuf),
    Sent,
    /// The message being sent was not; it is still open to try again.
    SendFailed(String),
    /// The account is blocked from sending; holds what the service said.
    SendBlocked(String),
    /// The calendar's appointments in the store changed.
    CalendarSynced,
    /// An appointment was saved. The calendar is synced right after.
    AppointmentSaved,
    /// The appointment was deleted and is gone from the store.
    AppointmentDeleted(AppointmentId),
    /// The appointment being saved was not, and why.
    AppointmentNotSaved(String),
    Error(String),
}

#[cfg(test)]
mod tests {
    use super::Event;
    use std::mem::size_of;
    use tokio::sync::mpsc::error::SendError;

    #[test]
    fn event_send_errors_stay_below_clippys_large_error_threshold() {
        assert!(size_of::<SendError<Event>>() < 128);
    }
}
