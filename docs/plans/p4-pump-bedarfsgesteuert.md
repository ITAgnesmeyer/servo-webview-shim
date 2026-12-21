# P4 — Pump bedarfsgesteuert statt starr 60 Hz („vsync-artig“) ✅

> Übersicht und Legende: [plans.md](../plans.md)

- Ehrliche Einordnung: `spin_event_loop` bleibt der Taktgeber; einen echten
  vsync-Callback liefert Servos öffentliche API dem Embedder **nicht** — deshalb
  Adaptivität statt vsync, und die README-Grenze wird entsprechend umformuliert.
- **Shim**: `notify_animating_changed` → Flag; Export `servo_webview_animating(handle)`;
  `pump` malt ohnehin nur bei neuem Frame.
- **Host**: Timer-Intervall 16 ms wenn animierend oder kürzlich Eingabe, sonst 60 ms.
  (Nachfolger P29: Idle auf 250 ms, dafür Wake-up-Meldung `WM_APP+29` —
  [p29-wakeup-signal-fuer-den-eventloop.md](p29-wakeup-signal-fuer-den-eventloop.md).)
- Verifikation: CPU-Last im Idle messbar niedriger; CSS-Animation bleibt flüssig.
- Umsetzung: Rauchtest `p4_smoke.ps1` mit selbststeuernder Seite (CSS-Animation
  3 s nach Load, 16 s laufend, dann aus): ~76 ms CPU/s während Animation gegen
  ~5 ms/s danach (Faktor 15); Idle bleibt reaktiv, Eingabe setzt den Takt sofort
  zurück auf 16 ms (`MarkInput` an Maus/Rad/Tastatur/Scrollbar).
- Umsetzung: Commit `aaa07f4`.
