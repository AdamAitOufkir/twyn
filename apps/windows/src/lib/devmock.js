// Fake backend for working on the window in a normal browser: `npm run dev`,
// then open http://localhost:5174. Only loaded in development, outside Tauri.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";

const now = Date.now();
const min = 60_000;

// A tiny gradient "photo" so image previews have something to show.
function fakeThumb(hue) {
  const c = document.createElement("canvas");
  c.width = c.height = 96;
  const g = c.getContext("2d");
  const grad = g.createLinearGradient(0, 0, 96, 96);
  grad.addColorStop(0, `hsl(${hue} 70% 60%)`);
  grad.addColorStop(1, `hsl(${hue + 60} 70% 35%)`);
  g.fillStyle = grad;
  g.fillRect(0, 0, 96, 96);
  g.fillStyle = "rgb(255 255 255 / 0.35)";
  g.beginPath();
  g.arc(64, 30, 12, 0, 7);
  g.fill();
  return c.toDataURL("image/jpeg", 0.7);
}

// A stand-in phone wallpaper. ?wall=light gives a near-white one (the hard case for
// white text), ?wall=none none at all.
function fakeWallpaper(light) {
  const c = document.createElement("canvas");
  c.width = 540;
  c.height = 1170;
  const g = c.getContext("2d");
  const sky = g.createLinearGradient(0, 0, 0, 1170);
  if (light) {
    sky.addColorStop(0, "#F4F8FC");
    sky.addColorStop(1, "#FFFFFF");
  } else {
    sky.addColorStop(0, "#14233F");
    sky.addColorStop(0.5, "#5E3C6E");
    sky.addColorStop(1, "#E39A6B");
  }
  g.fillStyle = sky;
  g.fillRect(0, 0, 540, 1170);
  g.fillStyle = light ? "#DDE7F1" : "#2A1F3D";
  g.beginPath();
  g.moveTo(0, 900);
  g.quadraticCurveTo(270, 760, 540, 880);
  g.lineTo(540, 1170);
  g.lineTo(0, 1170);
  g.fill();
  return c.toDataURL("image/jpeg", 0.8);
}
const wallMode = new URLSearchParams(location.search).get("wall");

const settings = {
  device_name: "Desktop PC",
  download_dir: "C:\\Users\\you\\Downloads\\Twyn",
  start_at_login: true,
  clipboard_auto: true,
  screenshots: true,
  mirror_notifications: true,
  history_days: 30,
  relay_url: "",
  wifi_direct: true,
  theme: new URLSearchParams(location.search).get("theme") ?? "dark",
  wallpaper_source: "lock",
  wallpaper_auto_color: wallMode === "light",
  wallpaper_style: new URLSearchParams(location.search).get("style") ?? "muted",
};

const view = {
  app_name: "Twyn",
  version: "0.1.0-dev",
  updates: false,
  me: "Desktop PC",
  lan_port: 47100,
  hotspot: "On",
  settings,
  phone_status: { battery_percent: 76, charging: true },
  wallpapers:
    wallMode === "none"
      ? {}
      : wallMode === "light"
        ? { lock: { bright: 0.99, tint: "#78AEF5", version: 1 } }
        : { lock: { bright: 0.46, tint: "#E9A07A", version: 1 }, home: { bright: 0.4, tint: "#6FC7B6", version: 1 } },
  peers: [{ id: "p1", name: "Galaxy S26 Ultra", state: "connected", path: "lan" }],
  transfers: [
    { id: "t1", name: "Screenshot_20261219_201455.png", incoming: true, state: "active", size: 2_400_000, done: 1_500_000, peer: "Galaxy S26 Ultra", thumb: fakeThumb(200) },
    { id: "t2", name: "IMG_20261219_181002.jpg", incoming: true, state: "done", size: 3_800_000, done: 3_800_000, peer: "Galaxy S26 Ultra", location: "C:\\x.jpg", thumb: fakeThumb(20) },
    { id: "t3", name: "Quarterly report.pdf", incoming: false, state: "done", size: 820_000, done: 820_000, peer: "Galaxy S26 Ultra", location: "C:\\r.pdf" },
    { id: "t4", name: "big-video.mp4", incoming: false, state: "failed", size: 1, done: 0, error: "Phone went offline" },
  ],
  notifications: [
    { key: "n1", peer: "p1", app_name: "Messages", title: "Sam", body: "Are you coming tonight?", posted_at_ms: now - 2 * min, actions: [["reply", "Reply", true], ["read", "Mark as read", false]] },
    { key: "n2", peer: "p1", app_name: "Calendar", title: "Dentist", body: "Tomorrow at 9:30", posted_at_ms: now - 40 * min, actions: [] },
  ],
};

const wallImg = fakeWallpaper(wallMode === "light");
const thumbs = { w: { lock: wallImg, home: wallImg }, f: { "C:\\x.jpg": fakeThumb(20) }, h: { 1: fakeThumb(200), 3: fakeThumb(280), 5: fakeThumb(20) } };
window.__twynThumb = (kind, key) => thumbs[kind][key] ?? "";
for (const t of view.transfers) t.preview = !!t.thumb && t.state === "done";

const history = [
  { id: 1, kind: "File", title: "Screenshot_20261219_201455.png", detail: "Receiving · 2.4 MB", incoming: true, peer: "Galaxy S26 Ultra", at_ms: now - 3 * min, payload: "C:\\s.png", thumb: fakeThumb(200) },
  { id: 2, kind: "Clipboard", title: "https://github.com/AdamAitOufkir/twyn", detail: "Text", incoming: false, peer: "Galaxy S26 Ultra", at_ms: now - 9 * min, payload: "https://github.com/AdamAitOufkir/twyn" },
  { id: 3, kind: "Clipboard", title: "Image · 473 KB", detail: "Clipboard from Galaxy S26 Ultra", incoming: true, peer: "Galaxy S26 Ultra", at_ms: now - 30 * min, thumb: fakeThumb(280) },
  { id: 4, kind: "Notification", title: "Sam: Are you coming tonight?", detail: "Messages", incoming: true, peer: "Galaxy S26 Ultra", at_ms: now - 50 * min },
  { id: 5, kind: "File", title: "IMG_20261218_101002.jpg", detail: "Received · 3.6 MB", incoming: true, peer: "Galaxy S26 Ultra", at_ms: now - 26 * 60 * min, payload: "C:\\x.jpg", thumb: fakeThumb(20) },
  { id: 6, kind: "File", title: "Quarterly report.pdf", detail: "Sent · 801 KB", incoming: false, peer: "Galaxy S26 Ultra", at_ms: now - 27 * 60 * min, payload: "C:\\r.pdf" },
];

for (const h of history) h.has_thumb = !!h.thumb;

mockWindows("main");
mockIPC(
  (cmd, args) => {
    switch (cmd) {
      case "get_state": return structuredClone(view);
      case "plugin:window|is_maximized": return false;
      case "save_settings": Object.assign(settings, args.settings); return null;
      case "history": {
        const q = (args.query ?? "").toLowerCase();
        return history.filter((h) => (!args.kind || h.kind === args.kind) && h.title.toLowerCase().includes(q));
      }
      case "check_relay": return new Promise((r) => setTimeout(() => r(args.url), 700));
      case "begin_pairing": return { qr_svg: "<svg viewBox='0 0 10 10'><rect width='10' height='10' fill='#ddd'/></svg>", code: "tandem1:demo", expires_in_s: 300 };
      case "send_clipboard": return "Clipboard sent";
      default: console.debug("mock:", cmd, args); return null;
    }
  },
  { shouldMockEvents: true },
);

// From the console: __link("offline" | "connecting" | "connected"), __unpair(), __paired().
import { emit } from "@tauri-apps/api/event";
const phone = view.peers[0];
window.__link = (state) => { phone.state = state; view.peers = [phone]; return emit("changed"); };
window.__unpair = () => { view.peers = []; return emit("changed"); };
window.__paired = async () => { await window.__link("connected"); return emit("paired", phone.name); };
