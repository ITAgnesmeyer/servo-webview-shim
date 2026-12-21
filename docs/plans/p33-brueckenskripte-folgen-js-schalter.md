# P33 — Brückenskripte folgen dem JavaScript-Schalter ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** Die Shim-Brücken (P12-Kanal, P13-DevTools, P21-MIME-
  Vorabruf, P24-AR-Marker, P25/P26-HLS-Helfer) werden als `UserScript`s pro
  Sicht über den `UserContentManager` registriert und liefen bisher immer —
  auch nach `servo_webview_set_javascript_enabled(0)` (P32 Teil 1). User-
  Scripts sind in libservo **nicht** an eine Kern-Pref gekoppelt (es gibt
  keine; siehe P32-Audit). Der Manager ist aber öffentlich erreichbar:
  `UserContentManager::add_script`/`remove_script`
  (`external/servo/components/servo/user_content_manager.rs:34/43`). Damit
  ist die Abschaltung host-seitig sauber machbar.
- **Umsetzung:**
  1. `Assembly.start` baut die Brücken jetzt als `Vec<Rc<UserScript>>`
     (`bridges`) und trägt sie über diese Liste ein; das `Rc` wandert mit ins
     Handle (`ServoWebView.bridge_scripts`).
  2. `servo_webview_set_javascript_enabled` entfernt beim Umschalten **erst
     immer** alle Brücken per `remove_script` und setzt sie bei `1` in
     Ruhe-Reihenfolge per `add_script` wieder. Das Entfernen-zuerst ist
     Absicht: upstream ist `add` ein `push` und `remove` ein `retain` über
     die Skript-Id (`components/constellation/constellation.rs:1607`), so
     können bei beliebigem Schalter-Hin-und-Her keine Duplikate entstehen.
  3. Die .NET-Seite brauchte keinen neuen Export — `IsJavaScriptEnabled`
     (P32) steuert alles; nur die Doku-Texte wurden angepasst.
- **Nachlese:** `remove_script` akzeptiert ein `Rc<UserScript>` und nutzt nur
  dessen Id (`user_script.id()`), darum genügt das gehaltene `Rc`; geklonte
  Skripte behalten die Id (Felddaten-Klon). Die Skriptliste friert die
  Constellation pro Pipeline ein — Änderung wirkt **ab der nächsten Ladung**;
  im offenen Dokument installierte Hooks bleiben stehen (kein Kern-Hebel für
  Retrospektive). Die Start-URL ist davon nicht betroffen: der Shim wendet
  den Schalter in `WireWebView` vor der ersten Fahrt an, die Meldungen laufen
  vor der Pipeline-Anlage auf.
- **Betroffene Dateien:** `rust/src/lib.rs` (Liste + Umschaltlogik),
  `dotnet/ServoWebView/ServoWebViewControl.cs` (nur Doku-Text),
  `docs/embedding/01` + `05`, README.
- **Test (UI, am Titelbild abgelesen):** Sonde
  `document.title = window.chrome ? 'BR' : 'NOBR'` —
  Default: `M:{echo…} BR` (Brücke da, Roundtrip läuft); `SERVO_JS=0`: `NOBR`
  ohne `M:` (Brücke vor der ersten Ladung abgehängt, Host-Eval abgelehnt),
  das Seiten-Skript der Sonde selbst lief natürlich weiter. ✅
- **Grenzen:** 1. Wirkt erst ab nächster Ladung (Snapshot, oben).
  2. Wirtsskripte aus `servo_webview_add_user_script` folgen dem Schalter
    nicht — die verwaltet der Host selbst (er hat die Ids).
- **Stand:** ✅ umgesetzt und getestet.
