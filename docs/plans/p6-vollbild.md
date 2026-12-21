# P6 — Vollbild (`notify_fullscreen_state_changed`) ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Shim**: `HostFullscreen`-Brücke (Flag + Callback, Muster `HostStatus`);
  Exporte `servo_webview_set_fullscreen_callback`, `servo_webview_fullscreen`
  und `servo_webview_exit_fullscreen` (→ `WebView::exit_fullscreen`).
- **Host**: Control blendet das Gastfenster randlos fullscreen um (alter
  Zustand = Rahmen/Bounds/Windowzustand wird gemerkt) und stellt bei `false`
  wieder her; Event `FullScreenToggled` informiert den Host. Zerstörung im
  Vollbild setzt das Fenster vorher zurück.
- Befund: Entgegen dem Plan behandelt Servo die Esc-Taste **nicht** selbst —
  der Exit ist Embedder-Aufgabe (`WebView::exit_fullscreen`). Das Control ruft
  den Export bei Esc im Vollbild, nachdem der Keydown die Seite erreicht hat
  (Seite sieht Escape wie im Browser).
- Verifikation: Rauchtest `p6_smoke.ps1` — Button-`requestFullscreen()` →
  Titel `F:true` + Fenster randlos auf Schirmbreite; Esc → Titel `F:false` +
  Breite zurück; Prozess lebt. P3/P5-Rauchtests gegenintestet (grün).
- Risiko: gering.
- Umsetzung: Commit `baf43cb`.
