# CHANGELOG

Die Wechselhistorie des Shims, je Plan gruppiert (Einzelheiten, Befunde und
Nachsteuerungen in den Plan-Dokumenten unter [`docs/plans/`](docs/plans/));
der aktuelle Planungsstand steht in [`docs/plans.md`](docs/plans.md).

## 24.12.2026

- **P44 - tagesschau-Player: Knöpfe wieder unerreichbar — zweiter Stylo-Pin-
  Drift, mit Drift-Wache (✅):** Auf Nutzerbericht („Bedienelemente mit der
  Maus nicht erreichbar; müssen wir Frame-Handling einbauen?“) sondierte ein
  TEMP-Harness die Seite: Der Player sitzt im **Hauptdokument** (einziges
  Iframe: 0×0-Tracker, cross-origin) — Frame-Handling ist nicht nötig. Die
  Knopf-Kette meldete `pointer-events: none` wie in P20: Der Kern war auf Rev
  `231ee85f106…` gerutscht, der Shim-Pin (`c8875e6aa6c…`) schrieb damit ins
  Leere (zwei `stylo_static_prefs`-Instanzen, `cargo tree` sagte „ambiguous“).
  Fix: Pin auf die Core-Rev gezogen (eine Instanz, verifiziert) und in
  `rust/build.ps1` eine **Drift-Wache** eingebaut: abweichende Revs im
  Shim-`Cargo.toml` und in Servos root-`Cargo.toml` brechen den Build ab —
  die P20-Nachtrag-Falle kann kein Checkout-Update mehr überleben.
  Verifikation per Harness und UIA an der Beispiel-App: mousemove zeigt die
  Bedienleiste (`show-controls`), Klick pausiert ▶/⏸, Zahnrad öffnet,
  Video-Klick startet. Nebenbefunde notiert (Einstellungs-Menü einfarbig
  gezeichnet; Mausrad-Fokusweg), Frame-Frage verneint.
- **P43 - Browser-Leiste als eigenes Steuerelement + Statusleiste im Beispiel (✅):**
  Neu `ServoNavigationBar` im ServoWebView-Paket: `ToolStrip` mit vier reinen
  Icon-Knöpfen (Zurück/Vor/Stopp/Neu laden — vektorisierte GDI+-Zeichenflächen,
  Name als Tooltip), Favicon-Kästchen und Adressfeld mit Restplatz-Federung
  (Federung gehört in `OnLayout`, da `AutoSize=false` das `Size` fragt);
  Zustand komplett aus den bestehenden View-Events (P30/P34/P40),
  `StatusTextChanged` speist die Host-Statuszeile (Link-Ziel > Seitenadresse);
  Eingaben normalisiert (Schemata durch, `C:\pfad` → `file:` — Achtung:
  `Uri.TryCreate` parst Laufwerkspfade bereits als `file:`-URI, Scheitern mit
  „Error loading page“ war der Beweis; `//host`/Punktwörter → https:, sonst
  `SearchUrlFormat`), Enter fährt, Esc verwirft. Die Beispiel-App zeigt oben
  die Leiste, unten eine `StatusStrip` mit der Adresse bzw. dem Hover-Ziel;
  Titelmarken bleiben unverändert. UIA-Test: Baum/Knopfzustände/Adresseingabe/
  Linkklick/Zurück/Vor ✅; Live-Hover war in der automatisierten Sitzung nicht
  prüfbar (keine echten Mausbewegungen) — die Event-Verdrahtung hielt ein
  Reflexions-Harness fest. Neue Grenze unverändert keine Shell mit Tabs.
- **P43-Nachtrag - deutliches Ausgrauen der Leisten-Knöpfe (✅):** Zurück/Vor
  wirkten „immer ausgegraut, auch wenn aktiv“. Zwei Ursachen behoben: (1) der
  Hell/Dunkel-Zweig in `Ink` war vertauscht — bei hellem Theme (dunkle
  Textfarbe) gab er helles Grau zurück, sodass aktive Icons auf heller Leiste
  selbst ausgegraut aussahen (jetzt hell→`24`, dunkel→`236`); (2)
  `ToolStripButton` (nicht `ToolStripMenuItem`) hat **kein `DisabledImage`**
  und der Professional-Renderer wusht nur fast-schwarze Pixel — jedes Icon wird
  jetzt zweimal gezeichnet (voll / 30-%-Alpha) und per `EnabledChanged`
  getauscht (greift auch bei Host-seitigem Enabled-Wechsel). Render-Harness:
  Luma-Delta aktiv/inaktiv 157–194; live per UIA-Screenshot gegengeprüft
  (Start → Link → Zurück → Langsam-Laden mit Stopp schwarz/Neu laden blass).
  Befund: der UIA-Baum meldet `isEnabled` hier nicht, Screenshots leiten den
  Zustand verlässlich ab.
- **P43-Nachtrag 2 - Beispiel-App startet sichtbar (✅):** auf Nutzerbefund
  „immer minimiert“ hin: WinForms zeigt ein Formular das erste Mal mit
  `SW_SHOWDEFAULT` und folgt damit dem Startzeiger des Aufrufers (Verknüpfung
  „Minimiert“, `dotnet run`, manche Shell-Starts) — im Repo minimiert nichts.
  `MainForm.SetVisibleCore` erzwingt nun beim ersten Sichtbar-Setzen
  `WindowState.Normal` + `Activate`; manuelles Minimieren und Wiederherstellen
  bleiben unverändert (gemessen: Start mit `-WindowStyle Minimized` endet
  `IsIconic=false`).

## 23.12.2026

- **P41 - Wikipedia-Crash: hermetischer Repro, Timing-Fenster als Mechanik,
  Grenze dokumentiert (✅):** Der harte `0xc0000409`-Crash (FAST_FAIL 0x39,
  Thread *Script*, Shadow-Stack-Verletzung beim Zurückkehren aus
  `ntdll!RtlFreeHeap` heraus aus `script::dom::node::Node::insert`) ist ohne
  Live-Zugriff reproduzierbar: Spiegel-HTML + echtes `startup.js`, dessen
  Loader-Nachläufe über den umgeschriebenen `addSource`-Local-Verweis auf einen
  lokalen Aufnahme-/Wiedergabe-Proxy laufen; der centralNotice-Misch-Payload
  (~859 KB, 73 `mw.loader.impl`-Sektionen) als eine Serve-Datei genügt
  (Crash nach 1,4–1,9 s, 3/3). Kein Regressionsthema: Baseline `1884f3b2cd8`
  und Eltern-Rev `8582d8f4ab0` crashen ebenfalls (rooted_vec-Verdacht
  entlastet); weder Größen- noch Inhaltsthema: Füllmaterial, leere
  `impl()`-Registrierungen und 12× duplizierte Teilgruppen überleben, während
  Weglassen *je einer* Gruppe und Duplieren *des Ganzen* entscheidet — es ist
  ein Zeitfenster, in dem Modul-Kaskaden-DOM-Arbeit (Banner, `page.ready`,
  toc/util, Skin) mit parser-seitigen `Node::insert`-Vorgängen überlappt;
  ein fehlendes Einzelmodul verschiebt es nur (`centralNotice.display`-Stub
  crasht weiter). Dump-Gegenprobe bestätigt identische Signatur wie beim
  Live-Crash. Randbefunde: `SERVO_JS=0` blockt Page-JS **nicht** (nur
  Host-Skripte, P32/P33 — Korrektur eines frühen Befunds); ohne Cache-Header
  fetch Servo jede Ressource doppelt (spekulativ + Parser), was allein nicht
  crasht; h2/TLS braucht es nicht. Linderung ist Shim-seitig vorhanden
  (`SERVO_SCRIPTS_BLOCKED=1`), sonst dokumentierte Kern-Grenze.

- **P40 - Stop Brücke + Pinch-Zoom Brücke aus neuem Checkout (✅):** Seit
  `WebView::stop()` öffentlich ist (#51027, Checkout `91b6a64324c`), bridgt
  der Shim `servo_webview_stop` (Abschluss meldet das bestehende
  Ladestatus-Ereignis als `Stopped` = 3) sowie
  `servo_webview_adjust_pinch_zoom`/`servo_webview_pinch_zoom` (C#:
  `Stop()`, `AdjustPinchZoom`/`PinchZoom`; x/y in physikalischen Pixeln wie
  bei den Maus-Meldungen, Klemmung 1.0..10.0, Gesten-Erkennung bleibt beim
  Host). Das Beispiel teste die Hebel ohne Touchscreen: F3 = Stop (Titel
  zeigt `R:`-Ergebnis und `S:`-Ladestatus), F4/Umschalt+F4 = eine Pinch-
  Stufe rein/raus. Messbefund Stop: **dokumentseitiger** Abbruch — die Seite
  wird nie fertig (keine Favicon-Anfrage, Status 3), aber eine schon
  laufende Ressourcen-Verbindung trennt der Kern nicht (upstream-TODO
  `AbortLoadUrl` in `stop_loading`); Messbefund Pinch: 5×F4 → Readback 1.46,
  Gegenzoom via Shift+F4 senkt sichtbar (Screenshot: Streifen 1.4×); dafür
  muss der Injektor Shift mit echtem Scan-Code (0x2A) melden, sonst zählt
  jeder Druck als Reinzoomen. Schritt 1 stellte zudem klar: Popup-Größen
  überträgt der Kern doch nicht (`CreateNewWebViewRequest` ohne
  `WindowFeatures`) — P37-Annahme korrigiert, Grenze bleibt.

- **P39 - YouTube: Ergebnisliste leer, als Kern-Grenze eingegrenzt (✅):**
  Ursache ist nicht das Layout, sondern die Script-Maschinerie: Servo hält
  alle `ytd-*`-Elemente auf ihrer Stub-Klasse (`w‹HTMLElement`), damit
  friert die `hidden$`-Bindung ein und das serverseitige `hidden` am
  Ergebnis-Container bleibt trotz liegender Daten stehen — die Liste
  verschwindet. Gegenproben: 13 lokale Sonden-Serien (A–Z: Flex/Float,
  Custom-Element-Upgrades, Shadow/slot, `display:contents`,
  `content-visibility`, Root-Höhen, Viewport-Meta, `html{overflow-y:scroll}`,
  `hidden`-Attribut) lassen nichts kollabieren; `hidden` manuell entfernt
  layourt die ganze Kette einwandfrei (Renderer 242 px, Trefferliste
  klickbar); Chrome-UA per `SERVO_PREF` ändert nichts am Befund. Bewusste
  Grenze (Fall 3): kein Kern-Hebel, Host-Unhide wäre nur Teilreparatur bei
  sonst toter SPA. Randbefund: `SERVO_PREF` trennt an `,` **und** `;` —
  Werte (z. B. User-Agent) dürfen keines von beiden enthalten. Details im
  P39-Dokument.
- **P38 - Echter DevTools-Inspektor im Mini-DevTools-Fenster (✅):** Die
  Bibliothek spricht Servos RDP-Server jetzt selbst an (interner
  Mini-Client `ServoRdp.cs`, TCP + `LEN:JSON`-Framing, kein neuer ABI): das
  P13-Panel bekommt bei laufendem DevTools-Server (`SERVO_DEVTOOLS=1`) den
  Reiter „Inspektor“ (F2) — DOM-Baum aus dem Walker-Actor (Lazy-Expand,
  „ausgeblendet“-Marke), Eigenschaften + CSS-Regeln (eigene/geerbte) aus dem
  PageStyle-Actor, innerHTML-Auszug; Tab-Zuordnung per Token-Sonde
  (`window.__servoDtProbes`), „Neu aufbauen“ nach Navigation, „Neu
  verbinden“ plus eine automatische Neuwahl bei abgerissener Verbindung.
  Bewiesene Grenzen: `highlighter.show/.hide` wird **nicht** gerufen — der
  Actor hebt kernseitig nichts hervor und panic-t bei toter Pipeline
  (`highlighter.rs:141`), und der Mutations-Abruf (`getMutations`) bleibt
  aus, weil die Warteschlange des Walkers Verbindungsende mit Bindungen ins
  alte Dokument überlebt und deren Übersetzung den Server-Thread killt
  (`actor.rs:370/382`); „Neu aufbauen“ geht deshalb über eine komplette
  frische Connection, die Auswahl markiert nur das Panel selbst.
  Style-Bearbeitung bleibt die P31-Grenze. UI-Smoke (UIAutomation,
  maximiertes Panel): Baum, Expand, Auswahl (CSS inkl. Vererbungskette),
  longString-innerHTML sowie Reload + Neubau + Expand + Auswahl panic-frei
  im Log.
  Details im P38-Dokument.
- **P31-Nachtrag - echte Firefox-DevTools an der Shim-View verifiziert (✅):**
  Die P31-Einordnung „Protokoll ohne Client“ war zu pessimistisch: Servo-Buch +
  Live-Test (Firefox 162 per UIAutomation) zeigen den offiziellen Weg —
  `about:debugging#/setup` → Netzwerk-Adresse `localhost:7000` → Verbinden →
  Untersuchen. Der Shim erscheint dort als Laufzeit „Servo (0.9.0)“;
  Inspektor (DOM-Baum, Style, Boxmodell) und Console (JS-Auswertung im
  Seitenkontext, `console.*`-Roundtrip, Remote-Navigation) funktionierten an
  `example.com`. Grenzen notiert: Inspektor-Style-Änderungen erreichen die
  Darstellung nicht, Debugger/Netzwerk je nach Servo-Stand unvollständig,
  `localhost:7000` als Browser-URL geht nicht (RDP = reiner TCP-JSON-Strom,
  kein HTTP). Neu an der Beispiel-App: `SERVO_DEVTOOLS=1` (Pref
  `devtools_server_enabled` + `DevToolsConnectionsAllowed`) mit
  Titel-Marke `D:<port>`; sauber trennen und Firefox-hart killen überlebt der
  Shim jeweils. Und als Bibliotheksschalter gefasst:
  `ServoWebViewControl.DevToolsServerEnabled` (eine Zeile pro Host-App,
  vor der ersten Control-Erzeugung; das Beispiel mappt `SERVO_DEVTOOLS=1`
  darauf — Nachtrag 2 im P31-Dokument). Details im P31-Dokument.

## 22.12.2026

- **P31 — Konsole nativ, Kernel-Fehler, DevTools-Server-Anbindung (✅):**
  Zwei übersehene Kern-Kanäle erschlossen, Servo unverändert. **Konsole:**
  `show_console_message` → Export `servo_webview_set_console_callback` →
  .NET-Event `ConsoleMessage` (Level nach `ConsoleLogLevel`-Reihenfolge,
  0 Log … 7 Table); das P13-Panel hängt jetzt daran und der UserScript-Hook
  ist **ersatzlos entfernt** — der Kern meldet `console.*`, uncaught
  exceptions und unhandled rejections schon vorformatiert (UI-Test: jeder
  Eintrag genau einmal). **Kernel-Fehler:** `notify_error` → prozessweiter
  Export `servo_webview_set_error_callback` (Code 0 Backend-Verlust, 1
  DevTools-Server-Start fehlgeschlagen, 2 Antwort nicht zustellbar) →
  statisches Event `ServoWebViewControl.KernelError`, per `BeginInvoke` in den
  UI-Thread des letzten lebenden Controls gehüpft. **DevTools-Server:**
  `request_devtools_connection` wird beantwortet —
  `servo_webview_set_devtools_connections_allowed(0|1)` (Default abweisen,
  der Server kann beliebiges JS in allen Seiten ausführen) +
  `servo_webview_devtools_port()`; .NET: `DevToolsConnectionsAllowed` +
  `DevToolsPort`. Mit Pref `devtools_server_enabled` vor der ersten View
  lauscht der Server auf `localhost:7000` und Firefox-DevTools erreichen ihn
  bei erlaubten Verbindungen (Ergänzung zu P13: „richtige“ DevTools als
  Alternative). Grenze dokumentiert: Kernel-Fehler ohne View-Bezug kommen nur
  im prozessweiten Event an; die Konsole des Panels beginnt weiter erst mit
  dem Anhängen. Details in den Plan-Dokumenten P31/P13.

- **P26-Nachtrag — ZDF-Live in den `/play/`-Routen der neuen App (✅):**
  „`zdf.de/play/live-tv/…` bewegt sich nicht“ (schwarz, readyState 0): Die
  Next.js-App führt keinen VideoObject im DOM, ihr Wiedergabe-JSON kommt zur
  Laufzeit per graphql von `api.zdf.de`. Fundquellen neu: canonicalProbe
  (ld+json der alten Artikelseite, max. ein fetch pro Dokument) plus passiver
  Netz-Mitleser (fetch-/XHR-Wraper, nur JSON-/m3u8-Antworten; überlebt
  SPA-Navigationen, re-armiert nach frühem Abbruch). An der Live-Kette drei
  Befunde ohne Servo-Änderung: Live-Master nie direkt montieren (hlsdemux
  scheitert an zwei STREAM-INF mit gleichem BANDWIDTH, danach baut Servos
  Pipeline nicht mehr um — `load()` wirkungslos); Variante steckt bei ZDF in
  nackten URI-Zeilen, nicht im `URI=`-Attribut; Servos appsrc-Fütterung kennt
  keine Basis-URI („uri_join: Can’t build a valid uri_copy“, gst 1.26),
  relative Segment-Zeilen laufen nie an — Abhilfe: Playlist selbst holen,
  allseitig absolutieren, als blob mounten (HLS-Fix dafür nicht nötig;
  Doku-Stelle „ZDF-Manifests sind durchgehend absolut“ Präzisierung: nur VOD).
  Da hlsdemux einen blob nie nachladen kann, lebt die Playlist als
  Prognose-Fenster weiter (fortlaufende Segmentnummern + ENDLIST, 1:1 zur
  echten Zeit; seekLive ans reale Ende, tick-Wache steckt vor Fensterende
  und nach Aussetzern neu nach). Verifiziert: Live readyState 4, 0 Fehler
  über 6 min, Bild bewegt sich sekundengenau; VOD und Tagesschau unverändert.
  Details im P26-Dokument.

- **P20/P16-Nachtrag — Stylo-Pin-Drift: beide Stylo-Schalter schreiben ins
  Leere (✅):** Der Nutzerbericht „Player-Knöpfe reagieren nicht, jeder Klick
  zählt wie ins Videobild" war das klassische P20-Ausfallbild, aber neue
  Ursache: `rust/Cargo.toml` pinnte seit P27 weiter Stylo `d363b07804a…`, der
  Kern baute gegen `c8875e6aa6c…` → Cargo legte zwei
  `stylo_static_prefs`-Instanzen, die `set_pref!`-Schalter (`:has()`,
  SVG/`pointer-events`) trafen das vom Stil-Code ungelesene Atomic. Pin
  angeglichen (nur Shim-eigene Cargo-Dateien, Servo unangetastet);
  `cargo tree -i stylo_static_prefs` zeigt eine Instanz. Im Beispiel
  verifiziert (maximiert, echte Maus): Mute ohne Play-Toggle, Vollbild
  rein/raus, Play/Pause, 10-s-Sprung. Pflichtliste in P27 um
  cargo-Tree-Prüfung ergänzt; Details im P20-Dokument.

- **P28 — Pref-Aufzählung: alle Schalter auslesbar und setzbar (✅):**
  Bisher war Servos Pref-Menge nur schaltbar, wenn der Host die Feldnamen
  kannte. Neu (nur lesend, prozessweit, panikfrei nach P17-Muster):
  `servo_webview_pref_count`/`_pref_name`/`_pref_type`/`_pref_default`
  (Name/Typ hinter `exists`/`type_of`-Guards + `catch_unwind`, Defaults
  aus `Preferences::default()`, Pufferkonvention wie `get_pref`);
  Komfortseite `PreferenceCount()`/`PreferenceNames()` (lazily)/
  `GetPreferenceName`/`GetPreferenceType`/`GetPreferenceDefault`, die
  geteilte Pufferlogik jetzt im `PrefRead`-Helper; Beispiel-Dump
  `SERVO_PREF_DUMP=1` (name | typ | aktuell | default). Aufgezählt wird
  `Preferences::all_fields()` — dieselbe derive-generierte Menge wie auf
  servoshells Config-Seite, synchronisiert sich mit jedem Checkout
  (181 Felder am Pin 1884f3b2cd8: 119 bool, 34 u64, 18 String, 5 f64, 4
  i64, 1 Array-Pref `[f64; 4]` als Typausnahme bei den Werten). Grenzen
  wie geplant: Stylo-Schalter (P16/P20) sind keine Felder und fehlen
  hier wie dort; Timing-Wirkung bleibt pro Pref in der bekannten
  Tabelle. Verifiziert: Vollständiger Roundtrip über alle 181 Felder ohne
  Panik, Fehlercodes 1/2/3 inkl. NULL und Zwergpuffer korrekt,
  SERVO_PREF-Startliste im Dump sichtbar (aktuell != default).
  Details im P28-Dokument.
  - **P28-Nachtrag — interaktiver Prefs-Dialog im Beispiel (✅):** F2 öffnet
    `PrefsForm` (ListView Name|Typ|aktuell|default über alle 181 Felder,
    Filterfeld auf Name oder Typ, Doppelklick/Enter öffnet den
    Setzen-Dialog mit Typ-/Default-Kontext, Menü „Werte neu lesen"/
    „Wert setzen…"/„auf Default zurück", Statusleiste); ganz ohne
    neue Exporte — nur die P28-Komfortmethoden. Das Neulesen nach dem
    Setzen erhält die Auswahl der betroffenen Zeile (sonst wäre „auf
    Default zurück“ direkt nach einem Setzen wirkungslos) und meldet ohne
    Auswahl einen Hinweis statt still nichts zu tun. Dazu in `Program.cs`
    ein anwendungsweiter Fehlerabfang (`ThreadException` +
    `AppDomain.UnhandledException` → stderr + Rückmeldung), damit
    auftrittstreue UI-Fehler sichtbar bleiben; per UI-Automation
    gegengeprüft (Öffnen, 181 Zeilen, Filter, Setzen true/false,
    Default-Rückweg, Abbruch, Typ-Ablehnung).

## 21.12.2026

- **P29-Nachtrag — Weißes Fenster bei ruhigen Seiten (✅):** `pump`
  präsentiert nur bei gemeldetem frischem Frame; ohne neuen Frame (Aktivierung,
  Überlappung, pausierendes Video) validierte der Fenster-Manager ins weiße
  Hintergrundfeld — die Player-Knöpfe schienen „mit der Maus nicht
  erreichbar“, obwohl die Klicks längst in der Seite ankamen. Neuer Export
  `servo_webview_repaint` ( malt und präsentiert den Stand der WebRender-Szene
  zwangsweise, `embedding/01`), den `ServoWebViewControl` in `WM_PAINT` nach
  der Default-Bearbeitung ruft — wie früher der bedingungslos malende
  Dauer-Takt. Beispiel startet zentriert (`StartPosition = CenterScreen`),
  was Wiederholtests unabhängig von der Fenster-Kaskade macht. Live verifiziert
  auf tagesschau.de (Überlapp- und Button-Serien, 22:46-Build); Details im
  P29-Dokument.
- **P37 — Grenzen nachziehen (✅, rein dokumentarisch):** Alle „Bekannten
  Grenzen“ gegen Kern `1884f3b2cd8`, rustdoc (`doc.servo.org`, Crate 0.9.0)
  und die Issues #22416/#50239 geprüft (alles lesend, keine Upstream-Kontakte):
  **13 von 15 Kern-Grenzen halten**, `window.open` ist teilweise überholt
  (Popup-Größe meldet der Kern jetzt in `CreateNewWebViewRequest`), Pinch hat
  einen neuen Kern-Hebel (`WebView::adjust_pinch_zoom`, Shim-Lücke).
  Nebenbefunde: Crate-Fassung 0.9.0, Servo-wgpu-Fork (mit cswgpu), ein neuer
  Schalter `layout.css.math-properties.enabled`
  (zu P28s Aufzählung), Delta-Check ohne Änderungen an Media-Backend,
  SVG-Auflösung und Clipboard-Spezik.
  README/P14/P23/P25/P27/P28/P35/`embedding03` nachgezogen; P27 mit
  dokumentarischem ✅ abgeschlossen.
- **P37-Nachtrag (JS-Workarounds, User-Frage):** Alle sechs eingebetteten
  Skripte (`WEBVIEW_BRIDGE`, `SCROLL_METRICS`, `SVG_SPRITE`, `HLS_FIX`,
  `ZDF_HLS`, DevTools-`ConsoleHook` in `ServoDevTools.cs`) gegen den frischen
  Kern geprüft: keiner durch Kernfortschritt entbehrlich, keine Anhiffstelle
  ungültig — `htmlmediaelement.rs` änderte sich nur intern (play/pause-
  Zustandsmaschine, GC-Feinschliff), Blob/URL/Globalscope nur Nullkopie-Refactor
  (`Bytes`), SVG-Pfade und `servosrc`-Lücke unverändert, `MediaSource`-WebIDL
  weiter absent. Beim nächsten Live-Lauf die refaktorierte play/pause-Logik
  (Autoplay-Pfad von `ZDF_HLS_SCRIPT`) mitgegenprüfen. Details im P37-Dokument.

- **P36 — Profil-/TLS-Ergänzungen (✅):** drei `Opts`-Nachbarn von P18
  exponiert: `servo_webview_set_cache_dir` (HTTP-Disk-Cache nach
  `cache.sqlite3`, braucht die Pref `network_http_disk_cache_enabled`),
  `servo_webview_set_certificate_path` (PEM-Roots, ergänzt P19) und
  `servo_webview_set_host_file` (eigene Namensauflösung) — alle
  prozess-einmal mit P18-Codes, bei Dateifeldern wird auf Existenz geprüft,
  weil der Kern fehlende Dateien stillschweigend ignoriert;
  `ignore_certificate_errors` bewusst nicht exponiert. .NET:
  `CacheDirectory`/`CertificatePath`/`HostFile` + `TrySet…`; Beispiel:
  `SERVO_CACHE_DIR`/`SERVO_CERT_FILE`/`SERVO_HOST_FILE`. Test: Cache-Dateien
  im Zielord (Pref an), alle Returncodes quer, https-Regression frei.
- **P35 — Async Clipboard: Präferenz-Hebel statt Brücke (✅):** kein neuer
  Code — die API hängt im Kern allein an `dom_async_clipboard_enabled`
  (Default aus, Spec-Permission-Check ist kernseitig TODO); Delegate und
  arboard-Brücken sind fertig. Doku in Kapitel 6 + README-Prefs-Kurzliste,
  Vermerk in P30; UI-Test: `writeText/readText`-Roundtrip `R:P35` mit Pref,
  `N` ohne.
- **P33 — Brückenskripte folgen dem JavaScript-Schalter (✅):** Der Shim hält
  alle Brücken-Skripte (P12-Kanal, P23/P25/P26-Polyfills) pro View als
  `Rc<UserScript>`-Liste; `servo_webview_set_javascript_enabled` entfernt
  beim Umschalten erst alle (`remove_script` = retain nach Id) und setzt sie
  bei `1` wieder an den `UserContentManager` (`add` = push — Entfernen-zuerst
  verhindert Duplikate). Wirkt ab der nächsten Ladung (Constellation-
  Snapshot bei Pipeline-Anlage); Wirtsskripte aus `add_user_script` folgen
  nicht. .NET: kein neuer Export, nur Doku-Text. UI-Test: Sonde
  `window.chrome` → default `BR`, `SERVO_JS=0` → `NOBR` ohne Roundtrip.
- **P32 — Skripte abschaltbar machen (✅):** Zwei View-Schalter:
  `servo_webview_set_javascript_enabled`/`IsJavaScriptEnabled` (an) lehnt
  **Host-Auswertungen** ab (`evaluate_js` → `0`, kein Callback; Seiten-Skripte
  und Shim-Brücken laufen weiter), `servo_webview_set_scripts_blocked`/
  `ScriptsBlocked` (aus) beantwortet im Delegate `load_web_resource` jede
  Netzlast mit Destination `script` mit Abbruch (`intercept(leere
  Antwort).cancel()` = Netzfehler, wie ein blockierter Request; `WebResourceLoad::cancel()`
  gibt es nicht). Grenzen ohne Kern-Hebel: Inline-Skripte und On-Attribute
  (keine Netzlast), `javascript:`-Fahrte (der Kern löst sie im Script-Thread,
  der Host wird nie gefragt — das angedachte Navigations-Veto war tote Code
  und wurde verworfen) und Worker (eigene Destination). UI-Test: externes
  `<script src>` fehlt unter Block im Seitentitel, Kern-Log „Load cancelled“;
  `SERVO_JS=0` ohne Host-`M:`-Roundtrip bei laufenden Seiten-Skripten.
- **P29 — Wake-up-Signal für den Eventloop (✅):** Der Shim übergibt dem
  `ServoBuilder` einen `EventLoopWaker`: `wake()` setzt eine prozess-globale
  Fahne und weckt einen Dispatcher-Thread, der von dort pro Signal eine
  `WM_APP+29` (mindestens-einmal, mehrere Signale dürfen zusammenlaufen) aufs
  zuletzt registrierte Host-Fenster postet — in `wake()` selbst wird nichts
  gepostet (kein Win32k-Call unter Engine-Locks); `pump` löscht die Fahne
  vor dem Spin, neu ist
  `servo_webview_take_wakeup()` (testen+löschen, für Hosts ohne
  Meldungs-Fang). Das .NET-Control holt den Tick in `WndProc` sofort nach und
  hebt den Idle-Takt von 60 auf 250 ms — der Timer ist nur noch
  Sicherheitsnetz. UI-Test: Titelwechsel ~15–20 ms nach dem Seiten-`setTimeout`.
  Grenze: Waker prozess-global, Meldung geht ans letzte Fenster.
- **P30 — Navigation und Verlauf (✅):** Exporte `servo_webview_can_go_back`/
  `_can_go_forward`/`_go_back`/`_go_forward`/`_reload` plus die Bridges
  `set_history_callback` (Button-Zustände), `set_traversal_callback`
  (Zieleinlage), `set_navigation_callback` + `deny_navigation` und
  `set_unload_callback` + `deny_unload` (synchrone Entscheidung im Callback,
  sonst antwortet Servos Drop „erlauben“ — kein 100-ms-Fenster wie geplant;
  `NavigationRequest` exponiert upstream nur die URL). .NET: Properties
  `CanGoBack/CanGoForward`, Methods `GoBack/GoForward/Reload`, Events
  `HistoryChanged`, `TraversalCompleted`, `NavigationStarting`/`Unload`
  (abbrechbar); Alt+←/→ und F5 im Control. UI-Test: Link-Fahrt, zurück/vor,
  F5 und Abbruch (`X:1`, Seite bleibt). Grenze: laufende Fahrten kann der
  Host nicht stoppen (kein `stop_load`; seitean `window.stop()`).
- **P34 — Favicon: natives Ereignis und Pixel-Callback (✅):**
  `servo_webview_set_favicon_callback` reicht dekoderte RGBA8-Icons aus
  `notify_favicon_changed` durch; .NET-seitig Event `FaviconChanged` +
  Property `Favicon`, Beispiel-Fenster übernimmt sie als Fenster-Icon
  (Titel-Marke `I:<n>`). UI-Test: mozilla.org → `I:2`, Fensterbild wechselt.
  Grenze: nur-SVG-Icons (z. B. servo.org) liefert der Upstream-Decoder nicht.
- **Build:** Shim baut gegen frischen Upstream in `..\servo` (main);
  `rust/Cargo.lock` nachgezogen. Der SpiderMonkey-Vorbau braucht Python ≥ 3.11
  im PATH (sonst bricht `mozjs_sys` mit „entity not found“ + Source-Bau ab);
  `Cursor` ist upstream jetzt `Named(NamedCursor)`/`Image` — der Shim bildet
  die NamedCursor-Diskriminanten auf die bewährten Codewerte 0–34 ab,
  eigene Bild-Zeiger zählen als Standard.

## 16.12.2026

- **P23 — Externe SVG-Sprites (✅):** UserScript-Polyfill für
  `<use href="datei.svg#id">` (fetch + `<defs>`-Kopie + Umschreibung auf `#id`),
  Schalter `servo_webview_set_svg_sprite` /
  `ServoWebViewControl.SvgSpriteInliningEnabled` (Beispiel: default-an,
  `SERVO_SVG_SPRITE=0` aus). Nachsteuerung: Start ~5 s verzögert auf Seiten mit
  React-Hydration-Anzeichen (React-Fehler #418). Die zdf.de-Icons sind wieder da.
- **P24 — `aspect-ratio` an nicht-ersetzten Boxen (✅):** prozessweiter Schalter
  `servo_webview_set_aspect_ratio` / `CssAspectRatioEnabled` (default-an,
  `SERVO_ASPECT_RATIO=0` aus); der ZDF-Teaser-Rumpf kollabiert nicht mehr.
- **P25 — Video zdf.de / MSE-Grenze (✅):** Befund: MediaSource fehlt im
  Servo-Kern (upstream servo/servo#22416); HLS mit relativen Playlist-URIs
  scheitert am Basis-URI-Verlust der `servosrc://`-Bridge. Dagegen
  Playlist-Rewrite-Schalter `servo_webview_set_hls_fix` /
  `HlsPlaylistFixEnabled` (Standard aus, `SERVO_HLS_FIX=1`).
- **P26 — ZDF-HLS-Fallback (✅):** UserScript liest das öffentliche
  `master.m3u8` aus dem `ld+json` der Mediathekseite und zeigt es in einem
  eigenen Overlay-Video (x-Knopf); Schalter `servo_webview_set_zdf_hls` /
  `ZdfHlsFallbackEnabled` (Standard aus, `SERVO_ZDF_HLS=1`). Beispiel-App setzt
  `GIO_MODULE_DIR` auf das GStreamer-SDK (TLS für https-Unteranfragen).
- **P27 — Checkout-Update-Plan (⬜):** Durchsicht der 125 Commits
  `5ea3cfe82a7 → 482d1b148b1` mit Bruchliste (Stylo-Rev, Cursor-API,
  Cargo.lock); Umsetzung steht aus.
- **Build:** Shim-DLL-Zentrale `lib\` im Repo, nach Profil getrennt
  (`lib\release\`, `lib\debug\`); `Directory.Build.props` verteilt sie in die
  Bin-Ordner beider DotNet-Projekte (`-p:ShimProfile=debug` wählt).

## 15.12.2026

- **P19 — Prozess-Exit (✅):** `servo_webview_shutdown` gibt die Anker-Referenz
  der geteilten Servo-Instanz frei; das Control zählt Handles und ruft nach dem
  letzten `destroy` selbst auf — keine Hängsleiche mehr im Taskmanager.
- **P20 — `pointer-events` SVG-Werte (✅):** `servo_webview_set_svg_properties` /
  `CssSvgPropertiesEnabled` (default-an, `SERVO_CSS_SVG=0` aus) schaltet Stylos
  SVG-CSS-Prefs an; die ARD-/tagesschau-Bedienleiste ist trafbar.
- **P21/P22 — MIME-Typ-Eingriff (✅):** Rohtext statt „Unknown content type“ bei
  Endung/Query-/Pfad-Mustern via `load_web_resource`-Interception; Schalter
  `MimeRetypeEnabled`/`MimeDefaultsEnabled`/`AddMimeRule` (`SERVO_MIME=0` aus);
  51 Endungen aus der MimeTypeExtension-Registry, Query-Muster
  `?displayMode=plain`/`?plain=1`, Pfad-Muster `/api/article/body`; neue Fenster
  erben Schalter und Regeln der Eltern-View.
- **Cargo-Feature `subtlecrypto`** einkompiliert (`crypto.subtle`, braucht der
  ZDF-NGPlayer/ApolloSSR).
- **Projektregeln:** AGENTS.md (Upstream bleibt unverändert, keine
  Upstream-Issues); TEMP-Harnesses (`.tmp-*/`) gitignore-seitig ausgeschlossen.

## 11.12.2026 — Plan-Pass P1–P18

- **P1 Seiten-Metadaten (✅):** Events für URL/Titel/Ladestatus,
  `PageClosed(reason)` (close und Crash), `IsLoading`.
- **P2 Zoom per Strg+Mausrad (✅)** ergänzt (Tastatur-Zoom war schon da).
- **P3 Embedder-Controls (✅):** `<select>`-Dropdowns (Zweit-Klick-Pfad wegen
  upstream servo/servo#50239), Tooltips (nur `alt`-Texte),
  `alert`/`confirm`/`prompt`.
- **P4 Bedarfsgesteuerter Pump (✅):** adaptiver Takt 16/60 ms statt starr 60 Hz.
- **P5 Tastatur/IME (✅):** Auto-Wiederholung (`event.repeat`) und
  IME-Komposition gebridgt.
- **P6 Vollbild (✅):** `notify_fullscreen_state_changed` +
  `servo_webview_exit_fullscreen` (Esc).
- **P7/P14 `window.open` (✅):** erst Anfrage-Event mit Verwerfen (P7), dann
  echte Hilfs-Fenster mit `AcceptNewWindow`/Standard-Popup (P14).
- **P8 Multi-WebView (✅):** alle Handles teilen eine Servo-Instanz, Beispiel-
  Schalter `--two`.
- **P9 CI (🟨):** `ci.yml` zurückgezogen; Servo als Submodule `external/servo`
  + Pfad-Rückfall/Junction-Automatik vorbereitet.
- **P10 Control als eigenes Projekt (🟨):** `dotnet/ServoWebView` ausgelagert
  (NuGet-Schritte offen).
- **P11 JS-Auswertung (✅):** `EvaluateJavaScriptAsync`, Ergebnis als JSON.
- **P12 Message-Kanal (✅):** `window.chrome.webview` per UserScript-Brücke,
  `PostWebMessage`/`WebMessageReceived`, `Add/RemoveUserScript`.
- **P13 Mini-DevTools (✅):** `ServoDevTools`-Inspect-Seite (F12) auf
  P11/P12-Basis, ohne neuen ABI.
- **P15 WebGPU (✅):** Cargo-Feature + `servo_webview_set_webgpu` /
  `WebGpuEnabled` (defaultaus).
- **P16 Web-Kompatibilität (✅):** `servo_webview_set_indexeddb` /
  `_has_selector` / `_intersection_observer` (Beispiel: default-an); Stylo-Rev
  muss zur Servo-Rev passen.
- **P17 Generischer Pref-Schalter (✅):** `servo_webview_set_pref` /
  `_get_pref` / `_pref_exists` mit Typprüfung statt Panic-Gefahr; Beispiel:
  `SERVO_PREF=name=value,...`.
- **P18 Persistente Profile (✅):** `servo_webview_set_storage_dir` /
  `StorageDirectory` (`SERVO_DATA_DIR`; IndexedDB überlebt Neustarts).

## 10.12.2026 — Grundgerüst

- Servo als `cdylib` mit schlankem C-ABI; Host-Pump, Rendering in eigenes
  HWND, Maus/Tastatur/Rad, Resize/DPI.
- Native Overlay-Scrollbars (Metrik per JS aus dem Dokument),
  Rechtsklick-Kontextmenü, Mauszeiger- und Link-Hover-Bridge,
  Tastatur-Zoom (Strg +/-/0).
- `ServoWebViewControl` als UserControl aus der Beispiel-App ausgelagert;
  Arbeitsplan `docs/plans.md` mit P1–P9 aus den „Bekannten Grenzen“.
