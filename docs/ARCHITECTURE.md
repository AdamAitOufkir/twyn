# How Twyn works

## Overview

```
            ┌──────────────── tandem-core (Rust, shared) ─────────────────┐
            │ identity · pairing (XXpsk3) · sessions (KK) · protocol      │
            │ sealed mail · connection manager · transfers · history      │
            └──────────┬────────────────────────────────┬─────────────────┘
          UniFFI (JNA) │ crates/tandem-ffi              │ direct crate dependency
        ┌──────────────▼──────────┐        ┌────────────▼──────────────────┐
        │ Android (Kotlin/Compose)│        │ Windows (Tauri 2)             │
        │ connects when needed    │        │ always listening              │
        │ foreground service,     │        │ tray service + Svelte window  │
        │ notification listener,  │        │ (the WebView exists only      │
        │ tile, widget, share     │        │  while the window is open)    │
        └──────────┬──────────────┘        └────────────┬──────────────────┘
                   │ 1. Same network: mDNS + last known address, TCP + Noise KK
                   │ 2. Elsewhere: the user's Cloudflare relay
                   │ 3. No network: the PC hosts a Wi-Fi Direct network
```

The PC is the hub: it always listens. The phone connects when it needs to.

## Choosing a path

The phone tries the PC's last known addresses and an mDNS lookup at the same time, and uses the first one that answers. If none answers and a relay is set up, it uses the relay. When a direct path appears later, for example after a network change, the link moves to it without the user noticing. The apps show one "Connected" state with a small hint: "same network" or "over the internet".

## Encryption

- Each device has a static X25519 key pair.
- The QR code holds the PC's device ID, public key, LAN addresses, relay address and a one-time 256-bit token. The code expires after 5 minutes and works once.
- Pairing uses `Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s` with the token as the pre-shared key. The phone checks the PC's key against the QR code before it reveals its own identity.
- Later connections use `Noise_KK_25519_ChaChaPoly_BLAKE2s`.
- Both devices derive a pair secret from the handshake hash (HKDF-SHA256). The relay room ID and the mailbox key come from it.
- Mail for an offline device is sealed with XChaCha20-Poly1305. The relay only sees room IDs and ciphertext.

## The relay

`relay/src/index.ts` is a Cloudflare Worker with one Durable Object per paired couple ("room").

- WebSocket Hibernation: an idle connection costs nothing.
- Live data is forwarded only while both devices are connected.
- Mail (notifications, clipboard, unpair) is stored in SQLite: up to 500 items per sender, 64 KB each, kept 7 days.
- Files are never stored.

## Files

Files go in 60 KB chunks with a 4 MB window, so a slow receiver slows the sender down. The receiver checks a SHA-256 hash at the end. If the link drops, the transfer resumes from where it stopped once the devices reconnect.

## Battery

- No polling. The apps react to events: network changes, the Windows clipboard listener, the phone's screen turning on.
- The PC sends one keepalive every 4 minutes on the local network.
- Away from home, the phone closes its relay connection after 90 seconds of quiet, unless the app is on screen or a transfer is running.
- The phone's foreground service notification is silent and can be hidden.

See [PROFILING.md](PROFILING.md) for how to measure this.
