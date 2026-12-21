# P36 — Profil-/TLS-Ergänzungen: cache_directory, certificate_path, host_file ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** P18 hat nur `Opts.storage_directory` über einen Vor-dem-
  ersten-Create-Schalter (`servo_webview_set_storage_dir`, rust/src/lib.rs:3622)
  erreichbar gemacht. Die Nachbarn in `Opts` (`external/servo/components/
  config/opts.rs:71-83`) sind ungenutzt: `cache_directory` (HTTP-Cache — ohne
  Angabe landet er nicht beim Profilordner), `certificate_path` (eigene
  Root-Zertifikate, Ergänzung zu P19-Umgebungshebeln) und `host_file`
  (eigene Namensauflösungs-Tabelle; wirkt wie eine hosts-Datei, nützlich für
  Werbeblock/Offline-Test). `ignore_certificate_errors` existiert ebenfalls,
  wird aber **nicht** exponiert (Sicherheit) — nur dokumentieren.
- **Umsetzung:**
  1. Rust: drei Exporte im Stil von P18 — `servo_webview_set_cache_dir`,
     `servo_webview_set_certificate_path`, `servo_webview_set_host_file`
     (Statiken `CACHE_DIR`/`CERT_PATH`/`HOST_FILE`; geteilter Prüfer
     `set_opt_path`: Verzeichnisse werden wie bei P18 sofort angelegt, bei
     Datei-Feldern prüft der Export auf Existenz, weil der Kern eine
     fehlende Datei stillschweigend ignorieren würde
     (`resource_thread.rs:103 ff.`, `net/hosts.rs:21`)). `shared_servo()`
     füllt jetzt alle vier Opts-Felder (nur die gesetzten) — ohne Aufrufe
     gilt weiterhin exakt das Opts-Default.
  2. .NET: `CacheDirectory`/`CertificatePath`/`HostFile` +
     `TrySet…`-Varianten analog `StorageDirectory`; Imports in
     `NativeServo.cs` (kein `NativeMethods.txt` — die Exporte sind manuell
     gebunden, Muster wie P18).
  3. Beispiel: `SERVO_CACHE_DIR`, `SERVO_CERT_FILE`, `SERVO_HOST_FILE`
     (ungesetzt = Servo-Default).
- **Nachlese:** Der Disk-Cache hängt zusätzlich an der Pref
  `network_http_disk_cache_enabled` (Default **aus**, `config/prefs.rs:635`);
  ohne sie wird das Cache-Verzeichnis nur angelegt, aber nie beschrieben.
  Beschrieben wird bei Verdrängung aus dem (kleinen, 5000-Byte-)
  Memory-Cache; servoshells ergänzendes `store_http_cache_to_disk` beim
  Herunterfahren ruft der Shim nicht auf — bei Kill bleiben die letzten
  Einträge im Memory-Anteil. Die Beispiele-Titelzeile zeigt bei langsamem
  Seitenempfang kurz nur den Basis-Titel (kein Fehlerbild).
- **Betroffene Dateien:** `rust/src/lib.rs`, `dotnet/ServoWebView/NativeServo.cs`,
  `dotnet/ServoWebView/ServoWebViewControl.cs`, `example/ServoWebViewExample/Program.cs`,
  `docs/embedding/01` (Export-Tabelle), `02` (TLS-Abschnitt), `06`
  (neues Kapitel), README-Schalterliste.
- **Test:** Funktional: `SERVO_CACHE_DIR` + `SERVO_PREF=network_http_disk_cache_enabled=true`,
  Fahrt auf `https://servo.org/` → `cache.sqlite3` (+`-shm`/`-wal`) im Zielord,
  nicht im Profil (`cache_directory` hat Vorrang vor dem Temp-Pfad,
  `servo.rs:1127`). Signaturen (Returncodes über P/Invoke-sonde):
  cache_dir neu `0` (+ Ordner angelegt), NULL/leer `1`; cert/host fehlende
  Datei `2`, vorhandene Datei `0`. Regression: https + Brücke + Titel ok.
- **Grenzen:** 1. Zertifikats-/hosts-Wirkung ist nur signaturgetestet
  (funktionale TLS-Tests bleiben P19-Vorbehalt). 2. `HOST_FILE`-Variable hat
  kernseitig Vorrang; der Export prüft sie nicht. 3. Disk-Cache braucht die
  o. g. Pref. 4. `ignore_certificate_errors` bewusst nicht exponiert.
- **Stand:** ✅ umgesetzt und getestet.
