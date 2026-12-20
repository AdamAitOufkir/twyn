# Twyn

Twyn connects your Android phone and your Windows PC.

- See your phone's notifications on the PC. Reply to messages from the PC.
- Send files both ways. Photos land in your Gallery.
- Share the clipboard. Copy on one device, paste on the other.
- Screenshots go straight to the other device's clipboard. Take one, then paste. You can turn this off on each side.
- See image previews in your transfers and history.
- Use your phone as a touchpad and keyboard for the PC.
- Search everything you sent in the history.

It works on your home Wi-Fi with no setup. It can also work over mobile data or any other network, through a small relay you run for free on your own Cloudflare account. Everything is end-to-end encrypted. Twyn does not use Bluetooth, and it keeps the phone's battery use close to zero when idle.

Requirements: Windows 10 or 11, and Android 13 or newer.

## Download and install

Get both files from the [latest release](https://github.com/AdamAitOufkir/twyn/releases/latest).

### On the PC

1. Download `Twyn_x.y.z_x64-setup.exe` and run it. It installs for your user only. You don't need admin rights.
2. Windows may show "Windows protected your PC", because the installer is not code-signed. Click **More info**, then **Run anyway**.
3. Twyn opens. It also stays in the system tray, next to the clock, when you close the window.
4. The first time, Windows Firewall asks about Twyn. Allow **Private networks**. This lets your phone find the PC at home.

### On the phone

1. Open the release page on your phone and download `Twyn-x.y.z.apk`.
2. Open the downloaded file. Android asks you to allow installs from your browser or file manager. Allow it.
3. Google Play Protect may say the app is from an unknown developer. Tap **More details**, then **Install anyway**.

### Updates

Both apps check for new versions on GitHub when you open them. The PC app installs the update itself. The phone app shows a card with a download button.

## Pairing

1. Put the phone and the PC on the same Wi-Fi.
2. Open Twyn on the PC. Click **Pair a phone**. A QR code appears.
3. Open Twyn on the phone. Tap **Scan code** and point the camera at the QR code.
4. The phone shows three optional switches. Each one says what it is for. Turn on the ones you want.

You only pair once. After that, the phone and PC find each other on their own whenever they are on the same network.

## Away-from-home setup

At home, nothing else is needed. To also connect when the phone is on mobile data or a different Wi-Fi, you need a relay. A relay is a tiny program that passes encrypted data between your two devices. You run your own, on a free Cloudflare account. Nobody else's relay is involved.

[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/AdamAitOufkir/twyn/tree/main/relay)

1. On the PC, open Twyn and go to **Settings**, then **Away from home**.
2. Click **Open Cloudflare**. This opens the same page as the button above.
3. Sign in to Cloudflare, or create a free account. Then click **Deploy**. Cloudflare copies the relay into your account and gives it an address like `https://twyn-relay.yourname.workers.dev`.
4. Copy that address. Paste it into Twyn and click **Check and save**. Twyn connects to the relay to make sure it works.
5. Click **Pair again** and scan the new QR code with your phone. The phone learns the relay address from the code.

Now the two devices connect from anywhere. When they are on the same Wi-Fi, they still talk directly and skip the relay.

### What the relay can see

The relay only sees encrypted data. It cannot read your notifications, clipboard or files. When your phone is offline, the relay keeps encrypted notifications and clipboard items for it: up to 500, for up to 7 days. Files are never stored. They only pass through while both devices are online.

### Cloudflare free plan limits

The relay runs on Cloudflare Workers with Durable Objects. On the free plan, at the time of writing:

- About 100,000 requests a day. Messages on an open connection count as one request for every 20 messages.
- 5 GB of storage. Twyn's mailbox uses a tiny part of it.
- No credit card needed.

Normal use is far below these limits. Sending a 1 GB file through the relay uses about 1,000 requests. If you ever reach the daily limit, the relay stops until the next day, and Twyn keeps working on your home Wi-Fi. See [Cloudflare's pricing page](https://developers.cloudflare.com/durable-objects/platform/pricing/) for current numbers.

### No network at all

Twyn can also connect with no router and no mobile data. The PC creates its own small Wi-Fi network, and the phone joins it. On the phone, tap **Connect directly** on the home screen when the PC is not reachable. Android asks you to confirm. This needs a PC Wi-Fi adapter that supports it, which most do.

## Permissions

The phone app asks for each permission with a short explanation. All of them are optional.

| Permission | Why Twyn needs it | When it asks |
|---|---|---|
| Notifications | To show file progress and a quiet "Connected" status | During setup |
| Notification access | To send your phone's notifications to the PC | During setup. Android opens a settings page. |
| Unrestricted battery | So Samsung and other phones don't stop Twyn in the background | During setup |
| Local network (Android 17 and later, shown as "Nearby devices") | To reach your PC on your Wi-Fi. Without it Android blocks the connection. | Before you scan the pairing code, or when the app starts if you updated |
| Nearby Wi-Fi devices | To join the PC's own Wi-Fi when there is no network | Only when you tap **Connect directly** |
| Photos (all photos) | To notice new screenshots and send them to the PC | Only when you turn on **Send screenshots to the PC**. Choose "Allow all": with limited access Android hides new screenshots. |

Twyn also uses network access, local network discovery and a "connected device" background service. Android grants these at install without asking.

Twyn does **not** need your camera (the QR scanner is part of Google Play services), location, contacts or Bluetooth. It only reads your photos if you turn on sending screenshots, and then only looks at new screenshots.

One Android rule to know: apps can only read the clipboard while they are on screen. To send your phone's clipboard to the PC, tap the **Send clipboard** tile in Quick Settings, use the widget, or tap the button in the app. The other direction, PC to phone, works in the background. Screenshots are the exception: with the setting on, a new screenshot goes to the PC on its own.

## Building from source

### What you need

- Windows 10 or 11
- Visual Studio 2022 Build Tools with the C++ workload
- Rust (stable)
- Node.js 20 or newer
- For the phone app: Java 21, the Android SDK (platform 37.1, NDK 29) and `cargo-ndk`

The setup script installs everything that is missing. It is safe to run more than once.

```powershell
git clone https://github.com/AdamAitOufkir/twyn.git
cd twyn
powershell -ExecutionPolicy Bypass -File scripts\setup.ps1
```

To see what is missing without installing anything, add `-Check`. To skip the Android tools, add `-SkipAndroid`. Open a new terminal when it finishes.

### Run the tests

```powershell
cargo test -p tandem-core -p tandem-ffi
```

### PC app

Run it in development mode, with live reload of the window:

```powershell
cd apps\windows
npm run tauri dev
```

Build the installer:

```powershell
cd apps\windows
npx tauri build
```

The installer is written to `target\release\bundle\nsis\`.

### Phone app

This builds the Rust library, generates its Kotlin bindings, then builds the APK:

```powershell
.\scripts\build-android.ps1
```

Add `-Install` to install it on a phone connected with USB debugging. After running the script once, you can also open `apps\android` in Android Studio.

Local builds are signed with the Android debug key, and they don't check for updates.

### Relay

Run a relay on your PC for testing:

```powershell
cd relay
npm run dev
```

It listens on `http://127.0.0.1:8787`. To include the relay tests, set `$env:TANDEM_RELAY_URL = "http://127.0.0.1:8787"` before running `cargo test`.

To deploy your own copy from the command line instead of the button, run `npx wrangler login`, then `npx wrangler deploy`.

### If the build fails with "LNK1104: cannot open file"

The folder path is too long for Windows. Clone the repository into a short path like `C:\src\twyn`, or set `$env:CARGO_TARGET_DIR = "C:\t"`.

## Contributing

Bug reports and pull requests are welcome.

- Open an issue to report a bug or suggest a change. Include your phone model, Android version and Windows version.
- Before you open a pull request, run the tests and the linter:
  ```powershell
  cargo test -p tandem-core -p tandem-ffi
  cargo clippy -p tandem-core -p tandem-ffi -p tandem-windows --all-targets -- -D warnings
  ```
- Keep the battery rules: no polling, no wake locks, no background timers on the phone. The app reacts to events, such as a network change or the screen turning on.

### How the code is organized

| Folder | What it contains |
|---|---|
| `crates/tandem-core` | The shared Rust core: pairing, encryption, the connection manager, file transfers and history |
| `crates/tandem-ffi` | The bridge that lets the Android app call the Rust core |
| `apps/windows` | The PC app: a Rust tray service (`src-tauri`) and a Svelte window (`src`) |
| `apps/android` | The phone app, in Kotlin with Jetpack Compose |
| `relay` | The Cloudflare relay |
| `scripts` | Setup and build scripts |
| `docs` | [How it works](docs/ARCHITECTURE.md), [battery checks](docs/PROFILING.md) and [publishing a release](docs/RELEASING.md) |

Some internal names still say "tandem", the project's working title. They don't appear in the apps.

## License

[MIT](LICENSE)
