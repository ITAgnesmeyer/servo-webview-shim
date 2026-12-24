# servo-webview-shim

Servo als eingebettete WebView in eine native Host-App (hier: **.NET / WinForms**) —
ohne Browser-Shell, ohne Chromium/WebView2.

Der Rust-Shim (`rust/`) baut Servo (`libservo`) zu einer `cdylib` mit schlankem
C-ABI. Das WinForms-Control (`dotnet/ServoWebView/`, eigenes Projekt mit
NuGet-Perspektive) enthält den kompletten Betrieb — ein `UserControl`, das in
sein eigenes `HWND` rendert und in jedem Container nutzbar ist; die
Beispiel-App (`example/`) ist nur dünner Host.
Abgedeckt: Pump-basierter Eventloop, Rendering, Maus/Tastatur/Rad,
Scrollbar (der Host zeichnet sie selbst — Servo kann das nicht upstream),
Rechtsklick-Kontextmenü (Einträge von Servo, Popup vom Host), Hover-Mauszeiger
(Hand über Links, I-Beam über Text), Link-Hover-Event (Ziel-URL als Status-Text,
z. B. für Statusleiste oder Fenstertitel), Seiten-Metadaten (URL/Titel/Ladestatus
folgen der Navigation per Events), `window.close()`/Crash-Signal, Zoom
(Strg +/-/0 und Strg+Mausrad, dazu die Pinch-Brücke `AdjustPinchZoom`, P40),
Abbruch einer laufenden Fahrt (`Stop`, P40), Resize und DPI-Wechsel, Vollbild
(`requestFullscreen`/Esc), `<select>`-Dropdowns, Tooltips und `alert`/
`confirm`/`prompt`-Dialoge, Tastatur-Wiederholung und IME-Komposition sowie
JS-Auswertung aus dem Host (`EvaluateJavaScriptAsync`) und ein
WebView2-artiger Message-Kanal (`window.chrome.webview`, `PostWebMessage`)
sowie Mini-DevTools als eigene Inspect-Seite (`ServoDevTools`, F12; Konsole
seit P31 über den nativen Kernel-Kanal als Event `ConsoleMessage`, Rest ohne
neuen ABI); `window.open`/`target=_blank` öffnet echte Zusatzfenster
(synchrones `NewWindowRequested`-Event, Bibliotheks-Default-Popup oder
`AcceptNewWindow` ins eigene Control);
WebGPU ist einkompiliert und prozessweit schaltbar — standardmäßig aus (`ServoWebViewControl.WebGpuEnabled`);
für Web-Kompatibilität sind IndexedDB, der `:has()`-Selector und IntersectionObserver prozessweit schaltbar — im Beispiel standardmäßig an (`ServoWebViewControl.IndexedDbEnabled` / `CssHasSelectorEnabled` / `IntersectionObserverEnabled`);
die Seitenkonsole kommt nativ aus dem Kern ins Event `ConsoleMessage`; Kernel-Fehler melden prozessweit über `KernelError`, und der eingebaute DevTools-Server (Firefox-DevTools per `localhost:PORT`) ist standardmäßig dicht (`DevToolsConnectionsAllowed` aus, Port: `DevToolsPort`);
mehrere WebViews pro Prozess teilen sich die eine Servo-Instanz (`--two`).

**Status:** funktionsfähiger Prototyp. Rendering, Navigation (inkl. HTTPS),
Scrollen, Kontextmenü und Tastatureingabe sind getestet; die Beispiel-App hat
seit P43 eine Browser-Leiste (`ServoNavigationBar`: Icon-Knöpfe für
Zurück/Vor/Stopp/Neu laden + Adressfeld) und eine Statusleiste (Adresse bzw.
Link-Ziel), aber weiterhin keine Browser-Shell (Tabs, Lesezeichen, Downloads);
exportiert wird nur, was in [`docs/embedding.md`](docs/embedding.md)
dokumentiert ist.

## Repo-Layout

```
rust/                     cdylib-Crate: Servo -> C-ABI
  build.ps1               Build-Skript (leitet Servo-/GStreamer-Pfade ab,
                          kopiert die fertige DLL nach lib\)
  .cargo/config.toml      Windows-Build-Einstellungen (wie Servo)
lib/                      zentrale Ablage der servo_webview_shim.dll (gebaut,
                          nicht committet): lib\release\ und lib\debug\
Directory.Build.props     kopiert lib\ in die Bin-Ordner aller DotNet-Projekte
dotnet/ServoWebView/      WinForms-Control als eigenes Projekt (NuGet-Vorbild)
  ServoWebViewControl.cs  WebView als UserControl (in beliebigem Container)
  ServoNavigationBar.cs   Browser-Leiste als eigenes Steuerelement (P43)
  NativeServo.cs          P/Invoke-Bindungen an servo_webview_shim.dll
  NativeScrollBar.cs      Overlay-Scrollbars (Win32-Klasse "ScrollBar")
example/ServoWebViewExample/   Beispiel-Host (net10.0-windows, ProjectReference)
  MainForm.cs             Formular mit Browser-Rahmen (Leiste + Statusleiste)
servo-webview-shim.slnx   .NET-Solution (Control + Beispiel)
CHANGELOG.md              Wechselhistorie (je Plan gruppiert)
docs/embedding.md         ABI-Referenz: Inhaltsverzeichnis (Kapitel unter docs/embedding/)
docs/plans.md             Arbeitsplan: Status-Tabelle aller Pläne (P1…)
docs/plans/               je Plan ein Dokument (p1-….md … p28-….md)
```

Der **Servo-Quellcode ist nicht Teil dieses Repos.** Er wird zur Buildzeit als
Pfad-Dependency eingebunden (Standard: Ordner `servo` eine Ebene über diesem Repo).

## Voraussetzungen (Windows x86_64)

| Was | Womit prüfen |
|---|---|
| Visual Studio Build Tools (MSVC, **inkl. `clang-cl` und `lld-link`**) | `where clang-cl lld-link` |
| Rust-Toolchain laut [`rust/rust-toolchain.toml`](rust/rust-toolchain.toml) | `rustc --version` |
| Servo-Checkout, gebaut (`x.py build` genügt, um C++-Anteile + GStreamer-SDK zu holen) — alternativ der Repo-eigene Submodule `external/servo` (unten) | `<servo>\target\release\` vorhanden |
| .NET SDK 10 (nur für die Beispiel-App) | `dotnet --version` |

Empfohlenes Verzeichnis-Layout:

```
D:\dev\servo\               <- Servo-Checkout  (oder beliebig, siehe SERVO_ROOT)
D:\dev\servo-webview-shim\  <- dieses Repo
```

Geht auch ohne separaten Checkout: dieses Repo enthält Servo als
**Git-Submodule** `external/servo` (festgenagelt auf den Pin unten). Mit
`git submodule update --init` (oder `git clone --recurse-submodules`) ist der
Build-Ordner komplett — `build.ps1` und die Beispiel-App nutzen ihn als
Rückfall und legen die Cargo-Konvention `..\servo` bei Bedarf selbst als
Junction an. Der Unterordner `tests/wpt` (~200 000 Dateien, für den Build
unnötig) ist im Submodule per Sparse-Checkout ausgenommen.

## Schnellstart

```powershell
# 1. Servo einmal bauen (lädt auch das GStreamer-SDK herunter)
cd D:\dev\servo
./x.py build --release

# 2. Dieses Repo daneben auschecken
git clone https://github.com/<dein>/servo-webview-shim.git
#    (statt eigener Checkout in Schritt 1: clone --recurse-submodules,
#     dann Servo im Submodule einmal mit x.py build --release bauen)

# 3. Shim bauen (lädt Servos target/-Verzeichnis mit fertigen Artefakten als
#    Cache, legt das Ergebnis zentral ins Repo)
cd servo-webview-shim\rust
.\build.ps1                      # -> <repo>\lib\release\servo_webview_shim.dll

# 4. Beispiel-App bauen und starten
cd ..\example\ServoWebViewExample
dotnet build
bin\Debug\net10.0-windows\ServoWebViewExample.exe
```

Die DotNet-Projekte kopieren `lib\release\servo_webview_shim.dll` bei jedem
Build in ihre Output-Ordner — aber nur beim Bauen: nach jedem `rust/build.ps1`
also erneut `dotnet build` ausführen, sonst läuft die App mit der alten DLL
weiter. Mit `dotnet build -p:ShimProfile=debug` holen sie stattdessen die
Debug-Variante aus `lib\debug\` (C#- und Shim-Profil sind unabhängig; der
Default bleibt release). Die Beispiel-App findet das GStreamer-Runtime über
`SERVO_ROOT` bzw. die Ordner-Konvention.

Andere Startseite: `ServoWebViewExample.exe https://example.com` oder
`$env:SERVO_EXAMPLE_URL`. `--two` zeigt zwei unabhängige Views im selben
Prozess (geteilte Servo-Instanz).

## Konfiguration

| Variable | Wirkung |
|---|---|
| `SERVO_ROOT` | Pfad zum Servo-Checkout (Build **und** Beispiel-App). Ohne sie gilt: `servo` eine Ebene über diesem Repo, dann Submodule `external/servo`. |
| `SERVO_SHIM_DLL` | Direkter Pfad zur fertigen DLL (überschreibt `lib\` und `SERVO_ROOT` im Build). |
| `SERVO_EXAMPLE_URL` | Startseite der Beispiel-App. |
| `SERVO_DEVTOOLS` | an der Beispiel-App (aus): startet Servos eingebauten DevTools-Server (Port 7000, Marke `D:<port>` im Titel) und erlaubt Firefox-DevTools über `about:debugging` → Netzwerk-Adresse → `localhost:7000` → Verbinden → Untersuchen; Bibliotheks-API dafür: `ServoWebViewControl.DevToolsServerEnabled` ([P31](docs/plans/p31-konsole-fehler-devtools-server.md), [Einbettung 05](docs/embedding/05-javascript-und-inspektion.md)). |
| `RUST_LOG` | Logstufe von Servo/Shim (`error`, `warn`, `info`); Ausgabe auf `stderr`. |
| Feature `media-gstreamer` | an (Default): Video/Audio über GStreamer, benötigt das SDK aus dem Servo-Checkout. `.\build.ps1 -NoGStreamer` baut ohne. |

**Versionierung:** `rust/rust-toolchain.toml` muss zur Toolchain des Servo-Checkouts
passen, sonst können dessen Artefakte nicht wiederverwendet werden und der Build
braucht sehr lange (bzw. schlägt fehl). Getestet mit Servo `main@1884f3b2cd8`
(482d1b148b1 + 84 Commits, Stand 21.12.2026; s. P27/P37)
und Rust `1.99.1`; `rust/Cargo.lock` ist auf die in Servo verwendete
Abhängigkeitsauflösung gehalten.

**Checkout an anderer Stelle:** Cargo kann den Pfad einer Pfad-Dependency nicht per
Umgebungsvariable biegen, `rust/Cargo.toml` muss ihn also enthalten. Zwei Wege
(`build.ps1` legt die Junction in a) selbst an, wenn `..\servo` fehlt und ein
Checkout auffindbar ist):

```powershell
# a) Verknüpfung in die Konvention legen (nichts am Checkout geändert)
New-Item -ItemType Junction -Path D:\dev\servo -Target D:\anderswo\servo
# b) oder in rust/Cargo.toml eine Zeile anpassen:
#    servo = { path = "../../anderswo/servo/components/servo" }
```

## Selbst in eine App einbetten

1. `rust/build.ps1` ausführen (legt die DLL nach `lib\`).
2. `servo_webview_shim.dll` (plus GStreamer-`bin` im `PATH`) zur App kopieren.
3. [`dotnet/ServoWebView/NativeServo.cs`](dotnet/ServoWebView/NativeServo.cs)
   als P/Invoke-Vorlage nehmen und [`docs/embedding.md`](docs/embedding.md) beachten —
   insbesondere: alle Aufrufe vom UI-Thread, physische Pixel, `pump` periodisch
   aufrufen, Start-URL über `create` (nicht über `load_url`) übergeben., und nach
   dem letzten `destroy` einmal `servo_webview_shutdown` aufrufen, damit Servos
   Threads vor dem Prozess-Exit sauber enden (sonst bleiben sie beim
   `ExitProcess` hängen).
   Unter WinForms geht's kürzer: auf das Projekt `dotnet/ServoWebView`
   verweisen (ProjectReference; später als NuGet-Paket `ServoWebView`, siehe
   `docs/plans/p10-steuerung-nuget.md`) und das `ServoWebViewControl` platzieren — alles
   andere erledigt es selbst.

Andere Hosts (Win32/C++, WPF, Avalonia …) funktionieren nach demselben Muster;
die Beispiel-App ist bewusst minimalistisch gehalten.

## Bekannte Grenzen

Die Einzelheiten liegen in den Plan-Dokumenten unter
[`docs/plans/`](docs/plans/) – dort je Plan: Befund, Umsetzung und die
dokumentierte Restgrenze; der Status (✅/🟨/⬜) steht in der Tabelle von
[`docs/plans.md`](docs/plans.md). Die Historie: [`CHANGELOG.md`](CHANGELOG.md).

Die gröbsten Restgrenzen auf einen Blick:

- **MediaSource (DASH/HLS-Player) fehlt im Servo-Kern** (upstream
  servo/servo#22416, offen — seit 11/2026 wieder aktiv: zugewiesen mit
  Milestone, Prototyp-PRs geschlossen, nichts gemergt; Details in
  [P25-Nachlese](docs/plans/p25-videos-zdf-mse.md)) – MSE-Player starten
  gar nicht; milde Auswege:
  HLS-Workaround `HlsPlaylistFixEnabled` (`SERVO_HLS_FIX=1`, aus) und
  ZDF-Fallback `ZdfHlsFallbackEnabled` (`SERVO_ZDF_HLS=1`, aus; seit 12.2026
  auch Live-/`/play/`-Routen über eigene absolutierte Playlists)
  ([P25](docs/plans/p25-videos-zdf-mse.md), [P26](docs/plans/p26-zdf-hls-fallback.md)).
- **Natives HLS mit relativen Playlist-URIs** stirbt am Basis-URI-Verlust der
  `servosrc://`-Bridge – absolute Playlists und progressive Quellen spielen
  ([P25](docs/plans/p25-videos-zdf-mse.md)).
- **Externe SVG-Sprites** (`<use href="datei.svg#id">`) löst Servo nicht auf –
  Polyfill `SvgSpriteInliningEnabled` (default-an, `SERVO_SVG_SPRITE=0` aus);
  Grenzen: Cross-Origin, Shadow-DOM, CSP
  ([P23](docs/plans/p23-externe-svg-sprites.md)).
- **Pref-behinderte Web-Features** (`:has()`, SVG-CSS/`pointer-events`,
  `aspect-ratio` nicht-ersetzt, IntersectionObserver, IndexedDB, WebGPU,
  Async Clipboard via `dom_async_clipboard_enabled`) sind
  bei Servo per Default aus – die Beispiel-Schalter stehen im Einführungstext
  oben; für die beiden Stylo-Schalter (`CssHasSelectorEnabled`,
  `CssSvgPropertiesEnabled`) muss die Stylo-Rev zur Servo-Rev passen
  (Prüfung: `cargo tree -i stylo_static_prefs` in `rust/` zeigt genau eine
  Instanz), sonst schreiben die Schalter ins Leere
  ([P16](docs/plans/p16-web-kompatibilitaet.md),
  [P20](docs/plans/p20-pointer-events.md),
  [P24](docs/plans/p24-aspect-ratio.md); Pflichtliste in
  [P27](docs/plans/p27-checkout-update.md); Clipboard:
  [P35](docs/plans/p35-async-clipboard-pref.md)).
- **MIME-Eingriff** (Rohtext für `.md`/`.csv` & Co.) triggert über URL-Muster
  (Endung/Query/Pfad), der Vorabruf tauscht nur die Cookie-Zeile –
  `MimeRetypeEnabled`/`MimeDefaultsEnabled`/`AddMimeRule`
  ([P21](docs/plans/p21-mime-typ-eingriff.md),
  [P22](docs/plans/p22-trefferquellen-mime.md)).
- **Tooltips** nur über `<img alt>` (Servo bridgt kein `title`);
  `<select>`-Dropdowns schließen sich beim Öffnen selbst (upstream
  servo/servo#50239) – das Beispiel öffnet per Zweit-Klick; ColorPicker,
  FilePicker und IME-Panel werden bewusst abgebrochen
  ([P3](docs/plans/p3-bridge-embedder-controls.md)).
- **`window.open`-Anfragen** kommen URL- und typlos an (beides folgt später
  über die Kind-Events); Popup-Größen überträgt der Kern gar nicht erst
  (`CreateNewWebViewRequest` enthält nur Servo + Responder, kein
  `WindowFeatures` in `components/` — die ältere Dokuannahme war gegen
  `91b6a64324c` falsch, s. P40-Schritt 1)
  ([P14](docs/plans/p14-neues-fenster.md)); Kneif-Zoom bridgt der Shim seit
  P40 (`AdjustPinchZoom`, Gesten-Erkennung beim Host), Tastatur-/Rad-Zoom
  schon ([P2](docs/plans/p2-zoom-per-strg-wheel.md)).
- **Stop bricht dokumentseitig ab** (`servo_webview_stop`, P40): Die Fahrt
  endet im Ladestatus `Stopped`, die Seite wird nie fertig — aber schon
  gestartete Ressourcen-Verbindungen laufen kernseitig aus (upstream-TODO
  `AbortLoadUrl` in `stop_loading`), werden also weitergelesen, nur
  verwaisen ihre Ergebnisse. Harte Absagen *vor* der Fahrt bleiben Sache des
  abbrechbaren `NavigationStarting`-Events (P30); seitean existiert
  `window.stop()` ([P40](docs/plans/p40-stop-und-pinch.md),
  [P30](docs/plans/p30-navigation-und-verlauf.md)).
- **Pump** nicht vsync-getrieben, sondern adaptiv 16/250 ms mit
  Wake-up-Meldung (`WM_APP+29`, `servo_webview_take_wakeup`;
  [P4](docs/plans/p4-pump-bedarfsgesteuert.md),
  [P29](docs/plans/p29-wakeup-signal-fuer-den-eventloop.md)); **IME-Komposition** mangels
  installierter fernöstlicher IME nur statisch geprüft
  ([P5](docs/plans/p5-tastatur-ime.md)).
- **Log-Ausgaben des Kerns sind synchron**: leitet der Host Servo-`stderr` in
  eine Pipe um, muss er sie fortlaufend lesen — eine volle Pipe stoppt den
  schreibenden Thread, die Seite wirkt dann timer-stehend, obwohl Engine und
  Host gesund sind ([P29](docs/plans/p29-wakeup-signal-fuer-den-eventloop.md)).
- **JS/Message-Kanal:** Ergebnisse WebDriver-artig serialisiert, Kanal
  transportiert JSON statt strukturiertes Klonen, eigene UserSkripte wirken ab
  nächster Navigation ([P11](docs/plans/p11-javascript-auswerten.md),
  [P12](docs/plans/p12-message-kanal.md)); **Mini-DevTools** ohne
  Konsolen-Historie; DOM-Baum+CSS erst mit DevTools-Server als Panel-
  Inspektor ([P38](docs/plans/p38-devtools-inspektor-in-der-app.md)) und dort
  ohne Seiten-Highlight und ohne Live-Mutationen (beide kernseitigen
   Abrufpfade bringen den DevTools-Server-Thread zu Panic — P38-Befunde) ([P13](docs/plans/p13-mini-devtools.md)).
- **Skripte abschalten** (`ScriptsBlocked`, `SERVO_SCRIPTS_BLOCKED=1`, aus;
  `IsJavaScriptEnabled`, `SERVO_JS=0`, an) erfasst Netzlasten mit Ziel `script`,
  Host-Auswertungen und — ab der nächsten Ladung — die Shim-Brücken;
  Inline-Skripte, On-Attribute, `javascript:`-Fahrte und Worker bleiben
  unerfasst (kernseitig ohne Hebel, nur Dokument-CSP)
  ([P32](docs/plans/p32-skripte-abschalten.md),
  [P33](docs/plans/p33-brueckenskripte-folgen-js-schalter.md)).
- **Persistente Profile** nur vor der ersten Control-Erzeugung setzbar
  (`StorageDirectory`, `SERVO_DATA_DIR`;
  [P18](docs/plans/p18-storage-directory.md)); ebenso die `Opts`-Nachbarn
  Cache-Ziel/Root-Zertifikate/hosts-Datei (`SERVO_CACHE_DIR`,
  `SERVO_CERT_FILE`, `SERVO_HOST_FILE`; Disk-Cache braucht die Pref
  `network_http_disk_cache_enabled`; `ignore_certificate_errors` bewusst
  nicht exponiert;
  [P36](docs/plans/p36-profil-und-tls-ergaenzungen.md)); generische Prefs wirken nach
  dem Start nur für neue Dokumente (Neuladen;
  [P17](docs/plans/p17-generischer-pref-schalter.md)). Seit P28 ist die Menge
  aufzählbar (`PreferenceCount`/`PreferenceNames`/`GetPreferenceType`/
  `GetPreferenceDefault`, Beispiel: `SERVO_PREF_DUMP=1`) — Schalten ohne
  Feldnamens-Kenntnis; im Beispiel öffnet F2 einen interaktiven Dialog dazu
  (Ansehen, Filtern, Setzen); die Stylo-Schalter bleiben außerhalb (P16/P20;
  [P28](docs/plans/p28-pref-aufzaehlung.md)).
- **YouTube: Ergebnisliste leer** – nicht Layout, sondern Kern-JS: die
  SPA-Elemente behalten ihre Stub-Klasse (Lazy-Upgrade der Polymer-Klassen
  schließt nie), das serverseitige `hidden` am Ergebnis-Container bleibt;
  kein Pref-/UA-Hebel, Host-Unhide wäre nur Teilreparatur
  ([P39](docs/plans/p39-youtube-suchliste.md)).
- **Wikipedia lässt den Kern hardcrashen** (Checkout `91b6a64324c`,
  `0xc0000409`/FAST_FAIL 0x39, Thread *Script*, Frame
  `script::dom::node::Node::insert`): **hermetisch reproduziert** — Auslöser ist die
  MediaWiki-Modul-Kaskade (centralNotice-Misch-Payload); weder einzelnes Modul
  noch Menge, sondern ein Zeitfenster, in dem Modul-DOM-Arbeit mit
  Parser-Insertions überlappt; kein Regressionsthema (Baseline crasht auch). Hebel:
  `SERVO_SCRIPTS_BLOCKED=1` verhindert den Crash um den Preis fehlender
  Skripte; sonst Grenze
  ([P41](docs/plans/p41-wikipedia-crash-skript-thread.md)).
- **surfman-Startwarnung** („GPU selection symbols“) ist Cosmetic: die
  Hersteller-Marken für die Hybridgrafik-Auswahl muss die **Haupt-EXE**
  exportieren (`declare_surfman!()`), und eine .NET-Exe kann das nicht — ohne
  practicalen Host-Hebel, kein Funktionsfehler, auch in gesunden Läufen
  identisch ([P42](docs/plans/p42-surfman-gpu-symbole.md)).
- **CI** ([P9](docs/plans/p9-ci.md)) und **NuGet-Paket**
  ([P10](docs/plans/p10-steuerung-nuget.md)) sind als ⏸ zurückgestellt: Repo ist
  submodule-seitig selbstgenügsam; beide werden langfristig nicht bearbeitet
  und nur nach **manueller Freigabe** reaktiviert, wenn die grundlegenden
  Punkte (P27/P28/P31) abgearbeitet sind.

## Lizenz

Der Shim-Code steht unter **MPL-2.0** ([`LICENSE`](LICENSE)), weil die fertige DLL
libservo (MPL-2.0) enthält; die Beispiel-App darf als MF/Demo unter MIT betrachtet
werden. Servo selbst ist MPL-2.0 — dieses Repo verteilt keinen Servo-Quellcode.
