# P35 — Async Clipboard: Präferenz-Hebel statt Brücke ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** Die Clipboard-API der Seite ist abgeschaltet, weil Servo
  sie hinter `dom_async_clipboard_enabled` versteckt (Default false,
  `external/servo/components/config/prefs.rs:479`). Die Einbettungsseite ist
  fertig: `ClipboardDelegate` hat eine Default-Implementierung über `arboard`
  (Feature `clipboard` ist im servo-Crate Standard, `components/servo/
  Cargo.toml:21`), die Embedder-Brücken `GetClipboardText`/`SetClipboardText`/
  `ClearClipboard` werden im Kern bereits bedient (`servo.rs:637-649`). Es
  fehlt also nur der Pref-Schalter — kein neuer Code nötig.
- **Umsetzung:** Rein dokumentarisch: Kapitel 6 (Featureschalter) um die
  Zeile `dom_async_clipboard_enabled` erweitert (setzbar über den generischen
  `servo_webview_set_pref`, P17); Berechtigungs-Grenze dokumentiert
  (`request_permission` für `clipboard-write` bleibt unbeantwortet — erst mit
  P30 Delegate-Basis nachrüstbar, Vermerk dort).
- **Betroffene Dateien:** `docs/embedding/06-featureschalter-und-web-
  kompatibilitaet.md` (neues Kapitel), README-Kurzliste der Prefs,
  `docs/plans/p30` (Vermerk Permission).
- **Test (UI, am Titelbild abgelesen):** Sonde
  `navigator.clipboard.writeText('P35') → readText()` mit
  `SERVO_PREF=dom_async_clipboard_enabled=true`: ohne Pref `N`
  (`navigator.clipboard` fehlt), mit Pref `R:P35` — Roundtrip durch die
  Windows-Zwischenablage über die arboard-Default des Kerns. ✅
- **Nachlese:** Die Spec-Berechtigungsprüfung ist im Kern selbst noch TODO
  (`components/script/dom/clipboard/clipboard.rs:110/137`, text-only-Zweige
  zusätzlich :196/:256) — die API hängt
  aktuell allein an der Pref — `request_permission` (Default-Delegate:
  unbeantwortet ⇒ Deny) wird dafür also gar nicht angefahren. Sollte der Kern
  die Prüfung nachrüsten, ist der Shim-Haken über die P30-Delegate-Basis
  nachrüstbar (Vermerk in `docs/embedding/06`). Der Pref-Wert wirkt pro
  Dokumentanlage — Neuladen genügt, kein Prozessneustart.
- **Grenzen:** 1. Berechtigungen unanswered (nur relevant, wenn der Kern die
  Spec-Prüfung je aktiviert). 2. arboard bedient Text; Binärformate (Blobs,
  Bilder) sind kernseitig offen (TODO ebendort).
- **Stand:** ✅ umgesetzt (dokumentiert) und getestet.
