# Publishing a release

Pushing a version tag builds both apps on GitHub and publishes them as a GitHub Release:

```powershell
git tag v0.2.0
git push origin v0.2.0
```

The release workflow (`.github/workflows/release.yml`) then:

1. Builds the Windows installer and signs it for the updater.
2. Creates the release `v0.2.0` with the installer and `latest.json`, the file the PC app reads to find updates.
3. Builds the Android APK, signs it with your release key, and attaches it as `Twyn-0.2.0.apk`.

The version comes from the tag. You don't edit version numbers in the code. Tags must look like `v1.2.3`.

Before the first release, create two signing keys and store them in GitHub. You do this once.

## 1. The Android signing key

Android only installs an update if it is signed with the same key as the installed app. Keep this key safe and back it up. If you lose it, users must uninstall Twyn and pair again to get new versions.

Create it with `keytool`, which comes with Java. Run this in a folder outside the repository, for example your Documents folder:

```powershell
keytool -genkeypair -v -keystore twyn-release.jks -alias twyn -keyalg RSA -keysize 4096 -validity 10000
```

It asks for a password and for your name. The name is stored in the certificate, which anyone can read from the APK. You can type a project name instead of your real name.

Then turn the key file into text, so it fits in a GitHub secret. This copies it to the clipboard:

```powershell
[Convert]::ToBase64String([IO.File]::ReadAllBytes("twyn-release.jks")) | Set-Clipboard
```

## 2. The PC updater key

The PC app only installs updates signed with this key. Create it from the repository folder:

```powershell
cd apps\windows
npx tauri signer generate -w "$env:USERPROFILE\.tauri\twyn.key"
```

It asks for a password. It writes two files: `twyn.key` (private, secret) and `twyn.key.pub` (public). Back up `twyn.key` too.

## 3. Add them to GitHub

On GitHub, open the repository, then **Settings**, **Secrets and variables**, **Actions**.

On the **Secrets** tab, click **New repository secret** for each of these:

| Name | Value |
|---|---|
| `ANDROID_KEYSTORE_BASE64` | The text you copied in step 1 |
| `ANDROID_KEYSTORE_PASSWORD` | The keystore password from step 1 |
| `ANDROID_KEY_ALIAS` | `twyn` |
| `ANDROID_KEY_PASSWORD` | The same password as the keystore, unless you chose a different key password |
| `TAURI_SIGNING_PRIVATE_KEY` | The full contents of `twyn.key` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | The password from step 2 |

On the **Variables** tab, click **New repository variable**:

| Name | Value |
|---|---|
| `TAURI_UPDATER_PUBKEY` | The full contents of `twyn.key.pub` |

The public key is not secret. It is a variable so that forks can use their own key without changing the code.

To copy a file's contents to the clipboard:

```powershell
Get-Content "$env:USERPROFILE\.tauri\twyn.key" -Raw | Set-Clipboard
```

Never commit the key files. The `.gitignore` already blocks `*.jks` and `*.key`.

## If you fork Twyn

Change the repository name in three places, so update checks look at your releases:

- `apps/windows/src/lib/api.js`: `REPO`
- `apps/windows/src-tauri/tauri.conf.json`: the updater `endpoints` URL
- `apps/android/gradle.properties`: `twyn.repo`

Also change the "Deploy to Cloudflare" link in `README.md`.
