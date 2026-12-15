# Erzeugt rust/src/mime_defaults.gen.rs aus der vendorierten MimeTypeExtension-
# Registry (MIT, https://github.com/ITAgnesmeyer/MimeTypeExtension): Kern-
# Tabelle MimeTypeExtension.cs.txt plus Zusatz-Tabelle otherTypes.json.
#
# Uebernommen werden nur Endungen, deren Typ-Essenz mit "text/" beginnt und die
# Servo NICHT selbst versteht - dieselbe Ausschlussliste wie servo_understands()
# in src/lib.rs (Sync-Markierung dort beachten). Endungen, die auf verdauliche
# Typen zeigen (.txt/.html/.css/.js/.xml/Bilder...), wuerfen sonst nur nutzlose
# Vorabrufe auf; application/*- und image/*-Typen waeren als Rohtext Unsinn.
# Einzel-Ausnahme: .htt ("text/webviewhtml") ist faktisch HTML und faelt raus.
# Die neun Hand-Defaults von P21 (.md/.markdown/.csv/.tsv/.yaml/.yml/.log/.ini/
# .toml) sind immer drin (Vereinigungsmenge).
#
# Aufruf:  powershell -File rust/tools/gen_mime_defaults.ps1   (ab Repo-Wurzel)

$ErrorActionPreference = "Stop"
$root   = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)   # repo-Wurzel
$csFile = Join-Path $root "rust\vendor\mimetypes\MimeTypeExtension.cs.txt"
$json   = Join-Path $root "rust\vendor\mimetypes\otherTypes.json"
$out    = Join-Path $root "rust\src\mime_defaults.gen.rs"

# muss zu servo_understands() in src/lib.rs passen
$understood = @(
    "text/html", "application/xhtml+xml", "text/xml", "application/xml",
    "text/css", "text/plain", "text/vtt", "text/javascript", "text/ecmascript",
    "application/javascript", "application/x-javascript", "application/ecmascript",
    "application/json", "text/json"
)
$exotic   = @(".htt")   # text/webviewhtml - faktisch HTML
$seeds    = @(
    ".md", ".markdown", ".csv", ".tsv", ".yaml", ".yml", ".log", ".ini", ".toml"
)

# { Endung -> Essence }, spaetere Quellen ueberschreiben nicht (text/* gewinnt)
$map = @{}
function Add-Pair($ext, $mime) {
    $ext = $ext.Trim().ToLowerInvariant()
    if ($ext -notmatch '^\.[a-z0-9][a-z0-9_.+-]*$') { return }
    $ess = (($mime.Trim().ToLowerInvariant() -split '[;,]')[0]).Trim()
    if ($map.ContainsKey($ext)) {
        if (-not $map[$ext].StartsWith("text/") -and $ess.StartsWith("text/")) {
            $map[$ext] = $ess
        }
        return
    }
    $map[$ext] = $ess
}

$cs = Get-Content -Raw -Encoding UTF8 $csFile
foreach ($m in [regex]::Matches($cs, 'Type\s*=\s*"([^"]+)"\s*,\s*Mime\s*=\s*"([^"]+)"')) {
    Add-Pair $m.Groups[1].Value $m.Groups[2].Value
}
foreach ($e in (Get-Content -Raw -Encoding UTF8 $json | ConvertFrom-Json).mime_types) {
    Add-Pair $e.type $e.mime
}

$keep = [ordered]@{}
foreach ($s in $seeds) { $keep[$s] = $true }
foreach ($ext in ($map.Keys | Sort-Object)) {
    if ($ext -in $exotic) { continue }
    $ess = $map[$ext]
    if (-not $ess.StartsWith("text/")) { continue }
    if ($understood -contains $ess) { continue }
    if ($ess.EndsWith("+xml")) { continue }
    $keep[$ext] = $true
}
$sorted = $keep.Keys | Sort-Object

$shaCs   = (Get-FileHash -Algorithm SHA256 $csFile).Hash.ToLowerInvariant()
$shaJson = (Get-FileHash -Algorithm SHA256 $json).Hash.ToLowerInvariant()
$lines = @(
    "// GENERATED - nicht von Hand editieren.",
    "// Quelle: rust/tools/gen_mime_defaults.ps1 ueber rust/vendor/mimetypes/",
    "// MimeTypeExtension.cs.txt und otherTypes.json (MimeTypeExtension, MIT -",
    "// Lizenz in rust/vendor/mimetypes/LICENSE,",
    "// https://github.com/ITAgnesmeyer/MimeTypeExtension,",
    "// sha256 cs $shaCs,",
    "// sha256 json $shaJson).",
    "// Endungen mit text/*-Typ, den Servo nicht selbst versteht; Hand-Defaults",
    "// aus P21 als Vereinigungsmenge. Sync: servo_understands() in lib.rs.",
    "pub(super) const GENERATED_DEFAULT_SUFFIXES: &[&str] = &["
)
$lines += $sorted | ForEach-Object { "    `"$_`"," }
$lines += @("];", "")
[System.IO.File]::WriteAllLines($out, $lines, (New-Object System.Text.UTF8Encoding($false)))
"$($sorted.Count) Endungen -> $out"
