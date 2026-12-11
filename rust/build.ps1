<#
.SYNOPSIS
    Baut den Rust-Shim gegen das servo-Paket von crates.io (Zweig "registry-dep").

.DESCRIPTION
    Kein Servo-Checkout, keine Junctions, keine Rueckfallketten: Cargo zieht die
    komplette Engine (~84 servo-Crates) von crates.io. Der Erstbau kompiliert die
    ganze Grafik (mozjs/SpiderMonkey inklusive) und dauert deutlich laenger als
    der Pfad-Build im main-Zweig, der ein fertiges target/ mitnutzt.

    Media (Video/Audio) ist opt-in: -GStreamer erwartet ein separat installiertes
    GStreamer-SDK (PKG_CONFIG-Pfade) und liefert zusaetzlich die Laufzeit-DLLs.

.EXAMPLE
    .\build.ps1                     # Release-Build ohne Media
    .\build.ps1 -ShimProfile debug
    .\build.ps1 -GStreamer          # mit media-gstreamer (SDK noetig)
#>
[CmdletBinding()]
param(
    [ValidateSet('release', 'debug')] [string]$ShimProfile = 'release',
    [switch]$GStreamer,
    [string]$GStreamerSdk,
    [Parameter(ValueFromRemainingArguments)] [string[]]$CargoArgs
)

$ErrorActionPreference = 'Stop'

# Hinweis: $Profile ist eine automatische PowerShell-Variable -> $ShimProfile.

if ($GStreamer) {
    # GStreamer-SDK fuer das media-gstreamer-Feature: pkg-config muss die .pc-
    # Dateien finden. Offizielles SDK: https://gstreamer.freedesktop.org/download/
    if ($GStreamerSdk) {
        if (-not (Test-Path (Join-Path $GStreamerSdk 'bin\pkg-config.exe'))) {
            throw "Kein GStreamer-SDK unter '$GStreamerSdk' (bin\pkg-config.exe fehlt)."
        }
        $env:PKG_CONFIG = Join-Path $GStreamerSdk 'bin\pkg-config.exe'
        $env:PKG_CONFIG_PATH = Join-Path $GStreamerSdk 'lib\pkgconfig'
    }
    elseif (-not $env:PKG_CONFIG_PATH) {
        throw "-GStreamer ohne -GStreamerSdk: PKG_CONFIG_PATH muss auf das SDK zeigen (lib\pkgconfig)."
    }
    $featureArgs = @('--features', 'media-gstreamer')
}
else {
    $featureArgs = @()
}

Push-Location $PSScriptRoot
try {
    $cmdArgs = @('build')
    if ($ShimProfile -eq 'release') { $cmdArgs += '--release' }
    if ($featureArgs) { $cmdArgs += $featureArgs }
    if ($CargoArgs) { $cmdArgs += $CargoArgs }

    & cargo @cmdArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo build fehlgeschlagen ($LASTEXITCODE)" }

    Write-Host "Fertig: $PSScriptRoot\target\$ShimProfile\servo_webview_shim.dll"
}
finally {
    Pop-Location
}
