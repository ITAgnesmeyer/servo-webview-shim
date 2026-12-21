# docreplace.ps1 — Unicode-sicherer Literal-Ersatz in Doku-Dateien.
# Nutzung:  .\docreplace.ps1 -Doc <Zieldatei> -OldFile <snippet-alt.txt> -NewFile <snippet-neu.txt>
# Beide Snippets als UTF-8 (no BOM) mit dem write-Tool erzeugen — niemals
# Doku-Text durch PowerShell-Interpolation oder das edit-Tool bei
# Typografie-Bytes (— “ … →) schicken.
# Verhalten: bricht ab, wenn Old 0 oder >1 Mal vorkommt; Zeilenenden bleiben.
param(
    [Parameter(Mandatory)] [string]$Doc,
    [Parameter(Mandatory)] [string]$OldFile,
    [Parameter(Mandatory)] [string]$NewFile
)
$ErrorActionPreference = 'Stop'
$utf8 = New-Object System.Text.UTF8Encoding($false)
$raw  = [System.IO.File]::ReadAllText($Doc, $utf8)
$old  = [System.IO.File]::ReadAllText($OldFile, $utf8)
$new  = [System.IO.File]::ReadAllText($NewFile, $utf8)

# Zeilenenden der Snippets an die Zieldatei anpassen (CRLF/LF-Toleranz).
$nl = if ($raw -match "`r`n") { "`r`n" } else { "`n" }
foreach ($t in @('old','new')) {
    $v = (Get-Variable $t).Value -replace "`r`n", "`n" -replace "`n", $nl
    Set-Variable $t $v
}

$cnt = ([regex]::Matches($raw, [regex]::Escape($old))).Count
if ($cnt -eq 0) { throw "OLD-Block nicht gefunden in $Doc" }
if ($cnt -gt 1) { throw "OLD-Block $cnt Mal in $Doc — nicht eindeutig" }
$raw2 = $raw.Replace($old, $new)
# Datei-EOF-Newline unverändert lassen:
if ((Get-Item $Doc).Length % 1 -eq 0) { } # no-op, nur Doku
[System.IO.File]::WriteAllText($Doc, $raw2, $utf8)
"OK: 1 Ersetzung in $Doc ($($raw.Length) -> $($raw2.Length) Zeichen)"
