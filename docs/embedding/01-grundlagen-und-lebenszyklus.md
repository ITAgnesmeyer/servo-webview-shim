# 1 · Grundlagen und Lebenszyklus

[Inhaltsverzeichnis](../embedding.md) · [2 Umgebung und Fehlerbilder ▶](02-umgebung-und-fehlerbilder.md)


## Funktionen

| Funktion | Bedeutung |
|---|---|
| `servo_webview_create(hwnd, w, h, scale, url) -> handle` | Erzeugt ein WebView auf dem gegebenen `HWND`; die Servo-Instanz selbst wird pro Prozess nur einmal gebaut und von allen Handles geteilt. `url` darf `NULL` sein. Bei Fehler `NULL`. |
| `servo_webview_destroy(handle)` | WebView herunterfahren und Speicher freigeben; die geteilte Servo-Instanz fährt erst beim letzten Handle zusammen mit `servo_webview_shutdown` herunter. |
| `servo_webview_shutdown() -> int` | Gibt den prozessweiten Anker des Shims auf die geteilte Servo-Instanz frei; ist das letzte Handle vorher weg, läuft Servos Exit-Handshake (alle Threads enden sauber) **vor** `ExitProcess` — ohne diesen Aufruf bleiben die Servo-Threads beim Beenden hängen (Hängsleiche im Taskmanager). Idempotent, `0` = OK. Danach ist kein neues `create` in diesem Prozess möglich. |
| `servo_webview_set_webgpu(enabled) -> int` | Prozessweiter WebGPU-Schalter (Servo-Pref `dom_webgpu_enabled`), kein Handle-Argument: `1` = an. Vor dem ersten `create` gesetzt wirkt er beim Start, danach sofort für neue Dokumente (siehe ["WebGPU"](06-featureschalter-und-web-kompatibilitaet.md#webgpu)). `0` = OK. |
| `servo_webview_set_indexeddb(enabled) -> int` | Prozessweiter IndexedDB-Schalter (Servo-Pref `dom_indexeddb_enabled`), kein Handle-Argument: `1` = an. Timing wie `set_webgpu`, aber ohne Cargo-Feature (Implementierung immer einkompiliert); siehe ["Web-Kompatibilität"](06-featureschalter-und-web-kompatibilitaet.md#web-kompatibilität-indexeddb-has-intersectionobserver). `0` = OK. |
| `servo_webview_set_intersection_observer(enabled) -> int` | Prozessweiter IntersectionObserver-Schalter (Servo-Pref `dom_intersection_observer_enabled`), `1` = an; betrifft die Exponierung der Schnittstelle (siehe ["Web-Kompatibilität"](06-featureschalter-und-web-kompatibilitaet.md#web-kompatibilität-indexeddb-has-intersectionobserver)). `0` = OK. |
| `servo_webview_set_has_selector(enabled) -> int` | Prozessweiter `:has()`-Schalter (stylo_static_prefs `layout.css.has-selector.enabled`, von Servo nicht gebridged - der Export schreibt Stylos statische Pref direkt); wirkt ab dem nächsten Selektor-Parse. `0` = OK. |
| `servo_webview_set_svg_properties(enabled) -> int` | Prozessweiter Schalter für Stylos SVG-Eigenschaften (stylo_static_prefs `layout.css.svg-properties.enabled`), `1` = an; nötig u. a. für `pointer-events: all` in ARD-/tagesschau-Playern (siehe ["Web-Kompatibilität"](06-featureschalter-und-web-kompatibilitaet.md#web-kompatibilität-indexeddb-has-intersectionobserver), P20). `0` = OK. |
| `servo_webview_set_svg_sprite(enabled) -> int` | Prozessweiter Schalter für den SVG-Sprite-Polyfill (P23), `1` = an: trägt ein UserScript ein, das externe `<use href="datei.svg#id">`-Ziele (gleichursprünglich, http/https) ins Dokument kopiert und auf `#id` umschreibt — Servos einzigen `<use>`-Pfad. Stand zur View-Erzeugung zählt; bestehende Views ändern sich nicht (siehe ["Web-Kompatibilität"](06-featureschalter-und-web-kompatibilitaet.md#web-kompatibilität-indexeddb-has-intersectionobserver)). `0` = OK. |
| `servo_webview_set_aspect_ratio(enabled) -> int` | Prozessweiter Schalter für `aspect-ratio` an nicht-ersetzten Boxen (Servo-Pref `layout_css_aspect_ratio_enabled`, P24), `1` = an: sonst bleibt die Eigenschaft auf ersetzte Boxen beschränkt und `picture{aspect-ratio} > img{absolut}`-Teaser (zdf.de) kollabieren auf Höhe 0. Timing wie IntersectionObserver (siehe ["Web-Kompatibilität"](06-featureschalter-und-web-kompatibilitaet.md#web-kompatibilität-indexeddb-has-intersectionobserver)). `0` = OK. |
| `servo_webview_set_hls_fix(enabled) -> int` | Prozessweiter Schalter für den HLS-Playlist-Workaround (P25-Nachlese), `1` = an: trägt ein UserScript ein, das `HTMLMediaElement.src` auf `.m3u8` fängt, die Playlist per `fetch` holt, alle URIs absolut macht und das Ergebnis als Blob unters Element legt — nötig, weil Servos `servosrc://`-Bridge die Basis-URI verliert und `hlsdemux` relative Playlists mit „Invalid playlist“ ablehnt. Stand zur View-Erzeugung zählt; bestehende Views ändern sich nicht (siehe ["Web-Kompatibilität"](06-featureschalter-und-web-kompatibilitaet.md#web-kompatibilität-indexeddb-has-intersectionobserver)). `0` = OK. |
| `servo_webview_set_zdf_hls(enabled) -> int` | Prozessweiter Schalter für den ZDF-HLS-Fallback (P26), `1` = an: trägt ein UserScript ein, das auf `*.zdf.de`/`*.zdfmedia.de` das öffentliche `master.m3u8` aus dem `ld+json`-Block der Beitragsseite in ein `<video>` legt - übernommen wird ein sichtbares, leeres Seitenvideo, sonst zeigt das Script nach ~4 s ein eigenes `<video controls>` als festes Overlay oben am Fensterrand (x-Knopf blendet es aus); nötig, weil der NGPlayer der Mediathek MediaSource braucht (Grenze P25) und in Servo gar kein `<video>` anlegt. Seit Nachtrag 12.2026 findet es auch die Live-/`/play/`-Routen der neuen ZDF-App (canonical-Seite + Netz-Mitleser; Live-Varianten mountet das Script selbst absolutiert, HLS-Fix nicht nötig). Stand zur View-Erzeugung zählt; bestehende Views ändern sich nicht (siehe ["Web-Kompatibilität"](06-featureschalter-und-web-kompatibilitaet.md#web-kompatibilität-indexeddb-has-intersectionobserver)). `0` = OK. |
| `servo_webview_set_pref(name, value) -> int` | Setzt eine Servo-Pref generisch per **Feldname** (P17, ohne Handle); der Rohtext wird nach dem Feldtyp geparst. `0` = OK, `1` = Name unbekannt, `2` = Wert passt nicht zum Feldtyp (oder Typ nicht unterstützt), `3` = interner Fehler. |
| `servo_webview_get_pref(name, buf, buf_len) -> int` | Schreibt den aktuellen Pref-Wert NUL-terminiert als UTF-8 in `buf`. `0` = OK, `1` = Name unbekannt, `2` = Puffer zu klein, `3` = Werttyp nicht darstellbar (Array-Pref). |
| `servo_webview_pref_exists(name) -> int` | `1`, wenn der Name ein Feld von Servos `Preferences` ist, sonst `0`; panikt niemals. |
| `servo_webview_pref_count() -> int` | Anzahl der Pref-Felder (P28) — genau die aufzählbare Menge von servoshells Config-Seite; die Stylo-Schalter (P16/P20) sind keine Felder und zählen nicht mit. |
| `servo_webview_pref_name(index, buf, buf_len) -> int` | Schreibt den Namen des `index`-ten Felds (Struct-Reihenfolge) NUL-terminiert nach `buf`. `0` = OK, `1` = Index ungültig, `2` = Puffer zu klein, `3` = interner Fehler. |
| `servo_webview_pref_type(name, buf, buf_len) -> int` | Schreibt den Feldtyp (`bool`, `i64`, `u64`, `f64`, `alloc::string::String`, `[f64; 4]`) nach `buf`; Rückgabe wie bei `servo_webview_get_pref`. |
| `servo_webview_pref_default(name, buf, buf_len) -> int` | Schreibt den Default-Wert (aus `Preferences::default()`, unabhängig von bisherigen Setzern) nach `buf`; Rückgabe wie bei `servo_webview_get_pref`. |
| `servo_webview_set_storage_dir(path) -> int` | Persistentes Speicherziel (Profil) vor dem ersten `create` (P18, ohne Handle): Servos `Opts.storage_directory` für IndexedDB, Web Storage, Caches, Cookies; das Verzeichnis wird beim Aufruf angelegt. `0` = OK, `1` = Pfad leer/ungültig, `2` = nicht anlegbar, `3` = Servo schon gebaut (zu spät). Siehe ["Persistente Profile"](06-featureschalter-und-web-kompatibilitaet.md#persistente-profile-storage_directory). |
| `servo_webview_set_cache_dir(path) -> int` | Cache-Ziel vor dem ersten `create` (P36, ohne Handle): Servos `Opts.cache_directory` — der HTTP-Disk-Cache (`cache.sqlite3`) landet dort statt im Temp; Verzeichnis wird beim Aufruf angelegt, nötig ist zusätzlich die Pref `network_http_disk_cache_enabled` (Kapitel 6). Codes wie `set_storage_dir`. |
| `servo_webview_set_certificate_path(path) -> int` | Eigene Root-Zertifikate (PEM-Datei) vor dem ersten `create` (P36, ohne Handle): Servos `Opts.certificate_path` übersteuert die Plattform-Roots prozessweit. Fehlende Datei = `2` (der Kern würde sie stillschweigend ignorieren); die PEM-Struktur prüft der Export nicht. `ignore_certificate_errors` ist bewusst **nicht** exponiert. |
| `servo_webview_set_host_file(path) -> int` | Eigene Namensauflösung (hosts-Datei, `IP Name` pro Zeile) vor dem ersten `create` (P36, ohne Handle): Servos `Opts.host_file`; ignoriert sie die Umgebungsvariable `HOST_FILE` (kernseitig, prüft der Export nicht). Für Werbeblock/Offline-Tests. |
| `servo_webview_pump(handle)` | Einen Eventloop-Tick ausführen und (bei neuem Frame) malen/präsentieren. **Muss periodisch aufgerufen werden** (Timer; Arbeit meldet der Wake-up-Waker vorab per `WM_APP+29`, siehe ["Wake-up-Signal"](03-darstellung-eingabe-und-host-controls.md#wake-up-signal-p29)), sonst passiert nichts. |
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
| `servo_webview_take_wakeup() -> int` | Testet und löscht die Wake-up-Fahne (P29): `1` = Servo hat seit dem letzten `pump`/Abfragen Arbeit signalisiert, `0` = nichts. Prozess-global, ohne Handle; der Normweg ist die Meldung `WM_APP+29` aufs Host-Fenster. |
| `servo_webview_set_error_callback(cb, user_data) -> int` | Prozessweiter Host-Callback für Kernel-Fehler (P31): `cb(user_data, code, message)` mit `code` 0 = Verbindungsverlust zum Backend (endgültig), 1 = DevTools-Server konnte nicht starten, 2 = Antwort an Servo nicht zustellbar; `message` UTF-8, **nur während des Callbacks gültig**. Kann aus einem beliebigen Servo-Thread feuern — der Host muss in seinen UI-Thread hopfen (`NULL` = abmelden). `0` = OK. |
| `servo_webview_devtools_port() -> u32` | Port des laufenden eingebauten DevTools-Servers (P31; `0` = noch nicht gestartet/gelauscht). Der Server lauscht, wenn die Pref `devtools_server_enabled` vor der ersten View-Erzeugung gesetzt wurde; bei erlaubten Verbindungen erreicht ihn externes (Firefox-)DevTools auf `localhost:PORT`. |
| `servo_webview_set_devtools_connections_allowed(allowed) -> int` | Externe Verbindungen zum DevTools-Server erlauben (`1`) oder abweisen (`0`, **Default**, Sicherheit); prozessweit, beantwortet `request_devtools_connection` (P31). `0` = OK. |
| `servo_webview_repaint(handle)` | Presentet den aktuellen Frame zwangsweise neu (P29-Nachtrag). `pump` malt nur bei frischem Frame; validiert der Fenster-Manager das Fenster ohne neuen Servo-Frame (ruhige Seite, pausierendes Video), bliebe sonst ein weißes Feld. Hosts rufen dies im `WM_PAINT` nach der Default-Bearbeitung. |
| `servo_webview_zoom(handle) -> float` | Aktueller Seitenzoom (`1.0` = 100 %). `<0` = Fehler. |
| `servo_webview_set_zoom(handle, scale) -> float` | Seitenzoom absolut setzen; Servo klemmt auf `0.1..10.0` und layoutet neu. Rückgabe = tatsächlich gesetzter Faktor, `<0` = Fehler. |
| `servo_webview_adjust_pinch_zoom(handle, delta, x, y) -> int` | Kneif-Zoom-Stufe (Faktor, z. B. `1.1` rein) um den Punkt `x`/`y` in **physikalischen** Pixeln (Konvention wie bei den Maus-Meldungen); Multiplikation auf den bisherigen Pinch-Faktor, Klemmung `1.0..10.0`, layoutet nicht neu (nur Darstellung). `delta == 1.0` ist wirkungslos. Gesten-Erkennung bleibt beim Host (P40). `0` = OK, `<0` = Fehler. |
| `servo_webview_pinch_zoom(handle) -> float` | Aktueller Pinch-Faktor (`1.0` = keine Geste), `<0` = Fehler (P40). |
| `servo_webview_set_status_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für Status-Text-Änderungen, z. B. Link-Ziel bei Hover (`NULL` = abmelden). `0` = OK. |
| `servo_webview_set_favicon_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für Seiten-Icon-Änderungen (P34): `cb(user_data, rgba, width, height)` mit dicht gepacktem RGBA8-Puffer, **nur während des Callbacks gültig** (`NULL` = abmelden). `0` = OK. |
| `servo_webview_set_page_info_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für URL-/Titel-/Ladestatus-Änderungen (`NULL` = abmelden). `0` = OK. |
| `servo_webview_set_console_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für Konsolenmeldungen der Seite (P31): `cb(user_data, level, message)`; `level` folgt Servos `ConsoleLogLevel`-Reihenfolge (0 Log, 1 Debug, 2 Info, 3 Warn, 4 Error, 5 Trace, 6 Dir, 7 Table), `message` UTF-8 und **nur während des Callbacks gültig**; feuert synchron im `pump` für jede `console.*`-Ausgabe, uncaught exception und unhandled rejection (`NULL` = abmelden). `0` = OK. |
| `servo_webview_can_go_back(handle) -> int` | `1` = die Seite kann einen Schritt zurück; `0` = nein, `<0` = Fehler (P30). |
| `servo_webview_can_go_forward(handle) -> int` | `1` = die Seite kann einen Schritt vor; `0` = nein, `<0` = Fehler (P30). |
| `servo_webview_go_back(handle) -> int` | Einen Schritt zurück im Sitzungsverlauf (P30). `0` = Fahrt gestartet, `1` = nichts zurück möglich, `<0` = Fehler. Abschluss meldet der Traversal-Callback. |
| `servo_webview_go_forward(handle) -> int` | Einen Schritt vor im Sitzungsverlauf (P30). Rückgabe wie `servo_webview_go_back`. |
| `servo_webview_reload(handle) -> int` | Aktuelle Seite neu laden (wie F5, zählt als Geschichts-Fahrt; P30). `0` = OK, `<0` = Fehler. Für den Abbruch einer laufenden Fahrt siehe `servo_webview_stop` (P40). |
| `servo_webview_stop(handle) -> int` | Bricht die laufende Fahrt ab — deckungsgleich zum seiteanen `window.stop()` (P40): Spec-Pfad über die Constellation (`LoadStoppingRequest`), der Abschluss meldet sich über das Ladestatus-Ereignis als `Stopped` (Wert 3). Gegen eine bereits abgeschlossene Fahrt ist der Aufruf gefahrlos wirkungslos. Achtung: **dokumentseitiger** Abbruch — Netzverbindungen bereits gestarteter Ressourcen laufen kernseitig aus (upstream-TODO zu `AbortLoadUrl`), ihre Ergebnisse verwaisen nur. `0` = OK, `<0` = Fehler. |
| `servo_webview_set_history_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für Verlaufs-Änderungen (P30): `cb(user_data, can_go_back, can_go_forward)` (0/1) für die Button-Zustände, synchron im `pump` (`NULL` = abmelden). `0` = OK. |
| `servo_webview_set_traversal_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für abgeschlossene Geschichts-Fahrten (P30): `cb(user_data)`, synchron im `pump` (`NULL` = abmelden). `0` = OK. |
| `servo_webview_set_navigation_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für Navigations-Anfragen (P30): `cb(user_data, url)`, `url` UTF-8 und **nur während des Callbacks gültig**; läuft synchron im `pump`, während die Constellation wartet — der Host kann innerhalb mit `servo_webview_deny_navigation` absagen, sonst lässt Servos Drop-Antwort die Fahrt durch (`NULL` = abmelden = alles zulassen). `0` = OK. |
| `servo_webview_deny_navigation(handle) -> int` | Lehnt die laufende Navigations-Anfrage ab (P30, nur innerhalb des Navigation-Callbacks sinnvoll). `0` = abgelehnt, `1` = keine Anfrage offen, `<0` = Fehler. |
| `servo_webview_set_unload_callback(handle, cb, user_data) -> int` | Registriert den Host-Callback für Unload-Anfragen (P30): `cb(user_data)`, läuft wie der Navigation-Callback synchron im `pump`, der Host kann innerhalb mit `servo_webview_deny_unload` die Entladung verhindern (`NULL` = abmelden = alles zulassen). `0` = OK. |
| `servo_webview_deny_unload(handle) -> int` | Lehnt die laufende Unload-Anfrage ab (P30, nur innerhalb des Unload-Callbacks sinnvoll). `0` = abgelehnt, `1` = keine Anfrage offen, `<0` = Fehler. |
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
| `servo_webview_set_eval_callback(handle, cb, user_data) -> int` | Registriert den Ergebnis-Callback `cb(user_data, eval_id, ok, json)`; `json` (UTF-8-Payload, siehe ["JS-Auswertung"](05-javascript-und-inspektion.md#js-auswertung-und-message-kanal)) ist **nur während des Callbacks** gültig (`NULL` = abmelden, nachlaufende Ergebnisse werden verworfen). `0` = OK. |
| `servo_webview_add_user_script(handle, source) -> u32` | UserScript eintragen, das in jedes **neu ladende** Dokument injiziert wird (ab der nächsten Navigation, wie WebView2). Rückgabe = Id (`>= 1`; `0` = abgelehnt). Das Message-Kanal-Brückenskript hängt der Shim selbst schon bei `create` an. |
| `servo_webview_remove_user_script(handle, id) -> int` | Eingetragenes UserScript entfernen (ab der nächsten Navigation). `0` = OK, `-2` = unbekannte Id. |
| `servo_webview_set_javascript_enabled(handle, enabled) -> int` | Host-JS-Auswertungen je View (P32): `1` = an (Default), `0` = aus — `evaluate_js` liefert dann `0` (kein Callback). P33: Aus entfernt zusätzlich die Shim-Brücken-Skripte aus dem `UserContentManager`, An setzt sie wieder; beides wirkt ab der nächsten Ladung. Seiten-Skripte bleiben unberührt (dazu `set_scripts_blocked`). `0` = OK, `-3` = Handle null. |
| `servo_webview_set_scripts_blocked(handle, blocked) -> int` | Skript-Block je View (P32): `1` = Netzlasten mit Destination `script` werden mit Abbruch beantwortet (Netzfehler), `0` = aus (Default). Grenzen: Inline-Skripte, On-Attribute, `javascript:`-Fahrte und Worker (kein Kern-Hebel, siehe [P32](../plans/p32-skripte-abschalten.md)). Wirkt ab der nächsten Last. `0` = OK, `-3` = Handle null. |
 | `servo_webview_set_mime_retype(handle, enabled) -> int` | Master-Schalter des MIME-Typ-Eingriffs (P21) für diese View: `1` = an (Default), `0` = aus; wirkt ab der nächsten Navigation. `0` = OK, `-3` = Handle null. |
 | `servo_webview_set_mime_defaults(handle, enabled) -> int` | An/Aus der eingebauten Defaults (P21, in P22 verbreitert): 51 Endungen mit text/*-Typen, die Servo nicht versteht (aus der MimeTypeExtension-Registry, u. a. `.md`, `.csv`, `.tsv`, `.yaml`, `.log`, `.rtx`, `.ics`), die Query-Muster `?displayMode=plain`/`?plain=1` und das Pfad-Muster `/api/article/body` (GitHub-Doku-Endpunkt) → `text/plain`. Aus lässt nur die Host-Regeln. `0` = OK, `-3` = Handle null. |
 | `servo_webview_add_mime_rule(handle, suffix, target) -> u64` | Eigene Regel: URL-Endung (muss mit `.` beginnen, case-insensitive) → Zieltyp (`NULL`/leer = `text/plain`; erlaubt sind nur Servo-verdauliche Typen). Rückgabe = Id (`>= 1`), `0` = abgelehnt. |
 | `servo_webview_remove_mime_rule(handle, id) -> int` | Regel per Id entfernen. `0` = entfernt, `1` = unbekannt, `-3` = Handle null. |
 | `servo_webview_clear_mime_rules(handle) -> int` | Alle Host-Regeln löschen (die Defaults bleiben, sofern nicht per `set_mime_defaults` aus). `0` = OK. |

## Aufrufreihenfolge

```
Prozessstart: GStreamer-bin in PATH (falls Feature media-gstreamer; für
             natives HLS über https zusätzlich GST_PLUGIN_PATH und
             GIO_MODULE_DIR, siehe ["TLS"](02-umgebung-und-fehlerbilder.md#tls))
  -> servo_webview_create  (sobald das HWND des Gastfensters/Controls existiert;
     Beispiel: ServoWebViewControl.OnHandleCreated)
  -> pump in einer Schleife (Timer, vsync o. ä.)
  -> Eingabe-/Geometrie-Events bei Bedarf
  -> servo_webview_destroy (vor dem Schliessen des Fensters)
   -> servo_webview_shutdown (nach dem letzten destroy, damit Servos Threads
      vor ExitProcess enden)
```

## Warum die Start-URL über `create` läuft

`WebViewBuilder::build()` schickt `NewWebView` asynchron an die Constellation.
Ein unmittelbar danach followinges `load_url()` kann dort landen, **bevor** der
Browsing-Context registriert ist, und wird verworfen
(`WARN LoadUrl for unknown browsing context`) — die Seite bleibt weiß.
Die URL im Builder wird dagegen als Teil derselben `NewWebView`-Nachricht
übergeben und ist damit race-frei. `load_url()` für spätere Navigationen ist
davon nicht betroffen.

## Mehrere WebViews pro Prozess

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

---

[Inhaltsverzeichnis](../embedding.md) · [2 Umgebung und Fehlerbilder ▶](02-umgebung-und-fehlerbilder.md)
