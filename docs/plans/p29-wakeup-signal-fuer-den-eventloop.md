# P29 — Wake-up-Signal für den Eventloop (EventLoopWaker statt reinem Takt) ⬜

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** Der Host treibt Servo nur über den Pump-Timer an
  (P4: `servo_webview_animating` + Eingabe-Fenster, sonst Drossel auf
  `SlowPumpMs`). libservo hat aber eine eingebaute Signalisierung:
  `ServoBuilder::event_loop_waker(Box<dyn EventLoopWaker>)`
  (`external/servo/components/servo/servo.rs:1614`) wird von Servo aufgerufen,
  wann immer Arbeit im Eventloop anfällt (Nachrichtenkanäle sind schon jetzt
  mit dem Waker verdrahtet, servo.rs:1042-1049). `Servo::spin_event_loop()` ist
  reines Nichtblock-Polen (`try_recv`, servo.rs:339ff.) — ein Tick zu früh oder
  zu spät kostet also nur Latenz, keine CPU. Der Shim setzt bis heute **keinen
  Waker** (Kommentar rust/src/lib.rs ~2695: „kein eigener EventLoopWaker
  nötig“).
- **Zu korrigierende irrige Annahme der Audit-Notiz:** `spin_event_loop` hat
  kein Timeout-Argument und es gibt kein `handle_requests`; der Shim wartet
  auch nicht „im internen Timeout“ — jeder Tick ist polend. Der Gewinn liegt
  allein in der Latenz beim Übergang Idle→Activity (aktuell bis zu ein
  Slow-Tick) und in der Möglichkeit, den Idle-Takt zu verlängern.
- **Umsetzung:**
  1. Rust: `HostWaker implements EventLoopWaker`; `wake()` setzt eine
     atomare Fahne und wirft eine Win32-Fenstermeldung (`PostMessageW`,
     `WM_APP+<n>`) auf die zuletzt registrierte Host-HWND (die der Shim beim
     Anlegen der Sicht kennt). Neue Exporte `servo_webview_take_wakeup() -> i32`
     (Fahne testen+löschen) und `servo_webview_set_wakeup_hwnd` (nicht nötig,
     wenn die HWND aus dem Create-Vorgang bekannt bleibt) — Schnittstelle beim
     Implementieren nach Aufwand wählen; Ziel: .NET kann im Idle-Takt
     signalisiert werden, ohne zu raten.
  2. .NET: `ServoWebViewControl` fängt die Meldung in `WndProc` und holt den
     Pump-Tick sofort nach; `SlowPumpMs` darf dadurch größer werden (z. B.
     250 ms, Wert beim Testen festlegen), die Latenz sinkt auf Nachrichtenpfad.
  3. Doku: Kapitel 3 (Pump) + `docs/plans/p4`-Querverweis.
- **Betroffene Dateien:** `rust/src/lib.rs` (Waker-Impl, Builder-Kette ~3097,
  Export), `dotnet/ServoWebView/ServoWebViewControl.cs` (WndProc, Takt),
  README-Schalter-/API-Liste, `docs/embedding/03-darstellung-eingabe-und-host-controls.md`.
- **Test:** UI-Test (Hinweis): Stillstand-Fenster, Seite mit später eintreffen-
  der Nachricht o. ä.; Bildaktualisation ohne Verzögerung des Idle-Takts.
- **Stand:** ⬜ geplant.
