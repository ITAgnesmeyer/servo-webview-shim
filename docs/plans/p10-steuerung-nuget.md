# P10 — ServoWebViewControl als eigenes Projekt → NuGet-Paket 🟨

> Übersicht und Legende: [plans.md](../plans.md)

- Aufteilung umgesetzt: `ServoWebViewControl.cs`, `NativeServo.cs` und
  `NativeScrollBar.cs` leben im eigenen Bibliotheksprojekt `dotnet/ServoWebView/`
  (Namespace `ServoWebView`, `internal`-Kapselung der Bindungen beibehalten);
  die Beispiel-App nutzt es per `ProjectReference`, die neue Solution
  `servo-webview-shim.slnx` (Repo-Wurzel) baut beide. Umsetzung: Commit
  `7fa1f0a`.
- Für das NuGet-Paket (`PackageId ServoWebView`, MPL-2.0-Metadaten sind schon
  vormarkiert; `dotnet pack` läuft) stehen noch aus:
  - native `servo_webview_shim.dll` als Runtime-Asset (`runtimes/win-x64/native/`)
    mitgeben — Entscheidung nötig, denn sie ist ~113 MB: direkt im Paket
    (nuget.org erlaubt das, ist aber schwer) vs. separater
    Download/Release-Asset + `ServoWebView.Native`-Metapaket;
  - GStreamer-Runtime bei Laufzeit-Versorgung (README-Abschnitt oder
    eigenes Verteil-Paket);
  - Packaging-Test in CI (paketieren + Install in Frisch-Projekt), Feed-Wahl
    (nuget.org vs. GitHub Packages), Versionierung zusammen mit dem Shim-ABI.
