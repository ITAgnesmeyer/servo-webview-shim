#  — ⬜

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** Der Shim exportiert keine Verlaufssteuerung — der Host
  kann weder zurück/vor noch neu laden, und es gibt kein Ereignis, das
  Verfügbarkeit (Button-Zustände) oder den Abschluss einer history-Prädikaten
  Navigation meldet. In der Baurevision (`5ea3cfe82a7`) vorhanden:
  `WebView::can_go_back/can_go_forward` (webview.rs:571/597),
  `go_back/go_forward(amount) -> TraversalId` (:580/:607), `reload()` (:560)
  sowie die Delegate-Hooks `notify_history_changed(entries, current)`
  (`webview_delegate.rs:966`), `notify_traversal_complete(traversal_id)` (:968),
  `request_navigation(NavigationRequest)` (:998, `.allow()`/`.deny()`) und
  `request_unload(AllowOrDenyRequest)` (:1001). **Grenze:** einen
  Host-„Ladevorgang abbrechen“ gibt es kernseitig nicht (kein `stop_load`;
  nur `window.stop()` seitean) — als Grenze dokumentieren.
- **Umsetzung:**
  1. Rust-Exporte: `servo_webview_go_back`/`_go_forward` (Schritt 1, ohne
     TraversalId-Rückgabe — 0/1 Erfolg), `servo_webview_can_go_back`/
     `_can_go_forward`, `servo_webview_reload`.
  2. Delegate: `notify_history_changed` → Callback
     `servo_webview_set_history_callback(canGoBack, canGoForward)` (Host malt
     Buttons); `notify_traversal_complete` → neuer
     `servo_webview_set_traversal_callback` (abgeschlossene Navigation,
     url + Ladeziel); `request_navigation` → neuer
     `servo_webview_set_navigation_callback(url, kind, user_initiated)` mit
     100-ms-Entscheid-Fenster auf der Host-Seite, standardmäßig erlaubt
     (Callback `NULL` = alles zu); `request_unload` analog mit
     `servo_webview_set_unload_callback`.
  3. `servo_webview_set_stop_boundary_note`? — nein: „Ladevorgang abbrechen“
     nur als README-Grenze + dieses Dokument.
  4. .NET: Methods `GoBack()/GoForward()/Reload()`, Properties `CanGoBack/
     CanGoForward`, Events `HistoryChanged(Navigationsereignis-Argumente)`,
     `NavigationStarting (abbrechbar, WebView2-Vorbild)`, `Unload`.
- **Betroffene Dateien:** `rust/src/lib.rs`, `dotnet/ServoWebView/ServoWebViewControl.cs`,
  `NativeMethods.txt`, `docs/embedding/01-…` (Export-Tabelle), `04-…`
  (Ereignisse), README-Grenzen (kein Abbrechen), `docs/plans/p7`-Verweis
  (Neues-Fenster-Pfade bleiben).
- **Test:** UI-Test (Hinweis): zwei Seiten hintereinader laden,
  CanGoBack/GoBack-Fluss, NavigationStarting-Abbruch verhindert Titelwechsel.
- **Stand:** ⬜ geplant.
