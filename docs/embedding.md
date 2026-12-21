# Einbetten des Shims (C-ABI)

`servo_webview_shim.dll` ist ein `cdylib` mit C-Funktionen (`cdecl`, `utf-8`-Strings).
`rust/build.ps1` legt es nach dem Build zentral in `lib\release\` bzw.
`lib\debug\` ab (je Profil); die DotNet-Projekte dieses Repos kopieren die per
`ShimProfile` gewählte Variante (Default release) per `Directory.Build.props`
in ihre Bin-Ordner.
Alle Aufrufe müssen **vom UI-Thread des Host-Fensters** kommen: Servos Zustand ist
`Rc`-basiert und nicht `Send`. Koordinaten und Größen sind **physische Pixel**
(Gerätekoordinaten), der HiDPI-Faktor wird separat über `scale` mitgeteilt.

Die Referenz ist nach Aufgaben gegliedert; Sprungliste:

- **Grundlagen und Lebenszyklus**: [Funktionen](#funktionen), [Aufrufreihenfolge](#aufrufreihenfolge), [Warum die Start-URL über `create` läuft](#warum-die-start-url-über-create-läuft), [Mehrere WebViews pro Prozess](#mehrere-webviews-pro-prozess)
- **Umgebung und Fehlerbilder**: [TLS](#tls), [Bekannte Begleitumstände (nicht-fatal)](#bekannte-begleitumstände-nicht-fatal)
- **Darstellung, Eingabe und Host-Controls**: [Pump-Takt (adaptiv)](#pump-takt-adaptiv), [Scrollbars](#scrollbars), [Mauszeiger (Hover-Cursor)](#mauszeiger-hover-cursor), [Zoom (Seitenzoom)](#zoom-seitenzoom), [Tastatur: Wiederholung und IME](#tastatur-wiederholung-und-ime), [Kontextmenü (Rechtsklick)](#kontextmenü-rechtsklick), [Embedder-Controls: Dropdown, Tooltip, Dialog](#embedder-controls-dropdown-tooltip-dialog)
- **Seitenereignisse und Fenster**: [Link-Hover (Status-Text)](#link-hover-status-text), [Seiten-Metadaten (URL/Titel/Ladestatus) + close/crash](#seiten-metadaten-urltitelladestatus--closecrash), [Vollbild](#vollbild), [Neues Fenster (`window.open`, `target=_blank`)](#neues-fenster-windowopen-target_blank)
- **JavaScript und Inspektion**: [JS-Auswertung und Message-Kanal](#js-auswertung-und-message-kanal), [Mini-DevTools (P13)](#mini-devtools-p13)
- **Featureschalter und Web-Kompatibilität**: [WebGPU](#webgpu), [Web-Kompatibilität (IndexedDB, `:has()`, IntersectionObserver)](#web-kompatibilität-indexeddb-has-intersectionobserver), [MIME-Typ-Eingriff (Rohtext statt „Unknown content type")](#mime-typ-eingriff-rohtext-statt-unknown-content-type), [Persistente Profile (`storage_directory`)](#persistente-profile-storage_directory)
- **Die .NET-Hostbibliothek**: [Beispiel-Host: `ServoWebViewControl` (UserControl)](#beispiel-host-servowebviewcontrol-usercontrol)

## 1 · Grundlagen und Lebenszyklus

### Funktionen

| Funktion | Bedeutung |
|---|---|
| `servo_webview_create(hwnd, w, h, scale, url) -> handle` | Erzeugt ein WebView auf dem gegebenen `HWND`; die Servo-Instanz selbst wird pro Prozess nur einmal gebaut und von allen Handles geteilt. `url` darf `NULL` sein. Bei Fehler `NULL`. |
| `servo_webview_destroy(handle)` | WebView herunterfahren und Speicher freigeben; die geteilte Servo-Instanz fährt erst beim letzten Handle zusammen mit `servo_webview_shutdown` herunter. |
| `servo_webview_shutdown() -> int` | Gibt den prozessweiten Anker des Shims auf die geteilte Servo-Instanz frei; ist das letzte Handle vorher weg, läuft Servos Exit-Handshake (alle Threads enden sauber) **vor** `ExitProcess` — ohne diesen Aufruf bleiben die Servo-Threads beim Beenden hängen (Hängsleiche im Taskmanager). Idempotent, `0` = OK. Danach ist kein neues `create` in diesem Prozess möglich. |
| `servo_webview_set_webgpu(enabled) -> int` | Prozessweiter WebGPU-Schalter (Servo-Pref `dom_webgpu_enabled`), kein Handle-Argument: `1` = an. Vor dem ersten `create` gesetzt wirkt er beim Start, danach sofort für neue Dokumente (siehe Abschnitt „WebGPU“). `0` = OK. |
| `servo_webview_set_indexeddb(enabled) -> int` | Prozessweiter IndexedDB-Schalter (Servo-Pref `dom_indexeddb_enabled`), kein Handle-Argument: `1` = an. Timing wie `set_webgpu`, aber ohne Cargo-Feature (Implementierung immer einkompiliert); siehe Abschnitt „Web-Kompatibilität“. `0` = OK. |
| `servo_webview_set_intersection_observer(enabled) -> int` | Prozessweiter IntersectionObserver-Schalter (Servo-Pref `dom_intersection_observer_enabled`), `1` = an; betrifft die Exponierung der Schnittstelle (siehe „Web-Kompatibilität“). `0` = OK. |
| `servo_webview_set_has_selector(enabled) -> int` | Prozessweiter `:has()`-Schalter (stylo_static_prefs `layout.css.has-selector.enabled`, von Servo nicht gebridged - der Export schreibt Stylos statische Pref direkt); wirkt ab dem nächsten Selektor-Parse. `0` = OK. |
| `servo_webview_set_svg_properties(enabled) -> int` | Prozessweiter Schalter für Stylos SVG-Eigenschaften (stylo_static_prefs `layout.css.svg-properties.enabled`), `1` = an; nötig u. a. für `pointer-events: all` in ARD-/tagesschau-Playern (siehe Abschnitt „Web-Kompatibilität“, P20). `0` = OK. |
| `servo_webview_set_svg_sprite(enabled) -> int` | Prozessweiter Schalter für den SVG-Sprite-Polyfill (P23), `1` = an: trägt ein UserScript ein, das externe `<use href="datei.svg#id">`-Ziele (gleichursprünglich, http/https) ins Dokument kopiert und auf `#id` umschreibt — Servos einzigen `<use>`-Pfad. Stand zur View-Erzeugung zählt; bestehende Views ändern sich nicht (siehe Abschnitt „Web-Kompatibilität“). `0` = OK. |
| `servo_webview_set_aspect_ratio(enabled) -> int` | Prozessweiter Schalter für `aspect-ratio` an nicht-ersetzten Boxen (Servo-Pref `layout_css_aspect_ratio_enabled`, P24), `1` = an: sonst bleibt die Eigenschaft auf ersetzte Boxen beschränkt und `picture{aspect-ratio} > img{absolut}`-Teaser (zdf.de) kollabieren auf Höhe 0. Timing wie IntersectionObserver (siehe Abschnitt „Web-Kompatibilität“). `0` = OK. |
| `servo_webview_set_hls_fix(enabled) -> int` | Prozessweiter Schalter für den HLS-Playlist-Workaround (P25-Nachlese), `1` = an: trägt ein UserScript ein, das `HTMLMediaElement.src` auf `.m3u8` fängt, die Playlist per `fetch` holt, alle URIs absolut macht und das Ergebnis als Blob unters Element legt — nötig, weil Servos `servosrc://`-Bridge die Basis-URI verliert und `hlsdemux` relative Playlists mit „Invalid playlist“ ablehnt. Stand zur View-Erzeugung zählt; bestehende Views ändern sich nicht (siehe Abschnitt „Web-Kompatibilität“). `0` = OK. |
| `servo_webview_set_zdf_hls(enabled) -> int` | Prozessweiter Schalter für den ZDF-HLS-Fallback (P26), `1` = an: trägt ein UserScript ein, das auf `*.zdf.de`/`*.zdfmedia.de` das öffentliche `master.m3u8` aus dem `ld+json`-Block der Beitragsseite in ein `<video>` legt — übernommen wird ein sichtbares, leeres Seitenvideo, sonst zeigt das Script nach ~4 s ein eigenes `<video controls>` als festes Overlay oben am Fensterrand (x-Knopf blendet es aus); nötig, weil der NGPlayer der Mediathek MediaSource braucht (Grenze P25) und in Servo gar kein `<video>` anlegt. Stand zur View-Erzeugung zählt; bestehende Views ändern sich nicht (siehe Abschnitt „Web-Kompatibilität“). `0` = OK. |
| `servo_webview_set_pref(name, value) -> int` | Setzt eine Servo-Pref generisch per **Feldname** (P17, ohne Handle); der Rohtext wird nach dem Feldtyp geparst. `0` = OK, `1` = Name unbekannt, `2` = Wert passt nicht zum Feldtyp (oder Typ nicht unterstützt), `3` = interner Fehler. |
| `servo_webview_get_pref(name, buf, buf_len) -> int` | Schreibt den aktuellen Pref-Wert NUL-terminiert als UTF-8 in `buf`. `0` = OK, `1` = Name unbekannt, `2` = Puffer zu klein, `3` = Werttyp nicht darstellbar (Array-Pref). |
| `servo_webview_pref_exists(name) -> int` | `1`, wenn der Name ein Feld von Servos `Preferences` ist, sonst `0`; panikt niemals. |
| `servo_webview_set_storage_dir(path) -> int` | Persistentes Speicherziel (Profil) vor dem ersten `create` (P18, ohne Handle): Servos `Opts.storage_directory` für IndexedDB, Web Storage, Caches, Cookies; das Verzeichnis wird beim Aufruf angelegt. `0` = OK, `1` = Pfad leer/ungültig, `2` = nicht anlegbar, `3` = Servo schon gebaut (zu spät). Siehe Abschnitt „Persistente Profile“. |
| `servo_webview_pump(handle)` | Einen Eventloop-Tick ausführen und (bei neuem Frame) malen/präsentieren. **Muss periodisch aufgerufen werden** (Timer, anfangs ≈ 16 ms; siehe „Pump-Takt“), sonst passiert nichts. |
| `servo_webview_resize(handle, w, h)` | Neue Client-Größe in physischen Pixeln. |
| `servo_webview_set_scale(handle, scale)` | Neuer HiDPI-Faktor (`deviceDpi / 96`). |
| `servo_webview_load_url(handle, url) -> int` | Navigation. `0` = OK, sonst Fehlercode (1 = ungültige URL, 2 = handle `NULL`). Für die **Start-URL** `create` verwenden, nicht `load_url` (siehe unten). |
| `servo_webview_set_focused(handle, focused)` | Fenster-Aktivierung mitteilen (0/1). |
| `servo_webview_notify_mouse_move(handle, x, y)` | Zeigerbewegung im Client. |
| `servo_webview_notify_mouse_button(handle, button, x, y, down)` | `button`: 0 Primär, 1 Mitte, 2 Sekundär. |
| `servo_webview_notify_mouse_leave(handle)` | Zeiger hat das Fenster verlassen. |
| `servo_webview_notify_wheel(handle, x, y, dx, dy)` | Scroll in Pixeln (`WheelMode::DeltaPixel`); WinForms-Delta: `delta / 120 * 76`. |
| `servo_webview_notify_key(handle, vk, down, repeat, modifiers)` | Win32-Virtual-Key-Code; `repeat` = 1 bei Auto-Wiederholung (Taste gehalten); `modifiers`: 1 Strg, 2 Shift, 4 Alt, 8 Win. |
| `servo_webview_notify_text_input(handle, text)` | Druckbare Zeichen / IME-Commits als `ImeEvent::Commit`. |
| `servo_webview_notify_ime(handle, kind, text, sel_start, sel_end)` | IME-Komposition: `kind` 0 = Update (`text` + Hervorhebungs-Byte-Offsets, `-1` = Caret am Ende), 1 = Commit, 2 = Dismissed. `text` = UTF-8, bei Dismissed `NULL`. |
| `servo_webview_scroll_metrics(handle, *mut ServoScrollMetrics) -> int` | Letzte Scroll-Metriken in CSS-Pixeln abholen. `0` = gültig, `1` = Seite liefert noch keine, `<0` = Fehler. |
| `servo_webview_scroll_to(handle, x, y)` | Dokument absolut scrollen (CSS-Pixel), z. B. aus einer Host-Scrollbar. `0` = OK. |
| `servo_webview_cursor(handle) -> int` | Von der Seite gewuenschter Mauszeiger als `Cursor`-Codewert (`1` Default, `2` Hand/Link, `9` I-Beam, ...); änderungsgetrieben, Aktualisierung im `pump`. `<0` = Fehler. |
| `servo_webview_animating(handle) -> int` | `1` = die Seite animiert gerade (`notify_animating_changed`), `0` = stabil; der Host steuert daraus sein Pump-Intervall. Änderung wirkt mit dem nächsten `pump`. `<0` = Fehler. |
| `servo_webview_zoom(handle) -> float` | Aktueller Seitenzoom (`1.0` = 100 %). `<0` = Fehler. |
| `servo_webview_set_zoom(handle, scale) -> float` | Seitenzoom absolut setzen; Servo klemmt auf `0.1..10.0` und layoutet neu. Rückgabe = tatsächlich gesetzter Faktor, `<0` = Fehler. |
| `servo_webview_set_status_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für Status-Text-Änderungen, z. B. Link-Ziel bei Hover (`NULL` = abmelden). `0` = OK. |
| `servo_webview_set_page_info_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für URL-/Titel-/Ladestatus-Änderungen (`NULL` = abmelden). `0` = OK. |
| `servo_webview_set_close_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für `window.close()`/Crash des Inhalts-Prozesses (`NULL` = abmelden). `0` = OK. |
| `servo_webview_set_fullscreen_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für Vollbild-Wechsel der Seite: `cb(user_data, fullscreen)`, `1` = verlangt (`requestFullscreen`), `0` = verlassen (`NULL` = abmelden). `0` = OK. |
| `servo_webview_fullscreen(handle) -> int` | `1` = die Seite ist im Vollbild (`notify_fullscreen_state_changed`), sonst `0`. `<0` = Fehler. |
| `servo_webview_exit_fullscreen(handle) -> int` | Seite verlässt das Vollbild (Embedder-Pendant zur Esc-Taste, die Servo nicht selbst belegt); der Delegate meldet danach `false`. `0` = OK. |
| `servo_webview_set_new_window_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback (`cb(user_data)`, ohne Argument), wenn die Seite ein neues Fenster öffnen will (`window.open`, `target=_blank`); er läuft synchron im `pump`-Aufruf, solange die Anfrage abholbar ist (`NULL` = abmelden). `0` = OK. |
| `servo_webview_accept_new_window(handle, child_hwnd, width, height, scale) -> handle` | Beantwortet die gerade anhängige Fenster-Anfrage mit einem Kind-WebView in `child_hwnd`; **nur innerhalb des New-Window-Callbacks gültig**, sonst `NULL`. Servo navigiert das Kind selbst zur Ziel-URL. Rückgabe = Kind-Handle (wie ein Top-Level-Handle zu behandeln) oder `NULL`. |
| `servo_webview_set_context_menu_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für Rechtsklick-Menüs (`NULL` = abmelden). `0` = OK. |
| `servo_webview_context_menu_select(handle, action_id) -> int` | Antwort auf das offene Menü: Index des gewählten Eintrags, `<0` = abgebrochen. `0` = OK, `1` = kein Menü offen. |
| `servo_webview_set_select_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für `<select>`-Dropdowns (`NULL` = abmelden). `0` = OK. |
| `servo_webview_select_response(handle, control_id, option_ids, count, commit) -> int` | Antwort auf ein Dropdown: flache Liste der Options-Indizes; `commit = 0` = „unverändert" (Liste wird ignoriert), `commit = 1` = Auswahl übernehmen (leere Liste = nichts ausgewählt). `0` = OK. |
| `servo_webview_set_tooltip_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für Tooltips (`NULL` = abmelden). `0` = OK. |
| `servo_webview_set_dialog_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für `alert`/`confirm`/`prompt` (`NULL` = abmelden). `0` = OK. |
| `servo_webview_dialog_response(handle, control_id, accepted, text) -> int` | Antwort auf einen Dialog: `accepted != 0` = OK, Text nur bei `prompt` (`NULL` = Vorbelegung behalten). `0` = OK. |
| `servo_webview_evaluate_js(handle, script) -> u64` | Script im aktiven Dokument auswerten (asynchron, P11). Rückgabe = Auswertungs-Id (`>= 1`; `0` = abgelehnt); das Ergebnis kommt genau einmal in einem späteren `pump` beim Eval-Callback an. |
| `servo_webview_set_eval_callback(handle, cb, user_data) -> int` | Registriert den Ergebnis-Callback `cb(user_data, eval_id, ok, json)`; `json` (UTF-8-Payload, siehe „JS-Auswertung") ist **nur während des Callbacks** gültig (`NULL` = abmelden, nachlaufende Ergebnisse werden verworfen). `0` = OK. |
| `servo_webview_add_user_script(handle, source) -> u32` | UserScript eintragen, das in jedes **neu ladende** Dokument injiziert wird (ab der nächsten Navigation, wie WebView2). Rückgabe = Id (`>= 1`; `0` = abgelehnt). Das Message-Kanal-Brückenskript hängt der Shim selbst schon bei `create` an. |
| `servo_webview_remove_user_script(handle, id) -> int` | Eingetragenes UserScript entfernen (ab der nächsten Navigation). `0` = OK, `-2` = unbekannte Id. |
 | `servo_webview_set_mime_retype(handle, enabled) -> int` | Master-Schalter des MIME-Typ-Eingriffs (P21) für diese View: `1` = an (Default), `0` = aus; wirkt ab der nächsten Navigation. `0` = OK, `-3` = Handle null. |
 | `servo_webview_set_mime_defaults(handle, enabled) -> int` | An/Aus der eingebauten Defaults (P21, in P22 verbreitert): 51 Endungen mit text/*-Typen, die Servo nicht versteht (aus der MimeTypeExtension-Registry, u. a. `.md`, `.csv`, `.tsv`, `.yaml`, `.log`, `.rtx`, `.ics`), die Query-Muster `?displayMode=plain`/`?plain=1` und das Pfad-Muster `/api/article/body` (GitHub-Doku-Endpunkt) → `text/plain`. Aus lässt nur die Host-Regeln. `0` = OK, `-3` = Handle null. |
 | `servo_webview_add_mime_rule(handle, suffix, target) -> u64` | Eigene Regel: URL-Endung (muss mit `.` beginnen, case-insensitive) → Zieltyp (`NULL`/leer = `text/plain`; erlaubt sind nur Servo-verdauliche Typen). Rückgabe = Id (`>= 1`), `0` = abgelehnt. |
 | `servo_webview_remove_mime_rule(handle, id) -> int` | Regel per Id entfernen. `0` = entfernt, `1` = unbekannt, `-3` = Handle null. |
 | `servo_webview_clear_mime_rules(handle) -> int` | Alle Host-Regeln löschen (die Defaults bleiben, sofern nicht per `set_mime_defaults` aus). `0` = OK. |

### Aufrufreihenfolge

```
Prozessstart: GStreamer-bin in PATH (falls Feature media-gstreamer; für
             natives HLS über https zusätzlich GST_PLUGIN_PATH und
             GIO_MODULE_DIR, siehe Abschnitt „TLS“)
  -> servo_webview_create  (sobald das HWND des Gastfensters/Controls existiert;
     Beispiel: ServoWebViewControl.OnHandleCreated)
  -> pump in einer Schleife (Timer, vsync o. ä.)
  -> Eingabe-/Geometrie-Events bei Bedarf
  -> servo_webview_destroy (vor dem Schliessen des Fensters)
   -> servo_webview_shutdown (nach dem letzten destroy, damit Servos Threads
      vor ExitProcess enden)
```

### Warum die Start-URL über `create` läuft

`WebViewBuilder::build()` schickt `NewWebView` asynchron an die Constellation.
Ein unmittelbar danach followinges `load_url()` kann dort landen, **bevor** der
Browsing-Context registriert ist, und wird verworfen
(`WARN LoadUrl for unknown browsing context`) — die Seite bleibt weiß.
Die URL im Builder wird dagegen als Teil derselben `NewWebView`-Nachricht
übergeben und ist damit race-frei. `load_url()` für spätere Navigationen ist
davon nicht betroffen.

### Mehrere WebViews pro Prozess

`servo_webview_create` ist mehrmals aufrufbar: Die Servo-Instanz selbst (Kern
mit Constellation/Script-Thread) wird pro Prozess **genau einmal** gebaut und
von allen Handles als `Rc`-Klon geteilt — ein zweites `ServoBuilder::build()`
panics in Servos globalem `Opts`-OnceLock. Jedes Handle bringt seinen eigenen
`WindowRenderingContext` (eigene GL-Contexte pro `HWND`) und seinen eigenen
Delegate/Callbacks mit; Input, Rendering und Events laufen daher pro View
unabhängig. `servo_webview_destroy` fährt nur das WebView herunter; der Kern
hängt zusätzlich an einer Anker-Referenz im Shim-Slot, die erst
`servo_webview_shutdown` freigibt (einmal nach dem letzten `destroy`
aufrufen). Dann erst läuft Servos Exit-Handshake (`Drop` des geteilten `Rc`
mit Spin auf dem UI-Thread) und alle Threads enden **vor** `ExitProcess`;
ohne den Aufruf blieben sie beim Beenden alive und blockierten die
DLL-Abmeldung (Hängsleiche im Taskmanager). Das Beispiel zeigt das
mit `ServoWebViewExample.exe --two` (zwei Views im `SplitContainer`); das
`ServoWebViewControl` zählt die Handles und ruft den Shutdown selbst.

## 2 · Umgebung und Fehlerbilder

### TLS

Vor der Servo-Initialisierung installiert der Shim den rustls-Crypto-Provider
`aws_lc_rs` (`rustls::crypto::aws_lc_rs::default_provider().install_default()`),
wie in `servo/components/servo/Cargo.toml` für Embedder beschrieben. Ohne Provider
schlagen HTTPS-Requests fehl.

Nicht über diesen Stapel laufen die Unteranfragen von GStreamers HLS-/DASH-
Demuxern (`hlsdemux` holt die Variante-/Media-Playlists selbst): die gehen über
glibs TLS-Module. Im GStreamer-SDK des Servo-Checkouts liegt das OpenSSL-Modul
unter `lib\gio\modules`, wird aber nicht immer automatisch gefunden — ohne es
melden https-Playlists „TLS/SSL support not available; install
glib-networking“. Das Beispiel zeigt deshalb per `GIO_MODULE_DIR` auf dieses
Verzeichnis; ein Host, der natives HLS über https nutzt, sollte das ebenso
tun. Der Hauptmedienstrom ist davon nicht betroffen (er läuft über
Servos Netzstapel via `servosrc://`).

### Bekannte Begleitumstände (nicht-fatal)

- `Missing optimized shader source` (WebRender): Shader laufen unoptimiert →
  Performance, kein Funktionsverlust.
- `couldn't open ...localstorage.json` (beim ersten Start ist der Store noch leer).
- GStreamer meldet `ErrorLoadingPlugins` und fällt auf eine Minimal-Init zurück, wenn
  `GST_PLUGIN_PATH` nicht zeigt. Die Beispiel-App setzt `PATH`, `GST_PLUGIN_PATH`,
  `GST_REGISTRY` und `GIO_MODULE_DIR` selbst; ein Host ohne diese Variablen verliert
  nur Video/Audio.

## 3 · Darstellung, Eingabe und Host-Controls

### Pump-Takt (adaptiv)

Der Shim hat keinen vsync — `spin_event_loop` braucht Aufrufe von außen, aber
gemalt wird ohnehin nur bei neuem Frame (`notify_new_frame_ready`). Starr 60 Hz
zu pumpen ist daher verschenkte CPU. Servo meldet über
`WebViewDelegate::notify_animating_changed`, ob die Seite gerade animiert
(CSS-Animationen, `requestAnimationFrame`, Videos); der Shim puffert das Flag
und gibt es mit `servo_webview_animating` billig lesbar zurück.

Das Beispiel fährt den Timer dadurch adaptiv: **16 ms** solange die Seite
animiert oder kürzlich Eingabe kam (Nachlauf 1 s, damit Navigation und
Eingaben reaktionsschnell bleiben), sonst **60 ms**. Im Idle mißt der Rauchtest
~1 % Kerndruck statt ~8 % (CSS-Animation an/aus); die Animation selbst bleibt
mit 16 ms flüssig.

### Scrollbars

Servo malt selbst **keine** Scrollbars (Upstream: „Servo does not yet support
scrollbars“) und liefert den Scroll-Zustand nicht über die API. Der Shim fragt
ihn deshalb intern per JavaScript (`scrollWidth/Height`, `scrollX/Y`, ca. alle
100 ms während `pump`) ab und stellt ihn über `scroll_metrics`/`scroll_to` dem
Host bereit; das Beispiel zeigt die Umsetzung mit nativen
Win32-`ScrollBar`-Kindfenstern (`example/.../NativeScrollBar.cs`).

Diagnostik gibt der Shim auf `stderr` aus (Panic-Hook, Fehlermeldungen); Servos eigene
Logs aktiviert der erste `create`-Aufruf via `setup_logging()`. Logstufe über
`RUST_LOG` (z. B. `warn`).

### Mauszeiger (Hover-Cursor)

Welcher Mauszeiger über dem Inhalt passt, ermittelt Servo selbst (Treffer-Test
in `set_cursor` der Seite) und meldet Änderungen über
`WebViewDelegate::notify_cursor_changed` — z. B. Hand über Links, I-Beam über
Editierfeldern. Der Shim merkt sich den letzten Wert (Diskriminante des
`Cursor`-Enum) und gibt ihn mit `servo_webview_cursor` billig lesbar zurück;
ein Navigationswechsel setzt ihn auf `Default` zurueck.

Der Host wendet den Wert in seiner `WM_SETCURSOR`-Bearbeitung an (Client-Treffer
nur dort; Titel-Leiste des Gastfensters und Kindfenster wie die Overlay-Scrollbars
behalten ihr Standardverhalten). Da `WM_SETCURSOR` mit dem Stand **vor** dem aktuellen
Mouse-Move antwortet, prüft das Beispiel zusätzlich in jedem Pump-Tick, ob sich
der Code geändert hat, und ruft dann sofort `SetCursor` — so erscheint die Hand
ohne zweite Mausbewegung (siehe `ServoWebViewControl.cs`, `UpdateCursor`).

Codewerte (= Deklarationsreihenfolge von `embedder_traits::Cursor`; bei Servo-
Updates prüfen!): `0` None, `1` Default, `2` Pointer/Hand, `3` ContextMenu,
`4` Help, `5` Progress, `6` Wait, `7` Cell, `8` Crosshair, `9` Text,
`10` VerticalText, `11` Alias, `12` Copy, `13` Move, `14` NoDrop, `15` NotAllowed,
`16` Grab, `17` Grabbing, `18` EResize, `19` NResize, `20` NeResize, `21` NwResize,
`22` SResize, `23` SeResize, `24` SwResize, `25` WResize, `26` EwResize,
`27` NsResize, `28` NeswResize, `29` NwseResize, `30` ColResize, `31` RowResize,
`32` AllScroll, `33` ZoomIn, `34` ZoomOut.

### Zoom (Seitenzoom)

`WebView::set_page_zoom` ist die API der Wahl für Tastatur-Zoom (Layout ändert
sich, `devicePixelRatio` folgt; Pinch-Zoom wäre die rein visuelle Variante).
Servo klemmt intern auf 0.1..10.0; der Shim gibt den geltenden Wert zurück
(`servo_webview_zoom`/`servo_webview_set_zoom`). Der neue Frame erscheint mit
dem nächsten `pump`.

Das Beispiel belegt `Strg`+`+`/`-`/`0` (beide Varianten: `Oemplus`/`OemMinus`
und Ziffernblock `Add`/`Subtract`) sowie **Strg+Mausrad** (eine Stufe pro
Raste, das Rad erreicht die Seite dann nicht — sonst gäbe es Zoom *und*
Scrollen): das Control führt eine Stufenleiter
`1.2^n` (Firefox-Schritt), setzt den Sollwert absolut — so addiert sich kein
Rundungsfehler aus `×1.2`/`÷1.2` — und synchronisiert `n` aus dem von Servo
gemeldeten Wert. Die Tasten werden **verbraucht** (kein `notify_key` an die
Seite, wie im Browser). Menü-Einträge kann der Host über die öffentlichen
`ZoomIn/Out/Reset`-Methoden selbst bauen; Pinch (`InputEvent::Gesture`) ist
nicht gebridgt; der Zoom gilt pro WebView und überlebt
Navigationen — wer „pro Seite 100 %“ will, setzt in seiner
`load_url`-Stelle `set_zoom(1.0)`.

### Tastatur: Wiederholung und IME

Reine Zeichen kommen als `ImeEvent::Commit` (über `notify_text_input`),
Sondertasten als `KeyboardEvent` aus der VK-Tabelle (`notify_key`). Das
Wiederholungs-Flag (`event.repeat` auf der Seite) speist der Host aus dem
lParam-Bit 30 von `WM_KEYDOWN` („Taste war schon unten“) — WinForms'
`KeyEventArgs` bietet dafür keine Property, also greift das Control die
Botschaft in `WndProc` ab und merkt sie sich für den `OnKeyDown`-Durchreich.

Für IME-Komposition (Fernost-Editoren, aber auch Totentasten mit Auswahl)
übersetzt der Host `WM_IME_COMPOSITION`: `GCS_COMPSTR` wird zu
`servo_webview_notify_ime(kind = 0)` (Caret-Position als UTF-8-Byte-Offset,
UTF-16-Index → Byte umgerechnet), `GCS_RESULTSTR` zu `kind = 1` (Commit) — der
direkt nachfolgende `WM_CHAR` wird unterdrückt, sonst wäre das Ergebnis
doppelt. Escape/Abbruch (`lParam = 0`) meldet `kind = 2`. Solange eine
Komposition läuft, lässt der Host `OnKeyPress` für Servo ruhen.
Grenze: Ohne installierte fernöstliche IME ist der Pfad nur statisch geprüft;
normales Tippen inkl. Umlaute und der Repeat-Pfad sind im Rauchtest abgedeckt.

### Kontextmenü (Rechtsklick)

Servo entscheidet pro Treffer-Test, ob die Seite das `contextmenu`-Event selbst
behandelt; sonst erzeugt sie einen `EmbedderControlRequest::ContextMenu` mit
fertiger Eintragsliste (Cut/Copy/Paste/Select All, Zurück/Vor/Neu laden,
Link-/Bild-Spezialfälle). Der Shim reicht sie im `pump`-Aufruf (UI-Thread!) als
Array von `ServoContextMenuItem { action_id, is_separator, is_enabled, title }`
an den registrierten Callback weiter; `title` ist **nur während des Callbacks**
gültig (kopieren!). `x`/`y` = Ankerpunkt in physischen Pixels, WebView-relativ.
`count == 0` signalisiert „Servo hat das Menü selbst beendet“ (z. B. Navigation)
— der Host schließt dann nur sein Popup. Auswahl beantwortet der Host mit
`context_menu_select(index)`, Abbruch mit `-1`; die Aktion führt Servo
selbst aus (Clipboard über `DefaultClipboardDelegate`/arboard). „In neuem
WebView öffnen“-Einträge lösen bei Auswahl Servos Fenster-Anfrage aus (siehe
„Neues Fenster“).
Ohne registrierten Callback antwortet der Shim automatisch mit dismiss.

Das Beispiel (`ServoWebViewControl.cs`) zeigt die Umsetzung als moduslose
`ContextMenuStrip`; sie wird per `BeginInvoke` **hinter** den laufenden
Maus-Event geschoben, damit das Rechtsklick-Mouse-Up nicht ins offene Menü
fällt, und nach dem `Show` an die Innenseite des Gastfensters geklemmt (Servos
Anker kann sonst über Scrollbar/Controlrand hinausragen). Die Overlay-Scrollbars
des Controls bleiben dabei einfach sichtbare Kindfenster: Das Popup ist ein eigenes
Top-Level-Fenster und überdeckt sie nur, wo es sie überdeckt.

### Embedder-Controls: Dropdown, Tooltip, Dialog

Servo meldet „Host-Controls" (`EmbedderControl`) über das Delegate; der Shim
übersetzt sie in drei Callbacks, die **synchron aus dem `pump`-Aufruf** (UI-Thread)
feuern, und puffert jedes offene Control in einer Registry, bis der Host
antwortet. Ein Control, das der Host nicht beantwortet, wird beim Verwerfen
(Server-Shutdown, Navigation) automatisch mit „Abbruch/unverändert" beantwortet.

- **Dropdown (`<select>`)** — `SelectCallback(userData, control_id, options,
  count, allow_multiple, x, y, w, h)`: `options` zeigt auf ein Array
  `ServoSelectOption { option_id, label (UTF-8), selected, enabled, group }`,
  gültig nur während des Callbacks. Optgroup-Köpfe kommen als nicht-wählbare
  Einträge (`option_id = u32::MAX`) in flacher Reihenfolge. Das Rechteck ist das
  Element in Geräte-Pixeln relativ zum WebView-Client. Antwort:
  `servo_webview_select_response` — das `commit`-Flag trennt „Abbruch"
  (`commit = 0`, Auswahl unverändert) von „leere Auswahl bestätigen".
- **Tooltip** — `TooltipCallback(userData, control_id, text)`: `text` = UTF-8
  oder `NULL` = Tooltip schließen. Servo liefert **kein Ankerrechteck**, der
  Host positioniert am Cursor. Grenze: Servo bridgt aktuell nur Alt-Texte von
  `<img>`-Elementen — das `title`-Attribut löst keinen Callback aus (upstream).
- **Dialoge (`alert`/`confirm`/`prompt`)** — `DialogCallback(userData,
  control_id, kind, message, default)`, `kind`: 0/1/2; Strings nur während des
  Callbacks gültig. Antwort über `servo_webview_dialog_response` — dieser
  Kanal läuft **nicht** über den `pump`, weil der Host den Dialog modal zeigt
  und der Pump währenddessen pausiert (im Beispiel via `_modalDepth`).
- **ColorPicker, FilePicker, IME** werden bewusst nicht durchgereicht: Die
  Registry beantwortet sie beim Drop mit Abbruch. Vollbild und neue Fenster
  haben eigene Abschnitte („Vollbild", „Neues Fenster").

Zwei WinForms-Besonderheiten trägt das Beispiel in sich: Der Pump pausiert
während `ShowDialog` (sonst ruft ein Callback in den geschlossenen Dialog
zurück), und `WM_SETFOCUS`/`WM_KILLFOCUS` melden Fokuswechsel nur bei echten
Übergängen an Servo — sonst schließt ein Fokus-Step das eben geöffnete
Dropdown (Workaround für servo/servo#50239, das sich dort über einen
Zweit-Klick öffnet).

## 4 · Seitenereignisse und Fenster

### Link-Hover (Status-Text)

Bewegt sich die Maus über einen Link, meldet Servo das Ziel als **Status-Text**
(`EmbedderMsg::Status`, `WebViewDelegate::notify_status_text_changed`) — wie bei
klassischen Browsern in der Statusleiste; verlässt der Zeiger den Link, kommt
`None`. Der Shim reicht das 1:1 an den registrierten
`ServoStatusCallback(user_data, status)` weiter, **synchron während `pump`**
(UI-Thread); `status` ist null-terminiertes UTF-8 und nur während des Callbacks
gültig (kopieren), `NULL` = „kein Link mehr überfahren“. Ohne registrierten
Callback fällt der Hinweis unter den Tisch.

Das Beispiel zeigt zwei Verwendungen: den Callback als .NET-Event
`ServoWebViewControl.LinkHovered` (`Action<string?>`, null beim Verlassen) und,
als Beispiel-Abnehmer im dünnen Host-Formular, den Fenstertitel, der beim Hover
die Link-URL anhängt
(`_baseTitle` + `" - " + url`). Eine Statusleiste (`StatusStrip`) wäre die
alternativ übliche Stelle. Der Callback wird vor `servo_webview_destroy` mit
`NULL` abgemeldet; der Host-Handler ruft aus dem Callback-Stack heraus nur
asynchron (`BeginInvoke`) zurück in die Fensterverwaltung.

Hinweis: Auch `window.status` (JS) läuft über denselben Kanal; Seiten, die
davon Gebrauch machen, erscheinen im Event ebenfalls.

### Seiten-Metadaten (URL/Titel/Ladestatus) + close/crash

Zwei weitere Delegate-Brücken, Muster wie beim Status-Text: Der Shim puffert den
letzten Stand und ruft den registrierten Callback **synchron während `pump`**
(UI-Thread); Strings sind null-terminiertes UTF-8 und nur während des Callbacks
gültig (kopieren).

- `ServoPageInfoCallback(user_data, url, title, load_status)` feuert bei jeder
  Änderung von `notify_url_changed`, `notify_page_title_changed` oder
  `notify_load_status_changed` mit dem **Gesamtstand** (`title` = `NULL` bei
  „kein Titel“; `load_status`: 0 Started, 1 HeadParsed, 2 Complete, 3 Stopped).
  Die URL kann der Host also als Adressleisten-Wert nachziehen, ohne selbst zu
  navigieren.
- `ServoCloseCallback(user_data, reason)` bündelt `notify_closed`
  (`window.close()`, `reason = NULL`) und `notify_crashed` (Inhalts-Prozess
  tot, `reason` = Meldung). Der Host soll daraufhin `servo_webview_destroy`
  aufrufen — von selbst baut der Shim nichts ab.

Das Beispiel spiegelt beides in `ServoWebViewControl`: Events `PageInfoChanged`
(Args mit `Url`/`Title`/`LoadStatus`; die `Url`-Property wird daraus nur
nachgezogen, der Setter navigiert wie gehabt), `PageClosed(reason)` sowie die
Property `IsLoading`; `MainForm` zeigt den Seitentitel im Fenstertitel (Hover-
URL hat Vorrang) und schließt bei `PageClosed` das Fenster. Beide Callbacks
werden vor `servo_webview_destroy` mit `NULL` abgemeldet.

### Vollbild

Ruft eine Seite `requestFullscreen()` auf (oder verlässt das Vollbild per
`document.exitFullscreen()`), meldet Servo das über
`WebViewDelegate::notify_fullscreen_state_changed`; der Shim hält den Zustand
als Flag (`servo_webview_fullscreen`) und feuert den mit
`servo_webview_set_fullscreen_callback` registrierten Callback auf dem
Host-Thread. Das Beispiel-Control blendet daraufhin sein Gastfenster randlos
auf den Bildschirm und merkt den vorigen Zustand (Rahmen, Position,
Windowzustand) zum Zurücksetzen; über das Event `FullScreenToggled` kann der
Host zusätzlich selbst reagieren (z. B. Menüleiste ausblenden).

Die Esc-Taste ist Sache des Hosts: Servo belegt sie im Vollbild nicht selbst,
das Beispiel ruft bei Esc im Vollbild `servo_webview_exit_fullscreen()` auf —
das löst auf der Seite das normale `fullscreenchange`-Event und dem Host-
Callback `false` aus. Das Control stellt beim Verlassen (auch beim Abbau im
Vollbild) exakt den vorigen Fensterzustand wieder her.

### Neues Fenster (`window.open`, `target=_blank`)

Will die Seite ein neues Fenster öffnen (JS `window.open` oder ein
`target=_blank`-Link), ruft Servo `WebViewDelegate::request_create_new` mit
einem Eröffnungs-Request. Der Shim hält die Anfrage bereit und ruft den mit
`servo_webview_set_new_window_callback` registrierten Callback auf —
**synchron mitten im `pump`-Aufruf**, denn Servos Constellation blockiert bis
zur Antwort und lässt sich nicht nachträglich entscheiden. Holt der Host die
Anfrage im Callback nicht mit `servo_webview_accept_new_window` ab (oder antwortet
gar nicht erst), verfällt sie beim Verlassen des Callbacks: der Responder
liefert „kein neues WebView“, `window.open()` ergibt `null`.

`servo_webview_accept_new_window(parent, child_hwnd, width, height, scale)`
baut aus der Anfrage ein echtes Hilfs-WebView — dieselbe Montage wie bei
`servo_webview_create`, nur dass der Builder die Anfrage trägt und Servo das
Kind selbst zur Ziel-URL navigiert (Opener-Beziehung, `window.close()` und
spätere Navigationen verhalten sich wie im Browser). Das zurückgegebene
Handle ist danach ein gewöhnlicher Handle: eigene Callbacks registrieren,
periodisch `pump`en, am Ende `destroy`en.

**Grenzen:** Servos Nachricht trägt keine Ziel-URL und keinen Fenster-Typ
(„Dialog“/„Popup“ aus `window.open`-Features); die URL erscheint erst später
über den URL-Callback des Kind-Handles, und Größenangaben aus
`window.open(url, name, features)` sind nicht durchgereicht. Ein „im selben
Fenster öffnen“ ist mangels URL bei der Anfrage nicht machbar. Ohne
Entscheidung des Hosts entsteht pro Anfrage ein Fenster — einen Popup-Blocker
gibt es nicht. `AcceptNewWindow`-Handle und New-Window-Event des WinForms-
Controls kapseln genau diesen Vertrag: Das Event läuft synchron, `Cancel`
unterdrückt das Fenster, und ohne Abonnenten öffnet das Control selbst ein
Standard-Popup (eigenes `Form` mit eigenem `ServoWebViewControl`, Größe ~80 %
des Elternformulars, Titel folgt dem Kind, `window.close` schließt es).

## 5 · JavaScript und Inspektion

### JS-Auswertung und Message-Kanal

**JS-Auswertung (P11).** `servo_webview_evaluate_js` lässt einen Script-Text
im Realm des aktiven Dokuments auswerten (Servo:
`WebView::evaluate_javascript`); das Ergebnis erreicht den Host
**genau einmal** in einem späteren `pump` über den mit
`servo_webview_set_eval_callback` registrierten Callback. Der JSON-Payload
(UTF-8, nur während des Callbacks gültig) hat zwei Formen:

```
Erfolg:  {"ok":true,"undefined":bool,"value":…}
Fehler:  {"ok":false,"kind":"document-not-found|compilation|evaluation|
          internal|webview-not-ready|serialization","message":…
          [,"filename":…,"line":…,"column":…,"stack":…]}
```

`value` serialisiert Servos `JSValue` WebDriver-artig: Primitive/Arrays/
Objekte als JSON, DOM-Knoten und Funktionen nur als Platzhalter
(`{"node":"…","reference":"…"}`), nicht-endlliche Zahlen als `null`.
Läuft während der Auswertung eine Navigation los, meldet der Callback
`webview-not-ready` (Konvention wie Servo selbst).

**Message-Kanal (P12).** Servo hat keinen Host↔Seite-Kanal; der Shim baut
ihn auf die Auswertung obendrauf. Bei `create` hängt der Shim ein
festes Brückenskript an den `UserContentManager` **vor** `build()` —
der Constellation-Snapshot der Skriptliste entsteht bei der Pipeline-Anlage,
nur so trifft die Brücke auch die Start-URL. Es definiert (idempotent) die
WebView2-Fassade `window.chrome.webview`: `postMessage(obj)` und
`postMessageAsJson(text)` legen `{"v":nachricht}` in eine Queue, `__drain()`
liefert sie als JSON-Text eines Arrays; `addEventListener("message", fn)`
nimmt Host-Nachrichten entgegen, `__hostMessage(json)` stellt den Umschlag
als Event zu.

- Host→Seite: der Host ruft `__hostMessage` über `evaluate_js` auf.
- Seite→Host: der Host pollt `__drain()` im Pump-Takt (Latenz = ein Tick;
  Stau nur, solange der Pump steht, z. B. in modalen Dialogen).
- Transport ist **JSON**, kein strukturiertes Klonen: Funktionen/undefined
  fallen weg, Datum wird String; iframes bekommen die Fassade ebenfalls,
  ohne Frame-Kennung in den Messages.
- `servo_webview_add_user_script`/`remove_user_script` tragen eigene
  Skripte nach; sie wirken (wie bei WebView2) erst ab der nächsten
  Navigation.

### Mini-DevTools (P13)

Servo hat keine DevTools-Oberfläche und kein CDP; die Bibliothek liefert
deshalb `ServoDevTools` — ein Mini-DevTools-Fenster **ohne neuen Shim-ABI**,
komplett auf Evaluation (P11) und Message-Kanal (P12) aufgebaut.

```csharp
// Beispiel: Taste ans Panel binden (im Control selbst steckt nur das Event)
webView.DevToolsRequested += () => ServoDevTools.Toggle(webView);
```

- **Anzeige:** ein eigenes `Form` mit einem zweiten `ServoWebViewControl`,
  das eine eingebettete Inspect-Seite (`data:text/html;base64,…`, als
  `EmbeddedResource` in der DLL) lädt. Pro Ziel-Control existiert höchstens
  ein Panel; `Open`/`Toggle`/`Close` sind statisch bzw. am Panel.
- **Konsole:** beim Anhängen registriert das Panel ein UserScript-Hook
  (`AddUserScript`) und injiziert denselben Hook sofort per Evaluation ins
  offene Dokument (Idempotenz-Flag). Der Hook fängt `console.log/info/warn/
  error/debug`, `window.onerror` und `unhandledrejection` und schickt
  `{devtools:"log",level,args,url}` über `chrome.webview.postMessage`; das
  Panel leitet jeden Umschlag mit `devtools`-Eigenschaft als `{ev:…}` an
  seine Seite weiter. Einträge aus iframes werden nach `window.top`
  weitergereicht, soweit prozessintern erreichbar.
- **Protokoll Seite↔Host:** Seite→Host `{cmd:"ready"|"eval"|"reload"}`,
  Host→Seite `{ev:"hello",url,title}`, `{ev:"eval",id,result}` (P11-Payload
  unverändert) und die Log-Umschläge; Reload ist eine Evaluation von
  `location.reload()`. Vor der `ready`-Meldung puffert das Panel bis zu 200
  Einträge. Schließt das Ziel (close/crash), zeigt das Panel einen Hinweis.
- **Grenzen:** Konsole beginnt erst mit dem Anhängen (keine Historie davor),
  kein Netzwerk-/CSS-Panel, DOM nur als String-Snapshot (kein
  Knotenbaum-Inspect — DOM-Knoten/Funktionen bleiben P11-Platzhalter),
  Einträge aus prozessfremden Frames können verloren gehen, und die Latenz
  beträgt ~ zwei Pump-Ticks. Das Panel teilt sich die Servo-Instanz mit dem
  Ziel (P8); ein hängendes Panel blockiert nicht das Ziel.

## 6 · Featureschalter und Web-Kompatibilität

### WebGPU

Servo bringt WebGPU (`navigator.gpu`, Rechen- und Rendering-Aufrufe direkt auf
die GPU) als `components/webgpu` auf wgpu-Basis mit, aber zweifach
abgestellt. Erstens: Servos Cargo-Feature `webgpu` steckt nicht in den
Standard-Features – der Shim schaltet es über sein gleichnamiges Feature ein
(das in `default` liegt; ohne dieses wäre der wgpu-Stapel gar nicht
einkompiliert und der Schalter wirkungslos). Zweitens: Servos Pref
`dom_webgpu_enabled` ist standardmäßig `false`; der Export
`servo_webview_set_webgpu(1|0)` setzt sie prozess-weit. Vor dem ersten
`servo_webview_create` gesetzt wirkt er beim Start (als Builder-Preferences –
`build()` setzt die globalen Preferences sonst zurück), danach sofort für neue
Dokumente: Die Bindings prüfen die Pref bei Dokumentanlage, geladene Seiten
müssen also neu geladen werden. Weiteres braucht es nicht – ein `<canvas>` mit
`getContext("webgpu")` läuft wie üblich; das Backend (Direct3D 12, Vulkan, …)
wählt wgpu selbst, Servos Pref `dom_webgpu_wgpu_backend` ist nicht
durchgereicht — sie ist es aber über den generischen Pref-Schalter (unten).

Das WinForms-Control stellt den Schalter als statische Property
`ServoWebViewControl.WebGpuEnabled` bereit (statisch, weil Servos Pref
prozess-global ist); das Beispiel setzt sie über `SERVO_WEBGPU=1`.

### Web-Kompatibilität (IndexedDB, `:has()`, IntersectionObserver)

Wenn moderne Seiten bei Servo scheitern, liegt das meist nicht an fehlendem
Code, sondern an Servos Freigabe-Schaltern: Die API ist implementiert, aber
standardmäßig aus. Mehrere davon hat der Shim als prozessweite Schalter (alle
standardmäßig aus, Muster wie WebGPU: vor dem ersten `create` über die
Builder-Preferences, danach über `set_preference`); bestehende Seiten brauchen
dafür je ein Neuladen. Der Zeitpunkt, wann ein Umschalten im laufenden Dokument
sichtbar wird, unterscheidet sich pro API (getestet):

- `servo_webview_set_indexeddb(1|0)` (Pref `dom_indexeddb_enabled`): exponiert
  `window.indexedDB` und erlaubt den Storage-Key für IDB-Transaktionen; ohne
  Profilangabe (siehe Abschnitt „Persistente Profile“) landen die Daten im
  temporären Servo-Verzeichnis und überleben keinen Prozessneustart.
  Wirkt erst ab dem nächsten Dokument — in einem geladenen bleibt das
  Attribut `undefined`.
- `servo_webview_set_intersection_observer(1|0)` (Pref
  `dom_intersection_observer_enabled`): exponiert die
  `IntersectionObserver`-Schnittstelle; im Test war der Konstruktor auch im
  offenen Dokument sofort erreichbar. Die Einträge rechnen die Schnittmenge
  gegen das Viewport-Rechteck (`window.innerWidth`/`innerHeight`), das
  Control-speist die Größe über `resize`/`set_scale` ein.
- `servo_webview_set_has_selector(1|0)`: schreibt Stylos statische Pref
  `layout.css.has-selector.enabled` direkt — Servo bridged diesen Key nicht in
  seine `Preferences`, `set_preference` kommt also nicht daran. Der Shim hängt
  dafür selbst an `stylo_static_prefs` (git, **dieselbe Rev** wie in
  `servo/Cargo.toml`; Cargo eint beide zu einer Crate-Instanz, nur dann
  schreibt `set_pref!` auf dasselbe Atomic, das `style` beim Selektor-Parse
  liest — bei abweichender Rev schreibt der Schalter ins Leere). Da die Pref
  bei jedem Parse geprüft wird und Servos Parse-Cache nur Erfolge speichert,
  wirkt das Umschalten ab dem nächsten Selektor-Parse (`querySelector` sofort,
  ganze Seitenbilder nach Neuladen). Nach Servo-Kriterien bleibt `:has()`
  experimentell.
- `servo_webview_set_svg_properties(1|0)`: schreibt Stylos statische Pref
  `layout.css.svg-properties.enabled` direkt (gleiche Rev-Mechanik wie beim
  `:has()`-Schalter). Sie schaltet neben den SVG-CSS-Eigenschaften (`fill`,
  `stroke`, …) vor allem die **SVG-Werte von `pointer-events`** an (`all`,
  `visible*`, `fill`, `stroke`): ohne sie parst Stylo diese Werte nicht, die
  Declaration fällt weg und der berechnete Wert erbt — ein
  `pointer-events: all`-Knopf in einem `pointer-events: none`-Container ist
  dann im Hit-Test unsichtbar und Klicks fallen auf dahinterliegende Elemente
  durch (so bauen der ARD- und der tagesschau-Player ihre Bedienleiste). In
  Gecko und Chrome ist die Pref an; der Shim liefert sie daher standardmäßig
  an aus (Web-Kompatibilität), wirkt ab dem nächsten Stylesheet-Parse (Seiten
  neu laden).
- `servo_webview_set_svg_sprite(1|0)`: **kein Pref** — Servo hat keinen Hebel
  für externe `<use href="datei.svg#id">`-Ziele (`svgsvgelement.rs` akzeptiert
  nur Gleichdokument-Fragmente `#id`, der usvg-Loader in `image_cache.rs` holt
  nichts Externes). Der Export steuert ein UserScript, das beim Anlegen einer
  View in deren `UserContentManager` eingetragen wird (P23): Es sucht `use`-
  Elemente mit externer `href`, holt das Sprite per `fetch` (nur gleichur-
  sprünglich, http/https), kopiert das referenzierte Element in ein `<defs>`
  desselben SVGs und schreibt `href` auf `#id` um — der in HEAD-Tests belegte
  Pfad, den Servo rendert. Ein MutationObserver erfasst dynamisch eingefügte
  Icons (zdf.de lädt sie per JS); Ziel-IDs werden bei Kollisionen umbenannt,
  verarbeitete Marker tragen `data-servo-shim-*`-Attribute gegen Doppel-
  verarbeitung. Der Stand zählt pro View-Erzeugung (UCM-Snapshot), bestehende
  Views ändern sich nicht — anders als die Pref-Schalter, die pro Dokument
  wirken. Grenzen: Cross-Origin-Sprites, Shadow-DOM, CSP-blockierte `fetch`.
- `servo_webview_set_aspect_ratio(1|0)` (Pref `layout_css_aspect_ratio_enabled`,
  P24): schaltet Servos seit 24.11.2026 experimentellen Support für
  `aspect-ratio` an **nicht-ersetzten** Boxen an (das Layout liest die Pref bei
  der Größenberechnung, `style_ext.rs` — bestehende Seiten neu laden). Ohne ihn
  gilt die Eigenschaft nur für ersetzte Boxen (Bild/Video); Container-Höhen
  aus `height:auto` + Verhältnis bleiben bei 0. Moderne Teaser-Baukästen
  (`picture{aspect-ratio} > img{position:absolute;inset:0}`, so baut zdf.de
  jede Karte) kollabieren damit komplett — der Nutzerbericht „Logo sichtbar,
  90 % der Seite fehlen" war genau dieses Muster (Belege in `docs/plans/p24-aspect-ratio.md`).
  Die Pref markiert bei Servo Unfertiges; Feinheiten wie die min/max-
  Interaktion in Flex-Containern bleiben experimentell, deshalb abschaltbar.
- `servo_webview_set_hls_fix(1|0)`: **kein Pref** — Servos nativer HLS-Pfad
  (`<video src=…m3u8>` → `playbin`/`hlsdemux`, ohne MSE) scheitert an
  relativen Segment-URLs, weil die `servosrc://`-Bridge
  (`components/media/backends/gstreamer/source.rs`, `player.rs`) die
  Basis-URI der Playlist nicht durchreicht; `hlsdemux` meldet dann
  „Invalid playlist“ (absolute Playlists und progressive Dateien spielen;
  Belege und A/B-Test in `docs/plans/p25-videos-zdf-mse.md`, P25-Nachlese). Der Export steuert
  ein UserScript, das beim Anlegen einer View in deren `UserContentManager`
  eingetragen wird (Muster wie P23): Es fängt das Setzen von
  `HTMLMediaElement.src` auf eine `.m3u8`-URL (http/https, einmalig pro
  Element) ab, holt die Playlist per `fetch`, ersetzt URI-Zeilen und die
  `URI=`-Angaben von `EXT-X-STREAM-INF`/`EXT-X-MEDIA`/`EXT-X-MAP`/
  `EXT-X-I-FRAME-STREAM-INF` gegen absolute URLs und legt das Ergebnis als
  Blob unters Element — danach arbeitet das unveränderte `hlsdemux` mit
  absoluten Angaben. Der Stand zählt pro View-Erzeugung, bestehende Views
  ändern sich nicht. Grenzen (bewusst): Live-Playlists ohne
  `#EXT-X-ENDLIST` werden nicht nachgeladen; MediaSource/EME bleibt
  unangetastet (Grenze P25, upstream servo/servo#22416); CORS gilt wie bei
  einem Seiten-Fetch.
- `servo_webview_set_zdf_hls(1|0)`: **kein Pref** — der NGPlayer der
  ZDFmediathek spielt über MediaSource (Grenze P25, servo/servo#22416) und
  legt in Servo gar kein `<video>`-Element an (P25-Sonde: `videos: 0`). Die
  Beitragsseiten selbst bieten dieselben Videos aber nativ an: die
  serverseitig gerenderten `ld+json`-Blöcke enthalten unter `contentUrl` ein
  öffentliches, DRM-freies `master.m3u8` (MPEG-TS, H.264/AAC; URIs
  durchgehend absolut, also ohne den HLS-Rewrite oben). Das UserScript läuft
  auf `*.zdf.de`/`*.zdfmedia.de` und nimmt pro Dokument höchstens ein Video
  ins Spiel: taucht ein sichtbares, leeres `<video>` (kein `src`/`srcObject`)
  auf, bekommt es die Playlist unters `src`; sonst wartet es ~4 s
  Hydration ab und zeigt dann ein eigenes `<video controls>` als festes
  Overlay oben am Fensterrand (zentriert, max. 920 px breit, x-Knopf blendet
  es für dieses Dokument aus). Die frühere Kasten-Heuristik (größter
  player-artiger Container) warf das Video in einen Inhalts-Block unterhalb
  der Falz — im Beispiel-Fenster unsichtbar; deshalb nach Screenshot-Befund
  auf Overlay umgestellt.
  Anlauf zuerst ohne Ton, eine Runde später gemuteter Zweitanlauf
  (Autoplay-Block, Muster wie P25). SPA-Navigationen (`history.pushState`)
  setzen die Übernahme zurück; ein eigenes, nicht übernommenes Video wird dann
  entfernt. Grenzen (bewusst): nur ZDF-Hosts, kein Live, keine
  EME-verschlüsselten Filme, auth-pflichtige Beitrags-JSONs werden nicht
  nachgebaut — eine gesperrte Sendung scheitert wie auf der Seite am CDN.

Das WinForms-Control stellt die Schalter als statische Properties
`ServoWebViewControl.IndexedDbEnabled`,
`ServoWebViewControl.CssHasSelectorEnabled`,
`ServoWebViewControl.IntersectionObserverEnabled` und
`ServoWebViewControl.CssSvgPropertiesEnabled` bereit; das Beispiel setzt
alle vier **per Default an** (dafür ist die Web-Kompatibilität da), abschaltbar
über `SERVO_INDEXEDDB=0` / `SERVO_CSS_HAS=0` / `SERVO_IO=0` /
`SERVO_CSS_SVG=0`. Hinzu kommt `ServoWebViewControl.SvgSpriteInliningEnabled`
(SVG-Sprite-Polyfill, P23 — ein polyfillartender UserScript-Einsatz, deshalb
als solcher dokumentiert und abschaltbar; auf Seiten mit React-Hydration-
Anzeichen greift er verspätet ~5 s nach `load`, damit die Hydration keinen
#418 meldet); das Beispiel setzt auch ihn per
Default an, `SERVO_SVG_SPRITE=0` aus. Ebenso `ServoWebViewControl.CssAspectRatioEnabled`
(aspect-ratio an nicht-ersetzten Boxen, P24 — eine Servo-Pref, immer
einkompiliert, kein Cargo-Feature nötig): das Beispiel setzt ihn per Default
an, `SERVO_ASPECT_RATIO=0` aus. Und `ServoWebViewControl.HlsPlaylistFixEnabled`
 (HLS-Playlist-Rewrite, P25-Nachlese — ein polyfillartender UserScript-Einsatz
 gegen eine Kern-Lücke, deshalb dokumentiert und abschaltbar): anders als die
 Kompatibilitäts-Schalter standardmäßig **aus**; `SERVO_HLS_FIX=1` schaltet
 ihn im Beispiel an. Ebenso `ServoWebViewControl.ZdfHlsFallbackEnabled`
 (ZDF-HLS-Fallback, P26 — ebenfalls ein polyfillartender, zudem
 seitenbezogener UserScript-Einsatz): standardmäßig **aus**;
 `SERVO_ZDF_HLS=1` schaltet ihn im Beispiel an.

Es gibt weitere implementierte, aber per Pref ausgeschaltete APIs bei Servo
(z. B. `dom_web_animations_enabled`, `dom_webgl2_enabled`,
`layout_css_container_queries_enabled`, `layout_css_backdrop_filter_enabled`,
`dom_fontface_enabled`); diese Pref-Gates markieren nach Servos Kriterien
Unfertiges, ein pauschales Anschalten droht Rendering-Regressionen — sie bleiben
per Default aus. Seit P17 sind sie einzeln über einen **generischen
Pref-Schalter** erreichbar, der jede Pref von Servos `Preferences`-Struct
namentlich setzt:

- `servo_webview_set_pref(name, value)` (Export, prozessweit, ohne Handle):
  `name` ist der **Feldname** (`dom_web_animations_enabled`), nicht der
  Punktstil der servoshell-CLI — stylo-statische Keys wie
  `layout.css.has-selector.enabled` sind keine Felder und bleiben dem
  dedizierten Export vorbehalten. Der String-Wert wird nach dem Feldtyp
  geparst (bool aus `true|false|1|0`, sonst Zahlen-Text, String-Felder roh);
  Rückgabe `0` OK, `1` Name unbekannt, `2` Wert passt nicht zum Typ, `3`
  interner Fehler. Die zeitliche Wirkung folgt dem bekannten Muster: vor dem
  ersten `create` über die Builder-Preferences, danach sofort für neue
  Dokumente — wann sie sichtbar wird, hängt pro Pref ab, wo Servo sie liest
  (DOM-Bindungen bei Dokumentanlage → Neuladen; anderes sofort).
- `servo_webview_get_pref(name, buf, buf_len)` liest den aktuellen Wert als
  Text zurück (`0`/`1`/`2` Puffer zu klein/`3` nicht darstellbar),
  `servo_webview_pref_exists(name)` prüft den Namen panikfrei (`1`/`0`).
- Servos generierte Zugriffe paniken bei unbekannten Namen und Typ-Mismatch —
  über FFI ein Prozess-Abort des Hosts. Der Export prüft darum vor jedem
  Zugriff `exists`/`type_of` und fängt Restfälle mit `catch_unwind` ab; ein
  Fehlaufruf kehrt mit Fehlercode zurück, statt den Host zu töten (getestet).

Das WinForms-Control reicht den Schalter als statische Methods durch:
`ServoWebViewControl.SetPreference(name, value)` (plus Komfort-Überladungen
mit `bool`/`long`/`double`, die invariant formatieren),
`GetPreference(name)` (`null` = unbekannt/nicht darstellbar) und
`PreferenceExists(name)`; das Beispiel wirft zusätzliche Paare aus der
Umgebungsvariable `SERVO_PREF` (komma- oder semikolon-getrennte
`name=value`-Paare) vor der ersten Control-Erzeugung an. Nur die Typen
bool/i64/u64/f64/String werden unterstützt — die eine Array-Pref
(`[f64; 4]`) wird mit Typfehler abgewiesen. Ob eine so aktivierte API
funktioniert, bleibt Servos „experimentell“-Urteil: das ist ein Hebel zum
Experimentieren, keine Kompatibilitätszusage.

### MIME-Typ-Eingriff (Rohtext statt „Unknown content type")

Servo klassifiziert gelieferte Content-Typen gegen eine feste Liste und kennt
als **Text** nur `text/plain` und `text/vtt` (`components/shared/net/
mime_classifier.rs`); ein `text/markdown` von der „Als Markdown anzeigen"-
Funktion der GitHub-Doku (wie CSV, YAML oder Logs) landet deshalb auf der
Fallbackseite „Unknown content type (…)". Das kann man ohne Kernänderung auf
der Embedder-Seite lösen: `WebViewDelegate::load_web_resource` läuft bei jedem
HTTP-Load, und `WebResourceLoad::intercept(WebResourceResponse)` ersetzt
Status, Header — also auch den `Content-Type` — und Body; eine unbeantwortet
gelassene Last beantwortet ihren Drop selbst mit `DoNotIntercept`, Durchlassen
ist also kostenlos und servo-seitig unversioniert vorgesehen.

Der Shim nutzt den Haken für eine **Regel-Tabelle nach URL-Endung,
Query- und Pfad-Muster**:

- Eingebaute Defaults (abschaltbar; P21, in P22 verbreitert): die 51 Endungen
  der MimeTypeExtension-Registry (MIT, https://github.com/ITAgnesmeyer/MimeTypeExtension,
  vendoriert unter `rust/vendor/mimetypes/`, generiert mit
  `rust/tools/gen_mime_defaults.ps1`), deren text/*-Typ Servo nicht selbst
  versteht - darunter `.md`, `.markdown`, `.csv`, `.tsv`, `.yaml`, `.yml`,
  `.log`, `.ini`, `.toml`, `.rtx`, `.ics`, `.vcf` - sowie die Query-Muster
  `?displayMode=plain` (Klickpfad "Als Markdown anzeigen" der GitHub-Doku) und
  `?plain=1` (github.com-Rohansicht) und das Pfad-Muster `/api/article/body`
  (der Rohtext-Endpunkt der GitHub-Doku, den deren `link rel=alternate` ohne
  jeden Parameter nennt - Nachtrag 2, an ihm scheiterten sowohl Endung als
  auch Query); alle mit Zieltyp `text/plain`. Muster sind nur der Auslöser -
  der Verdaulichkeits-Check nach dem Vorabruf hält HTML-Seiten mit solchen
  URLs weiterhin unangetastet.
- Der Host legt eigene Regeln dazu (`servo_webview_add_mime_rule`), auch mit
  anderem Zieltyp; als Zieltypen sind nur Servo-verdauliche Typen erlaubt
  (`text/plain`, `text/html`, `text/xml`, `application/xml`,
  `application/json`, `text/css`).
- Ein neu erzeugtes Fenster (`window.open`/`target=_blank`, also jeder
  Kind-View aus `servo_webview_accept_new_window`) **erbt** die Schalter und
  Host-Regeln der Eltern-View (P22-Nachtrag); ohne Vererbung stünde im zweiten
  Fenster nur die Defaults-Konfiguration.

Passt eine Dokument-Last (nur `GET`, nur Hauptnavigation/Popup, nur
`http`/`https`, keine Unter-Ressource) auf eine Regel **und** wäre ihr
gelieferter Typ für Servo unverstanden, beantwortet der Shim die Last mit dem
Zieltyp; sonst lässt er Servo selbst laden. Weil die Last nicht `Send` ist,
parkt sie der Delegate in einer Map auf dem Host-Thread; ein eigener Worker-
Thread (HTTP/1.1 auf `rustls` mit System-Roots plus `webpki-roots`, gzip/
deflate über `flate2`, 8 s Gesamtbudget, folgt bis zu 3 Redirects) ruft die
URL vor und liefert Status/Typ/Body; beantwortet wird im nächsten `pump`-Tick,
nichts blockiert den Event-Loop. Ausstiegsgründe (dann Durchlassen):
Abruffehler, nicht-2xx nach Redirects, Body über 8 MiB, `Content-Encoding`
`br`/`zstd`/`compress`, oder der gelieferte Typ ist für Servo ohnehin verdaulich
(html/xhtml/`+xml`/css/plain/vtt/js/json/font/Bild/Media) — den Typ erfährt der
Shim aber erst durch den Vorabruf, also folgt dann ein zweiter Load durch Servo
selbst (Nebeneffekt im Server-Log; das Ergebnis bleibt korrekt).

- `servo_webview_set_mime_retype(handle, 1|0)`: Master-Schalter je View
  (Default an), wirkt ab der nächsten Navigation.
- `servo_webview_set_mime_defaults(handle, 1|0)`: Defaults an/aus.
- `servo_webview_add_mime_rule(handle, suffix, target)` → Id (`0` = abgelehnt),
  `servo_webview_remove_mime_rule` (`0`/`1`/`-3`), `servo_webview_clear_mime_rules`.

Im WinForms-Control entsprechen `ServoWebViewControl.MimeRetypeEnabled` und
`MimeDefaultsEnabled` (dürfen schon vor der Erzeugung gesetzt werden und werden
dann beim Verdrahten nachgetragen), `AddMimeRule`/`RemoveMimeRule`/
`ClearMimeRules`; das Beispiel hält den Eingriff standardmäßig an,
`SERVO_MIME=0` schaltet ihn ab.

Grenzen der Bauart: Auslöser ist die URL-Endung oder ein Query-Muster — den
gelieferten Typ kennt man erst nach dem Vorabruf; was von beidem nicht getroffen
wird, bleibt Servo selbst überlassen (das Klick-Ziel der GitHub-Doku heißt
übrigens `/api/article/body?pathname=…&displayMode=plain` und trifft über das
Muster). Und der Vorabruf führt nur
die Cookie-Zeile der Originalanfrage mit, tauscht aber keinen Vorrat mit Servo
— bei Fehler oder Redirect-Kette ohne Ziel wird deshalb lieber durchgelassen
als falsch umbenannt (Login-geschützte Rohtexte erscheinen also weiterhin als
Servo-Fallbackseite, aber nicht kaputter).

### Persistente Profile (`storage_directory`)

Servo sammelt **alles Persistent eines Laufs in einem Zielverzeichnis** —
dem Profil: IndexedDB (unter `client-storage-v1\` als SQLite-Dateien pro
Origin-„Bottle“), Web Storage, HTTP-Caches, Cookies (`cookie_jar.json`),
HSTS-Liste (`hsts_list.json`) und `auth_cache.json`. Ohne Angabe ist das ein
**temporäres** Verzeichnis (tempfile), das Servo beim Beenden löscht — der
Hintergrund der P16-Anmerkung zu IndexedDB.

- `servo_webview_set_storage_dir(path)` (Export, prozessweit, ohne Handle,
  P18) setzt Servos `Opts.storage_directory` auf einen persistenten Pfad:
  Das Verzeichnis wird beim Aufruf sofort angelegt (`fs::create_dir_all`),
  ungültige Pfade kehren mit Fehlercode zurück, statt spät in `build()`
  zu panicen. Wirksam nur **vor dem ersten `create`** — Servo initialisiert
  die globalen `Opts` einmalig aus dem Builder (OnceLock, dasselbe Muster
  wie bei den Builder-Preferences in P15–P17); danach meldet der Export
  `3` (zu spät) — das angeforderte Verzeichnis wird dabei allerdings
  trotzdem schon angelegt, nur ohne jede Wirkung.
- Das WinForms-Control stellt dazu die statische Property
  `ServoWebViewControl.StorageDirectory` (get: gesetzter Pfad oder `null` =
  temporär) und `bool TrySetStorageDirectory(path)` (Rückgabe: wurde die
  Setzung wirksam?) bereit.
- Das Beispiel nutzt per Default `%LOCALAPPDATA%\ServoWebViewExample\profile`;
  `SERVO_DATA_DIR` übersteuert den Pfad, mit `SERVO_DATA_DIR=""` bleibt es
  beim temporären Verzeichnis.

Grenzen: ein Profil pro Prozess (alle Views teilen die eine Instanz, P8);
zwei Prozesse parallel auf demselben Profilord sind ungetestet
(SQLite-Sperrfragen); der private Modus bleibt immer temporär; das Profil
löscht niemand von selbst — Aufräumen ist Aufgabe des Hosts. Getestet:
IndexedDB-Schreiben, **Prozessneustart**, Wert wieder gelesen; Cookies und
HSTS Liste liegen danach ebenfalls im Profilord.

## 7 · Die .NET-Hostbibliothek

### Beispiel-Host: `ServoWebViewControl` (UserControl)


Die ganze Host-Logik (Erzeugung, Pump, Resize/DPI, Eingabe, Scrollbars,
Kontextmenü, Dropdowns, Tooltips, Dialoge, Cursor, Link-Hover,
Seiten-Metadaten, Zoom, DevTools-Tasten) steckt im Beispiel in einem wiederverwendbaren
`UserControl`, das in **sein eigenes** HWND rendert — es lässt sich daher in
beliebige Container setzen (`Form`-Client, `Panel`, `SplitContainer`, `TabPage`,
docking-fähige Fenster); ein `Form` mit `Dock = Fill` ist davon nicht bevorzugt.
Das Beispiel-`MainForm` ist ein dünner Host: Control erzeugen, `Url` setzen,
`LinkHovered`/`PageInfoChanged` auf den Fenstertitel ziehen, bei `PageClosed`
schließen, Fokus geben; nach dem ersten Complete demonstriert es den
Message-Kanal mit einem Echo-Roundtrip (Antwort als `M:...` im Titel) und
verdrahtet `DevToolsRequested` auf `ServoDevTools.Toggle` (F12).

API des Controls: `Url` (vor dem ersten Handle-Aufbau = Start-URL, danach =
Navigation; folgt Seitennavigationen nach), `IsReady`, `PageTitle`, `IsLoading`,
Events `LinkHovered`, `PageInfoChanged`, `PageClosed`,
`InitializationFailed` und `DevToolsRequested` (F12/Strg+Umschalt+I; ohne
Abonnent laufen die Tasten an die Seite), Methoden
`ZoomIn`/`ZoomOut`/`ZoomReset` (für
Toolbar-Buttons o. ä.) sowie `EvaluateJavaScriptAsync` (Task-Ergebnis als
`ServoJsResult`), `PostWebMessage`/`PostWebMessageAsJson` + Event
`WebMessageReceived` und `AddUserScript`/`RemoveUserScript` (P11/P12).
Dazu die Bibliotheksklasse `ServoDevTools` (`Open`/`Toggle`/`Close`, P13). Und `ServoWebViewControl.WebGpuEnabled` (statische Property) schaltet WebGPU prozess-weit ein oder aus (P15, siehe „WebGPU“); `IndexedDbEnabled`, `CssHasSelectorEnabled` und `IntersectionObserverEnabled` (ebenfalls statische Properties) die Web-Kompatibilitäts-Schalter (P16, siehe dort).

Lifecycle-Hinweis: WinForms kann das Handle eines Controls neu erzeugen
(Sichtbarkeitswechsel, Parent-Wechsel, manche Style-Änderungen). Eine WebView
hängt aber an genau einem HWND, deshalb baut das Control sie in
`OnHandleCreated` auf und in `OnHandleDestroyed` ab (die hinterlegte `Url`
überlebt); wer das selbst macht, muss `servo_webview_destroy` **vor** dem
Handle-Untergang aufrufen. Tastatur und Zeiger erreichen das Control direkt
(Fokus via `TabStop`/`Focus()`), `WM_VSCROLL` der Overlay-Scrollbars kommt als
Kindfenster-Nachricht ebenfalls in seinem `WndProc` an.
