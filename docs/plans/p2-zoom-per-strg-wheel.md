# P2 — Zoom per Strg+Wheel ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Host nur**: `OnMouseWheel` mit `e.Control` → `ZoomIn`/`ZoomOut` nach Delta-Vorzeichen,
  Ereignis wird **nicht** an Servo weitergereicht (sonst doppelte Wirkung); Tastatur-Pfad
  bleibt. README-Featureliste + embedding.md-Zoom-Abschnitt nachziehen.
- Verifikation: automatisiert (Scrollbar-Range als Zoom-Beweis, wie bisher).
- Umsetzung: Commit `3eff496`.
