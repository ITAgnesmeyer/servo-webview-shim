<#
.SYNOPSIS
    Baut den Rust-Shim gegen einen lokalen Servo-Checkout.

.DESCRIPTION
    Der Servo-Checkout ist eine Pfad-Dependency in Cargo.toml und muss daher an
    dem Pfad liegen, den Cargo.toml deklariert (Konvention: "servo" eine Ebene
    ueber diesem Repo). build.ps1 nutzt SERVO_ROOT zusaetzlich fuer das geteilte
    target/-Verzeichnis und fuer das GStreamer-SDK (pkg-config).

      1. Umgebungsvariable SERVO_ROOT
      2. Convention: Ordner "servo" eine Ebene ueber diesem Repository

.EXAMPLE
    .\build.ps1                     # Release-Build
    .\build.ps1 -ShimProfile debug
    .\build.ps1 -NoGStreamer        # ohne Media-Backend, kein SDK noetig
#>
[CmdletBinding()]
param(
    [ValidateSet('release', 'debug')] [string]$ShimProfile = 'release',
    [switch]$NoGStreamer,
    [Parameter(ValueFromRemainingArguments)] [string[]]$CargoArgs
)

$ErrorActionPreference = 'Stop'

# Hinweis: $Profile ist eine automatische PowerShell-Variable -> $ShimProfile.
$repoRoot = Split-Path -Parent $PSScriptRoot
$servoRoot = if ($env:SERVO_ROOT) {
    $env:SERVO_ROOT
}
else {
    Join-Path (Split-Path -Parent $repoRoot) 'servo'
}
$servoRoot = (Resolve-Path -LiteralPath $servoRoot -ErrorAction SilentlyContinue).Path
if (-not $servoRoot) {
    throw "Servo-Checkout nicht gefunden (versucht: $servoRoot)."
}
if (-not (Test-Path (Join-Path $servoRoot 'components/servo/Cargo.toml'))) {
    throw "In '$servoRoot' liegt kein Servo-Checkout (components/servo fehlt). SERVO_ROOT setzen oder Servo gemaess README auschecken."
}

# Cargo.toml deklariert den Pfad der servo-Dependency; der muss existieren.
$declaredDep = Join-Path $repoRoot '..\servo\components\servo\Cargo.toml'
if (-not (Test-Path $declaredDep)) {
    $expected = Join-Path $repoRoot '..\servo'
    throw "Cargo-Pfad-Dependency nicht erfuellt: $(Resolve-Path -LiteralPath $expected -ErrorAction SilentlyContinue). Lege einen Servo-Checkout dort ab (auch als Junction/Symlink moeglich) oder passe 'servo = { path = ... }' in Cargo.toml an."
}

# Gemeinsames Target-Verzeichnis mit Servo -> Wiederverwendung der Artefakte.
$env:CARGO_TARGET_DIR = Join-Path $servoRoot 'target'
Write-Host "Servo-Checkout: $servoRoot"

if (-not $NoGStreamer) {
    $sdk = Join-Path $servoRoot 'target\dependencies\gstreamer\1.0\msvc_x86_64'
    if (Test-Path (Join-Path $sdk 'bin\pkg-config.exe')) {
        $env:PKG_CONFIG = Join-Path $sdk 'bin\pkg-config.exe'
        $env:PKG_CONFIG_PATH = Join-Path $sdk 'lib\pkgconfig'
        Write-Host "GStreamer-SDK:  $sdk"
    }
    else {
        Write-Warning "GStreamer-SDK nicht gefunden unter $sdk. Ein Servo-Build (x.py build) laedt es herunter, oder mit -NoGStreamer bauen."
    }
    $featureArgs = @()
}
else {
    $featureArgs = @('--no-default-features')
}

Push-Location $PSScriptRoot
try {
    $cmdArgs = @('build')
    if ($ShimProfile -eq 'release') { $cmdArgs += '--release' }
    if ($featureArgs) { $cmdArgs += $featureArgs }
    if ($CargoArgs) { $cmdArgs += $CargoArgs }

    & cargo @cmdArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo build fehlgeschlagen ($LASTEXITCODE)" }

    Write-Host "Fertig: $(Join-Path $env:CARGO_TARGET_DIR "$ShimProfile\servo_webview_shim.dll")"
}
finally {
    Pop-Location
}
