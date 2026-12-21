#  — ⬜

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** Die Shim-Brücken (P12-Kanal, P13-DevTools, P21-MIME-
  Vorabruf, P24-AR-Marker, P25/P26-HLS-Helfer) werden als `UserScript`s pro
  Sicht über den `UserContentManager` registriert und liefen bisher immer —
  auch nach `servo_webview_set_javascript_enabled(0)` (P32 Teil 1). User-
  Scripts sind in libservo **nicht** an eine Kern-Pref gekoppelt (es gibt
  keine; siehe P32-Audit). Der Manager ist aber öffentlich erreichbar:
  `WebView::user_content_manager() -> Option<Rc<UserContentManager>>`
  (`external/servo/components/servo/webview.rs:744`), mit
  `add_script`/`remove_script` (`user_content_manager.rs:34/43`). Damit ist
  die Abschaltung host-seitig sauber machbar.
- **Umsetzung:** Die beim Anlegen erzeugten `Rc<UserScript>` aller Brücken
  werden pro Sicht in einer Liste gehalten. Beim Umschalten des
  JavaScript-Schalters (Export aus P32) auf aus: `remove_script` für alle
  registrierten Brücken; auf an: `add_script`. Grenzhinweis in der Doku:
  Die Änderung wirkt erst zur nächsten Ladung — im offenen Dokument
  installierte Hooks bleiben dort stehen (kein Kern-Hebel für Retroscope).
- **Betroffene Dateien:** `rust/src/lib.rs` (Speicherung + Umschaltlogik),
  `docs/embedding/05-javascript-und-inspektion.md`.
- **Test:** UI-Test (Hinweis): Schalter aus + Neuladen → `window.__shim*`
  -Objekte der Brücken fehlen; Schalter an + Neuladen → wieder da.
- **Stand:** ⬜ wartet auf P32 Teil 1 (gleiche Schalterstelle).
