# Arbeitsregeln für dieses Repo (Menschen und Agenten)

## Unveränderlich: der Servo-Upstream

- Der Quellcode des Servo-Checkouts wird **unter keinen Umständen verändert** —
  keine Patches, keine lokalen Commits, keine Formatierungen, auch nicht in
  seinen Cargo-/Build-Dateien. Das gilt ebenso für die anderen Upstream-Quellen,
  gegen die der Shim baut (z. B. der Stylo-Checkout/Crate, `external/servo`).
- Es werden **keine Issues oder Pull Requests an servo/servo** (oder Stylo etc.)
  gestellt, kommentiert oder per `gh` vorbereitet. Die Upstream-Projekte werden
  bewusst nicht mitangefasst.

**Grund:** Der Shim soll jederzeit gegen einen frischen, unveränderten
Upstream-Baum baubar bleiben; Wartung und Kommunikation der Upstream-Projekte
liegen nicht in diesem Projekt.

Erlaubt und erwünscht ist alles, was der **unveränderte** Baum hergibt:
Cargo-Features des `servo`-Crates aktivieren (z. B. `media-gstreamer`,
`webgpu`, `subtlecrypto`), Prefs/Embedder-API ansprechen, eigene Abhängigkeiten
wie `stylo_static_prefs` auf identischer Rev.

## Konsequenz für Fehlerbilder, die im Servo-Kern entstehen

Reihenfolge der Optionen, immer ohne Servo-Änderung:

1. **Shim-Schalter**, wenn der Kern die Stelle ohnehin prüft (Pref-, Feature-
   oder API-Hebel), analog P16/P17/P20.
2. **Host-Seite**, wenn Servo es nicht kann, aber der Host kann: eigene
   Scrollbars (P3), Mini-DevTools per User-Script (P13), Klick-Korrekturen.
   Ein polyfillartender `servo_webview_add_user_script`-Einsatz muss als solche
   Funktion klar dokumentiert und abschaltbar sein.
3. **Als Grenze dokumentieren**: Kurzpunkt in README „Bekannte Grenzen“ +
   Begründung im Plan-Dokument unter `docs/plans/`, mit der Beobachtung,
   was Firefox/Chrome an der Stelle tun — damit die Entscheidung
   nachvollziehbar bleibt.

## Repo-Konventionen (Kurzform)

- Dokumentation und Antworten auf **Deutsch**.
- Pro Thema ein Dokument in `docs/plans/` (`pXX-…md`); `docs/plans.md` führt
  nur die Status-Tabelle aller Pläne; `CHANGELOG.md` die Wechselhistorie
  (je Plan ein Punkt, beim Abschluss schreiben). Commits im Stil
  `PXX: Plan …` → `PXX Schritt 1: …` → `Schritt 2` → `Schritt 3: Test + Doku`.
- Bei neuen Schaltern: README-Schalterliste, die Export-Tabelle in
  `docs/embedding/01-grundlagen-und-lebenszyklus.md` und das Plan-Dokument
  in `docs/plans/` mitpflegen;
  README „Bekannte Grenzen“ bleibt die Kurzliste mit Links auf die
  Plan-Dokumente (Details dort, nicht im README).
- TEMP-Harnesses (`<repo>\.tmp-*`) sind Arbeitsmittel: nach Abschluss löschen,
  nie committen.
- Build des Shims: `rust/build.ps1` (Release gegen
  `<servo>\target\dependencies\...`); Beispiel-CSP defaultet auf `ShimProfile=release`.
