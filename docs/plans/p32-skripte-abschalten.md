# P32 — Skripte abschaltbar machen (Schalter `javascript_enabled` und `scripts_blocked`) ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** Bei der Durchsicht fiel auf, dass der Shim angeforderte
  JS-Ausführungen ausnahmslos an libservo weitergibt. **Korrektur gegenüber
  der ersten Audit-Notiz:** die vermutete `UserContentManager`-Prüfung
  `allow_js` **existiert nicht** (in keiner Servo-Revision; Beobachtung
  stammte aus einem anderen Browser-Toolkit). Auch eine
  `dom_javascript_enabled`-Pref fehlt; das in älteren Revisionen existierende
  `SchemeList`-Feld mit `javascript`-Eintrag ist im aktuellen Baum nicht mehr
  vorhanden. **Servo bietet kernseitig keinen JS-Aus-Schalter** — alles ist
  host-seitig zu lösen. Was es gibt: den Delegate-Hook `load_web_resource`
  (P21-Pfad) für Subresource-Lasten, und (nach P30) das
  `request_navigation`-Veto für Navigationen.
- **Umsetzung:**
  1. Export `servo_webview_set_javascript_enabled(handle, 0|1)` + Property
     `ServoWebViewControl.IsJavaScriptEnabled` (Default **an**). Aus:
     `servo_webview_evaluate_js` liefert `0` (keine ID, kein Callback);
     betroffen sind nur **vom Host angeforderte** Auswertungen (P11/P12/
     P13-Brücken laufen weiter, siehe P33 für deren Abschaltung).
  2. Export `servo_webview_set_scripts_blocked(handle, 0|1)` (Default **aus**):
     an = `load_web_resource` beantwortet Netzlasten mit Destination *script*
     mit Abbruch. Der Delegate teilt sich den Schalter (`Rc<Cell<bool>>`) mit
     dem Handle; `.NET`-Properties vererben wie die MIME-Schalter auf Kind-
     Views und werden in `WireWebView` auf frische Handles angewandt.
- **Nachlese (Upstream-Stand 1884f3b2cd8):**
  - `WebResourceLoad::cancel()` **existiert nicht**. Der Weg ist
    `load.intercept(leere WebResourceResponse).cancel()` auf dem
    `InterceptedWebResourceLoad` (`external/servo/components/servo/
    webview_delegate.rs:317`); das ist ein `CancelLoad` und erscheint im
    Script-Thread als Netzfehler („Fetching classic script failed: Load
    cancelled“), also genau wie ein blockierter Request. Ein bloßes Drop ohne
    Eingriff hieße dagegen *durchlassen*.
  - Das angedachte `javascript:`-Veto im `request_navigation` **greift nicht**:
    der Kern löst `javascript:`-Fahrte bereits im Spec-Schritt 20 des
    Script-Threads (`components/script/navigation.rs`, Origin-Check und CSP,
    Auswertung, erst bei Dokument-Treffer `LoadUrl`) — der Embedder wird nie
    gefragt. Im Test ausgeführt und verworfen; der Kommentar im Delegate hält
    die Beobachtung fest.
- **Test (UI, alle vier Läufe am Titelbild abgelesen):**
  - Externes `<script src>` auf blockierter Seite: Titel bleibt ohne dessen
    Markierung, Kern-Log meldet `Load cancelled` ✅
  - Dieselbe Seite ohne Block: Markierung erscheint ✅
  - `SERVO_JS=0`: Host-Roundtrip unterbleibt (kein `M:` im Titel), Seiten-
    skripte laufen ungestört ✅
  - Block an, `location.href = 'javascript:…'`: Ausführung **erfolgt
    trotzdem** (Grenze, dokumentiert) ✅
  - Die Shim-Brücken (Message-Kanal, Metriken) laufen unter dem Skript-Block
    weiter, denn User-Scripts sind keine Netzlasten mit Destination *script*;
    unter dem JS-Schalter ab P33 nicht mehr (erst ab nächster Ladung).
- **Grenzen (bewusst, kein Kern-Hebel):**
  1. Inline-`<script>`-Blöcke und On-Attribute (`onclick=…`) laufen ohne
     Netzlast und sind vom Block nicht erfasst.
  2. `javascript:`-URLs (`location`, `<a href>`) werden kernseitig im
     Script-Thread aufgelöst, ohne den Host zu fragen; nur die CSP des
     Dokuments kann dort blocken. Firefox/Chrome schalten an diesen Stellen
     den ganzen Skript-Kontext ab (Kernel-Pref), das bietet Servos
     Embedder-API nicht.
  3. Worker/SharedWorker tragen Destination *worker*/*sharedworker*, nicht
     *script* — ebenfalls nicht erfasst.
- **Betroffene Dateien:** `rust/src/lib.rs` (Delegate-Feld + Hook, Exporte),
  `dotnet/ServoWebView/NativeServo.cs` + `ServoWebViewControl.cs`
  (Imports/Properties/Vererbung), `example/ServoWebViewExample/MainForm.cs`
  (`SERVO_JS`, `SERVO_SCRIPTS_BLOCKED`), README, `docs/embedding/01` + `05`.
- **Stand:** ✅ umgesetzt und getestet.
