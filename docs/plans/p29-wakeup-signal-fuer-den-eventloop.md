# P29 — Wake-up-Signal für den Eventloop (EventLoopWaker statt reinem Takt) ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** Der Host treibt Servo nur über den Pump-Timer an
  (P4: `servo_webview_animating` + Eingabe-Fenster, sonst Drossel auf
  `SlowPumpMs`). libservo hat aber eine eingebaute Signalisierung:
  `ServoBuilder::event_loop_waker(Box<dyn EventLoopWaker>)`
  (`../servo/components/servo/servo.rs:1689`) wird von Servo aufgerufen,
  wann immer Arbeit im Eventloop anfällt (Nachrichtenkanäle sind schon jetzt
  mit dem Waker verdrahtet). `Servo::spin_event_loop()` ist reines
  Nichtblock-Polen (`try_recv`) — ein Tick zu früh oder zu spät kostet also
  nur Latenz, keine CPU. Der Shim setzte bis dahin **keinen Waker**.
- **Zu korrigierende irrige Annahme der Audit-Notiz:** `spin_event_loop` hat
  kein Timeout-Argument und es gibt kein `handle_requests`; der Shim wartet
  auch nicht „im internen Timeout“ — jeder Tick ist polend. Der Gewinn liegt
  allein in der Latenz beim Übergang Idle→Activity (aktuell bis zu ein
  Slow-Tick) und in der Möglichkeit, den Idle-Takt zu verlängern.
- **Umsetzung:**
   1. Rust: `HostWaker` implementiert `EventLoopWaker`; `wake()` setzt eine
      atomare prozess-globale Fahne (`WAKE_PENDING`) und weckt einen eigenen
      Dispatcher-Thread (`servo-webview-wake`, beim ersten Signal per `Once`
      gestartet), der von dort — auf jedes Signal, also mindestens-einmal —
      `PostMessageW(HWND, WM_APP+29, 0, 0)` auf das zuletzt registrierte
      Host-HWND (`WAKE_HWND`, beim `create`/Kind-Anlage gesetzt; totes HWND =
      Meldung verworfen, Timer-Netz greift) wirft. Das Posten liegt bewusst
      nicht in `wake()` selbst: `wake()` kann auf Servo-Threads bei
      gehaltenen Internalocks auflaufen, und ein Win32k-Call unter fremdem
      Lock neben dem `paint`/`present`-Win32k-Pfad des Hosts ist die
      klassische Sperrreihenfolge-Falle. Der Dispatcher hält keine
      Engine-Locks; `wake()` bleibt lock- und syscall-frei. Mehrere Wakes
      laufen zu wenigen Ticks zusammen, keiner darf verloren gehen; eine
      Leerlauf-Seite erzeugt praktisch keine Signale. Das `pump` löscht die
      Fahne vor dem Spin. Ein Export: `servo_webview_take_wakeup() -> i32`
      (testen+löschen, für Hosts ohne Meldungs-Fang). Ursprünglich war Dedup
      nur beim false-true-Übergang geplant; die mindestens-einmal-Fassung ist
      die bewusste Simple.
   2. .NET: `ServoWebViewControl` fängt `WM_APP+29` (0x41D) im `WndProc` und
      holt den Pump-Tick sofort nach (PumpTick prüft Handle/modale Schleife);
      `SlowPumpMs` von 60 auf **250 ms** angehoben — der Takt ist damit nur
      noch Sicherheitsnetz, Latenz läuft über den Nachrichtenpfad.
   3. Doku: Kapitel 3 (neuer Abschnitt „Wake-up-Signal“) + Export-Tabelle in
      Kapitel 1 + `p4`-Querverweis + README-Grenze.
- **Abweichungen vom Plan:** Kein zweiter Export `servo_webview_set_wakeup_hwnd`
  — die HWND ist aus `create`/`from_request` bekannt und wird dort
  registriert; bei Handle-Neuerzeugung (WinForms-Rebuild) läuft wieder
  `create`, die Registrierung erneuert sich also von selbst. Die
  WM_APP-Nummer ist fest 29 (0x0400+29).
- **Betroffene Dateien:** `rust/src/lib.rs` (Waker-Impl, Dispatcher-Thread,
  Builder-Kette, Exporte), `dotnet/ServoWebView/NativeServo.cs`,
  `dotnet/ServoWebView/ServoWebViewControl.cs` (WndProc, Takt),
  `docs/embedding/01-…` (Export-Tabelle), `docs/embedding/03-…`
  (Pump/Wake), README-Grenze, `docs/plans/p4`-Verweis.
- **Test:** UI-Test (21.12.2026): Idle-Seite mit `setTimeout(…,4000)` ändert
  Titel und DOM; der Host-Titel wechselt **~15–20 ms** nach dem Feuer des
  Seiten-Timers (vorher: bis zu ein Idle-Tick; Poll-Puffer inklusive). Endserie
  (21.12.2026, ruhige Maschine, Titel-Fernzugriff ohne Log-Umleitung): vier
  Läufe `setInterval(…,500)` je 6 s mit sauberem Durchlauf 0, 1, 2, …, 11
  (12 Events, kein Versatz); Selbstnachprogrammierung mit
  `setTimeout(…,300)`: 32 Events in 10 s (erwartet ~33, Drift < 1 %).
  P30-Regression (Link-Klick per UIA): Navigation A→B, Titel
  `…V:10 L:1 B` ✓. Serien am selben Nachmittag, die zuvor „eingefroren“
  wirkten (Titel bleibt bei 0), waren Messartefakte des Test-Harness —
  siehe Grenze 2; der Kern lief durchgehend korrekt.
- **Grenze 1 (Design):** Der Waker ist prozess-global (ein Servo-Kern,
  §„Mehrere WebViews“): die Meldung geht ans zuletzt angelegte Fenster;
  dort reicht der Tick für alle Views (geteilter Eventloop), die anderen
  laufen weiter auf ihrem Takt/Netz.
- **Grenze 2 (Betrieb, kein Shim-Fehler):** Zwei Beobachtungen aus dem
  Nachmittags-Testbetrieb haben sich als Messartefakte der Testumgebung
  herausgestellt: (a) vergessene PowerShell-Busy-Loops hungerten die
  Maschine aus; (b) ein `RUST_LOG`-Trace, dessen stderr in eine nicht
  entleerte Pipe umgeleitet war, blockierte beim Log-Schreiben den
  schreibenden Servo-Thread — die Seite wirkte eingefroren (Timer stehen,
  Klick holt nach), obwohl Engine und Host gesund waren. Merksatz für
  Embedder: Log-Ausgaben des Kerns sind synchron; eine volle Pipe stoppt
  den schreibenden Thread — Umleitungen sind fortlaufend zu lesen.
  Firefox/Chrome zeigen den Zustand nicht, weil sie ihren Eventloop selbst
  treiben und kein Host-Takt-Sicherheitsnetz benötigen.
- **Nachtrag (21.12., abends): weißes Fenster ohne frischen Frame.** Im
  Live-Betrieb (tagesschau.de) fiel auf den Abendaufbauten auf: Nach
  Fenster-Klicks — Aktivieren, Überlappen — blieb die Seite weiß stehen, die
  Player-Knöpfe schienen „mit der Maus nicht erreichbar". Die Klicks kamen
  längst in der Seite an; nur war nichts Sichtbares neu gemalt worden, bis die
  nächste echte Änderung (F12, Video-Tick) einen frischen Frame meldete.
  Lücke: `pump` malt und präsentiert nur bei gemeldetem frischem Frame
  (`frame_ready`) — validierte der Fenster-Manager ohne neuen Servo-Frame
  (pausierendes Video, statische Seite), blieb der weiß gelöschte Hintergrund
  sichtbar. Auf lebenden Seiten überspielt der nächste echte Frame die
  Invalidation sofort, deshalb fiel es dort nie auf; in ruhigen Szenen
  (P4-Drossel ohnehin ohne Maltakt) heilte nichts nach. Behoben ohne
  Servo-Änderung: neuer Export
  `servo_webview_repaint` (malt und präsentiert den Stand der WebRender-Szene
  zwangsweise); `ServoWebViewControl` ruft ihn in `WM_PAINT` nach der
  Default-Bearbeitung — damit heilt jede Invalidation selbst. Das Beispiel
  startet zentriert (`StartPosition = CenterScreen`), was die Wiederholtests
  unabhängig von der Fenster-Kaskade macht. Verifikation: Überlappen mit
  anderem Fenster, Klicks auf Pause-/Stummschalt-Knopf — Inhalt bleibt
  sichtbar, Buttons reagieren (Nutzer-Livetest und UIA-Serien, 22:46-Build).
- **Nachtrag (22.12., nachts): Ursprungsfehlerbild verifiziert.** Der
  Nutzerbericht „Player-Knöpfe reagieren nicht, Re-Play nach Video-Wechsel
  klemmt" (samt Messung „Videobild steht, Media-Clock läuft") wurde mit
  echtem Mauszeiger nachgestellt: Video-Artikel abspielen, pausieren,
  weiterlaufen lassen, Wechsel zu zweitem Artikel und zurück, jeweils Re-Play.
  Erfasst wurden `currentTime` (Sonden-Eval im Dokument) und fortlaufende
  MD5-Hashes der Video-Bildregion. In allen drei Wiedergabephasen wechselten
  die Bild-Hashes binnen <1 s — auch während der Mauszeiger stillstand — und
  die Uhr lief in Echtzeit; das Einfrieren trat nicht mehr auf. Die alte
  Messung erklärte sich aus dem Zustand vor dem vorherigen Nachtrag (kein
  Repaint ohne frischen Frame) und aus unzuverlässigen Messkanälen
  (`PostMessage`-Klicks ohne vorherige Fenster-Aktivierung, Auswerte-Ergebnisse
  über den Titel, Capture-Region neben dem Video). Kein Handlungsbedarf über
  die obige Reparatur hinaus.
- **Stand:** ✅ abgeschlossen am 21.12.2026 (Nachträge eingeschlossen).
