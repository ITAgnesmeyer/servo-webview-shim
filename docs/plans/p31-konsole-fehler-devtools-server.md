#  — ⬜

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** P13 hat das Mini-DevTools als UserScript-Hook auf
  `console.*` gebaut, weil die Shim-Oberfläche (Baurevision `5ea3cfe82a7`)
  bei der Aufnahme keine nativen Konsolen-/Fehlerkanäle zeigte. Das Audit hat
  zwei übersehene Kanäle gefunden:
  1. `WebViewDelegate::show_console_message(level, message)`
     (`external/servo/components/servo/webview_delegate.rs:1087`) — Servo meldet
     jede Konsolennachricht der Seite nativ (Log-Level-Typ `ConsoleLogLevel`).
  2. `ServoDelegate::notify_error(ServoError)` — Kernel-Fehler (z. B.
     Verbindungsverlust zum Backend), im Shim nirgends behandelt.
  Dazu kommt: libservo hat einen eingebauten DevTools-Server
  (`default_tooling`-Feature, servo.rs). `ServoDelegate::
  notify_devtools_server_started(port, token)` (:26) und
  `request_devtools_connection(AllowOrDenyRequest)` (:29) melden ihn dem Host —
  bisher ungenutzt; externe DevTools-Verbindungen verpuffen damit, weil niemand
  die Anfrage beantwortet.
- **Umsetzung:**
  1. `FrameDelegate::show_console_message` override → neue
     `servo_webview_set_console_callback(level, message)` (Level: 0=Error,
     1=Warn, 2=Info, 3=Log nach `ConsoleLogLevel`-Reihenfolge); die .NET-Seite
     speist sie in das P13-Protokollfenster ein (neben dem UserScript-Zweig,
     Duplikate werden am Text ausgefiltert — beim Test prüfen, ggf. UserScript-
     Hook auf `window.onerror`-Ereignisse beschränken).
  2. `ServoDelegate::notify_error` override → eigene Impl (bisher gar keiner?)
     + `servo_webview_set_error_callback(code, message)`; Rechen:
     ServoError-Varianten als ganzzahliger Code.
  3. DevTools-Server: `request_devtools_connection` beantworten — neuer Export
     `servo_webview_set_devtools_connections_allowed(0|1)` (Default **0** =
     Verbindungen abweisen, Sicherheit) + `servo_webview_devtools_port()`
     (0 = Server nicht gestartet; aus `notify_devtools_server_started` gemerkt).
     Dokumentation: Externes Firefox-DevTools kann bei erlaubten Verbindungen
     auf `localhost:PORT` zugreifen — Ergänzung zu P13 („richtige“ DevTools als
     Alternative).
- **Betroffene Dateien:** `rust/src/lib.rs`, `dotnet/ServoWebView/ServoWebViewControl.cs`,
  README-Schalterliste, `docs/embedding/05-javascript-und-inspektion.md`,
  `docs/plans/p13-mini-devtools.md` (Nachsteuerungs-Abschnitt).
- **Test:** UI-Test (Hinweis): Seite mit `console.warn`/`console.error` →
  Callback-Count im Beispiel-Fenster; DevTools-Port-Export != 0.
- **Stand:** ⬜ geplant; erste Implementierung (Konsole) folgt als Schritt 1.
