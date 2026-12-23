# P37 — Grenzen nachziehen: hält unsere „Bekannte Grenzen“-Liste noch? ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage (21.12.2026):** Nach der Audit-Reihe P29–P36 wurden alle in
  README und Plan-Dokumenten dokumentierten Kern-Grenzen („Bekannte Grenzen“)
  systematisch gegen drei Quellen abgeglichen: (1) den unveränderten
  Servo-Checkout `1884f3b2cd8` (Quellen, lesend), (2) `D:\servo\doc.servo.org`
  (rustdoc-Ausgabe, Crate „servo“ 0.9.0 — zweite Quelle für öffentliche API),
  (3) die Upstream-Issues servo/servo#22416 und #50239 (**nur lesend**
  betrachtet, wie immer ohne Issues/PRs). Kernmethode für die Aktualität:
  `git diff --name-only 482d1b148b1..HEAD -- components/` plus gezielte
  Delta-Checks pro Grenz-Pfad.
- **Ergebnis in Kurzform:** **13 von 15 Kern-Grenzen halten unverändert; eine
  ist teilweise überholt** (`window.open`: Größe meldet der Kern jetzt),
  **eine hat einen neuen Kern-Hebel** (Pinch: `WebView::adjust_pinch_zoom`).
  Die host-/architekturseitigen Grenzen (Pump, Wake-up, Log-Sync, IME,
  Serialisierung, Mini-DevTools, Skript-Block, Profile/Opts) berührt kein
  Kern-Commit im Fenster — sie gelten Wort für Wort weiter. Dazu ein neuer
  Feldschalter (`layout.css.math-properties.enabled` → P28) und zwei
  korrigierte Doku-Pins (Getestet-Version, Crate-Fassung). Nachtrag:
  Update-Check aller sechs JS-Workarounds — alle aktuell, keiner entbehrlich
  (Details unten).
- **Prüftabelle** (rustdoc bestätigt die öffentlichen Signaturen, wo
  angegeben):

  | # | Grenze (Kurzform) | Plan | Befund |
  |---|---|---|---|
  | 1 | MediaSource (DASH/HLS-Player) fehlt | P25 | **hält** — kein MSE im Checkout (`grep MediaSource` nur in `tests/wpt`); Delta `482d1b..HEAD` in `components/media` nur servo-media-IPC; Issue #22416 offen, seit 30.11.2026 wieder aktiv (Meilenstein A.A. Media, zugewiesen; Prototyp-PRs geschlossen, nichts gemergt) → bei frischem Checkout erneut prüfen |
  | 2 | HLS nur mit absoluten Segment-URIs (`servosrc` ohne Basis-URI) | P25 | **hält** — `media/backends/gstreamer/player.rs`/`source.rs` im Delta unverändert (`servosrc://`-Umschaltung, kein `set_base_uri`) |
  | 3 | Async-Clipboard nur Text | P35 | **hält** — `clipboard.rs:110/137` TODO-Zweige („Support other data types besides plain text“) wörtlich unverändert (Delta nur `Bytes`-Nullkopie-Adaption) |
  | 4 | Kein Embedder-Weg, eine Fahrt abzubrechen | P30 | **hält, Präzisierung** — `CancelLoad` bleibt eine Interception-Antwort; intern existiert der Abbruch wohl (`window.stop()` → `AbortReason::StopLoading`, `script/dom/window.rs:938/954`), nur ohne Aufhänger für den Host. Der README-Text („seitean existiert `window.stop()`“) stimmt damit überein |
  | 5 | `window.open`: URL/typlos, Größe ignoriert | P14 | **Richtigstellung 23.12. (P40 Schritt 1):** „teilweise überholt“ war gegen `91b6a64324c` falsch — `CreateNewWebViewRequest` enthält weder `target_url` noch Größe (nur `servo` + Responder, `new_for_create_request` setzt nur den Responder); der Shim-Interceptionspfad bleibt gültig, eine Größen-Brücke ist mangels Kern-Daten unmöglich |
  | 6 | Pinch-Gesten nicht gebridgt | P2/Emb03 | **neuer Kern-Hebel** — `WebView::adjust_pinch_zoom(delta, zentrum)`/`pinch_zoom()` sind öffentlich (rustdoc: auf `struct.WebView.html`, `webview.rs:741/748`); die Ereignis-Variante `InputEvent::Gesture` bleibt entfernt (`91d61433b`; Enum-Varianten nachgesehen). Grenze ist jetzt eine reine Shim-Lücke |
  | 7 | Tooltips nur für `<img alt>`; `title` bridge nicht | P3 | **hält, Präzisierung** — Kern hat ein natives `TooltipControl` (rustdoc: Felder `id`/`text`; Text Quelle ist allein `alt`, `document_event_handler.rs:1205`), die Shim-Weiterleitung an HostControls besteht; die `title`-Lücke ist unverändert |
  | 8 | `<select>` schließt sich beim Öffnen selbst | P3 | **hält** — Issue #50239 offen; Code-Stelle (`htmlselectelement.rs:1026` blur-Bedingung) unverändert |
  | 9 | Externes `<use href="datei.svg#id">` | P23 | **hält** — SVG-Pfade (`components/svg`, `script/dom/svg`) im Delta **unverändert**; `svguseelement.rs` ist weiter ein Stub ohne `href`-Auflösung |
  | 10 | Stylo-Schalter `has-selector`/`svg-properties` defaulten aus | P16/P20 | **hält** — `stylo_static_prefs/preferences.toml:43/:74` (Pin `d363b07804a`): beide `false`; die Shim-Schalter greifen wie dokumentiert |
  | 11 | `dom_events_unloading_enabled` false | P14 | **hält** — `components/config/prefs.rs` (Delta hier nur `math-properties`-Weiterleitung) |
  | 12 | `dom_async_clipboard_enabled` false | P35 | **hält** — `prefs.rs:479f` unverändert |
  | 13 | `network_http_disk_cache_enabled` false | P36 | **hält** — `prefs.rs:614` unverändert |
  | 14 | IndexedDB-Quota 50 MB | P18 | **hält** — `prefs.rs:541` (`Some(I64(52428800))`) |
  | 15 | Animationen ohne Embedder-Anschluss | — | **hält** — intern `cancel_animations_for_node`/`cancel_animation_frame` nur für das Dokument selbst (`document.rs:2109`, `node.rs:456`), kein Aufhänger für Host/WebView |
- **Nachtrag: Update-Check der JS-Workarounds (User-Frage, 21.12.2026):** Alle
  sechs eingebetteten Skripte gegen Kern `1884f3b2cd8` abgeglichen — keines ist
  durch Kernfortschritt entbehrlich geworden, keine Anhiffstelle ungültig:
  - `WEBVIEW_BRIDGE_SCRIPT` (P12) und `SCROLL_METRICS_SCRIPT`: nur
    Standard-DOM/postMessage; `window.rs`, `messageport.rs` im Delta
    unverändert. **aktuell**.
  - `SVG_SPRITE_SCRIPT` (P23): externes `<use>` löst der Kern weiter nicht auf
    (SVG-Pfade im Delta unverändert, `process_use_elements` gleichdokument-intern
    wie dokumentiert). **aktuell, weiterhin nötig**.
  - `HLS_FIX_SCRIPT` (P25): greift den `src`-Accessor von
    `HTMLMediaElement.prototype` — `htmlmediaelement.rs` änderte sich im Delta
    nur intern (play/pause-Zustandsmaschine, `no_gc`-Anpassungen), Bindings und
    `Blob`/`URL.createObjectURL` nur Nullkopie-Refactor (`Bytes`), MIME-Registry
    kennt `application/vnd.apple.mpegurl` weiter (`registry_scanner.rs`), und die
    `servosrc`-Basis-URI-Lücke ist unverändert. **aktuell, weiterhin nötig**;
    die refaktorierte play/pause-Logik beim nächsten Live-Lauf gegenprüfen.
  - `ZDF_HLS_SCRIPT` (P26): Kern-seitig unverändert nötig (`MediaSource`-WebIDL
    existiert nicht); die ld+json-Struktur ist **seiten**abhängig, kein
    Kernbefund — Live-Test bleibt wie gehabt maßgeblich.
  - `ConsoleHookScript` (P13, `dotnet/ServoWebView/ServoDevTools.cs`):
    `console.rs` unverändert, `globalscope.rs` nur Nullkopie/Webview-Id-Fix —
    Hook (`__servoDevtools`, `unhandledrejection`) **aktuell**. Die geänderten
    DevTools-Actors (`components/devtools`, 5 Dateien) betreffen nur den
    Kern-Server und sind Stoff für P31, nicht für den Hook.
- **Nebenbefunde:**
  - Crate-Fassung: `components/servo/Cargo.toml` ist inzwischen **0.9.0**
    (rustdoc-Deckel der doc.servo.org-Ausgabe bestätigt das); `wgpu` liefert
    Servo inzwischen als eigenen Fork (`servo/wgpu`, mit `cswgpu`) — der Shim
    hält kein eigenes wgpu-Pin, daher nur als Beobachtung notiert.
  - Kein Kern-Commit im Update-Fenster, der eine unserer Grenzen beseitigt
    hätte; die früheren Media-Fenster-Commits (`e97467d84`, `f35f12e0c`,
    `71776e55d`, `d3e1e2b1a`, `70375d96d`, `5471a7315`, `78573c97e`) liegen
    unter `482d1b148b1`.
  - Die Rust-API-Obergrenze des Kerns (kein `stop_load`-Aufhänger, kein
    Script-Interception-Hook, keine Dialog-Rückmeldung) ist unverändert: die
    Internals existieren, haben aber keinen Embedder-Eingang.
- **Ausgelöste Dokuänderungen (kein Code-Wechsel — nichts davon war eine
  Shim-Fehlerstelle):**
  - README: Pinch-/`window.open`-Bulle präzisiert; MSE-Bulle auf
    „zugewiesen, Prototypen geschlossen“ gestellt; „Getestet mit“ auf
    `main@1884f3b2cd8`; P9/P10 auf ⏸ (Zurückstellung, s. deren Pläne).
  - `docs/embedding/03` (Zoom-Abschnitt): Pinch-Hinweis auf die neue API.
  - `docs/plans/p14-neues-fenster.md`, `p23-externe-svg-sprites.md`,
    `p27-checkout-update.md` (✅-Feststellung), `p28-pref-aufzaehlung.md`
    (neuer Schalter): Nachzugs-Vermerke; `p9-ci.md`/`p10-steuerung-nuget.md`:
    Zurückstellungs-Vermerke.
  - Neue offene Punkte (bewusst **nicht** umgesetzt, nur vermerkt):
    Shim-Brücke für `adjust_pinch_zoom` und für die Popup-Größe aus
    `CreateNewWebViewRequest` — Kandidaten für einen kleinen P14/P2-Nachfolger.
    **Korrektur 23.12. (P40):** der zweite Kandidat existiert nicht (siehe
    Zeile 5 der Matrix oben); der Pinch-Kandidat ist real und wird mit P40
    umgesetzt, ebenso der Stop-Hebel aus `WebView::stop` (#51027).
- **Grenzen des Audits:** rustdoc bestätigt öffentliche Signaturen, keine
  Laufzeitsemantik; die Issue-Betrachtung war Momentaufnahme (Stand
  21.12.2026); #22416 kann sich mit nächstem Checkout wieder bewegen — die
  MSE-Zeile ist bei jedem P27-Update erneut zu prüfen.
- **Umsetzung:** Prüfprotokoll + Doku-Nachzüge; Commits mit Plan-Präfix.
- Risiko: keines — rein dokumentarisch, Quellcode unverändert.
