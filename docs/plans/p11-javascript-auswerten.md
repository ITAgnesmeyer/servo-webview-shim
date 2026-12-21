# P11 — JavaScript aus dem Control auswerten ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Machbarkeit geklärt (Dez 2026, Quellenlage geprüft):**
  Servo liefert `WebView::evaluate_javascript(script, callback)` (webview.rs
  ~750) — asynchron per Closure, Ergebnis `Result<JSValue,
  JavaScriptEvaluationError>`. Identisch im Checkout-Pin `5ea3cfe82a7` wie im
  crates.io-Paket `servo-0.9.0` (`registry-dep`). Läuft im Realm des aktiven
  Dokuments; ein `alert()` dabei nutzt die bestehende Dialog-Pipeline.
- **Design (aus Quellenstudie constellation.rs:1665/script_thread.rs:4622/
  javascript_evaluator.rs):**
  - ABI: `servo_webview_evaluate_js(handle, script) -> u64` (Id, 0 =
    Ablehnung) und `servo_webview_set_eval_callback(handle, cb, user_data)`
    mit `cb(user_data, id, ok, json)`; `json` nur während des Callbacks
    gültig (Konvention wie Status/PageInfo).
  - Payloaddaten als JSON: Erfolg `{"ok":true,"undefined":bool,"value":…}`,
    Fehler `{"ok":false,"kind":"document-not-found|compilation|evaluation|
    internal|webview-not-ready|serialization","message":…,"filename":…,
    "line":…,"column":…,"stack":…}`; DOM-Referenzen `{"node":"…"}`.
    Mapping des `JSValue` von Hand serialisiert (kein `serde_json` im Shim).
  - Threads/Firing: Callback läuft im Engine-Eventloop, also während
    `pump` auf dem UI-Thread; der Abschluss erfolgt **genau einmal** (beide
    Fehlerpfade — keine Pipeline, toter Event-Loop — senden `Finish…` an den
    Evaluator zurück, der das Pending-entry entfernt).
  - .NET: `Task<ServoJsResult> EvaluateJavaScriptAsync(string script)`;
    `TaskCompletionSource` pro Id (Dictionary); beim Control-Abbau offene
    Tasks cancellen. `ServoJsResult`: `IsSuccess`, `IsUndefined`, `Value`
    (JsonElement), `ErrorKind`, `Message`, `Stack`.
- Umsetzung: Shim-Brücke (Commit `0538468`), .NET-Seite (Commit `f7f8a9b`;
  Rauchtest: `{t: document.title, n: 1 + 2, ok: true}` lieferte auf
  example.org korrekt als JSON zurück).
