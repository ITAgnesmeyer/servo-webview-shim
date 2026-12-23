# P42 — surfman-Startwarnung: GPU-Auswahl-Symbole im Host fehlen

Status: ⬜ (notiert 23.12.2026 „für später“; reine Cosmetics, kein Fehlerbild)

## Beobachtung

Jeder Start des Beispiels (und jedes jeden anderen Hosts, der den Shim lädt)
meldet einmalig auf `stderr`:

```text
surfman: Could not find the NVIDIA and/or AMD GPU selection symbols. Your
application may end up using the wrong GPU (discrete vs. integrated). To fix
this issue, ensure that you are using the MSVC version of Rust and invoke the
`declare_surfman!()` macro at the root of your crate.
```

## Was dahintersteckt

- Servo hängt `surfman` 0.14.0 (Registry, Workspace-Dep in `Cargo.toml`
  Zeile 254) als Fenster-/GL-Oberflächenbibliothek ein. Bei der
  Initialisierung prüft surfman, ob im Prozess die GPU-Auswahl-Symbole der
  Hersteller
  existieren — die Konvention für Hybridgrafik (NVIDIA Optimus, AMD
  PowerXpress): Der Treiber-Lader liest beim Prozessstart exportierte Marken
  wie `NvOptimusEnablement` / `AmdPowerXpressRequestHighPerformance` aus der
  **Haupt-EXE** und entscheidet danach, ob dedizierte oder integrierte GPU
  angebunden wird.
- Diese Exporte erzeugt surfman über das Macro `declare_surfman!()`, das im
  **Wurzel-Crate des ausführbaren Programms** aufgerufen werden muss. Unser
  Host ist aber `ServoWebViewExample.exe` (.NET) — eine CLR-Exe kann keine
  Exporte dieser Art bereitstellen, und die Shim-DLL zählt nicht: gesucht
  wird in der Exporttabelle der Hauptdatei.

## Einordnung

- **Rein kosmetisch/Leistungsthema:** höchstens falsche GPU-Wahl auf
  Hybridgrafik-Rechnern. Kein Funktionsfehler, keine Crash-Beteiligung —
  die Zeile erscheint identisch in Läufen, die nicht crashen (P41-Vergleich:
  de.wikipedia- und Mirror-Fahrten leben bis zum Timeout, melden aber
  dieselbe Warnung; der P41-Script-Thread-Crash hat damit nichts zu tun).
- Auf Rechnern ohne Hybridgrafik (hier: klassische iGPU/DGPU-Konstellation
  ohne Umschaltlogik bzw. Desktop) ist die Meldung gegenstandslos.

## Hebel, falls es je jemand genau wissen will (Host-Seite, Servo unangetastet)

1. Kleine native Stub-DLL…, die **als EXE-Export** lebt: praktisch also ein
   winziger nativer Launcher, der die CLR-Exe startet — unverhältnismäßig
   für ein Beispielprogramm.
2. `Set-GraphicsStreamPerThread`/`D3DKMT`-Tricks sind irrelevant — es geht
   nur um den Prozessstart-Moment.
3. .NET-seitig gibt es keinen Supported-Weg, Exporte in die eigene EXE zu
   schreiben (PE-Editoren wären ein Hack).

Deshalb: **nicht umsetzen, nur notieren.** Die Warnung darf im Beispiel-
`stderr` bleiben; wer sie stört, filtert die Zeile am Host-Ausgang.
