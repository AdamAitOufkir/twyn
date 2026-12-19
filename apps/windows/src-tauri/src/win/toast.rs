//! Native Windows toasts with inline reply, action buttons and dismiss sync.
//!
//! The app is unpackaged, so it registers an AppUserModelID under
//! HKCU\Software\Classes\AppUserModelId (name + icon). Activation is handled
//! in-process through the toast's events; the tray service is always running.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sha2::{Digest, Sha256};
use tandem_core::protocol::Notification;
use tokio::sync::mpsc::UnboundedSender;
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::{IPropertyValue, TypedEventHandler};
use windows::UI::Notifications::{
    ToastActivatedEventArgs, ToastDismissalReason, ToastDismissedEventArgs, ToastNotification,
    ToastNotificationManager, ToastNotifier,
};
use windows::core::{HSTRING, IInspectable, Interface};

const GROUP: &str = "phone";

/// What the user did with a toast.
#[derive(Debug, Clone)]
pub enum ToastAction {
    /// Clicked the body: open the app window.
    Open,
    /// Clicked one of the phone's action buttons.
    Action { key: String, action_id: String },
    /// Typed a reply and pressed Send.
    Reply { key: String, action_id: String, text: String },
    /// Swiped away / closed: dismiss it on the phone too.
    Dismissed { key: String },
    OpenFile(String),
    RevealFile(String),
}

pub struct Toasts {
    aumid: String,
    notifier: Option<ToastNotifier>,
    live: Mutex<HashMap<String, ToastNotification>>,
    icon_dir: PathBuf,
    tx: UnboundedSender<ToastAction>,
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => {}
            c => o.push(c),
        }
    }
    o
}

fn tag_for(key: &str) -> String {
    hex::encode(&Sha256::digest(key.as_bytes())[..12])
}

fn file_uri(p: &Path) -> String {
    format!("file:///{}", p.to_string_lossy().replace('\\', "/"))
}

impl Toasts {
    pub fn new(aumid: &str, display_name: &str, icon: &Path, data_dir: &Path, tx: UnboundedSender<ToastAction>) -> Self {
        super::system::register_aumid(aumid, display_name, icon);
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(aumid)).ok();
        let icon_dir = data_dir.join("toast-icons");
        let _ = std::fs::create_dir_all(&icon_dir);
        Self { aumid: aumid.into(), notifier, live: Mutex::new(HashMap::new()), icon_dir, tx }
    }

    fn show_xml(&self, xml: &str, key: Option<&str>, tag: &str) -> windows::core::Result<()> {
        let Some(notifier) = &self.notifier else { return Ok(()) };
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        toast.SetTag(&HSTRING::from(tag))?;
        toast.SetGroup(&HSTRING::from(GROUP))?;

        let tx = self.tx.clone();
        let k = key.map(str::to_string);
        toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, args| {
            let Some(args) = args.as_ref() else { return Ok(()) };
            let a: ToastActivatedEventArgs = args.cast()?;
            let arg = a.Arguments()?.to_string();
            let reply = a
                .UserInput()
                .and_then(|vs| vs.Lookup(&HSTRING::from("reply")))
                .and_then(|v| v.cast::<IPropertyValue>()?.GetString())
                .map(|s| s.to_string())
                .unwrap_or_default();
            let (verb, rest) = arg.split_once('|').unwrap_or((arg.as_str(), ""));
            let action = match (verb, &k) {
                ("reply", Some(key)) if !reply.trim().is_empty() => {
                    ToastAction::Reply { key: key.clone(), action_id: rest.into(), text: reply }
                }
                ("action", Some(key)) => ToastAction::Action { key: key.clone(), action_id: rest.into() },
                ("file-open", _) => ToastAction::OpenFile(rest.into()),
                ("file-reveal", _) => ToastAction::RevealFile(rest.into()),
                _ => ToastAction::Open,
            };
            let _ = tx.send(action);
            Ok(())
        }))?;

        if let Some(key) = key {
            let tx = self.tx.clone();
            let k = key.to_string();
            toast.Dismissed(&TypedEventHandler::<ToastNotification, ToastDismissedEventArgs>::new(move |_, args| {
                if let Some(a) = args.as_ref()
                    && a.Reason()? == ToastDismissalReason::UserCanceled {
                        let _ = tx.send(ToastAction::Dismissed { key: k.clone() });
                    }
                Ok(())
            }))?;
            let mut live = self.live.lock().unwrap();
            if live.len() > 200 {
                live.clear();
            }
            live.insert(key.to_string(), toast.clone());
        }
        notifier.Show(&toast)
    }

    /// Show (or update in place) a phone notification.
    pub fn show_notification(&self, n: &Notification, phone: &str) {
        let tag = tag_for(&n.key);
        let mut logo = String::new();
        if let Some(png) = n.icon_png.as_ref().filter(|p| !p.is_empty()) {
            let p = self.icon_dir.join(format!("{}.png", hex::encode(&Sha256::digest(png)[..8])));
            if p.exists() || std::fs::write(&p, png).is_ok() {
                logo = format!(r#"<image placement="appLogoOverride" hint-crop="circle" src="{}"/>"#, esc(&file_uri(&p)));
            }
        }
        let title = if n.title.is_empty() { &n.app_name } else { &n.title };
        let mut actions = String::new();
        // Windows shows at most 5 toast buttons.
        for a in n.actions.iter().take(5) {
            if a.is_reply {
                actions.push_str(r#"<input id="reply" type="text" placeHolderContent="Reply"/>"#);
                actions.push_str(&format!(
                    r#"<action content="Send" arguments="reply|{}" hint-inputId="reply" activationType="foreground"/>"#,
                    esc(&a.id)
                ));
            } else {
                actions.push_str(&format!(
                    r#"<action content="{}" arguments="action|{}" activationType="foreground"/>"#,
                    esc(&a.label),
                    esc(&a.id)
                ));
            }
        }
        let xml = format!(
            r#"<toast launch="open" activationType="foreground"><visual><binding template="ToastGeneric"><text hint-maxLines="1">{}</text><text>{}</text><text placement="attribution">{} · {}</text>{}</binding></visual>{}<audio silent="true"/></toast>"#,
            esc(title),
            esc(&n.body),
            esc(&n.app_name),
            esc(phone),
            logo,
            if actions.is_empty() { String::new() } else { format!("<actions>{actions}</actions>") },
        );
        let _ = self.show_xml(&xml, Some(&n.key), &tag);
    }

    /// The phone cleared a notification: remove ours.
    pub fn remove(&self, key: &str) {
        self.live.lock().unwrap().remove(key);
        if let Ok(h) = ToastNotificationManager::History() {
            let _ = h.RemoveGroupedTagWithId(&HSTRING::from(tag_for(key)), &HSTRING::from(GROUP), &HSTRING::from(&self.aumid));
        }
    }

    /// Simple informational toast (file received, pairing done…).
    pub fn info(&self, title: &str, body: &str, file: Option<&str>) {
        let actions = match file {
            Some(f) => format!(
                r#"<actions><action content="Open" arguments="file-open|{0}"/><action content="Show in folder" arguments="file-reveal|{0}"/></actions>"#,
                esc(f)
            ),
            None => String::new(),
        };
        let launch = file.map(|f| format!("file-open|{}", esc(f))).unwrap_or_else(|| "open".into());
        let xml = format!(
            r#"<toast launch="{launch}"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual>{actions}<audio silent="true"/></toast>"#,
            esc(title),
            esc(body)
        );
        let _ = self.show_xml(&xml, None, &tag_for(&format!("info{title}{body}")));
    }
}
