//! Application messages, encoded with postcard.
//!
//! Compatibility rule: postcard encodes enum variants by index, so only ever
//! append new variants/fields at the end, and bump `PROTOCOL_VERSION` when an
//! old peer could misread something.

use serde::{Deserialize, Serialize};

use crate::identity::DeviceInfo;
use crate::pairing::WifiDirectCredentials;

/// 2: adds [`Message::Wallpaper`]. Send newer kinds only to a peer whose
/// `Hello` says it understands them (see `Node::peer_protocol`).
pub const PROTOCOL_VERSION: u16 = 2;

pub type TransferId = [u8; 16];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Message {
    /// PC → phone, first message after a successful pairing handshake.
    PairingAccept {
        device: DeviceInfo,
        wifi_direct: Option<WifiDirectCredentials>,
    },
    /// First message of every session, both directions.
    Hello {
        protocol: u16,
        app_version: String,
    },
    Ping {
        nonce: u32,
    },
    Pong {
        nonce: u32,
    },

    /// A notification posted on the sender (phone app notification or PC event).
    Notification(Notification),
    /// The notification was dismissed on the sender; remove it on the receiver.
    NotificationRemoved {
        key: String,
    },
    /// Receiver dismissed it; ask the sender to dismiss the original.
    NotificationDismiss {
        key: String,
    },
    NotificationAction {
        key: String,
        action_id: String,
    },
    NotificationReply {
        key: String,
        action_id: String,
        text: String,
    },

    Clipboard(ClipboardItem),
    File(FileMessage),
    Input(InputEvent),

    /// The sender forgot this pairing.
    Unpair,

    /// Phone status shown on the PC (sent on connect and when it changes).
    Status(DeviceStatus),

    /// Phone → PC, protocol 2+: a small copy of the phone's wallpaper, for the
    /// PC window's background. Empty `data` means "none": forget it.
    Wallpaper(Wallpaper),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wallpaper {
    pub kind: WallpaperKind,
    pub mime: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WallpaperKind {
    Home,
    Lock,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceStatus {
    pub battery_percent: Option<u8>,
    pub charging: bool,
}

impl Message {
    /// Kinds that may be stored by the relay while the peer is offline.
    /// Files, input and images too big for a mail item are live-only.
    pub fn is_mailable(&self) -> bool {
        match self {
            Message::Clipboard(ClipboardItem {
                content: ClipboardContent::Image { data, .. },
                ..
            }) => data.len() + 1024 <= crate::mail::MAX_MAIL_SIZE,
            Message::Notification(_)
            | Message::NotificationRemoved { .. }
            | Message::NotificationDismiss { .. }
            | Message::Clipboard(_)
            | Message::Unpair => true,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notification {
    /// Stable key on the sender (Android `StatusBarNotification.key`).
    pub key: String,
    /// Package name / app identifier.
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub posted_at_ms: u64,
    /// Small PNG app icon, optional (kept small so mail fits).
    pub icon_png: Option<Vec<u8>>,
    pub actions: Vec<NotificationActionDef>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NotificationActionDef {
    pub id: String,
    pub label: String,
    /// True if the action takes free text (messaging "Reply").
    pub is_reply: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipboardItem {
    pub id: [u8; 16],
    pub copied_at_ms: u64,
    pub content: ClipboardContent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClipboardContent {
    Text(String),
    Image { mime: String, data: Vec<u8> },
}

/// File transfer. Flow: Offer → Accept(resume_from) → Chunk… (sender keeps at
/// most a window of un-acked bytes in flight; receiver sends Ack) → Complete
/// (SHA-256 of the whole file) → Verified. A dropped connection resumes with a
/// new Offer of the same id and Accept{resume_from = bytes already on disk}.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FileMessage {
    Offer {
        id: TransferId,
        name: String,
        size: u64,
        mime: Option<String>,
        modified_ms: Option<u64>,
    },
    Accept {
        id: TransferId,
        resume_from: u64,
    },
    Reject {
        id: TransferId,
        reason: String,
    },
    Chunk {
        id: TransferId,
        offset: u64,
        data: Vec<u8>,
    },
    Ack {
        id: TransferId,
        received: u64,
    },
    Complete {
        id: TransferId,
        sha256: [u8; 32],
    },
    Verified {
        id: TransferId,
        ok: bool,
    },
    Cancel {
        id: TransferId,
        reason: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpecialKey {
    Enter,
    Backspace,
    Delete,
    Tab,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Space,
    F(u8),
    VolumeUp,
    VolumeDown,
    Mute,
    PlayPause,
    NextTrack,
    PrevTrack,
}

/// Modifier bit flags for [`InputEvent::Key`].
pub mod modifiers {
    pub const SHIFT: u8 = 1;
    pub const CTRL: u8 = 2;
    pub const ALT: u8 = 4;
    pub const META: u8 = 8;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum InputEvent {
    /// Relative pointer motion in device-independent pixels.
    Move {
        dx: f32,
        dy: f32,
    },
    Scroll {
        dx: f32,
        dy: f32,
    },
    Button {
        button: MouseButton,
        pressed: bool,
    },
    Click {
        button: MouseButton,
        count: u8,
    },
    Key {
        key: SpecialKey,
        modifiers: u8,
    },
    Text(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_events_are_tiny() {
        let m = Message::Input(InputEvent::Move { dx: 3.5, dy: -1.0 });
        let bytes = postcard::to_allocvec(&m).unwrap();
        assert!(bytes.len() <= 10, "move event is {} bytes", bytes.len());
        assert_eq!(postcard::from_bytes::<Message>(&bytes).unwrap(), m);
    }

    #[test]
    fn mailable_kinds() {
        assert!(Message::Unpair.is_mailable());
        assert!(!Message::Input(InputEvent::Text("x".into())).is_mailable());
        assert!(
            !Message::File(FileMessage::Cancel {
                id: [0; 16],
                reason: String::new()
            })
            .is_mailable()
        );
        let img = |n: usize| {
            Message::Clipboard(ClipboardItem {
                id: [0; 16],
                copied_at_ms: 0,
                content: ClipboardContent::Image {
                    mime: "image/png".into(),
                    data: vec![0; n],
                },
            })
        };
        assert!(
            img(10_000).is_mailable(),
            "a small image fits in a mail item"
        );
        assert!(!img(3_000_000).is_mailable(), "a screenshot must go live");
    }
}
