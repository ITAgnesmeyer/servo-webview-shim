# P9 — CI ⏸ (langfristig zurückgestellt; Repo-Seite vorbereitet)

> Übersicht und Legende: [plans.md](../plans.md)

> **Zurückstellung (21.12.2026):** Auf Wunsch langfristig ⏸ — Erstellung von
> `ci.yml` und Anbindung erst nach **manueller Freigabe**, wenn die
> grundlegenden Punkte (offene Pläne P27/P28/P31, Checkout-Stand) abgearbeitet
> sind. Der vorbereitete Stand bleibt unverändert gültig.

- war „ready, untested" mit `.github/workflows/ci.yml` (Windows-Job:
  Servo-Checkout auf Pin via Junction, `target/`-Cache, `build.ps1`,
  `dotnet build`; Umsetzung Commit `c942a88`) — zurückgezogen, weil der
  nötige Servo-Checkout nicht im Repo lag und der Job so nie hätte bauen
  können (Commit `11d43bc`).
- Repo-Seite jetzt vorbereitet (Variante A, Commit `90b6ed5`): Servo liegt
  als Git-Submodule `external/servo` im Repo, festgenagelt auf Pin
  `5ea3cfe82a7` (Arbeitsbaum ohne `tests/wpt` per Sparse); `build.ps1`,
  csproj und Beispiel-App fallen automatisch auf den Submodule zurück, und
  `build.ps1` legt die Cargo-Junction `..\servo` selbst an, wenn der Pfad
  frei ist. Ein `actions/checkout` mit Submodules + Build-Job wäre damit
  sofort möglich.
- Bewusst noch nicht getan: die `ci.yml` selbst (Auftrag des Nutzers) — und
  vor dem Erstanlegen lohnt das Design von `target/`-Cache und
  Warmhalte-Schedule, weil ein Kaltstart praktisch ganz Servo baute.
