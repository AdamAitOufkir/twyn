// Twyn relay: one Durable Object per paired couple ("room").
//
// The relay never sees plaintext. It forwards Noise frames between two live
// sockets and stores sealed mail for a peer that is offline. Sockets use the
// WebSocket Hibernation API, and "ping" text frames are answered by the
// runtime without waking the object, so idle connections cost nothing.
//
// Wire format (binary WebSocket messages, first byte = kind):
//   client -> relay  0x01 LIVE  | noise frame
//                    0x02 MAIL  | id(16) | sealed envelope
//                    0x03 ACK   | id(16)            (mail received, delete it)
//                    0x04 PUSH  | utf-8 push token  (stored for a future FCM wake-up)
//   relay -> client  0x01 LIVE  | noise frame
//                    0x02 MAIL  | id(16) | sealed envelope
//                    0x10 PRESENCE | 0/1           (is the peer connected?)
//                    0x11 STORED | id(16)          (relay accepted your mail)
//                    0x1f ERROR | utf-8 reason

import { DurableObject } from "cloudflare:workers";

export interface Env {
  ROOMS: DurableObjectNamespace<Room>;
}

const C_LIVE = 0x01, C_MAIL = 0x02, C_ACK = 0x03, C_PUSH = 0x04;
const S_LIVE = 0x01, S_MAIL = 0x02, S_PRESENCE = 0x10, S_STORED = 0x11, S_ERROR = 0x1f;

const MAX_MAIL_BYTES = 64 * 1024;
const MAX_MAIL_PER_SENDER = 500;
const MAIL_TTL_MS = 7 * 24 * 3600 * 1000;
const ROOM_RE = /^\/v1\/rooms\/([0-9a-f]{64})$/;
const DEVICE_RE = /^[0-9a-f]{32}$/;

export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    const url = new URL(req.url);
    if (url.pathname === "/") return new Response("twyn relay\n");
    const m = url.pathname.match(ROOM_RE);
    if (!m) return new Response("not found\n", { status: 404 });
    if (req.headers.get("Upgrade")?.toLowerCase() !== "websocket") {
      return new Response("expected a websocket\n", { status: 426 });
    }
    if (!DEVICE_RE.test(url.searchParams.get("device") ?? "")) {
      return new Response("bad device id\n", { status: 400 });
    }
    return env.ROOMS.get(env.ROOMS.idFromName(m[1])).fetch(req);
  },
} satisfies ExportedHandler<Env>;

const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
const unhex = (s: string) => new Uint8Array(s.match(/../g)!.map((h) => parseInt(h, 16)));

function frame(kind: number, ...parts: Uint8Array[]): Uint8Array {
  const len = parts.reduce((n, p) => n + p.length, 1);
  const out = new Uint8Array(len);
  out[0] = kind;
  let o = 1;
  for (const p of parts) {
    out.set(p, o);
    o += p.length;
  }
  return out;
}

const text = (s: string) => new TextEncoder().encode(s);

export class Room extends DurableObject<Env> {
  private sql: SqlStorage;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    this.sql.exec(`CREATE TABLE IF NOT EXISTS mail (
      id TEXT PRIMARY KEY, sender TEXT NOT NULL, ts INTEGER NOT NULL, data BLOB NOT NULL)`);
    this.sql.exec(`CREATE TABLE IF NOT EXISTS devices (
      id TEXT PRIMARY KEY, push_token TEXT, last_seen INTEGER NOT NULL)`);
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));
  }

  async fetch(req: Request): Promise<Response> {
    const device = new URL(req.url).searchParams.get("device")!;
    const known = this.sql.exec<{ id: string }>("SELECT id FROM devices").toArray().map((r) => r.id);
    if (!known.includes(device)) {
      // A room belongs to exactly one pair of devices.
      if (known.length >= 2) return new Response("room full\n", { status: 403 });
      this.sql.exec("INSERT INTO devices (id, last_seen) VALUES (?, ?)", device, Date.now());
    }
    // A device reconnecting (new network) replaces its old socket.
    for (const old of this.ctx.getWebSockets(device)) {
      try { old.close(4000, "replaced"); } catch {}
    }

    const [client, server] = Object.values(new WebSocketPair());
    this.ctx.acceptWebSocket(server, [device]);

    const peer = this.peerOf(device);
    if (peer) peer.send(frame(S_PRESENCE, new Uint8Array([1])));
    server.send(frame(S_PRESENCE, new Uint8Array([peer ? 1 : 0])));
    this.deliverMail(server, device);

    if ((await this.ctx.storage.getAlarm()) === null) {
      await this.ctx.storage.setAlarm(Date.now() + 24 * 3600 * 1000);
    }
    return new Response(null, { status: 101, webSocket: client });
  }

  private deviceOf(ws: WebSocket): string {
    return this.ctx.getTags(ws)[0];
  }

  private openSockets(device?: string): WebSocket[] {
    return this.ctx.getWebSockets(device).filter((ws) => ws.readyState === WebSocket.OPEN);
  }

  private peerOf(device: string): WebSocket | undefined {
    return this.openSockets().find((ws) => this.deviceOf(ws) !== device);
  }

  private deliverMail(ws: WebSocket, device: string) {
    const rows = this.sql
      .exec<{ id: string; data: ArrayBuffer }>(
        "SELECT id, data FROM mail WHERE sender != ? AND ts > ? ORDER BY ts",
        device,
        Date.now() - MAIL_TTL_MS,
      )
      .toArray();
    for (const r of rows) ws.send(frame(S_MAIL, unhex(r.id), new Uint8Array(r.data)));
  }

  async webSocketMessage(ws: WebSocket, msg: string | ArrayBuffer) {
    if (typeof msg === "string") return; // "ping" is answered by the runtime
    const b = new Uint8Array(msg);
    if (b.length === 0) return;
    const me = this.deviceOf(ws);

    switch (b[0]) {
      case C_LIVE: {
        const peer = this.peerOf(me);
        if (peer) peer.send(frame(S_LIVE, b.subarray(1)));
        else ws.send(frame(S_PRESENCE, new Uint8Array([0])));
        break;
      }
      case C_MAIL: {
        if (b.length < 17 || b.length - 17 > MAX_MAIL_BYTES) {
          ws.send(frame(S_ERROR, text("mail too large")));
          break;
        }
        const idBytes = b.subarray(1, 17);
        const id = hex(idBytes);
        const data = b.slice(17);
        this.sql.exec(
          "INSERT OR IGNORE INTO mail (id, sender, ts, data) VALUES (?, ?, ?, ?)",
          id, me, Date.now(), data.buffer,
        );
        // Keep only the newest MAX_MAIL_PER_SENDER items from this sender.
        this.sql.exec(
          `DELETE FROM mail WHERE sender = ? AND id NOT IN
             (SELECT id FROM mail WHERE sender = ? ORDER BY ts DESC LIMIT ?)`,
          me, me, MAX_MAIL_PER_SENDER,
        );
        ws.send(frame(S_STORED, idBytes));
        const peer = this.peerOf(me);
        if (peer) peer.send(frame(S_MAIL, idBytes, data));
        // else: when FCM is configured, wake the peer here (see README).
        break;
      }
      case C_ACK: {
        if (b.length !== 17) break;
        this.sql.exec("DELETE FROM mail WHERE id = ? AND sender != ?", hex(b.subarray(1, 17)), me);
        break;
      }
      case C_PUSH: {
        const token = new TextDecoder().decode(b.subarray(1)).slice(0, 4096);
        this.sql.exec("UPDATE devices SET push_token = ? WHERE id = ?", token, me);
        break;
      }
      default:
        ws.send(frame(S_ERROR, text("unknown kind")));
    }
  }

  async webSocketClose(ws: WebSocket, _code: number, _reason: string, _clean: boolean) {
    const me = this.deviceOf(ws);
    this.sql.exec("UPDATE devices SET last_seen = ? WHERE id = ?", Date.now(), me);
    try { ws.close(1000, "bye"); } catch {}
    if (this.openSockets(me).length === 0) {
      this.peerOf(me)?.send(frame(S_PRESENCE, new Uint8Array([0])));
    }
  }

  async webSocketError(ws: WebSocket) {
    await this.webSocketClose(ws, 1011, "error", false);
  }

  async alarm() {
    this.sql.exec("DELETE FROM mail WHERE ts < ?", Date.now() - MAIL_TTL_MS);
    const left = this.sql.exec<{ n: number }>("SELECT COUNT(*) AS n FROM mail").one().n;
    if (left > 0 || this.openSockets().length > 0) {
      await this.ctx.storage.setAlarm(Date.now() + 24 * 3600 * 1000);
    }
  }
}
