//! Windows app: a tray service that owns the connection, plus a window that is
//! created only when opened and destroyed when closed (no idle WebView).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod thumbs;
mod wallpaper;
mod win;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use app::{App, AppView, Settings};
use serde::Serialize;
use tandem_core::{HistoryItem, HistoryKind, now_ms};
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

/// Product name. Change it here, in tauri.conf.json and in the Android strings.
pub const APP_NAME: &str = "Twyn";

type Ctx<'a> = State<'a, Arc<App>>;

pub fn open_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    // Our own title bar (drawn by the page), so the background runs under it.
    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title(APP_NAME)
        .inner_size(1000.0, 680.0)
        .min_inner_size(780.0, 540.0)
        .decorations(false)
        .shadow(true)
        .theme(Some(tauri::Theme::Dark))
        // Shown before the page paints and at the edges while resizing.
        .background_color(tauri::window::Color(28, 28, 31, 255))
        .center()
        .build();
}

// ---- commands -----------------------------------------------------------------

#[tauri::command]
fn get_state(app: Ctx, handle: AppHandle) -> AppView {
    let mut v = app.view();
    v.version = handle.package_info().version.to_string();
    v.updates = updates_enabled(&handle);
    v
}

/// Release builds get the updater public key from CI. Local builds have none,
/// so they never offer an update they couldn't verify.
fn updates_enabled(handle: &AppHandle) -> bool {
    handle
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str())
        .is_some_and(|k| !k.trim().is_empty())
}

/// Checks that a relay address works and returns it cleaned up.
#[tauri::command]
async fn check_relay(url: String) -> Result<String, String> {
    tandem_core::relay::check(&url).await.map_err(|e| match e {
        tandem_core::Error::Relay(m) => m,
        e => e.to_string(),
    })
}

/// Opens a web page in the default browser (https only).
#[tauri::command]
fn open_link(url: String) {
    if url.starts_with("https://") {
        win::system::open_path(&url);
    }
}

#[derive(Serialize)]
struct PairingCode {
    svg: String,
    code: String,
    expires_at_ms: u64,
}

#[tauri::command]
async fn begin_pairing(app: Ctx<'_>) -> Result<PairingCode, String> {
    let node = app.node().ok_or("Still starting, try again in a moment")?;
    let code = node.begin_pairing().await.map_err(|e| e.to_string())?;
    let qr = qrcode::QrCode::with_error_correction_level(code.as_bytes(), qrcode::EcLevel::M)
        .map_err(|e| e.to_string())?;
    let svg = qr
        .render::<qrcode::render::svg::Color>()
        .quiet_zone(true)
        .dark_color(qrcode::render::svg::Color("#0E1014"))
        .light_color(qrcode::render::svg::Color("#FFFFFF"))
        .build();
    Ok(PairingCode {
        svg,
        code,
        expires_at_ms: now_ms() + tandem_core::pairing::PAIRING_TTL.as_millis() as u64,
    })
}

#[tauri::command]
async fn cancel_pairing(app: Ctx<'_>) -> Result<(), String> {
    if let Some(n) = app.node() {
        n.cancel_pairing().await;
    }
    Ok(())
}

#[tauri::command]
async fn send_clipboard(app: Ctx<'_>) -> Result<&'static str, String> {
    app.send_clipboard_now().await
}

#[tauri::command]
fn send_files(app: Ctx, paths: Vec<String>) -> Result<usize, String> {
    app.send_files(paths.into_iter().map(PathBuf::from).collect())
}

#[tauri::command]
fn cancel_transfer(app: Ctx, id: String) {
    if let (Some(n), Ok(b)) = (app.node(), hex::decode(&id))
        && let Ok(id) = b.try_into()
    {
        n.cancel_transfer(id);
    }
}

#[tauri::command]
fn history(
    app: Ctx,
    query: String,
    kind: Option<HistoryKind>,
    limit: Option<u32>,
) -> Result<Vec<HistoryItem>, String> {
    let n = app.node().ok_or("starting")?;
    n.history()
        .list(&query, kind, limit.unwrap_or(200))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn history_delete(app: Ctx, id: i64) -> Result<(), String> {
    let n = app.node().ok_or("starting")?;
    n.history().delete(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn history_clear(app: Ctx) -> Result<(), String> {
    let n = app.node().ok_or("starting")?;
    n.history()
        .prune(now_ms() + 1, 0)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// `/h/<history id>`: a stored history preview. `/f/<url-encoded path>`: a
/// preview of a finished transfer (only files in the transfer list).
fn thumb_response(app: &App, path: &str) -> tauri::http::Response<Vec<u8>> {
    if let Some(id) = path.strip_prefix("/h/").and_then(|s| s.parse::<i64>().ok())
        && let Some(t) = app
            .node()
            .and_then(|n| n.history().thumb(id).ok().flatten())
    {
        return thumbs::jpeg(&t, 3600);
    }
    if let Some(file) = path.strip_prefix("/w/").and_then(|w| wallpaper::path(&app.data_dir, w))
        && let Ok(bytes) = std::fs::read(file)
    {
        return thumbs::jpeg(&bytes, 0);
    }
    if let Some(file) = path.strip_prefix("/f/").and_then(thumbs::percent_decode)
        && app.is_transfer_location(&file)
        && let Some(t) = app.file_thumbs.get_or_make(&file)
    {
        return thumbs::jpeg(&t, 600);
    }
    thumbs::not_found()
}

#[tauri::command]
fn copy_text(text: String) {
    std::thread::spawn(move || {
        win::clipboard::write(&tandem_core::protocol::ClipboardContent::Text(text))
    });
}

#[tauri::command]
fn open_path(path: String) {
    win::system::open_path(&path);
}

#[tauri::command]
fn reveal_path(path: String) {
    win::system::reveal_path(&path);
}

#[tauri::command]
async fn save_settings(app: Ctx<'_>, settings: Settings) -> Result<AppView, String> {
    let app = app.inner().clone();
    if app.save_settings(settings) {
        app.start_node().await?;
    }
    app.changed();
    Ok(app.view())
}

#[tauri::command]
async fn unpair(app: Ctx<'_>, id: String) -> Result<(), String> {
    let n = app.node().ok_or("starting")?;
    let id = tandem_core::DeviceId::from_hex(&id).map_err(|e| e.to_string())?;
    n.unpair(id).await;
    Ok(())
}

/// From the window's notification panel: reply / action / dismiss.
#[tauri::command]
async fn notification_act(
    app: Ctx<'_>,
    key: String,
    action_id: Option<String>,
    text: Option<String>,
) -> Result<(), String> {
    use win::toast::ToastAction as A;
    let act = match (action_id, text) {
        (Some(action_id), Some(text)) => A::Reply {
            key,
            action_id,
            text,
        },
        (Some(action_id), None) => A::Action { key, action_id },
        _ => A::Dismissed { key },
    };
    app.inner().handle_toast(act).await;
    Ok(())
}

#[tauri::command]
async fn sync_now(app: Ctx<'_>) -> Result<(), String> {
    if let Some(n) = app.node() {
        n.network_changed().await;
    }
    Ok(())
}

// ---- tray -----------------------------------------------------------------------

fn tray_icon(connected: bool) -> Image<'static> {
    let bytes: &'static [u8] = if connected {
        include_bytes!("../icons/tray.png")
    } else {
        include_bytes!("../icons/tray-off.png")
    };
    Image::from_bytes(bytes).expect("tray icon")
}

fn pick_and_send(handle: &AppHandle) {
    let h = handle.clone();
    handle
        .dialog()
        .file()
        .set_title("Send files to your phone")
        .pick_files(move |files| {
            let Some(files) = files else { return };
            let paths: Vec<PathBuf> = files
                .into_iter()
                .filter_map(|f| f.into_path().ok())
                .collect();
            let app = h.state::<Arc<App>>();
            if let Err(e) = app.send_files(paths) {
                app.toasts.info("Couldn't send", &e, None);
            }
        });
}

fn setup_tray(handle: &AppHandle, app: &Arc<App>) -> tauri::Result<()> {
    let status = MenuItem::with_id(handle, "status", "Starting…", false, None::<&str>)?;
    let open = MenuItem::with_id(
        handle,
        "open",
        format!("Open {APP_NAME}"),
        true,
        None::<&str>,
    )?;
    let clip = MenuItem::with_id(
        handle,
        "clip",
        "Send clipboard to phone",
        true,
        None::<&str>,
    )?;
    let files = MenuItem::with_id(handle, "files", "Send files…", true, None::<&str>)?;
    let auto = CheckMenuItem::with_id(
        handle,
        "auto",
        "Sync clipboard automatically",
        true,
        app.settings.lock().unwrap().clipboard_auto,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(
        handle,
        "quit",
        format!("Quit {APP_NAME}"),
        true,
        None::<&str>,
    )?;
    let sep = || PredefinedMenuItem::separator(handle);
    let menu = Menu::with_items(
        handle,
        &[
            &status,
            &sep()?,
            &open,
            &clip,
            &files,
            &sep()?,
            &auto,
            &sep()?,
            &quit,
        ],
    )?;

    let tray = TrayIconBuilder::with_id("main")
        .icon(tray_icon(false))
        .tooltip(APP_NAME)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|h, ev| {
            let app = h.state::<Arc<App>>().inner().clone();
            match ev.id().as_ref() {
                "open" => open_window(h),
                "clip" => {
                    tauri::async_runtime::spawn(async move {
                        if let Err(e) = app.send_clipboard_now().await {
                            app.toasts.info("Clipboard not sent", &e, None);
                        }
                    });
                }
                "files" => pick_and_send(h),
                "auto" => {
                    let mut s = app.settings.lock().unwrap().clone();
                    s.clipboard_auto = !s.clipboard_auto;
                    app.save_settings(s);
                    app.changed();
                }
                "quit" => {
                    if let Some(n) = app.node() {
                        n.shutdown();
                    }
                    h.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                open_window(tray.app_handle());
            }
        })
        .build(handle)?;

    *app.on_status.lock().unwrap() = Some(Box::new(move |app: &App| {
        let (line, connected) = app.status_line();
        let _ = status.set_text(&line);
        let _ = auto.set_checked(app.settings.lock().unwrap().clipboard_auto);
        let _ = tray.set_icon(Some(tray_icon(connected)));
        let _ = tray.set_tooltip(Some(format!("{APP_NAME}\n{line}")));
    }));
    Ok(())
}

// ---- startup --------------------------------------------------------------------

fn handle_args(handle: &AppHandle, args: &[String], first_launch: bool) {
    let rest: Vec<&String> = args.iter().skip(1).collect();
    if let Some(i) = rest.iter().position(|a| *a == "--send") {
        let paths: Vec<PathBuf> = rest[i + 1..].iter().map(PathBuf::from).collect();
        let app = handle.state::<Arc<App>>().inner().clone();
        tauri::async_runtime::spawn(async move {
            // On a cold start the node may still be coming up.
            for _ in 0..50 {
                if app.node().is_some() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            match app.send_files(paths) {
                Ok(n) => app.toasts.info(
                    &format!("Sending {n} file{}", if n == 1 { "" } else { "s" }),
                    "Progress is in the app window.",
                    None,
                ),
                Err(e) => app.toasts.info("Couldn't send", &e, None),
            }
        });
        return;
    }
    let background = rest.iter().any(|a| *a == "--background");
    if !(background && first_launch) {
        open_window(handle);
    }
}

fn main() {
    let tauri_app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|h, argv, _cwd| {
            handle_args(h, &argv, false)
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .register_asynchronous_uri_scheme_protocol("thumb", |ctx, req, responder| {
            let app = ctx.app_handle().state::<Arc<App>>().inner().clone();
            let path = req.uri().path().to_string();
            tauri::async_runtime::spawn(async move {
                let res = tokio::task::spawn_blocking(move || thumb_response(&app, &path)).await;
                responder.respond(res.unwrap_or_else(|_| thumbs::not_found()));
            });
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            begin_pairing,
            cancel_pairing,
            send_clipboard,
            send_files,
            cancel_transfer,
            history,
            history_delete,
            history_clear,
            copy_text,
            open_path,
            reveal_path,
            save_settings,
            unpair,
            notification_act,
            sync_now,
            check_relay,
            open_link
        ])
        .setup(|tapp| {
            let handle = tapp.handle().clone();
            let (app, mut toast_rx) = App::new(handle.clone());
            tapp.manage(app.clone());
            setup_tray(&handle, &app)?;

            let s = app.settings.lock().unwrap().clone();
            win::system::set_start_at_login(APP_NAME, s.start_at_login);
            win::system::install_send_to(APP_NAME);

            // Toast clicks/replies.
            let a = app.clone();
            tauri::async_runtime::spawn(async move {
                while let Some(act) = toast_rx.recv().await {
                    a.handle_toast(act).await;
                }
            });

            // Clipboard changes (event-driven), debounced.
            let (ctx, mut crx) = tokio::sync::mpsc::unbounded_channel();
            win::clipboard::watch(ctx);
            let a = app.clone();
            tauri::async_runtime::spawn(async move {
                while crx.recv().await.is_some() {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    while crx.try_recv().is_ok() {}
                    a.on_local_clipboard().await;
                }
            });

            // Network changes → reconnect relay sockets / re-advertise.
            let (ntx, mut nrx) = tokio::sync::mpsc::unbounded_channel();
            let token = win::net::watch_network(ntx);
            let a = app.clone();
            tauri::async_runtime::spawn(async move {
                let _keep = token;
                while nrx.recv().await.is_some() {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    while nrx.try_recv().is_ok() {}
                    if let Some(n) = a.node() {
                        n.network_changed().await;
                    }
                    a.changed();
                }
            });

            let a = app.clone();
            let args: Vec<String> = std::env::args().collect();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = a.start_node().await {
                    a.toasts
                        .info(&format!("{APP_NAME} couldn't start"), &e, None);
                    return;
                }
                let unpaired = a.node().is_some_and(|n| n.peers().is_empty());
                let h = a.handle.clone();
                // First run (nothing paired): always show the window so pairing is one step away.
                let args = if unpaired {
                    vec![args[0].clone()]
                } else {
                    args
                };
                let _ = h
                    .clone()
                    .run_on_main_thread(move || handle_args(&h, &args, true));
            });
            let _ = handle.emit("changed", ());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building app");

    tauri_app.run(|_, event| {
        // Closing the window must not quit: the tray service keeps running.
        if let RunEvent::ExitRequested {
            api, code: None, ..
        } = event
        {
            api.prevent_exit();
        }
    });
}
