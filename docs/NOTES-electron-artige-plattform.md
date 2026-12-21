# Notiz: Electron-artige Plattform auf Basis von servo_webview_shim

> Stand: 2026-12-15. Bezogen auf den lokalen Servo-Checkout unter `../servo`
> (libservo = Crate `servo` aus `components/servo`) und den C-ABI-Shim dieses Projekts.
> Zeilennummern beziehen sich auf den Checkout von diesem Datum.

## Kernfrage

Kann man mit Servo + diesem Shim so etwas wie Electron bauen: eine per Script
steuerbare Desktop-Weboberfläche (App-Logik in HTML/CSS/JS, native Fenster/Dialoge)?

**Kurze Antwort: Ja, als Prototyp realistisch.** Die kritischen Bausteine
existieren bereits in libservo. Die eigentliche Arbeit liegt in der
Bridge-Schicht (IPC Page→Host) und im Umbau des Shims auf Multi-Window.

## Electron-Anatomie vs. unser Stack

| Electron | Entsprechung bei uns | Status |
|---|---|---|
| Main-Prozess (Node.js) | .NET/WinForms-Host (C#), treibt `servo_webview_pump` ~60 Hz | ✅ vorhanden |
| Renderer-Fenster (Chromium) | Servo-`WebView` pro HWND | ⚠️ Shim: bisher 1 WebView pro eigener `Servo`-Instanz |
| IPC (`ipcMain`/`ipcRenderer`) | — | ❌ existiert nicht, muss gebaut werden |
| `app://`-Protokoll für Assets | `ProtocolRegistry` | ✅ vorhanden |
| DevTools | Pref `devtools_server_enabled` (Standard-Port 127.0.0.1:7000) | ✅ vorhanden |
| Menüs/Dialoge | `WebViewDelegate` Embedder-Controls | ✅ in libservo, shim-seitig noch nicht genutzt |

## Was libservo bereits bietet (verifiziert im Checkout)

- **Multi-WebView aus einer Engine:** `WebViewBuilder::new(&servo, ctx)` —
  eine `Servo`-Instanz kann beliebig viele `WebView`s haben
  (`components/servo/webview.rs`). Umbau im Shim nötig: globales `Servo`,
  Handle↔WebView-Map, ein gemeinsamer Pump-Tick statt N Instanzen.
- **Host → Page (Push & RPC):** `WebView::evaluate_javascript(script, callback)`
  (`components/servo/webview.rs:750`). Ergebnis als `JSValue`
  (`components/shared/embedder/lib.rs:1065`): String/Number/Bool/Array/Object/
  Element … JSON-serialisierbar. Callbacks laufen beim nächsten
  `spin_event_loop()`, also exakt im bestehenden Pump-Modell, ohne
  Thread-Marginalien. Events an die Page zustellen:
  `evaluate_javascript("window.__host__.deliver(...)")`.
- **Bridge-Injektion (à la preload/contextBridge):**
  `UserContentManager::add_script` / `add_stylesheet`
  (`components/servo/user_content_manager.rs:34/52`, erreichbar über
  `WebView::user_content_manager`). UserScript läuft vor dem Seiteninhalt und
  kann `window.native = {...}` definieren.
- **Fenster-/Navigation-Hooks** (alle in `components/servo/webview_delegate.rs`):
  - `request_create_new` → `window.open` = neues natives Fenster (Zeile 1041)
  - `request_navigation` → Navigation filtern/verhindern (Electron: `will-navigate`) (Zeile 998)
  - `request_move_to` / `request_resize_to` → scriptgesteuerte Fenstergeometrie (1003/1021)
  - `notify_closed` (972), `request_unload` (1001), `request_permission` (1045),
    `request_authentication` (1048)
  - Embedder-Controls: Kontextmenüs, `<select>`-Dropdowns, File-Picker,
    Color-Picker mit Positionsangabe (`DeviceIntRect`) → als native Overlays rendern
- **Eigene URL-Schemata:** `ProtocolRegistry::register(scheme, handler)`
  (`components/net/protocols/mod.rs:104`), einhängbar über
  `ServoBuilder::protocol_registry` (`components/servo/servo.rs:1619`);
  Handler-Flags `is_fetchable` / `is_secure`. → `app://` für gebündelte
  UI-Assets direkt machbar.

## Die eine echte Lücke: Page → Host

Servo hat keinen „postMessage an den Embedder"-Kanal. Realistische Optionen:

1. **IPC über Custom-Scheme (Favorit):** Bridge-JS ruft
   `fetch("ipc://host/invoke", { body: json })`; ein `ProtocolHandler` im Shim
   reicht den Body per Callback an C# weiter und antwortet synchron mit JSON.
   → `ipcRenderer.invoke()`-Semantik **ohne Servo-Fork**.
2. **WebSocket zu einem Localhost-Server in C#:** voll duplex, aber
   Port-Management, Mixed-Content- und Security-Fragen.
3. **Servo-Fork mit echten Channel-Bindings:** möglich (Checkout ist lokal),
   aber Wartungsaufwand bei jedem Servo-Update.

Empfohlene Kombination: **Weg 1 für Calls + `evaluate_javascript` für Push**
ergibt einen kompletten bidirektionalen IPC-Kanal.

## „Über Script steuerbar" – zwei Bedeutungen sauber trennen

- **UI-Logik im Page-JS** (Renderer-seitig): sofort möglich, das ist der
  Normalfall bei Electron-Apps.
- **Main-Prozess-Logik in JS** (wie `main.js` bei Electron): Hostseitig nötig;
  Optionen in .NET: **Jint** (reiner .NET-JS-Interpreter, kein Sidecar) oder
  Node als Sidecar-Prozess. Host exponiert dann Fenster-APIs an das Skript.
  Architecturentscheidung unabhängig von Servo.

## Missverständnisse, die wir nicht noch haben sollten

- `prefs::Preferences.dom_script_asynch` hat **nichts** mit „DOM-Elemente
  binden" zu tun: Es schaltet nur die asynchrone Kompilierung von
  `<script src=...>` (HTML-Spec-Pfad, off-thread) um
  (`components/config/prefs.rs:227/513`,
  `components/script/dom/html/scripting/htmlscriptelement.rs:425`).
- „Bindings" in der Servo-Doku meint **WebIDL-Bindings** (auto-generierte
  Rust-Brücken, `components/script/dom/webidls/`) bzw. `dom_testbinding_*`
  (WPT-Tests). Nicht: Host-Objekte an DOM-Elemente binden.
- Eine API wie WebView2s `AddHostObjectToScript` existiert in Servo nicht.

## Risiken / offene Punkte

- **Web-Kompatibilität:** Servo ≠ Chromium. Eigene App-UIs gut kontrollierbar;
  beliebige Third-Party-Seiten können Scheitern. Vor Produktionsentscheidung
  Target-Feature-Matrix gegen unsere UI-Abhängigkeiten prüfen.
- **Kein Multiprocessing/Sandboxing:** Content-Crash kann die App reißen;
  `notify_crashed` als Fusionshook nutzen.
- **Performance:** First-Paint (Shader/Fonts) und JS-JIT unter Electron-Niveau;
  60-Hz-Pump-Modell selbst ist ok.
- **Shim-Umbauten:** Multi-Window (1 Servo, N WebView), `servo_webview_eval`-Export,
  IPC-Protocol-Export, Delegate-Callbacks in der DLL-ABI (Funktionspointer +
  User-Data pro Fenster).

## Nächste sinnvolle Schritte (wenn wir es angehen)

1. Architektur-Entwurf: C-ABI-Skizze + Bridge-Schicht (`window.native`)
2. Shim-Refactoring auf „ein Servo, viele Fenster"
3. IPC-Proof-of-Concept über `ipc://`-ProtocolHandler + C#-Callback
4. C#-Window-Manager: `request_create_new`/`notify_closed` → WinForms-Fenster
