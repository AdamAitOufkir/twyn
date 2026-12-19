<#
.SYNOPSIS
  Installs everything needed to build Twyn on Windows.

.DESCRIPTION
  Safe to run more than once: it skips what is already installed.
  Installs, if missing:
    - Visual Studio 2022 Build Tools (C++ workload), Rust, Node.js LTS, JDK 21 (via winget)
    - The Rust Android target and cargo-ndk
    - The Android SDK command-line tools, platform 37.1, build tools and NDK
  Then installs the npm packages and writes apps\android\local.properties.

.PARAMETER Check
  Only report what is installed and what is missing. Changes nothing.

.PARAMETER SkipAndroid
  Skip the Android SDK, NDK and Rust Android target (PC app only).

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\setup.ps1
#>
param(
    [switch]$Check,
    [switch]$SkipAndroid
)

$ErrorActionPreference = "Stop"
$Root = Split-Path $PSScriptRoot -Parent

# Versions this repo is built and tested with.
$NdkVersion = "29.0.14206865"
$AndroidPackages = @("platform-tools", "platforms;android-37.1", "build-tools;37.0.0", "ndk;$NdkVersion")

$missing = New-Object System.Collections.Generic.List[string]

function Write-Step($text) { Write-Host "`n== $text" -ForegroundColor Cyan }
function Write-Ok($text) { Write-Host "  ok       $text" -ForegroundColor Green }
function Write-Missing($text) { Write-Host "  missing  $text" -ForegroundColor Yellow; $missing.Add($text) }

function Test-Command($name) { [bool](Get-Command $name -ErrorAction SilentlyContinue) }

function Update-Path {
    $machine = [Environment]::GetEnvironmentVariable("Path", "Machine")
    $user = [Environment]::GetEnvironmentVariable("Path", "User")
    $env:Path = "$machine;$user;$env:USERPROFILE\.cargo\bin"
}

function Install-Winget($id, $label, $extra = @()) {
    if ($Check) { Write-Missing $label; return }
    if (-not (Test-Command winget)) { throw "winget is not available. Install '$label' by hand, then run this script again." }
    Write-Host "  installing $label..."
    winget install --id $id --exact --silent --accept-package-agreements --accept-source-agreements @extra
    Update-Path
}

# ---- Windows build tools, Rust, Node, Java -------------------------------------

Write-Step "Compilers and runtimes"
Update-Path

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$hasCpp = (Test-Path $vswhere) -and (& $vswhere -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
if ($hasCpp) { Write-Ok "Visual Studio C++ build tools" }
else {
    Install-Winget "Microsoft.VisualStudio.2022.BuildTools" "Visual Studio C++ build tools" `
        @("--override", "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended")
}

if (Test-Command rustup) { Write-Ok "Rust ($(rustc -V))" } else { Install-Winget "Rustlang.Rustup" "Rust" }
if (Test-Command node) { Write-Ok "Node.js ($(node -v))" } else { Install-Winget "OpenJS.NodeJS.LTS" "Node.js" }

$javaOk = $false
if (Test-Command java) {
    # java prints its version on stderr; cmd keeps PowerShell 5.1 from treating that as an error.
    $javaVersion = (cmd /c "java -version 2>&1" | Select-Object -First 1) -replace '.*"(\d+).*', '$1'
    $javaOk = [int]$javaVersion -ge 17
}
if ($javaOk) { Write-Ok "Java $javaVersion" } elseif (-not $SkipAndroid) { Install-Winget "Microsoft.OpenJDK.21" "Java 21 (for Android)" }

# ---- Android --------------------------------------------------------------------

if (-not $SkipAndroid) {
    Write-Step "Android"

    if (Test-Command rustup) {
        if ((rustup target list --installed) -contains "aarch64-linux-android") { Write-Ok "Rust target aarch64-linux-android" }
        elseif ($Check) { Write-Missing "Rust target aarch64-linux-android" }
        else { rustup target add aarch64-linux-android }

        if (Test-Command cargo-ndk) { Write-Ok "cargo-ndk" }
        elseif ($Check) { Write-Missing "cargo-ndk" }
        else { cargo install cargo-ndk --locked }
    }

    # Find an existing SDK before installing a new one.
    $localProps = Join-Path $Root "apps\android\local.properties"
    $sdk = $env:ANDROID_HOME
    if (-not $sdk -and (Test-Path $localProps)) {
        $line = Get-Content $localProps | Where-Object { $_ -match '^sdk\.dir=' } | Select-Object -First 1
        if ($line) { $sdk = ($line -replace '^sdk\.dir=', '') -replace '\\\\', '\' -replace '\\:', ':' }
    }
    if (-not $sdk) { $sdk = Join-Path $env:LOCALAPPDATA "Android\Sdk" }

    $sdkmanager = Join-Path $sdk "cmdline-tools\latest\bin\sdkmanager.bat"
    if (Test-Path $sdkmanager) { Write-Ok "Android SDK command-line tools ($sdk)" }
    elseif ($Check) { Write-Missing "Android SDK command-line tools ($sdk)" }
    else {
        # Read the current download link from Google's repository index.
        Write-Host "  downloading the Android command-line tools..."
        $index = (Invoke-WebRequest "https://dl.google.com/android/repository/repository2-3.xml" -UseBasicParsing).Content
        $zip = [regex]::Match($index, 'commandlinetools-win-\d+_latest\.zip').Value
        if (-not $zip) { throw "Couldn't find the command-line tools download. Install Android Studio instead, then run this script again." }
        $tmp = Join-Path ([IO.Path]::GetTempPath()) "twyn-cmdline-tools"
        Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
        New-Item -ItemType Directory -Force $tmp | Out-Null
        Invoke-WebRequest "https://dl.google.com/android/repository/$zip" -OutFile "$tmp\tools.zip" -UseBasicParsing
        Expand-Archive "$tmp\tools.zip" $tmp
        New-Item -ItemType Directory -Force (Join-Path $sdk "cmdline-tools") | Out-Null
        Move-Item "$tmp\cmdline-tools" (Join-Path $sdk "cmdline-tools\latest")
        Remove-Item $tmp -Recurse -Force
    }

    foreach ($p in $AndroidPackages) {
        $dir = Join-Path $sdk ($p -replace ';', '\')
        if (Test-Path $dir) { Write-Ok $p }
        elseif ($Check) { Write-Missing $p }
        else {
            Write-Host "  installing $p..."
            "y`ny`ny`ny`ny`ny`n" | & $sdkmanager --sdk_root="$sdk" --licenses | Out-Null
            & $sdkmanager --sdk_root="$sdk" $p | Out-Null
        }
    }

    if (-not $Check) {
        # Gradle reads the SDK path from here.
        "sdk.dir=$($sdk -replace '\\', '\\' -replace ':', '\:')" | Set-Content -Encoding ascii $localProps
        [Environment]::SetEnvironmentVariable("ANDROID_HOME", $sdk, "User")
        [Environment]::SetEnvironmentVariable("ANDROID_NDK_HOME", (Join-Path $sdk "ndk\$NdkVersion"), "User")
        $env:ANDROID_HOME = $sdk
        $env:ANDROID_NDK_HOME = Join-Path $sdk "ndk\$NdkVersion"
        Write-Ok "Wrote apps\android\local.properties and set ANDROID_HOME, ANDROID_NDK_HOME"
    }
}

# ---- npm packages -----------------------------------------------------------------

Write-Step "npm packages"
foreach ($dir in @("apps\windows", "relay")) {
    $full = Join-Path $Root $dir
    if (Test-Path (Join-Path $full "node_modules")) { Write-Ok $dir }
    elseif ($Check) { Write-Missing "npm packages in $dir" }
    elseif (Test-Command npm) { Push-Location $full; npm ci; Pop-Location }
}

# ---- summary --------------------------------------------------------------------------

Write-Host ""
if ($Check -and $missing.Count) {
    Write-Host "Missing $($missing.Count) item(s). Run without -Check to install them." -ForegroundColor Yellow
    exit 1
}
if ($Check) { Write-Host "Everything is installed." -ForegroundColor Green; exit 0 }
Write-Host "Done. Open a new terminal so the PATH changes apply, then see 'Building from source' in README.md." -ForegroundColor Green
