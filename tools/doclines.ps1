# doclines.ps1 — ersetzt in einer Markdown-Datei einen Zeilenbereich durch den
# Inhalt einer neuen Datei (beides UTF-8). Unicode-sicher, keine Literal-Suche,
# keine PowerShell-Interpolation von Doku-Text. Zeilennummern vorher mit
# [IO.File]::ReadAllText + -split prüfen, NIEMALS mit Konsolen-Select-String
# (Codepage-Müll).
# Nutzung: .\doclines.ps1 -Doc <datei> -From <zeilenzahl> -To <zeilenzahl> -NewFile <snippet.txt>
param(
    [Parameter(Mandatory)] [string]$Doc,
    [Parameter(Mandatory)] [int]$From,
    [Parameter(Mandatory)] [int]$To,
    [Parameter(Mandatory)] [string]$NewFile
)
$ErrorActionPreference = 'Stop'
$utf8 = New-Object System.Text.UTF8Encoding($false)
$raw = [System.IO.File]::ReadAllText((Resolve-Path $Doc), $utf8)
$nl = if ($raw -match "`r`n") { "`r`n" } else { "`n" }
$lines = $raw -split "`r?`n"
if ($From -lt 1 -or $To -gt $lines.Count -or $From -gt $To) {
    throw "Bereich $From..$To außerhalb (Datei hat $($lines.Count) Zeilen)"
}
$newRaw = [System.IO.File]::ReadAllText((Resolve-Path $NewFile), $utf8) -replace "`r`n", "`n" -replace "`n", $nl
$newLines = $newRaw -split [regex]::Escape($nl)
# genau ein abschließendes Newline des Snippet-Files ist Dateiformat, kein Inhalt:
if ($newLines.Count -gt 0 -and $newLines[-1] -eq '') {
    $newLines = $newLines[0..($newLines.Count - 2)]
}
$out = @()
if ($From -gt 1) { $out += $lines[0..($From - 2)] }
$out += $newLines
if ($To -lt $lines.Count) { $out += $lines[$To..($lines.Count - 1)] }
[System.IO.File]::WriteAllText((Resolve-Path $Doc), ($out -join $nl), $utf8)
"OK: $Doc Zeilen $From..$To -> $($newLines.Count) neue Zeilen (gesamt $($out.Count))"
