# servo-webview-shim

> **Zweig `registry-dep` (Experiment):** Servo kommt hier als **crates.io-Paket**
> (`servo = "=0.9.0"`) statt als Quell-Checkout/Submodule — der Build braucht
> keinen Servo-Checkout mehr. Grenzen dieses Standes: Caret-Hervorhebung bei
> IME-Komposition fehlt (API kam 1 Tag nach dem 0.9.0-Snapshot, ab 0.10.0 drin)
> und Video/Audio (`-GStreamer`) verlangt ein separat installiertes
> GStreamer-SDK. Details: [docs/registry-notes.md](docs/registry-notes.md).

Servo als eingebettete WebView in eine native Host-App (hier: **.NET / WinForms**) —
ohne Browser-Shell, ohne Chromium/WebView2.

Der Rust-Shim (`rust/`) baut Servo (`libservo`) zu einer `cdylib` mit schlankem
C-ABI. Eine WinForms-Beispiel-App (`example/`) zeigt den kompletten Betrieb —
als wiederverwendbares `ServoWebViewControl` (`UserControl`, rendert in sein
eigenes `HWND`, in jedem Container nutzbar), das Formular ist nur dünner Host.
Abgedeckt: Pump-basierter Eventloop, Rendering, Maus/Tastatur/Rad,
Scrollbar (der Host zeichnet sie selbst — Servo kann das nicht upstream),
Rechtsklick-Kontextmenü (Einträge von Servo, Popup vom Host), Hover-Mauszeiger
(Hand über Links, I-Beam über Text), Link-Hover-Event (Ziel-URL als Status-Text,
z. B. für Statusleiste oder Fenstertitel), Seiten-Metadaten (URL/Titel/Ladestatus
folgen der Navigation per Events), `window.close()`/Crash-Signal, Zoom
(Strg +/-/0 und Strg+Mausrad), Resize und DPI-Wechsel, Vollbild
(`requestFullscreen`/Esc), `<select>`-Dropdowns, Tooltips und `alert`/
`confirm`/`prompt`-Dialoge sowie Tastatur-Wiederholung und IME-Komposition;
mehrere WebViews pro Prozess teilen sich die eine Servo-Instanz (`--two`).

**Status:** funktionsfähiger Prototyp. Rendering, Navigation (inkl. HTTPS),
Scrollen, Kontextmenü und Tastatureingabe sind getestet; es gibt **keine**
Browser-Shell (Tabs, History-Buttons) und nur die in
[`docs/embedding.md`](docs/embedding.md) dokumentierten Exporte.

## Repo-Layout

```
rust/                     cdylib-Crate: Servo -> C-ABI
  build.ps1               Build-Skript (cargo build, optional -GStreamer)
  .cargo/config.toml      Windows-Build-Einstellungen (wie Servo)
example/ServoWebViewExample/   WinForms-Host (net10.0-windows)
  ServoWebViewControl.cs  WebView als UserControl (in beliebigem Container)
  MainForm.cs             dünnes Beispiel-Formular (Control + Dock=Fill)
  NativeScrollBar.cs      Overlay-Scrollbars (Win32-Klasse "ScrollBar")
docs/embedding.md         ABI, Thread-/Pixel-Konvention, Aufrufreihenfolge
docs/plans.md             Arbeitsplan: Grenzen abbauen (Status je Schritt)
docs/registry-notes.md    Dieser Zweig: Servo als crates.io-Paket (Befunde)
```

Der **Servo-Quellcode ist nicht Teil dieses Repos** — und wird hier auch nicht
als Checkout gebraucht: `rust/Cargo.toml` zieht die Engine als Crate-Paket
(`servo` + ~84 `servo-*`-Pakete) direkt von crates.io.

## Voraussetzungen (Windows x86_64)

| Was | Womit prüfen |
|---|---|
| Visual Studio Build Tools (MSVC, **inkl. `clang-cl` und `lld-link`**) | `where clang-cl lld-link` |
| Rust-Toolchain laut [`rust/rust-toolchain.toml`](rust/rust-toolchain.toml) | `rustc --version` |
| CMake + Python (nur für MozJS' SpiderMonkey-Build, wie überall, wenn Servo aus Quellen gebaut wird) | `where cmake python` |
| .NET SDK 10 (nur für die Beispiel-App) | `dotnet --version` |
| Optional Video/Audio: GStreamer-SDK/Runtime ≥ 1.22 (getrennt installierbar) | `-GStreamer`-Schalter in `build.ps1` |

Es genügt **ein** Verzeichnis — dieses Repo. Kein Servo-Checkout, keine
Junctions, keine `SERVO_ROOT`-Konvention:

```
D:\dev\servo-webview-shim\   <- dieses Repo, alles drin
```

## Schnellstart

```powershell
# 1. Dieses Repo auschecken (kein --recurse-submodules noetig)
git clone https://github.com/<dein>/servo-webview-shim.git
cd servo-webview-shim\rust

# 2. Shim bauen — der Erstbau kompiliert die ganze Servo-Engine inkl.
#    SpiderMonkey aus crates.io und dauert deutlich (danach inkrementell)
.\build.ps1                      # -> rust\target\release\servo_webview_shim.dll
.\build.ps1 -GStreamer -GStreamerSdk C:\gstreamer   # optional mit Video/Audio

# 3. Beispiel-App bauen und starten
cd ..\example\ServoWebViewExample
dotnet build
bin\Debug\net10.0-windows\ServoWebViewExample.exe
```

Die Beispiel-App übernimmt die Shim-DLL automatisch in ihren Output-Ordner und
findet ein separat installiertes GStreamer-Runtime über `GSTREAMER_ROOT` bzw.
die Standardinstallationspfade.

Andere Startseite: `ServoWebViewExample.exe https://example.com` oder
`$env:SERVO_EXAMPLE_URL`. `--two` zeigt zwei unabhängige Views im selben
Prozess (geteilte Servo-Instanz).

## Konfiguration

| Variable | Wirkung |
|---|---|
| `GSTREAMER_ROOT` | Pfad zu einem separat installierten GStreamer-SDK/Runtime (Build mit `-GStreamer` **und** Laufzeit der Beispiel-App). Ohne sie sucht die App die Standardinstallationspfade. |
| `SERVO_SHIM_DLL` | Direkter Pfad zur fertigen DLL (überschreibt `rust\target\…` im `.csproj`). |
| `SERVO_EXAMPLE_URL` | Startseite der Beispiel-App. |
| `RUST_LOG` | Logstufe von Servo/Shim (`error`, `warn`, `info`); Ausgabe auf `stderr`. |
| Feature `media-gstreamer` | **aus** (Default): an schaltet `.\build.ps1 -GStreamer` es zu — dann sind Build-SDK und Runtime-DLLs selbst beizubringen (Servos x.py liefert hier keins mehr mit). Ohne Feature: kein Video/Audio. |

**Versionierung:** Gepinnt wird exakt `servo = "=0.9.0"` (crates.io, Snapshot von
Servo `main@d3c09dcb1e3`, 1.12.2026); `rust/Cargo.lock` hält die komplette
Auflösung (~1000 Pakete) fest. Servo publiziert im Monatsrhythmus — das Pin bei
`cargo update -p servo` bewusst neu setzen, die API springt zwischen Versionen
(siehe IME-Kommentar in `rust/src/lib.rs`).

**Warum überhaupt das Paket statt Quell-Checkout?** Diskussion und Details:
[docs/registry-notes.md](docs/registry-notes.md).

## Selbst in eine App einbetten

1. `rust/build.ps1` ausführen.
2. `servo_webview_shim.dll` (plus GStreamer-`bin` im `PATH`) zur App kopieren.
3. [`example/ServoWebViewExample/NativeServo.cs`](example/ServoWebViewExample/NativeServo.cs)
   als P/Invoke-Vorlage nehmen und [`docs/embedding.md`](docs/embedding.md) beachten —
   insbesondere: alle Aufrufe vom UI-Thread, physische Pixel, `pump` periodisch
   aufrufen, Start-URL über `create` (nicht über `load_url`) übergeben.
   Unter WinForms geht's kürzer: `ServoWebViewControl.cs` (plus
   `NativeScrollBar.cs`) in das eigene Projekt übernehmen und das Control
   platzieren — alles andere erledigt es selbst.

Andere Hosts (Win32/C++, WPF, Avalonia …) funktionieren nach demselben Muster;
die Beispiel-App ist bewusst minimalistisch gehalten.

## Bekannte Grenzen / To-dos

Abbauplan mit Fortschritt: [`docs/plans.md`](docs/plans.md).

- Von den Embedder-Controls sind Kontextmenü, `<select>`-Dropdowns, Tooltips
  und die einfachen Dialoge (`alert`/`confirm`/`prompt`) gebridgt; ColorPicker,
  FilePicker und IME-Panel werden bewusst nicht durchgereicht (Antwort =
  Abbruch). Zwei Grenzen dabei: Servo bridgt für Tooltips nur Alt-Texte von
  `<img>`-Elementen (das `title`-Attribut löst nichts aus), und ein Dropdown
  schließt sich beim Öffnen selbst (upstream servo/servo#50239) — das Beispiel
  öffnet es deshalb per Zweit-Klick. Neue Fenster (`window.open`/`target=_blank`)
  werden als Event gemeldet und bewusst verworfen — Servo liefert bei der
  Anfrage keine URL. Gebridgte Delegate-Pfade sonst: Hover-Mauszeiger
  (`notify_cursor_changed`), Status-Text/Link-Hover
  (`notify_status_text_changed`), URL/Titel/Ladestatus
  (`notify_url_changed`/`notify_page_title_changed`/`notify_load_status_changed`),
  close und Crash (`notify_closed`/`notify_crashed`), Vollbild
  (`notify_fullscreen_state_changed`; die Esc-Taste handled der Host per `servo_webview_exit_fullscreen`),
  Fenster-Anfragen (`request_create_new`).
- Zoom: Tastatur (Strg +/-/0) und Strg+Mausrad sind angebunden. Eigenen
  Menü-Eintrag kann der Host über die öffentlichen `ZoomIn/Out/Reset`-Methoden
  selbst bauen; Pinch-Gesten (`InputEvent::Gesture`) sind nicht gebridgt. Der
  Zoom überlebt Navigationen.
- Resize/DPI: Rendering folgt. Der Pump ist nicht vsync-getrieben (das liefert
  Servos öffentliche API dem Embedder nicht), sondern adaptiv: 16 ms bei
  Animation oder frischer Eingabe, 60 ms im Idle (`servo_webview_animating`).
- Multi-WebView pro Prozess: Alle Handles teilen die eine Servo-Instanz
  (Servos globale `Opts` vertragen nur ein `build()`); getestet mit
  `ServoWebViewExample.exe --two` (zwei Views, eine schließbar).
- Tastatur/IME: Sondertasten per VK-Tabelle, Zeichen als Commit; Auto-Wiederholung
  (`event.repeat`) und IME-Komposition (`WM_IME_COMPOSITION` → Update/Commit/
  Dismissed) sind gebridgt — der IME-Pfad ist mangels installierter fernöstlicher
  IME nur statisch geprüft.
- CI ist noch nicht eingerichtet, aber auf diesem Zweig **trivial geworden**:
  kein Submodule/Checkout mehr nötig, ein Windows-Job wäre nur noch
  `cargo build --release` + `dotnet build` mit Registry-Cache. Bewusst fehlt
  die Datei noch: der Kaltbau der Engine (Stunden) will vorher als Cache- bzw.
  Schedule-Frage designiert sein.

## Lizenz

Der Shim-Code steht unter **MPL-2.0** ([`LICENSE`](LICENSE)), weil die fertige DLL
libservo (MPL-2.0) enthält; die Beispiel-App darf als MF/Demo unter MIT betrachtet
werden. Servo selbst ist MPL-2.0 — dieses Repo verteilt keinen Servo-Quellcode.
