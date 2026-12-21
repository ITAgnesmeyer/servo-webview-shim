# P35 — Async Clipboard: Präferenz-Hebel statt Brücke ⬜

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** Die Clipboard-API der Seite ist abgeschaltet, weil Servo
  sie hinter `dom_async_clipboard_enabled` versteckt (Default false,
  `external/servo/components/config/prefs.rs:477`). Die Einbettungsseite ist
  fertig: `ClipboardDelegate` hat eine Default-Implementierung über `arboard`
  (Feature `clipboard` ist im servo-Crate Standard, `components/servo/
  Cargo.toml:21`), die Embedder-Brücken `GetClipboardText`/`SetClipboardText`/
  `ClearClipboard` werden im Kern bereits bedient (`servo.rs:637-649`). Es
  fehlt also nur der Pref-Schalter — kein neuer Code nötig.
- **Umsetzung:** Rein dokumentarisch: Kapitel 6 (Featureschalter) um die
  Zeile `dom_async_clipboard_enabled` erweitern (setzbar über den generischen
  `servo_webview_set_pref`, P17); Berechtigungs-Grenze dokumentieren
  (`request_permission` für `clipboard-write` bleibt unbeantwortet — erst mit
  P30 Delegate-Basis nachrüstbar, Vermerk dort).
- **Betroffene Dateien:** `docs/embedding/06-featureschalter-und-web-
  kompatibilitaet.md`, README-Kurzliste der Prefs, ggf. `docs/plans/p30`
  (Vermerk Permission).
- **Test:** Nicht nötig (Doku); Hinweis: Seitencheck mit
  `navigator.clipboard` nach Pref-Setzung.
- **Stand:** ⬜ geplant.
