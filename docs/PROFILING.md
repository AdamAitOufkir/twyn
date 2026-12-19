# Battery and resource profiling checklist

Run these checks after any change to the connection manager, the services or the background behavior.

## Windows service at idle (measured 2026-12-19, release build)

| State | Private memory | Working set | CPU | WebView2 |
|---|---|---|---|---|
| Window open, just started | not measured | not measured | ~0.9 s/min (startup) | running |
| Window closed, tray only | **17.3 MB** | 86 MB (mostly shared system DLLs) | **78 ms over 90 s ≈ 0.09 % of one core** | **none** |

- 29 threads; listening on `0.0.0.0:47800`.
- Closing the window destroys the WebView entirely, so the steady state has no browser process.

To reproduce:

```powershell
$p = Start-Process "$env:LOCALAPPDATA\Twyn\twyn.exe" -ArgumentList --background -PassThru
Start-Sleep 30; $p.Refresh(); $c0 = $p.TotalProcessorTime
Start-Sleep 90; $p.Refresh()
"{0:N1} MB private, {1} ms CPU in 90 s" -f ($p.PrivateMemorySize64/1MB), ($p.TotalProcessorTime - $c0).TotalMilliseconds
Get-Process msedgewebview2 -ErrorAction SilentlyContinue | Where-Object { $_.Parent.Id -eq $p.Id }
```

**Pass if:** less than 30 MB private, less than 0.2 % CPU, and no WebView2 child while the window is closed.

## Android

Connect with `adb` (USB or Wireless debugging), with the phone unplugged from power for the battery checks.

1. **No wake locks.** This should print nothing for `app.twyn.android` while idle:
   ```powershell
   adb shell dumpsys power | Select-String -Pattern "twyn"
   ```
2. **Doze behaves normally.** Force deep idle, then confirm the app is not woken by alarms (it schedules none):
   ```powershell
   adb shell dumpsys deviceidle force-idle
   ```
   ```powershell
   adb shell dumpsys alarm | Select-String -Pattern "twyn"
   ```
   ```powershell
   adb shell dumpsys deviceidle unforce
   ```
3. **Network traffic at idle on home Wi-Fi.** Expect one keepalive ping and pong (a few hundred bytes) every 4 minutes. Read the counters twice, 10 minutes apart:
   ```powershell
   adb shell dumpsys netstats detail | Select-String -Context 0,3 -Pattern "app.twyn.android"
   ```
4. **Off the LAN there is no permanent socket.** Turn Wi-Fi off. After about 90 seconds this should show no established connection from the app:
   ```powershell
   adb shell "cat /proc/net/tcp6 /proc/net/tcp" | Select-String -Pattern " 01 "
   ```
   Compare with the app's UID (`adb shell dumpsys package app.twyn.android | Select-String userId`).
5. **Overnight drain.** Charge to 100 %, leave the phone paired on home Wi-Fi overnight, then read Settings → Battery → Usage for Twyn. **Pass if it is under 1 %.**
6. **Battery Historian (optional, detailed).** Run `adb shell dumpsys batterystats --reset`. Use the phone normally for a few hours, then run `adb bugreport bugreport.zip` and upload the zip to Battery Historian. Look for: no `wake_lock` entries from Twyn, `mobile_radio` activity only around transfers, and `job`/`alarm` rows absent.
7. **Foreground-service notification.** It should sit in the "Silent" section and never sound or vibrate. Long-press it → turn off "Connection" to hide it completely. The service keeps working.

## What the design guarantees (and where to look if a check fails)

| Rule | Where it's enforced |
|---|---|
| No polling | Network changes come from `ConnectivityManager` callbacks (Android) and `NetworkStatusChanged` (Windows). Clipboard changes on Windows come from `AddClipboardFormatListener`. |
| No idle wake locks | Nothing in the Android app acquires a `WakeLock`. The multicast lock is held only during an mDNS lookup (seconds). |
| LAN keepalive in minutes | `crates/tandem-core/src/node/mod.rs`: ping every 240 s, 20 s pong timeout, sent only by the PC. |
| No permanent relay socket off-LAN | The satellite (phone) closes an idle relay link after 90 s unless the app is on screen or a transfer is running. |
| Woken on demand | The phone reconnects on screen unlock, on a network change, when you open the app, or when you send something. FCM push is wired (`set_push_token`) but off until Firebase is set up. |
