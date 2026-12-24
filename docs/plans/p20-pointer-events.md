# P20 - `pointer-events` für ARD-/tagesschau-Bedienelemente ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Motivation (Nutzerbericht, Dez 2026):** Auf tagesschau.de reagiert der
  Video-Player auf Klicks in die untere Bedienleiste „als hätte man irgendwo in
  dem Videobereich geklickt“ — die Knöpfe (Play/Pause, Lautstärke, …) bekommen
  den Mauszeiger nie ab.
- **Diagnose (ClickLab-Repro, Dez 2026):** Kleinst-Repro mit der
  Player-Struktur (Footer `pointer-events: none`, darin Knöpfe
  `pointer-events: all`, wie beim ARD-Player im Hauptdokument): Shim-Klick auf
  den Knopf trifft dort `DIV#videoB` statt `BUTTON#btnB`;
  `getComputedStyle(knopf).pointerEvents` liefert `none` obwohl inline `all`
  steht. Chromium macht an derselben Stelle `pe=all` draus und trifft den
  Knopf.
- **Ursache (Quellen-Check):** `pointer-events: all` (und `visible*`, `fill`,
  `stroke`, …) sind die **SVG-Werte** des Eigentums. In Stylo sind sie an die
  statische Pref `layout.css.svg-properties.enabled` geknüpft
  (`style/values/specified/ui.rs`: `#[parse(condition =
  "svg_pointer_events_enabled")]`; Pref-Default `false` in
  `stylo_static_prefs/preferences.toml`, gecko = `true`). Ohne die Pref
  schlägt der Parse der Declaration fehl, sie fällt weg, und der **geerbte**
  Wert kommt durch — vom `none`-Footer also `none`. Servos Hit-Test
  (`components/layout/display_list/hit_test.rs`: `pointer_events ==
  PointerEvents::None -> false`) blendet das Fragment dann komplett aus, der
  Klick geht durch den Footer hindurch auf das Video dahinter. Dass Servo
  Mouse-Events zu `pointerdown`/`pointerup` normal weiterreicht, war vorher
  schon geprüft (komponente `script`: `document_event_handler.rs`).
- **Design:** analog P16s `:has()`-Schalter — die Pref ist kein Feld von Servos
  `Preferences` und damit auch dem generischen P17-Schalter unerreichbar:
  - Shim: `servo_webview_set_svg_properties(int) -> int` schreibt
    `stylo_static_prefs::set_pref!("layout.css.svg-properties.enabled", …)`
    (identische Git-Rev wie servo/Cargo.toml, Cargo eint die Crate-Instanz);
    wirkt ab dem nächsten Stylesheet-Parse, geladene Seiten brauchen Reload.
  - .NET: `ServoWebViewControl.CssSvgPropertiesEnabled` (prozessweit); das
    Beispiel setzt sie **per Default an** (Gecko-Verhalten, Web-Kompat),
    `SERVO_CSS_SVG=0` schaltet ab.
- **Umsetzung und Test (Dez 2026):** Release-Shim neu gebaut; ClickLab
  (WinForms-Harness mit Pump, Selector-Klicks und Capture-Logger) fährt die
  Variante B des Repros ohne Schalter auf `DIV#videoB` laufen, mit Schalter auf
  `BUTTON#btnB`; A und C bleiben unverändert. Auf der echten Seite
  (`tagesschau.de/video/video-…`) trifft der Klick in die Mitte des
  48×48-Knopfs `.ardplayer-button-playpause` ohne Schalter
  `VIDEO.ardplayer-mediacanvas` (gemeldetes Verhalten, `pe` berechnet `none`),
  mit Schalter `BUTTON.ardplayer-button-playpause` (`pe: all`). Belege:
  Chromium macht am Repro `pe=all` und trifft den Knopf; die Server-Auslieferung
  ist UA-unabhängig identisch. Nebenbefund fürs Harness: der Player erscheint
  im Shim nur, wenn auch die Beispiel-Defaults `:has()` und
  IntersectionObserver gesetzt sind (P16) — sonst bricht das Seiten-Skript
  vorher ab bzw. initialisiert das Control-Layout nie.
- **Grenzen:** Der Schalter aktiviert nicht nur die `pointer-events`-SVG-Werte,
  sondern Stylos ganze SVG-Eigenschaftsgruppe (`fill`, `stroke`, …) — wie in
  Gecko/Chrome standardmäßig an. Reine SVG-Rendering-Unterschiede sind danach
  eher Erwartungshaltung als Risiko; theoretisch kann eine Seite, die auf Servos
  `false`-Default gebaut hat, anders aussehen.
- **Nachtrag (22.12., nachts): Schalter write-void durch Stylo-Pin-Drift.**
  Der Nutzerbericht „Player-Knöpfe reagieren nicht, jeder Klick zählt wie ins
  Videobild" war exakt das Ausfallbild dieses Schalters — nur dass er diesmal
  nicht aus war, sondern **ins Leere schrieb**: `rust/Cargo.toml` pinnte weiter
  Stylo `d363b07804a…`, der Kern (seit P27s Update auf `1884f3b2cd8`) baute
  gegen `c8875e6aa6c…`. Cargo legte damit zwei `stylo_static_prefs`-Crate-
  Instanzen an (Cargo.lock wies beide aus); das `set_pref!` des Sharters traf
  das Atomic, das der Stil-Code nicht liest — `:has()` (P16) und
  `pointer-events` (P20) waren stillgelegt, ohne dass irgendetwas fehlschlug.
  Fix: Pin auf `c8875e6aa6c…` gezogen; `cargo tree -i stylo_static_prefs`
  zeigt jetzt eine Instanz, an der beide Zweige (`servo-config` und Shim)
  hängen. Verifiziert im Beispiel (maximiert, echte Maus): Mute-Klick in der
  Bedienleiste stumm schalten, ohne das Wiedergabe pausiert; Vollbild-Knopf
  rein/raus; Play/Pause im 10-s-Schritt. Firefox/Chrome kennen die Falle
  nicht, weil sie Pref und Parser im selben Crate tragen.
- **Nachtrag 2 (24.12.): dieselbe Falle, zweiter Auftritt.** Ein weiteres
  Checkout-Update (Kern-Rev `231ee85f106…`) ließ den Pin wieder driften —
  gleicher Nutzerbericht, gleicher write-void. Pin erneut gezogen; damit das
  nie wieder unbemerkt passiert, prüft `rust/build.ps1` jetzt bei jedem Build
  die Pin-Identität und bricht ab (Drift-Wache). Details in
  [p44-stylo-pin-drift-abermals.md](p44-stylo-pin-drift-abermals.md).
