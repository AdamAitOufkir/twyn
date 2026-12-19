//! Clipboard: event-driven change notifications (AddClipboardFormatListener on a
//! message-only window, no polling) plus read/write helpers.

use std::io::Cursor;
use std::sync::OnceLock;

use sha2::{Digest, Sha256};
use tandem_core::protocol::ClipboardContent;
use tokio::sync::mpsc::UnboundedSender;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// Images above this are not synced (raw RGBA size).
const MAX_IMAGE_RGBA: usize = 40 * 1024 * 1024;

static CHANGED: OnceLock<UnboundedSender<()>> = OnceLock::new();

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        if let Some(tx) = CHANGED.get() {
            let _ = tx.send(());
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// Start listening; every clipboard change sends `()` on `tx`.
pub fn watch(tx: UnboundedSender<()>) {
    if CHANGED.set(tx).is_err() {
        return;
    }
    std::thread::Builder::new()
        .name("clipboard-listener".into())
        .spawn(|| unsafe {
            let Ok(hinst) = GetModuleHandleW(None) else { return };
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinst.into(),
                lpszClassName: w!("TandemClipboardListener"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("TandemClipboardListener"),
                w!(""),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hinst.into()),
                None,
            ) else {
                return;
            };
            if AddClipboardFormatListener(hwnd).is_err() {
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .expect("spawn clipboard thread");
}

pub fn content_hash(c: &ClipboardContent) -> [u8; 32] {
    let mut h = Sha256::new();
    match c {
        ClipboardContent::Text(t) => {
            h.update(b"t");
            h.update(t.as_bytes());
        }
        ClipboardContent::Image { data, .. } => {
            h.update(b"i");
            h.update(data);
        }
    }
    h.finalize().into()
}

fn with_clipboard<T>(f: impl Fn(&mut arboard::Clipboard) -> Option<T>) -> Option<T> {
    // Another app may hold the clipboard open for a moment: retry briefly.
    for _ in 0..5 {
        if let Ok(mut c) = arboard::Clipboard::new()
            && let Some(v) = f(&mut c) {
                return Some(v);
            }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    None
}

/// Read the current clipboard as text or PNG.
pub fn read() -> Option<ClipboardContent> {
    if let Some(t) = with_clipboard(|c| c.get_text().ok()).filter(|t| !t.is_empty()) {
        return Some(ClipboardContent::Text(t));
    }
    let img = with_clipboard(|c| c.get_image().ok())?;
    if img.bytes.len() > MAX_IMAGE_RGBA {
        return None;
    }
    let rgba = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned())?;
    let mut png = Vec::new();
    rgba.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(ClipboardContent::Image { mime: "image/png".into(), data: png })
}

pub fn write(c: &ClipboardContent) -> bool {
    match c {
        ClipboardContent::Text(t) => with_clipboard(|c| c.set_text(t.clone()).ok()).is_some(),
        ClipboardContent::Image { data, .. } => {
            let Ok(img) = image::load_from_memory(data) else { return false };
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let raw = rgba.into_raw();
            with_clipboard(|c| {
                c.set_image(arboard::ImageData { width: w as usize, height: h as usize, bytes: raw.clone().into() }).ok()
            })
            .is_some()
        }
    }
}
