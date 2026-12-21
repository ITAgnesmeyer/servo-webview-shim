# P30 — Navigation und Verlauf: zurück/vor, neu laden, abbrechbare Fahrten ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** Der Shim exportiert keine Verlaufssteuerung — der Host
  kann weder zurück/vor noch neu laden, und es gibt kein Ereignis, das
  Verfügbarkeit (Button-Zustände) oder den Abschluss einer history-Prädikaten
  Navigation meldet. In der Baurevision vorhanden:
  `WebView::can_go_back/can_go_forward` (`../servo/components/servo/webview.rs:617/643`),
  `go_back/go_forward(amount) -> TraversalId` (:626/:634), `reload()` (:606)
  sowie die Delegate-Hooks `notify_history_changed(entries, current)`
  (`webview_delegate.rs:970`), `notify_traversal_complete(traversal_id)` (:972),
  `request_navigation(NavigationRequest)` (:1002) und
  `request_unload(AllowOrDenyRequest)` (:1005). **Grenze:** einen
  Host-„Ladevorgang abbrechen“ gibt es kernseitig nicht (kein `stop_load`;
  nur `window.stop()` seitean) — als Grenze dokumentiert.
- **Umsetzung:**
  1. Rust-Exporte: `servo_webview_can_go_back`/`_can_go_forward` (0/1, <0
      Fehler), `servo_webview_go_back`/`_go_forward` (0/1 Erfolg, ohne
      TraversalId-Rückgabe), `servo_webview_reload`.
  2. Delegate-Brücken wie bei P1/P34: `notify_history_changed` →
      `servo_webview_set_history_callback(cb(user_data, can_go_back,
      can_go_forward))`; `notify_traversal_complete` →
      `servo_webview_set_traversal_callback(cb(user_data))`;
      `request_navigation` → `servo_webview_set_navigation_callback(cb(user_data,
      url))` + `servo_webview_deny_navigation`; `request_unload` analog mit
      `servo_webview_set_unload_callback` + `servo_webview_deny_unload`.
      Alle Callbacks feuern synchron im `pump` (UI-Thread).
  3. .NET: Methods `GoBack()/GoForward()/Reload()`, Properties `CanGoBack/
      CanGoForward` (fragen den Shim direkt, kein Cache-Feld), Events
      `HistoryChanged`, `TraversalCompleted`, `NavigationStarting`
      (abbrechbar, WebView2-Vorbild: `e.Cancel = true` → `deny_navigation`)
      und `Unload` (abbrechbar); Browser-Tasten Alt+←/Alt+→ und F5 im
      Control belegt (die Seite sieht diese Tasten nicht — wie im Browser). Beispiel zählt `L:<n>`/`X:<n>` und zeigt `V:<bz>` im Titel
      (Test-Marken).
- **Abweichungen vom Plan:**
  - Der Navigations-Callback erhält **nur die URL** (nicht `url, kind,
    user_initiated`): `NavigationRequest` (upstream `webview_delegate.rs:39`)
    hat in der Baurevision nur `url` public — Art und NutzerAuslösung sind
    `pub(crate)` und lassen sich ohne Upstream-Änderung nicht abfragen.
  - **Kein 100-ms-Entscheid-Fenster:** die Entscheidung ist synchron —
    `servo_webview_deny_navigation` muss innerhalb des Callbacks aufrufen
    werden; antwortet der Host nicht, gibt der Shim das Request zurück und
    Servos `Drop` beantwortet es automatisch als „erlauben“ (genau wie beim
    bestehenden `AllowOrDenyRequest`-Muster). Ein Zeitfenster wäre nur mit
    zurückgehaltenen Requests auf dem Servo-Thread baubar und würde den
    Eventloop blockieren.
  - `TraversalId` wird nicht durchgereicht (upstream liefert bei
    `notify_traversal_complete` nur die Id ohne URL; der Host erfährt das
    neue Ziel über `HistoryChanged`/URL-Changed).
  - Nach einem **abgelehnten** Top-Level-Abbruch meldet Servos Constellation
    nichts weiter (`constellation.rs:4555 ff.` — kein History-/URL-Changed);
    die Button-Zustände bleiben korrekt, weil sich die Historie nicht
    geändert hat. Ein synthetisches Ereignis ist dafür nicht nötig.
- **Betroffene Dateien:** `rust/src/lib.rs`, `dotnet/ServoWebView/NativeServo.cs`,
  `dotnet/ServoWebView/ServoWebViewControl.cs`, `example/ServoWebViewExample/MainForm.cs`,
  `docs/embedding/01-…` (Export-Tabelle), `04-…` (Ereignisse), README-Grenzen
  (kein Abbrechen), `docs/plans/p7`-Verweis (Neues-Fenster-Pfade bleiben).
- **Test:** UI-Test (21.12.2026, uiautomation) mit zwei Data-URL-Seiten
  (EINS ↔ ZWEI): Link-Klick navigiert (Titel ZWEI, `V:10`); Alt+← zurück
  (`V:01`, Titel EINS); Alt+→ vor (`V:10`); F5 neu laden (`L:2`). Abbruch
  über `SERVO_DENY_NAV=ZWEI`: Klick bleibt wirkungslos — Seite zeigt weiter
  EINS, Titel `V:00 L:1 X:1` (keine Historien-Einträge, Request gezählt,
  einer abgewehrt). Irreführender Nebenbefund: unmittelbar nach dem
  Abbruch zeigte der Titel die Ziel-URL — das ist nur die bestehende
  Hover-Anzeige (Link-Hover), kein Locatons-Wechsel.
- **Grenze:** „Ladevorgang abbrechen“ (stop) gibt es kernseitig nicht; der
  Host kann nur vor der Fahrt absagen (`NavigationStarting.Cancel`), nicht
  eine laufende Fahrt beenden. Siehe README „Bekannte Grenzen“.
- **Vermerk (P35):** dieselbe Delegate-Basis wäre der Einstieg, falls der
  Kern die Spec-Berechtigungsprüfung fürs Async Clipboard nachrüstet —
  `request_permission` (`webview_delegate.rs:1049`) beantwortet der Shim
  bisher nicht (Default: Deny); aktuell hängt die API allein an
  `dom_async_clipboard_enabled`.
- **Stand:** ✅ abgeschlossen am 21.12.2026.
