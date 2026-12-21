# P36 — Profil- und TLS-Ergänzungen: cache_directory, certificate_path, host_file ⬜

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
- **Umsetzung:** Drei Exporte im Stil von P18 —
  `servo_webview_set_cache_dir`/`servo_webview_set_certificate_path`/
  `servo_webview_set_host_file` (je: Pfad, wirkt nur vor dem ersten
  `servo_webview_create`, 1 = zu spät/unzulässig), gespeichert in Statiken,
  in `shared_servo()` in die Opts eingesetzt. .NET: drei statische Setter
  (StorageDir analog, siehe bestehende Implementation). Doku: Kapitel 2/5
  (TLS-Abschnitt um certificate_path + Hinweis ignore_certificate_errors
  bewusst nicht exponiert) + Kapitel 6.
- **Betroffene Dateien:** `rust/src/lib.rs`, `dotnet/ServoWebView/ServoWebViewControl.cs`,
  `NativeMethods.txt`, `docs/embedding/01-…` (Export-Tabelle),
  `docs/embedding/02-…`/TLS-Kapitel (Ziffer 5), README-Schalterliste.
- **Test:** Kompakt: Cache-Verschiebung per Dateiablage nachweisbar
  (cache_dir gesetzt → Dateien dort); Zertifikats-/Host-Pfade nur
  Signatur-/Default-Test (funktionale TLS-Tests bleiben P19-Vorbehalt).
- **Stand:** ⬜ geplant.
