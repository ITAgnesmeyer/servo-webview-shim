<#
.SYNOPSIS
    Baut den Rust-Shim gegen einen lokalen Servo-Checkout.

.DESCRIPTION
    Der Servo-Checkout ist eine Pfad-Dependency in Cargo.toml und muss daher an
    dem Pfad liegen, den Cargo.toml deklariert (Konvention: "servo" eine Ebene
    ueber diesem Repo). build.ps1 nutzt SERVO_ROOT zusaetzlich fuer das geteilte
    target/-Verzeichnis und fuer das GStreamer-SDK (pkg-config).

    Cargo baut weiterhin GEGEN Servos target/-Verzeichnis (dort liegen die
    fertigen Abhaengigkeits-Artefakte; ein Umzug in ein Repo-eigenes
    target/-Verzeichnis wuerde den kompletten Servo-Graph neu bauen lassen).
    Das fertige cdylib wird nach dem Build zentral ins Repo kopiert:
    <repo>\lib\release\ bzw. <repo>\lib\debug\ (nach ShimProfile). Die
    DotNet-Projekte holen sich die DLL von dort in ihre Bin-Ordner
    (Directory.Build.props an der Repo-Wurzel), "kopieren wenn neuer";
    welche Variante sie nehmen, steuert dort ShimProfile (Default release).

    Gesucht wird der Servo-Checkout in dieser Reihenfolge:
      1. Umgebungsvariable SERVO_ROOT
      2. Convention: Ordner "servo" eine Ebene ueber diesem Repository
      3. Repo-eigener Submodule external/servo (git submodule update --init)
    Falls die deklarierte Pfad-Dependency "..\servo" fehlt, legt build.ps1 dort
    eine Junction auf den gefundenen Checkout an (machbar, weil ein Checkout
    genau einmal vorhanden sein muss; bestehende Pfade werden nie angefasst).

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

# Servo-Checkout suchen: SERVO_ROOT > Konvention ..\servo > Submodule external/servo.
$candidates = @()
if ($env:SERVO_ROOT) { $candidates += $env:SERVO_ROOT }
$candidates += (Join-Path (Split-Path -Parent $repoRoot) 'servo')
$candidates += (Join-Path $repoRoot 'external\servo')
$servoRoot = $null
foreach ($c in $candidates) {
    $r = (Resolve-Path -LiteralPath $c -ErrorAction SilentlyContinue).Path
    if ($r -and (Test-Path (Join-Path $r 'components/servo/Cargo.toml'))) {
        $servoRoot = $r
        break
    }
}
if (-not $servoRoot) {
    throw "Servo-Checkout nicht gefunden (versucht: $($candidates -join ', ')). SERVO_ROOT setzen oder 'git submodule update --init external/servo' ausfuehren."
}

# Cargo.toml deklariert den Pfad der servo-Dependency; der muss existieren.
$declaredDep = Join-Path $repoRoot '..\servo\components\servo\Cargo.toml'
if (-not (Test-Path $declaredDep)) {
    $declaredRoot = Join-Path $repoRoot '..\servo'
    if (Test-Path -LiteralPath $declaredRoot) {
        throw "Cargo-Pfad-Dependency nicht erfuellt: '$declaredRoot' existiert, enthaelt aber keinen Servo-Checkout. checkout-Pfad anpassen ('servo = { path = ... }' in Cargo.toml)."
    }
    # Pfad frei -> Junction auf den gefundenen Checkout anlegen (Submodule-Fall).
    New-Item -ItemType Junction -Path $declaredRoot -Target $servoRoot | Out-Null
    Write-Host "Junction angelegt: $declaredRoot -> $servoRoot"
}

# Gemeinsames Target-Verzeichnis mit Servo -> Wiederverwendung der Artefakte.
$env:CARGO_TARGET_DIR = Join-Path $servoRoot 'target'
Write-Host "Servo-Checkout: $servoRoot"

# Drift-Wache (P20-Nachtrag 3 / P44): der Pin von stylo_static_prefs muss der
# Rev in Servos root-Cargo.toml entsprechen. Sonst entstehen zwei Instanzen
# der Crate und die set_pref!-Schalter P16 (:has()) und P20 (pointer-events)
# schreiben ins Leere — die Player-Bedienleisten trifft man nicht mehr, ohne
# dass irgendwo ein Fehler fiele. cargo tree zeigt den Fall als "ambiguous".
function Get-StyloPin($tomlPath) {
    if (-not (Test-Path $tomlPath)) { return $null }
    $m = Select-String -Path $tomlPath -Pattern 'stylo_static_prefs\s*=\s*\{[^}]*?rev\s*=\s*"([0-9a-f]+)"'
    if ($m) { return $m.Matches[0].Groups[1].Value }
    return $null
}
$shimPin  = Get-StyloPin (Join-Path $PSScriptRoot 'Cargo.toml')
$corePin  = Get-StyloPin (Join-Path $servoRoot 'Cargo.toml')
if ($shimPin -and $corePin -and $shimPin -ne $corePin) {
    throw "Stylo-Pin-Drift: rust/Cargo.toml pinnt stylo_static_prefs auf '$shimPin', der Servo-Checkout ($servoRoot) auf '$corePin'. Pin in rust/Cargo.toml angleichen — sonst wirken die Schalter P16/P20 ins Leere (Cargo baut zwei Crate-Instanzen)."
}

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

    # Zentrale Ablage im Repo: lib\<profil> — von dort kopieren die
    # DotNet-Projekte per Directory.Build.props in ihre Bin-Ordner.
    $built = Join-Path $env:CARGO_TARGET_DIR "$ShimProfile\servo_webview_shim.dll"
    $libDir = Join-Path $repoRoot "lib\$ShimProfile"
    New-Item -ItemType Directory -Force -Path $libDir | Out-Null
    $libDll = Join-Path $libDir 'servo_webview_shim.dll'
    try {
        Copy-Item -LiteralPath $built -Destination $libDll -Force
    } catch {
        throw "Kopieren nach '$libDll' fehlgeschlagen (laeuft noch eine App mit der DLL?): $($_.Exception.Message)"
    }
    Write-Host "Fertig: $libDll  (Cargo-Ausgabe: $built)"
}
finally {
    Pop-Location
}
