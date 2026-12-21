# P12 — Message-Kanal à la WebView2 (`chrome.webview`) ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Machbarkeit geklärt:** Servo hat keinen Host↔Seite-Message-Kanal;
  baubar auf P11 plus `UserContentManager.add_script(UserScript)` — Servos
  Script-Injection pro Dokument (Re-Exporte `servo::UserScript`,
  `servo::UserContentManager` bestätigt; `WebViewBuilder::user_content_manager`).
- **Design (Umsetzung leicht modifiziert, s. u.):**
  - ABI: `servo_webview_add_user_script(handle, source) -> u32` (Id; 0 =
    Fehler) und `servo_webview_remove_user_script(handle, id)`; Injection
    läuft zur Laufzeit des jeweiligen Dokuments an, sobald dessen `head`
    existiert (dom/userscripts.rs: `load_script` → Delayed-Task) —
    Skripte im `head` der Seite können der Fassade also zuvorkommen;
    Protokoll dazu: Brückenskript ist idempotent (`__servoBridge`-Flag).
  - Bridge-Skript: definiert `window.chrome.webview` mit
    `postMessage(object)` / `postMessageAsJson(string)` (legen `{"v":…}`
    in eine Queue; `__drain()` liefert sie als JSON-Text) sowie
    `addEventListener/removeEventListener` für den `message`-Event;
    Host→Seite stellt `__hostMessage(json)` das Event zu.
  - Host→Seite: `evaluate_js` mit Aufruf von `__hostMessage(<json>)`.
  - Seite→Host: Poll `__drain()` im Pump-Takt, ein offener Poller;
    Rückgabe = Array von Umschlägen → `WebMessageReceived` pro Eintrag.
    Latenz = ein Pump-Tick; Stau nur, solange der Pump steht (Modal-Dialoge).
  - Control-API: Event `WebMessageReceived` (Poll nur bei Abonnent),
    `PostWebMessage(object)` / `PostWebMessageAsJson(string)`,
    `AddUserScript`/`RemoveUserScript`; kein strukturiertes Klonen
    (JSON-Transport), Funktionen/Transferables/DOM-Knoten in Messages
    scheitern am `JSON.stringify` der Seite.
  - Frames: Injection gilt pro Window — iframes bekommen die Fassade
    ebenfalls; Messages kommen ohne Frame-Kennung an.
- Abweichung vom Erst-Design: Das Brückenskript liegt als Konstante im
  **Shim** und wird bei `create` vor `build()` an den UserContentManager
  gehängt — ein Nachreichen vom Control aus wäre dem Constellation-Snapshot
  (Pipeline-Anlage der Start-URL) ins Rennen gefallen. Property
  `EnableHostMessaging` entfällt (Poll-Pflicht bereits aus dem Event).
- Umsetzung: Shim (Commits `ffb626d`), Control + Demo im Beispiel
  (Commit `f4efddd`; Rauchtest: Echo-Roundtrip ergab
  `M:{"echo":{"hello":"world","n":7}}` im Fenstertitel).
