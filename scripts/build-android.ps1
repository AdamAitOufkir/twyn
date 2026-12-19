<#
.SYNOPSIS
  Builds the Android app: the Rust library, its Kotlin bindings, then the APK.

.PARAMETER Debug
  Build a debug APK instead of a release APK.

.PARAMETER Install
  Install the APK on the phone connected with adb.

.EXAMPLE
  .\scripts\build-android.ps1 -Install
#>
param(
    [switch]$Debug,
    [switch]$Install
)

$ErrorActionPreference = "Stop"
$Root = Split-Path $PSScriptRoot -Parent
$Android = Join-Path $Root "apps\android"

if (-not $env:ANDROID_HOME) { throw "ANDROID_HOME is not set. Run scripts\setup.ps1 first." }
if (-not $env:ANDROID_NDK_HOME) {
    $ndk = Get-ChildItem (Join-Path $env:ANDROID_HOME "ndk") -Directory -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1
    if (-not $ndk) { throw "No Android NDK found. Run scripts\setup.ps1 first." }
    $env:ANDROID_NDK_HOME = $ndk.FullName
}
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root "target" }

function Invoke-Checked {
    param([scriptblock]$Block)
    & $Block
    if ($LASTEXITCODE -ne 0) { throw "Command failed with exit code $LASTEXITCODE" }
}

Push-Location $Root
try {
    Write-Host "== Rust library (arm64)" -ForegroundColor Cyan
    Invoke-Checked { cargo ndk -t arm64-v8a -o apps\android\app\src\main\jniLibs build -p tandem-ffi --release }

    # The bindings are generated from an unstripped host build: release builds
    # strip the symbols UniFFI reads its metadata from. They are the same on every platform.
    Write-Host "== Kotlin bindings" -ForegroundColor Cyan
    Invoke-Checked { cargo build -q -p tandem-ffi }
    $lib = Join-Path $target "debug\tandem_ffi.dll"
    Invoke-Checked { cargo run -q -p tandem-ffi --features bindgen --bin uniffi-bindgen -- generate --library $lib --language kotlin --out-dir apps\android\app\src\main\java }

    Write-Host "== APK" -ForegroundColor Cyan
    Set-Location $Android
    $task = if ($Debug) { "assembleDebug" } else { "assembleRelease" }
    Invoke-Checked { .\gradlew.bat $task --console=plain }

    $kind = if ($Debug) { "debug" } else { "release" }
    $apk = Join-Path $Android "app\build\outputs\apk\$kind\app-$kind.apk"
    Write-Host "Built $apk" -ForegroundColor Green

    if ($Install) {
        Invoke-Checked { & (Join-Path $env:ANDROID_HOME "platform-tools\adb.exe") install -r $apk }
    }
} finally {
    Pop-Location
}
