# P7 — `window.open` / `request_create_new` ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Shim**: `WebViewDelegate::request_create_new` implementiert — informiert
  den Host-Callback (`servo_webview_set_new_window_callback`) und lässt den
  Request dann verfallen (Responder antwortet `None`, Servo öffnet nichts).
- **Host**: Event `NewWindowRequested`; das Beispiel zählt die Anfragen im
  Titel (`N:<n>`). Abweichung vom Plan: **eine URL liefert Servo bei der
  Anfrage nicht mit** (`AllowOpeningWebView` enthält nur die Opener-ID), daher
  kein „öffnen im gleichen View“ — die Anfrage wird verworfen, der Host kann
  URL-los reagieren.
- Verifikation: Rauchtest `p7_smoke.ps1` — `target=_blank`-Link und
  `window.open()`-Button erhöhen den Zähler (N:1/N:2), `window.open()` gibt
  `null` zurück, es entsteht genau ein Fenster; P3-P6-Rauchtests grün.
- Doku: embedding.md (ABI-Zeile + Abschnitt), README-Grenze aktualisiert.
- Umsetzung: Commit `7882ef6`.
