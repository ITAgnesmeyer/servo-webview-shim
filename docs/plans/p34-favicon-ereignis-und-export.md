# P34 — Favicon: natives Ereignis und Pixel-Callback ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** Seiten-Icons landen bisher nur als Datei-URL in der
  P1-Pagemeta-Bridge, ein Host-Fenster-Icon kann der Host daraus nicht
  bauen. libservo bietet mehr: `WebViewDelegate::notify_favicon_changed`
  (`../servo/components/servo/webview_delegate.rs:964`) und
  `WebView::favicon() -> Option<Ref<Image>>` (`webview.rs:402`) mit
  dekodierten RGBA-Pixeln (`embedder_traits::Image`). Beides war im Shim
  ungenutzt.
- **Umsetzung:**
  1. Rust: Override `notify_favicon_changed` im `FrameDelegate` →
     `webview.favicon()` sofort anfassen und die RGBA8-Pixel über den
     Callback `servo_webview_set_favicon_callback(handle, cb, user_data)`
     weitergeben: `cb(user_data, rgba, width, height)`, Puffer dicht
     gepackt (`width * height * 4` Bytes), gültig nur während des Callbacks,
     feuert synchron im `pump` (UI-Thread) — Muster wie beim Status-Callback.
     Ein separater Pixel-Export ist nicht nötig (Ref gilt nur kurz); andere
     Farbmodelle als RGBA8 werden nicht durchgereicht.
  2. .NET: Event `FaviconChanged` + Property `Favicon` (`Bitmap`, Besitz beim
     Control, bei neuer Ladung auf null) im Control; Beispiel-Form setzt
     daraus per `GetHicon`/`DestroyIcon` das Fenster-`Icon` und zählt `I:<n>`
     im Titel (Test-Marke).
- **Betroffene Dateien:** `rust/src/lib.rs`, `dotnet/ServoWebView/NativeServo.cs`,
  `dotnet/ServoWebView/ServoWebViewControl.cs`, `example/ServoWebViewExample/MainForm.cs`,
  `docs/embedding/01-…` (Export-Tabelle), `docs/embedding/04-seitenereignisse-und-fenster.md`.
- **Test:** UI-Test (21.12.2026, uiautomation): mozilla.org lädt → Titel zeigt
  `I:2` (180×180-Link-Icon und 196×196-PNG, beide RGBA8), das Fensterbild
  wechselt zum Seiten-Icon. Reset-Pfad (Property auf null bei neuer Ladung)
  läuft über die Lastatus-Meldung in `OnPageInfo`.
- **Grenze:** Seiten, die **nur ein SVG-Icon** anbieten (Beispiel servo.org),
  lösen kein Ereignis aus — Servos Icon-Decoder liefert dafür kein
  RGBA-Bild; ein `Image` ohne dekodierten Rasterdatensatz gibt es nicht
  (Upstream-Verhalten, ohne Shim-Änderung nicht auflösbar).
- **Stand:** ✅ abgeschlossen am 21.12.2026.
