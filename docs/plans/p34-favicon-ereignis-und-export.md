# P34 — Favicon: natives Ereignis und Pixel-Export ⬜

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** Seiten-Icons landen bisher nur als Datei-URL in der
  P1-Pagemeta-Bridge, ein Host-Fenster-Icon kann der Host daraus nicht
  bauen. libservo bietet mehr: `WebViewDelegate::notify_favicon_changed`
  (`external/servo/components/servo/webview_delegate.rs:960`) und
  `WebView::favicon() -> Option<Ref<Image>>` (`webview.rs:398`) mit
  dekodierten RGBA-Pixeln (`embedder_traits::Image`). Beides ist im Shim
  ungenutzt.
- **Umsetzung:**
  1. Rust: Override `notify_favicon_changed` im `FrameDelegate` → Callback
     `servo_webview_set_favicon_callback(handle, cb, user_data)` (Signature:
     webviewHandle, user_data — Details beim Implementieren; die Pixel holt
     sich der Host über Punkt 2). Neuer Export `servo_webview_favicon(handle,
     buf_w, buf_h) -> i32` (0 = kein Icon; schreibt Breite/Höhe; RGBA-Puffer
     in einen mit `buf_cap` begrenzten Puffer, Rückgabe = Bytezahl oder 0 —
     Schnittstelle analog zu bestehenden Bild-/Screenshot-Exporten, falls
     vorhanden).
  2. .NET: Event `FaviconChanged` + Property `Favicon` (`System.Drawing.Image`)
     im Control; Beispiel-Form setzt daraus `Icon` (Titelbild des Fensters).
- **Betroffene Dateien:** `rust/src/lib.rs`, `dotnet/ServoWebView/ServoWebViewControl.cs`,
  `docs/embedding/04-seitenereignisse-und-fenster.md`,
  `docs/plans/p1-bridge-seiten-metadaten.md` (Nachsteuerung).
- **Test:** UI-Test (Hinweis): Icon-reiche Seite (z. B. Wikipedia-Hauptseite)
  → Fensterbild ändert sich; Event-Counter im Beispiel-Fenster.
- **Stand:** ⬜ geplant.
