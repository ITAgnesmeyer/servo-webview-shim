# P44 — tagesschau-Player: „Knöpfe nicht erreichbar“, zweiter Stylo-Pin-Drift (und die Frame-Frage)

Status: ✅ fertig (Fix-Commit `2dca179`, Doku im direkt folgenden Commit dieses Plans)

## Nutzerbericht (24.12.2026)

Auf tagesschau.de seien die Video-Player-Bedienelemente „mit der Maus nicht
erreichbar“ — die Bedienleiste wird gezeichnet (−10 s / Pause / +10 s /
Lautstärke / Info / Teilen / ⋮), aber Klicks treffen sie nicht. Fraue des
Nutzers: „Müssen wir Frame-Handling einbauen?“ — Verdacht: der Player lebe in
einem Iframe, dessen Eingaben wir nicht durchreichen.

Das Ausfallbild ist wortgleich zu P20 („Das hatten wir jetzt schon öfters“)
und dem Repaint-Bild aus P29. Beide waren abschließend gelöst — naheliegend
also, dass etwas davon zurückgekommen ist.

## Diagnose (Sonden-Harness, JS in der echten View)

Ein TEMP-Harness (WinForms-Form + `ServoWebViewControl`, `EvaluateJavaScriptAsync`
mit vier Sonden) lief gegen `https://www.tagesschau.de/video/video-1706178.html`:

- **Iframe-Sonde:** `iframeCount` 0 → nach Wiedergabestart 1, aber das eine
  Iframe ist ein Cross-Origin-Tracker (`cdn-gl.nmrodam.com`) mit Rect 0×0.
  **Der Player liegt vollständig im Hauptdokument** — die Frame-Hypothese ist
  damit widerlegt.
- **pointer-events-Kette:** die Knöpfe melden `computedStyle.pointerEvents:
  "none"` mit der Ahnenkette `BUTTON:none ← DIV:none ← DIV:none ← DIV:auto …`
  — exakt das P20-Bild: das `pointer-events: all` des Knopfs (SVG-Wert!) wird
  ignoriert, `none` von oben geerbt. `elementFromPoint` in der Knopfmitte
  trifft `VIDEO.ardplayer-mediacanvas`.
- **Klassen-Sonde:** setzt man `ardplayer-show-controls` von Hand, kippt
  `pointer-events` auf `"all"` — die Regeln selbst wirken also, es fehlt nur
  der Wert des SVG-Zweigs.
- **After-Click-Kette:** echtes `mousemove` (PostMessage) über dem Video zählt
  in der Seite an, die Klasse kommt von allein, ein Klick auf die
  Play/Pause-Mitte pausiert das Video. Der Maussteuerzug ist intakt.

## Befund: Pin-Drift — die P20-Nachtrag-Falle, zweiter Auftritt

`cargo tree -i stylo_static_prefs` meldete **„ambiguous“**: zwei Instanzen der
Crate im Graph. Der Servo-Checkout war inzwischen auf main `91b6a64324c`
(Pendel-Rev `231ee85f106…`), der Pin in `rust/Cargo.toml` stammte noch von der
P20-Reparatur auf die alte Core-Rev `c8875e6aa6c…`. Damit schrieb das
Shim-`set_pref!` für `layout.css.svg-properties.enabled` auf das Atomic der
**eigenen** Crate-Instanz, Stylos `pref!`-Reads lasen die Core-Instanz
(Default false) — der Schalter war faktisch aus, ohne dass irgendwo ein
Fehler fiel. Genau die im P20-Nachtrag beschriebene Falle, durch ein normales
Checkout-Update erneut zugeschlagen.

**Frame-Handling braucht es dafür nicht** — die Frage ist mit der Iframe-Sonde
endgültig beantwortet (Spieler im Hauptdokument, ein unsichtbarer
0×0-Tracker-Iframe ändert an der Eingabe nichts).

## Fix

1. `rust/Cargo.toml`: Pin von `stylo_static_prefs` auf `231ee85f106…` gezogen
   (identisch zu `servo/Cargo.toml`); `cargo tree -i stylo_static_prefs` zeigt
   jetzt **eine** Instanz.
2. `rust/build.ps1`: **Drift-Wache** — vor dem Build werden die
   `stylo_static_prefs`-Rev in `rust/Cargo.toml` und in Servos root-`Cargo.toml`
   verglichen; bei Ungleichheit bricht der Build mit Hinweis ab. Damit kann
   der Zustand „Schalter wirken ins Leere“ nicht mehr unbemerkt aus einem
   Checkout-Update überleben (P16-`:has()`- und P20-`pointer-events`-Schalter
   hängen an derselben Identität).

## Verifikation

- Harness nach dem Fix: mousemove → `show-controls` kommt von allein, Klick auf
  (379,689) pausiert das Video (`paused: true`), Trefferkette korrekt.
- Beispiel-App (UIA, echte Mauspfade): Play/Pause-Knopf der Bedienleiste
  schaltet ⏸→▶ (Laufton hält), Zahnrad öffnet ein Menü, Video-Klick startet,
  `PageDown` scrollt. Hinweis für spätere Automatisierungen: ein `ui_click`
  meldet das Fenster, das physisch traf — zunächst landeten alle Klicks auf
  einem „OpenCode“-Fenster über der App; erst `activate` + Klick-Protokoll
  prüfen ließ. Kein App-Fehler.

## Nebenbefunde (nicht Ursache, nicht Grenzwert)

- Das Einstellungs-Menü des Players öffnet, wird aber als einfarbige Fläche
  ohne Einträge gezeichnet — eigener Styling-/Renderbefund, bei Bedarf als
  Folgebericht behandeln.
- `WM_MOUSEWHEEL` landet laut Befund nicht an der Seite, wenn die Leiste den
  Fokus hält — Scrollen klappte per Tastatur/Scrollbar; für echtes
  Mausrad-Scrollen wäre der Fokusweg (`Control.CanSelect`) noch zu prüfen.
  Bislang kein Nutzerbericht, hier nur notiert.

## Antworten auf die Nutzerfragen

- **Frame-Handling einbauen?** Nein. Der Player ist im Hauptdokument; die
  unerreichbaren Knöpfe kamen vom toten pointer-events-Schalter (Pin-Drift),
  nicht von fehlender Iframe-Durchreichung.
- **„Das hatten wir doch schon öfter?“** Ja — P20 und P29 waren zwei andere
  Ursachen desselben Symptoms. Diesmal war es erneut der im P20-Nachtrag
  dokumentierte Pin, dessen Drift jetzt durch die Drift-Wache in `build.ps1`
  dauerhaft ausgeschlossen ist.

## Commits

- `c1` — `P44 Schritt 1: Stylo-Pin auf Core-Rev ziehen + Drift-Wache in build.ps1`
- `c2` — `P44 Schritt 2: Test + Doku (Plan, plans.md, CHANGELOG)`
