# P27 — Checkout-Update: Servo main 5ea3cfe82a7 → 482d1b148b1 → 1884f3b2cd8 ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Umsetzung (21.12.2026, dokumentarischer Abschluss):** Der Checkout steht
  inzwischen auf `1884f3b2cd8` (482d1b148b1 + 84 Commits) und der Shim baut und
  testet dagegen (Release-Build fehlerfrei; `p27_smoke.ps1` grün — `page_zoom`
  1.2, `current_url` korrekt; Kernunit `servo_config` 12/12). Der Delta-Check
  über dieses Update ist in [P37](p37-grenzen-nachziehen.md) dokumentiert. Die
  Pufferfrage aus der Vorarbeit klärte sich: im Delta `482d1b148b1..HEAD` mit
  `components/`-Berührung nur **ein** Commit (`e7222571a`), plus winit
  0.30.13→0.30.14; Toolchain unverändert (1.99.1), Stylo-Pin unverändert
  (`d363b07804a`). Die Cursor-Adaption (Bruchstelle 2) entfiel: sie war
  bereits unter `482d1b148b1` erfolgt.

- **Ausgangslage (Stand 16.12.2026):** Unser Pin ist `5ea3cfe82a7` (10.12.,
  prefs-Cookiestore-Commit); upstream main steht bei `482d1b148b1` — 125
  Commits Abstand. Durchgesehen für alle Pfade, an denen der Shim hängt.
- **Gewinn (warum lohnend):**
  - `f414f44ac` ServiceWorker scharfgeschaltet (PWA-/Cache-Seiten laufen erst
    damit), `4c9f271b2`/`d10c00538` natives lazy loading für `<img>`/`<iframe>`,
    `de7fce6e8` `cursor: url(...)` (inkl. `.cur`), `3be6102d6` `<a>` in SVG
    relanded (Sprite-Icons als Links trafbar), `bcaf9e559` `window.close()` für
    noopener-Fenster.
  - Render-Treue: `5860b0cab` synthetisches Oblique, `6aefcb226`
    `FontFaceSet.load()` korrekt, Stylo-Bumps `f16003e2b`/`de6d36dc5`
    (transform-box alle Werte), Layout-Fixes `f34ce03e7` (Input-Zentrierung),
    `90ec579b0`/`b3c022226`/`9dc20c493` (Baselines), `6099a3518` (BFC bei
    writing-mode), `37769378d` (RTL); `af1bf7a38` getrennte Reference-Frames
    für HiDPI-Scale/Pinch (Zoom-Schärfe), `5e71552ec` Scroll-Markierung nur
    noch für Embedder-Events (berührt P3), `70d181a98` Touchmove-Slop.
- **Bruchstellen (Pflichtliste für Schritt 1/2):**
  1. **Stylo-Rev:** servo/Cargo.toml pinnt jetzt `f8f9c17694db…` (war
     `d363b07804a…`); unser `rust/Cargo.toml` (`stylo_static_prefs`) MUSS
     dieselbe Rev tragen, sonst zwei Crate-Instanzen und die Schalter P16
     (`:has()`) / P20 (svg-properties) schreiben ins Leere.
     **Nachsteuerung (22.12.):** Dieser Punkt wurde beim Update selbst
     übersehen (Pin blieb auf `d363b07804a…`, Kern inzwischen `c8875e6aa6c…`)
     und fiel erst über das tagesschau-Fehlerbild auf — Details im
     P20-Dokument. Der Punkt ist jetzt maschinell prüfbar:
     `cargo tree -i stylo_static_prefs` (in `rust/`) muss GENAU einen
     Eintrag mit der Rev aus `servo/Cargo.toml` zeigen; zwei Einträge
     bedeuten stillgelegte Schalter.

  2. **Cursor-API umgebaut** (`de7fce6e8`): flaches `enum Cursor` →
     `Cursor::Named(NamedCursor) | Cursor::Image(CursorId)` + Registry und
     Cleanup-Delegate-Methode; `components/servo/webview_delegate.rs`-Signatur
     bleibt, Typ aber nicht mehr `as u32`-tauglich. Zu treffen: `lib.rs`
     (Delegate Z.~97, C-ABI-Tabelle Z.~3904) und die .NET-Mapping-Tabelle;
     neuer NamedCursor `VerticalText` (`289e36225`) mitzählen, `Image` auf
     Host-Seite als Fallback (Default-Pfeil) bis evt. Custom-Cursor-Brücke.
  3. **Cargo.lock** auf Servos Auflösung nachziehen (u. a. ipc-channel
     0.23.2, brotli, serde-Gruppe, fontsan→crates.io `2ad3e207b`).
  4. README „Versionierung“/Submodule-Pin nachziehen (Pin-Angabe,
     Toolchain: `rust-toolchain.toml` upstream UNVERÄNDERT → 1.99.1 bleibt).
- **Unverändert (unsere Grenzen gelten weiter, Polyfills bleiben an):**
  externes `<use href="datei.svg#id">` (`svgsvgelement.rs` nicht angefasst →
  P23), HLS/`servosrc`-Basis-URI und MediaSource (kein media-Commit im
  Fenster → P25/P26), Shadow-DOM-Slots; usvg-`1.5rem`-Warnungen.
- **Schritte:**
  - **Schritt 1:** Checkout auf `482d1b148b1` (pull; Submodule-Pin mitziehen),
    Stylo-Rev + Cargo.lock in `rust/` angleichen, `rust/build.ps1` —
    Erwartung: Compile-Fehler nur an der Cursor-Stelle.
  - **Schritt 2:** Cursor-Adaption (Shim + `NativeServo.cs`/`ServoWebViewControl`
    Mapping inkl. VerticalText), Doku (README-Schaltertext, `docs/embedding.md`
    Cursor-Abschnitt, dieser Abschnitt).
  - **Schritt 3:** Regressions-Suite: zdf.de-Startseite (Icons + kein #418),
    Heute-Show-Videoseite (P25/P26-Schalter), tagesschau/ardsounds
    (P16/P20-Schalter), `cursor:url`-Testseite, lazy-loading-Seite, eine
    ServiceWorker-Seite, Prozess-Exit (RNG-Shutdown `482d1b148` berührt
    `servo.rs`); Schalter-Befund: welche Polyfills wären jetzt verzichtbar
    (bleiben an, nur dokumentieren).
  - **Abbruchkriterium:** wenn Schritt 1/2 nicht in einem Tag sitzt, bleibt der
    bewährte Pin stehen; Erkenntnisse hier eintragen (⛔ mit Begründung).
- Risiko: mittel — ServiceWorker und fontsan-Shaping sind neue Laufzeitflächen
  (Speicher/Fehlerbilder), und der Cursor-Eingriff ist ABI-sichtbar.
