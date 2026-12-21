# P19 - Prozess-Exit: keine Hängsleiche im Taskmanager ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Motivation (Nutzerbericht, Dez 2026):** Nach dem Schließen des Fensters
  bleibt `ServoWebViewExample.exe` in der Prozessliste stehen („wenn man in
  den Prozessen nachsieht, ist die Exe noch vorhanden“): Exit-Code 0, alle
  User-Mode-Threads weg, aber voller Working Set — der Prozess hängt in der
  Abschluss-Terminierung fest, `WaitForExit` läuft ins Leere.
- **Diagnose (Messthreads-Harness):** ~50 Threads überleben das Schließen —
  Constellation, ResourceManager, Script, FetchThread, IndexedDB/Cache/
  ClientStorage, WebStorageManager, StyleThreads, SystemFontService,
  MemoryProfiler, tokio-Runtime 0..5, GStreamer-GlobalPool/Appsrc.
  Seiten- und feature-unabhängig (example.com wie zdf.de); das
  `subtlecrypto`-Feature war verdächtigt, ist aber nicht der Auslöser.
- **Ursache (Quellen-Check):** `SHARED_SERVO` war ein thread-lokales
  `OnceCell<Servo>` (P8) — der Slot hält einen **starken** Rc, der nie
  geleert wird. Damit überlebt der Kern (`Servo` = `Rc<ServoInner>`) jedes
  `servo_webview_destroy`, `ServoInner::Drop` (components/servo/servo.rs:978:
  Exit an die Constellation + `while spin_event_loop() {}`) läuft **nie**,
  und die Servo-Threads blockieren beim `ExitProcess` die DLL-Abmeldung.
- **Design:**
  - Shim: Slot wird `RefCell<Option<Servo>>` plus `SERVO_BUILT`-Flag; neuer
    Export `servo_webview_shutdown() -> int` gibt den Anker per `take()`
    frei und lässt ihn außerhalb des TLS-Borrow fallen (der Drop spinnt die
    Eventloop; Exporte, die dabei auflaufen, sollen den Cell nicht belegt
    vorfinden). Ist das letzte Handle schon weg, fällt der Kern genau hier
    und der Exit-Handshake läuft auf dem UI-Thread durch; der Prozess endet
    danach sauber. Idempotent; solange Views leben, ist der Aufruf
    folgenlos. Nach einem Shutdown mit leerem Stand panikt ein neues
    `create` mit klarer Meldung als Fehlercode (Servos globales `Opts`
    verträgt genau ein `build()` pro Prozess — der Prozess ist fertig).
  - .NET: `ServoWebViewControl` zählt statisch die lebenden Handles
    (`_liveHandles`; `create`/`AcceptNewWindow` hoch, `DestroyWebView`
    runter) und ruft beim Übergang auf 0 `servo_webview_shutdown` — ein
    normaler Host (auch das Beispiel) muss dafür nichts tun.
- **Umsetzung und Test (Dez 2026):** Im Harness sind ~50 ms nach
  Fensterschluss sämtliche Servo-Threads weg (nur CLR-/GStreamer-Reste, die
  nachkonvergieren); die Beispiel-App endet jetzt mit `WaitForExit` true und
  Exit-Code 0 und ist in `tasklist` spurlos verschwunden — mit
  `https://example.com` (≈10 s) wie mit `https://www.zdf.de` (Video, ≈14 s).
  Auch die früheren Zombies waren beim nächsten Blick weg (ihre
  festgefahrene Terminierung löste sich mit der neuen DLL-Generation).
- **Grenzen:**
  - Der Shutdown läuft wie alle Exporte auf dem Thread der Handles (UI-
    Thread-Konvention); das `ServoWebViewControl` übernimmt Zähler und Aufruf.
  - Danach ist der Prozess „zu Ende“: neues `create` liefert nur NULL
    (Panic abgefangen), Abhilfe ist ein Prozessneustart.
  - GStreamer-`GlobalPool`/`appsrc0:src` brauchen nach Media-Nutzung
    Sekundenbruchteile; sie blockieren den Exit nicht mehr.
