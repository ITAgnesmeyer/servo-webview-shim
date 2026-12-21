# P10 — ServoWebViewControl als eigenes Projekt → NuGet-Paket ⏸ (langfristig zurückgestellt)

> Übersicht und Legende: [plans.md](../plans.md)

> **Zurückstellung (21.12.2026):** Auf Wunsch langfristig ⏸ — die offenen
> NuGet-Schritte (Größen-Entscheidung, GStreamer-Versorgung, Feed/CI) werden
> erst nach **manueller Freigabe** wieder aufgenommen, wenn die grundlegenden
> Punkte (offene Pläne P27/P28/P31, Checkout-Stand) abgearbeitet sind. Die
> Aufteilung in das Bibliotheksprojekt bleibt erfolgt und gültig.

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
