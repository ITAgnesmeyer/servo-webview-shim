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
(Strg +/-/0 und Strg+Mausrad), Resize und DPI-Wechsel, Vollbild
(`requestFullscreen`/Esc), `<select>`-Dropdowns, Tooltips und `alert`/
`confirm`/`prompt`-Dialoge, Tastatur-Wiederholung und IME-Komposition sowie
JS-Auswertung aus dem Host (`EvaluateJavaScriptAsync`) und ein
WebView2-artiger Message-Kanal (`window.chrome.webview`, `PostWebMessage`)
sowie Mini-DevTools als eigene Inspect-Seite (`ServoDevTools`, F12 — ohne
neuen ABI); `window.open`/`target=_blank` öffnet echte Zusatzfenster
(synchrones `NewWindowRequested`-Event, Bibliotheks-Default-Popup oder
`AcceptNewWindow` ins eigene Control);
WebGPU ist einkompiliert und prozessweit schaltbar — standardmäßig aus (`ServoWebViewControl.WebGpuEnabled`);
für Web-Kompatibilität sind IndexedDB, der `:has()`-Selector und IntersectionObserver prozessweit schaltbar — im Beispiel standardmäßig an (`ServoWebViewControl.IndexedDbEnabled` / `CssHasSelectorEnabled` / `IntersectionObserverEnabled`);
mehrere WebViews pro Prozess teilen sich die eine Servo-Instanz (`--two`).

**Status:** funktionsfähiger Prototyp. Rendering, Navigation (inkl. HTTPS),
Scrollen, Kontextmenü und Tastatureingabe sind getestet; es gibt **keine**
Browser-Shell (Tabs, History-Buttons) und nur die in
[`docs/embedding.md`](docs/embedding.md) dokumentierten Exporte.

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
  NativeServo.cs          P/Invoke-Bindungen an servo_webview_shim.dll
  NativeScrollBar.cs      Overlay-Scrollbars (Win32-Klasse "ScrollBar")
example/ServoWebViewExample/   Beispiel-Host (net10.0-windows, ProjectReference)
  MainForm.cs             dünnes Beispiel-Formular (Control + Dock=Fill)
servo-webview-shim.slnx   .NET-Solution (Control + Beispiel)
docs/embedding.md         ABI, Thread-/Pixel-Konvention, Aufrufreihenfolge
docs/plans.md             Arbeitsplan: Grenzen abbauen (Status je Schritt)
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
| `RUST_LOG` | Logstufe von Servo/Shim (`error`, `warn`, `info`); Ausgabe auf `stderr`. |
| Feature `media-gstreamer` | an (Default): Video/Audio über GStreamer, benötigt das SDK aus dem Servo-Checkout. `.\build.ps1 -NoGStreamer` baut ohne. |

**Versionierung:** `rust/rust-toolchain.toml` muss zur Toolchain des Servo-Checkouts
passen, sonst können dessen Artefakte nicht wiederverwendet werden und der Build
braucht sehr lange (bzw. schlägt fehl). Getestet mit Servo `main@5ea3cfe82a7`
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
   `docs/plans.md` P10) und das `ServoWebViewControl` platzieren — alles
   andere erledigt es selbst.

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
  sind echte Hilfs-WebViews (Standard-Popup oder `AcceptNewWindow`), bei der
  Anfrage liefert Servo weder URL noch Fenster-Typ (beides erscheint später
  über die Events des Kind-Controls), und `window.open`-Größenangaben sind
  nicht durchgereicht. Gebridgte Delegate-Pfade sonst: Hover-Mauszeiger
  (`notify_cursor_changed`), Status-Text/Link-Hover
  (`notify_status_text_changed`), URL/Titel/Ladestatus
  (`notify_url_changed`/`notify_page_title_changed`/`notify_load_status_changed`),
  close und Crash (`notify_closed`/`notify_crashed`), Vollbild
  (`notify_fullscreen_state_changed`; die Esc-Taste handled der Host per `servo_webview_exit_fullscreen`),
  Fenster-Anfragen (`request_create_new`).
- WebGPU: Eingebaut (Shim-Cargo-Feature `webgpu`), aber prozessweit
  standardmäßig aus; `ServoWebViewControl.WebGpuEnabled` setzt Servos Pref
  `dom_webgpu_enabled` — vor der ersten Control-Erzeugung beim Start wirksam,
  sonst sofort für neue Dokumente (geladene Seiten brauchen ein Neuladen).
  Die Backend-Wahl übernimmt wgpu automatisch; Servos
  `dom_webgpu_wgpu_backend` ist über den generischen Pref-Schalter setzbar.
- Web-Kompatibilität: IndexedDB, `:has()`-Selector, IntersectionObserver und
  Stylos SVG-Eigenschaften (damit auch die SVG-Werte von `pointer-events` wie
  `all`) sind bei Servo implementiert, aber per Pref standardmäßig aus; das
  Beispiel schaltet sie prozessweit **an** (`SERVO_INDEXEDDB=0` /
  `SERVO_CSS_HAS=0` / `SERVO_IO=0` / `SERVO_CSS_SVG=0` setzt sie zurück).
  Ebenso `aspect-ratio` an nicht-ersetzten Boxen (Servo-Pref
  `layout_css_aspect_ratio_enabled`, upstream seit 24.11.2026 und per Default
  aus): das Beispiel schaltet sie prozessweit **an** über
  `ServoWebViewControl.CssAspectRatioEnabled` (`SERVO_ASPECT_RATIO=0` aus);
  ohne diesen Schalter kollabieren `picture{aspect-ratio} > img{absolut}`-
  Teaser (zdf.de) auf Höhe 0, die Seite zeigt dann nur noch Header und
  Icons (P24).
  Grenzen: `window.indexedDB` erscheint erst
  im nächsten Dokument (Neuladen), `:has()` bleibt experimentell und braucht
  im Shim eine Stylo-Abhängigkeit mit identischer Rev wie der Servo-Checkout.
  Ohne die SVG-Eigenschaften erben Bedienelemente des ARD-/tagesschau-Players
  (`pointer-events: all` in `none`-Containern) das `none` und sind nicht
  trafbar (P20).
- SVG-Icons/Buttons aus **externen Sprites** (`<use href="datei.svg#id">`):
  Servo löst `<use>` nur auf Gleichdokument-Fragmente `#id` auf, externe Ziele
  zeichnet es nicht — deshalb fehlten auf zdf.de und weiteren ARD-Seiten viele
  Buttons (Suche/Menü/Play) komplett, während Edge sie zeigt. Dagegen trägt der
  Shim einen **SVG-Sprite-Polyfill** (P23) als UserScript ein: Er holt
  gleichursprünliche http/https-Sprites per `fetch`, kopiert das Ziel in ein
  `<defs>` desselben SVGs und schreibt `href` auf `#id` um — genau den Pfad,
  den Servo rendert. Auf Seiten mit React-Hydration-Anzeichen (Next.js u. ä)
   beginnt der Eingriff verspätet (~5 s nach `load`), damit er nicht in die
   Vergleichswelle der Hydration fällt (React-Fehler #418; Details P23 in
   `docs/plans.md`). Prozessweit über
  `ServoWebViewControl.SvgSpriteInliningEnabled` (im Beispiel standardmäßig
  an, `SERVO_SVG_SPRITE=0` aus; zählt pro View-Erzeugung, bestehende Views
  ändern sich nicht). Grenzen: Cross-Origin-Sprites, Shadow-DOM, CSP-blockierte
  `fetch`; Befund und Belege in `docs/plans.md` (P23).
- HLS mit **relativen Segment-URLs** (`<video src="index.m3u8">`): Servos
  nativer HLS-Pfad (`hlsdemux` über GStreamer) läuft gegen eine
  `servosrc://`-Bridge, die die Basis-URI der Playlist verliert — jede
  Playlist mit relativen Segment-Angaben stirbt mit „Invalid playlist“,
  obwohl Decoder und Netzwerk da sind (absolute Playlists spielen). Dagegen
  trägt der Shim einen **abschaltbaren HLS-Workaround** (P25-Nachlese) als
  UserScript ein: Er fängt `HTMLMediaElement.src` auf `.m3u8`, holt die
  Playlist per `fetch`, setzt alle URIs absolut und legt das Ergebnis als
  Blob unters Element. Prozessweit über
  `ServoWebViewControl.HlsPlaylistFixEnabled` (Standard: **aus**; zählt pro
  View-Erzeugung, bestehende Views ändern sich nicht). Grenzen:
  Live-Playlists werden nicht nachgeladen, MSE-Player bleiben unberührt;
  Befund und Belege in `docs/plans.md` (P25-Nachlese).
- **ZDF-Mediathek ohne MSE**: der NGPlayer der Mediathek braucht MSE (Grenze
  oben) und legt in Servo nie ein `<video>`-Element an — die Seite selbst
  liefert aber im serverseitig gerenderten `ld+json`-Block unter `contentUrl`
  dasselbe Video als öffentliches, natives `master.m3u8` (MPEG-TS, ohne DRM).
  Der Schalter `ServoWebViewControl.ZdfHlsFallbackEnabled` (Beispiel:
  `SERVO_ZDF_HLS=1`, Standard: **aus** — seitenbezogener Polyfill) trägt dafür
  ein UserScript für `*.zdf.de`/`*.zdfmedia.de` ein: es übernimmt ein
  sichtbares, leeres `<video>`, sonst zeigt es nach ~4 s ein eigenes
  `<video controls>` als festes Overlay oben am Fensterrand (x-Knopf blendet
  es aus) und spielt die Playlist (bei Autoplay-Block gemuteten Zweitanlauf).
  Der HLS-Workaround
  oben ist dafür nicht nötig (die ZDF-Manifests sind durchgehend absolut).
  Grenzen: nur Sendungen mit `ld+json`-Wiedergabe-Eintrag, kein Live, keine
  EME-verschlüsselten Filme; Befund und Belege in `docs/plans.md` (P26).
- Video/Audio: progressive Quellen (`<video src>` mit mp4/webm über
  GStreamer, Feature `media-gstreamer`) spielen — auch in der Shim-DLL
  getestet (readyState 4, `currentTime` läuft). natives HLS spielt, wenn die
  Playlist absolute Segment-URLs enthält (oder der Workaround-Schalter oben
  an steht); über https brauchen die Unter-Playlists dabei ein TLS-Backend —
  die Beispiel-App weist GStreamer es per `GIO_MODULE_DIR` auf das
  SDK-Verzeichnis `lib\gio\modules` hin, sonst heißt es
  „TLS/SSL support not available“. **MediaSource Extensions
  fehlen** jedoch komplett (`window.MediaSource` ist in Servo `undefined`,
  der Checkout hat keine `SourceBuffer`-Implementierung): Adaptive-Streaming-
  Player (DASH/HLS über MSE), wie ihn zdf.de in der Mediathek einsetzt,
  starten dort gar nicht — oft wird nicht einmal eine Player-Oberfläche
  angelegt. Befund und Belege in `docs/plans.md` (P25).
- Content-Typen: Servo kennt als Text nur `text/plain` und `text/vtt`; was der
  Server sonst als Text liefert (`text/markdown` aus der GitHub-Doku, CSV,
  YAML, Logs …), zeigt Servo als „Unknown content type"-Fallbackseite. Der Shim
  greift deshalb bei Dokument-Lasten ein, deren URL-Endung, Query- oder
  Pfad-Muster auf eine Regel passt:
  Er ruft die URL auf einem eigenen Thread vor und liefert sie als `text/plain`
  (oder den Zieltyp der Regel) an Servo um, aber nur, wenn der gelieferte Typ
  Servo wirklich unverstanden ließe — sonst lässt er Servo selbst laden.
  Eingebaute Defaults: 51 Endungen aus der MimeTypeExtension-Registry (MIT),
  deren `text/*`-Typen Servo nicht versteht (u. a. `.md`, `.markdown`, `.csv`,
  `.tsv`, `.yaml`, `.yml`, `.log`, `.ini`, `.toml`, `.rtx`, `.ics`), plus die
  Query-Muster `?displayMode=plain`, `?plain=1` und das Pfad-Muster
  `/api/article/body` (GitHub-Doku-Rohtext-Endpunkt); der Host ergänzt Regeln per
  `ServoWebViewControl.AddMimeRule` und schaltet Defaults/Eingriff über
  `MimeDefaultsEnabled`/`MimeRetypeEnabled` (im Beispiel standardmäßig an,
  `SERVO_MIME=0` aus). Neu geöffnete Fenster (`window.open`, `target=_blank`)
  erben Schalter und Regeln der Eltern-View. Grenzen: Auslöser ist die
  URL-Endung, das Query- oder das Pfad-Muster (den Typ kennt man vor dem
  Request nicht), Nur-GET-Navigationen
  im Hauptrahmen, der Vorabruf führt
  nur die Cookie-Zeile der Anfrage mit, tauscht aber keinen Vorrat mit Servo —
  bei Fehler, Redirect-Kette ohne Ziel, mehr als
  8 MiB Body oder unklarer Kodierung wird durchgelassen (P21).
- Persistente Profile: Mit `ServoWebViewControl.StorageDirectory` bzw.
  `servo_webview_set_storage_dir` setzt der Host Servos
  `Opts.storage_directory` — IndexedDB, Web Storage, Cookies und Caches
  landen dann in einem freien Verzeichnis und überleben den
  Prozessneustart (ohne Angabe: temporäres Verzeichnis wie bisher). Wirksam
  nur vor der ersten Control-Erzeugung; das Beispiel nutzt per Default
  `%LOCALAPPDATA%\ServoWebViewExample\profile` (`SERVO_DATA_DIR`
  übersteuert, `SERVO_DATA_DIR=""` = temporär).
- Generischer Pref-Schalter: `ServoWebViewControl.SetPreference`/
  `GetPreference`/`PreferenceExists` setzen/lesen jede Feld-Pref von Servos
  `Preferences` namentlich (kein pauschales Anschalten; das Beispiel nimmt
  zusätzliche Paare aus `SERVO_PREF=name=value,...` entgegen). Weitere
  Servo-Freigabeflaggen (WebGL2, Web Animations, Container Queries,
  backdrop-filter …) bleiben per Default aus — die Gates markieren bei Servo
  Unfertiges. Grenzen: nur Feldnamen (nicht der Punktstil der CLI;
  `layout.css.has-selector.enabled` bleibt dem dedizierten Schalter
  vorbehalten), Werttypen bool/i64/u64/f64/String (eine Array-Pref wird
  abgewiesen), und unbekannte Namen/Typfehler kehren als Fehlercode zurück,
  statt den Host per Panik zu töten.
- Zoom: Tastatur (Strg +/-/0) und Strg+Mausrad sind angebunden. Eigenen
  Menü-Eintrag kann der Host über die öffentlichen `ZoomIn/Out/Reset`-Methoden
  selbst bauen; Pinch-Gesten (`InputEvent::Gesture`) sind nicht gebridgt. Der
  Zoom überlebt Navigationen.
- Resize/DPI: Rendering folgt. Der Pump ist nicht vsync-getrieben (das liefert
  Servos öffentliche API dem Embedder nicht), sondern adaptiv: 16 ms bei
  Animation oder frischer Eingabe, 60 ms im Idle (`servo_webview_animating`).
- Multi-WebView pro Prozess: Alle Handles teilen die eine Servo-Instanz
  (Servos globale `Opts` vertragen nur ein `build()`); getestet mit
  `ServoWebViewExample.exe --two` (zwei Views, eine schließbar). Damit
  Servos Threads vor dem Prozess-Exit enden (sonst Hängsleiche), gibt
  `servo_webview_shutdown` nach dem letzten `destroy` die Anker-Referenz
  frei und Servos Exit-Handshake läuft; das `ServoWebViewControl` erledigt
  das über einen Handle-Zähler selbst.
- Tastatur/IME: Sondertasten per VK-Tabelle, Zeichen als Commit; Auto-Wiederholung
  (`event.repeat`) und IME-Komposition (`WM_IME_COMPOSITION` → Update/Commit/
  Dismissed) sind gebridgt — der IME-Pfad ist mangels installierter fernöstlicher
  IME nur statisch geprüft.
- JS-Auswertung und Message-Kanal: Ergebnisse werden WebDriver-artig
  serialisiert (DOM-Knoten/Funktionen nur als Platzhalter); der Kanal
  transportiert JSON statt strukturiertes Klonen (Funktionen/undefined
  fallen weg, iframes teilen sich die Fassade ohne Frame-Kennung) und
  eigene UserSkripte wirken — wie bei WebView2 — erst ab der nächsten
  Navigation (die interne Brücke ausgenommen, sie gilt ab der Start-URL).
- Mini-DevTools (`ServoDevTools`, F12): Konsole und Ausdruck-Evaluation in
  einer eigenen Inspect-Seite, ganz auf P11/P12 aufgebaut — Servo hat weder
  DevTools-UI noch CDP. Die Konsole beginnt erst beim Anhängen (keine
  Historie), das DOM erscheint nur als String-Snapshot, Einträge aus
  prozessfremden iframes können verloren gehen, und Reload/Evaluation laufen
  über den Pump (Latenz ~ zwei Ticks).
- CI ist noch nicht eingerichtet, aber das Repo ist inzwischen dafür
  selbstgenügsam: Servo liegt als Git-Submodule `external/servo` (auf den Pin
  oben festgenagelt) im Repo, und die Skripte finden ihn dort automatisch als
  Rückfall (Junction auf `..\servo` legt `build.ps1` selbst an). Ein
  Windows-Job (Checkout inkl. Submodule, `target/`-Cache, `build.ps1`,
  `dotnet build`) ließe sich damit sofort schreiben — bewusst fehlt die Datei
  noch: der Erstbau ohne Cache baut quasi ganz Servo (Stunden), bevor sich ein
  zeitgeplanter Warmhalte-Job lohnt.

## Lizenz

Der Shim-Code steht unter **MPL-2.0** ([`LICENSE`](LICENSE)), weil die fertige DLL
libservo (MPL-2.0) enthält; die Beispiel-App darf als MF/Demo unter MIT betrachtet
werden. Servo selbst ist MPL-2.0 — dieses Repo verteilt keinen Servo-Quellcode.
