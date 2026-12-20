import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const api = {
  state: () => invoke("get_state"),
  beginPairing: () => invoke("begin_pairing"),
  cancelPairing: () => invoke("cancel_pairing"),
  sendClipboard: () => invoke("send_clipboard"),
  sendFiles: (paths) => invoke("send_files", { paths }),
  cancelTransfer: (id) => invoke("cancel_transfer", { id }),
  history: (query, kind, limit) => invoke("history", { query, kind, limit }),
  historyDelete: (id) => invoke("history_delete", { id }),
  historyClear: () => invoke("history_clear"),
  copyText: (text) => invoke("copy_text", { text }),
  openPath: (path) => invoke("open_path", { path }),
  revealPath: (path) => invoke("reveal_path", { path }),
  saveSettings: (settings) => invoke("save_settings", { settings }),
  unpair: (id) => invoke("unpair", { id }),
  notificationAct: (key, actionId, text) => invoke("notification_act", { key, actionId, text }),
  syncNow: () => invoke("sync_now"),
  checkRelay: (url) => invoke("check_relay", { url }),
  openLink: (url) => invoke("open_link", { url }),
  on: listen,
};

// The GitHub repository this build comes from. Forks: change it here, in
// tauri.conf.json (updater endpoint) and in apps/android/gradle.properties.
export const REPO = "AdamAitOufkir/twyn";
export const RELAY_DEPLOY_URL = `https://deploy.workers.cloudflare.com/?url=https://github.com/${REPO}/tree/main/relay`;
export const RELAY_HELP_URL = `https://github.com/${REPO}#away-from-home-setup`;

// Image previews come from the app's own thumb:// protocol (Windows serves it
// as http://thumb.localhost). The browser caches them, and only rows on screen load.
export function thumbSrc(kind, key) {
  if (window.__twynThumb) return window.__twynThumb(kind, key);
  return `http://thumb.localhost/${kind}/${encodeURIComponent(key)}`;
}

// The phone's wallpaper as the PC stored it; `version` changes with each new picture.
export function wallSrc(which, version) {
  const u = thumbSrc("w", which);
  return u.startsWith("http") ? `${u}?v=${version}` : u;
}

export function size(n) {
  if (n >= 1 << 30) return (n / (1 << 30)).toFixed(1) + " GB";
  if (n >= 1 << 20) return (n / (1 << 20)).toFixed(1) + " MB";
  if (n >= 1 << 10) return Math.round(n / 1024) + " KB";
  return n + " B";
}

// "From Galaxy S26 · 2 MB". The stored detail repeats the direction ("Received · 2 MB",
// "Clipboard from Galaxy S26"), so that part is left out.
export function historyLine(it) {
  const who = `${it.incoming ? "From" : "To"} ${it.peer}`;
  const detail = it.kind === "Clipboard" ? "" : it.detail.replace(/^(Received|Sent) · /, "");
  return detail ? `${who} · ${detail}` : who;
}

export function ago(ms) {
  const s = Math.max(0, (Date.now() - ms) / 1000);
  if (s < 50) return "now";
  if (s < 3600) return Math.round(s / 60) + " min";
  if (s < 86400) return Math.round(s / 3600) + " h";
  return new Date(ms).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export function linkText(peer) {
  if (!peer) return "";
  if (peer.state === "connected") return peer.path === "relay" ? "Connected · over the internet" : "Connected · same network";
  if (peer.state === "connecting") return "Connecting…";
  return "Not reachable right now";
}
