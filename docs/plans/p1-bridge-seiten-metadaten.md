# P1 — Bridge: Seiten-Metadaten (URL/Titel/Ladestatus, window.close, Crash) ✅

> Übersicht und Legende: [plans.md](../plans.md)

Ziel: erster Teil des Delegate-Punkts — „Title/URL-Änderungen, close“.

- **Shim**: `FrameDelegate` erhält `HostMeta` (Muster = bestehende `HostStatus`-Bridge):
  puffert `url`/`title`/`load_status` und feuert bei jeder Änderung **synchron im
  `pump`** einen C-Callback. Exporte:
  - `servo_webview_set_page_info_callback(handle, cb, user_data)` mit
    `cb(user_data, url, title, load_status)` (`title` darf `NULL` sein; Status:
    0 Started, 1 HeadParsed, 2 Complete, 3 Stopped);
  - `servo_webview_set_close_callback(handle, cb, user_data)` mit
    `cb(user_data, reason)` — `notify_closed` (`reason = NULL`) und `notify_crashed`
    (Grund als UTF-8) laufen hier zusammen; der Host muss dann die WebView abbauen.
- **Host** (`ServoWebViewControl`): Events `PageInfoChanged` (kein Reload-Seiteneffekt:
  `Url` wird aus der Seite **nur nachgezogen**, navigiert nicht selbst) und
  `PageClosed(reason)`; `IsLoading`-Property. `MainForm` zeigt den Seitentitel im
  Fenstertitel. Abmeldung vor `destroy` wie bei Status.
- **Entfernt** die dokumentierte Grenze „`Url` ändert sich bei Seiten-Navigation nicht“.
- **Verifikation**: servo.org → Titel im Fenster; Klick auf Link → URL/Titel aktualisiert.
- Risiko: gering (Pattern existiert).
- Umsetzung: Commit `3f21bd4`.
