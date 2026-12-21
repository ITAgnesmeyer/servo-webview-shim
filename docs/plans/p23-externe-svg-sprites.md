# P23 - Externe SVG-Sprites: fehlende Icons/Buttons auf zdf.de (Nutzerbericht Dez 2026) ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Symptom:** Auf www.zdf.de fehlen in ServoWebViewExample Buttons
  (Suche/Menü/Play-Icons), die Edge zeigt; die Seite wirkt sonst geladen.
  Headless-Nachlauf gegen www.zdf.de (Dec 2026): KEINE JS-Fehler mehr, wenn die
  Schalter aus P16/P20 gelten (im Beispiel Standard) — ohne IO-Schalter stirbt
  ZDFs Bootstrap-Chunk mit `ReferenceError: IntersectionObserver is not defined`
  (`_next/static/chunks/3bpvr9a8-ntnk.js`), mit Schalter läuft alles durch.
  CSS-Restfälle (`:has()`-Regeln, `pointer-events:all`) werden von den
  P16/P20-Schaltern abgedeckt. usvg-Meldungen `Failed to parse
  width/height value: '1.5rem'` (56x) begleiten das Icon-Rasterizing.
- **Ursache (Quellen-Check + Kleinst-Repro mit Pixelanalyse):** ZDF (wie weitere
  ARD-Seiten) zeichnet seine Icons als Inline-SVG mit `<use>` auf eine
  **Sprite-Datei**: `<use href="/_next/static/media/mediathek-monochrome-icons-sprite…svg#leftMagnifyingGlass">`
  (92 Vorkommen im HTML der Startseite, alle Navigations-/Icon-Buttons).
  Servo serialisiert jedes Inline-SVG für die Rasterung und löst dabei in
  `components/script/dom/svg/svgsvgelement.rs` (`process_single_use_element`)
  nur `<use>`-hrefs als Gleichdokument-Fragment auf (`strip_prefix("#")`);
  externe Ziele bleiben als `use` stehen, und usvg
  (`components/net/image_cache.rs`) lädt extern gar nichts => nichts wird
  gezeichnet. Kleinst-Repro (`<use href="#g1">` gegen
  `<use href="sprite.svg#g2">`, servoshell --headless --output + Pixelzählung):
  Gleichdokument-Referenz färbt 40000 px, Sprite-Referenz 0 px. Edge zeichnet
  beides.
- **Einordnung:** Kein Schalter hilft: `layout.css.svg-properties.enabled` (P20)
  betrifft nur pointer-events/fill/stroke-Eigenschaften, nicht die
  Referenzauflösung; keine Servo-Pref steuert externes `<use>`.
- **Machbarkeit des Polyfills gesichert (Dez 2026, Drei-Test-Repro):**
  1. `<use href="#id">` auf ein per JS ergänztes `<defs>` im selben Dokument
    wird gerendert (Pixeltest: 40 000 px blau vs. 0 px bei externem Ziel).
  2. Servo invalidiert den SVG-Raster-Cache bei `children_changed` und
    `attribute_mutated` am `<svg>`-Element
    (`components/script/dom/svg/svgsvgelement.rs:253-322`) — ein nachträglich
    angehängtes `<defs>` löst also Neu-Serialisierung inkl.
    `process_use_elements` aus, auch nach dem ersten Paint.
  3. Randbefund Headless: `fetch()` von einer `file://`-Seite aus wird
    abgelehnt (Pixeltest rot); für HTTPS-Seiten wie zdf.de irrelevant, und der
    Host pumpt Frames ohnehin weiter (kein Screenshot-Timing-Problem).
- **Optionen (nach AGENTS.md, ohne Servo-Änderung):**
  1. **Host-Seite: Polyfill per `servo_webview_add_user_script`** — ein
    User-Script scannt (MutationObserver + initial) `<use href="datei.svg#id">`
    mit Gleichursprung-Ziel, holt die Sprite per `fetch`, kopiert das
    referenzierte Element in ein `<defs>` des Dokuments und schreibt den href
    auf das neue Gleichdokument-Fragment um — genau der Pfad, den Servo
    unterstützt. Als Polyfill klar zu dokumentieren und abschaltbar
    (analog `SERVO_CSS_HAS=0`). Grenzen: Cross-Origin-Sprites (Sicherheits-
    vorlage), Timing (UMschreiben muss vor der Rasterisierung landen; nach
    DOM-Change invalidiert Servo das SVG-Element neu), Shadow-DOM-Traversierung.
  2. Als Grenze dokumentieren (README) — mit dem Vermerk, dass Chromium
    externe `<use>`-Referenzen nativ auflöst.
- **Umsetzung (Dez 2026, Variante 1):** Option 1 gebaut; Option 2 entfällt als
  alleinige Dokumentation, die Grenze bleibt aber mit ihren Restfällen stehen.
  - **Schritt 1 (Shim):** UserScript `SVG_SPRITE_SCRIPT` in `rust/src/lib.rs`
    (Direkt-DOM, `importNode`, `fetch`): beim Anlegen einer View wird es in
    deren `UserContentManager` eingetragen, wenn der prozessweite Schalter
    `servo_webview_set_svg_sprite(1|0)` (Export, AtomicBool) steht. Es stellt
    jedes Sprite-Ziel in ein `<defs>` **desselben SVGs** (von Servo übersprin-
    gener Zielcontainer-Wechsel so vermieden); bei Kollision mit einer seitenei-
    genen ID wird die Kopie `servo-shim-N-…` umbenannt, `href` (und ein vorhan-
    denes `xlink:href`) auf das neue Fragment umgeschrieben, und ein Bump-
    Attribut am `<svg>` löst die Neu-Rasterisierung auch dann aus, wenn das
    `<defs>` schon bestand. Nachträgliche DOM-Änderungen erfasst ein Muta-
    tionObserver; verarbeitete `use` tragen `data-servo-shim-sprite` als
    Marker gegen Doppelverarbeitung; nur gleichursprüngliche http/https-Ziele,
    CSP-blockierte `fetch` laufen ins Leere.
  - **Schritt 2 (.NET + Beispiel):** `NativeServo.servo_webview_set_svg_sprite`
    (P/Invoke) und statische Property `ServoWebViewControl.SvgSpriteInli-
    ningEnabled` (Semantik: Stand pro View-Erzeugung, nicht pro Dokument);
    Beispiel defaultet **an**, `SERVO_SVG_SPRITE=0` aus.
  - **Schritt 3 (Test + Doku):** lokaler http-Test (Polyfill-Code als Inline-
    Script, `sprite.svg#g2` vom Server): 40 000 px blau, auch für das per
    `setTimeout` nachträglich eingefügte Icon (MutationObserver-Pfad). A/B am
    Control gegen http-Testseite: aus `stillExternal:3`/`marked:0`, an
    `fragHref:3`/`marked:3`. Live zdf.de mit Polyfill: `ran:true`, 91 `use`
    (alle extern im HTML) → `marked:91`, `fragHref:91`, `stillExternal:0`,
    91 Shim-`<defs>`; Screenshot-Diff der View-Kopfzeile: 123 901 helle
    Pixel (Icons auf dunklem Grund) vs. 44 155 ohne Polyfill.
- **Nachsteuerung (Nutzerbericht: „Uncaught Minified React error #418“ beim
  Laden von zdf.de im DevTools-Log, Dez 2026):** Die Startseite ist eine
  Next.js-App (App-Router, Flugdaten-Marker `self.__next_f` im HTML), und
  Reacts Hydration vergleicht Server-HTML mit Client-Render. Liegt da unser
  Sprite-Rewrite schon in den von React gerenderten `<svg>`-Bäumen, zählt
  das ergänzte `<defs>` als Struktur-Unterschied: React meldet #418
  („server rendered HTML didn't match the client“; Prod-Build,
  `_next/static/chunks/…:32`) und verwirft den Server-Baum. Ob man in die
  Welle läuft, ist Netzwerk-/Cache-Glück — im Default-Profil einmal
  beobachtet, in sieben folgenden Läufen nicht mehr; reproduzieren ließ
  sich der Fehler nicht zuverlässig, der Mechanik-Nachweis aber schon:
  - Variante „Kopien in zentralem, verstecktem Sprites-`<svg>` außerhalb
    jeder React-Box; im Baum nur `href`/MarkerAttribute“: **kein #418
    mehr**, selbst wenn der Rewrite vor der Hydration landet —
    Attribut-Diffs toleriert React im Prod-Build, keine Struktur-Diffs.
    Aber: Servo löst `use href="#id"` nur auf, wenn die Ziel-Defs im
    selben `<svg>`-Wurzelbaum sitzen (Quelle: `process_single_use_
    element`; Bildbefund: Logo/Spiel-Button/Lupe bleiben leer) — Variante
    tot, die `defs` müssen in die React-Box.
  - Variante „DOM-Eingriff wie bisher, aber Erstdurchsuchung und Observer
    erst ~5 s nach `load`“: **kein #418, Icons sichtbar** (Screenshot).
- **Umsetzung der Nachsteuerung:** Das Script prüft beim
  `DOMContentLoaded`, ob die Seite nach React-Hydration aussieht
  (`__NEXT_DATA__`-Global oder -Script, `self.__next_f`-Inline-Skripte,
  `data-reactroot`, `window.next`); nur dann beginnt es verzögert
  (`load` + 5 s, Obergrenze 15 s, falls `load` nie feuert), sonst wie
  bisher sofort zur Durchsuchung. Damit wartet keine nicht-Reaktive Seite
  länger auf Icons, und Reaktive bekommen die `defs` erst, nachdem die
  Hydrationswelle gelaufen ist. Nachweis mit dem Shim selbst (kein
  Host-Injektionspfad), `SERVO_SVG_SPRITE` an: warmes Default-Profil und
  frisches Profil, je ein Lauf von 25 s — kein Fehler, 95 `use`
  umgeschrieben, Erstumsetzung bei ~7,3–7,8 s (`load` bei ~2,3–2,8 s +
  5 s), Screenshots mit Logo/Spiel-Button/Lupe wie bisher.
  Restrisiko (Grenze): spät hydratisierte Grenzen (Interaktion triggert
  Hydration einer noch nicht verglichenen Box) können weiterhin #418
  auslösen; sichtbar ist der Fall nur im Log, der Baum regeneriert sich
  clientseitig wie bisher.
- **Grenzen:** Cross-Origin-Sprites (Sicherheitsvorlage, bewusst nicht umsetz-
  bar ohne Proxy im Host), Shadow-DOM (kein Zugriff auf `<use>` in Slots),
  CSP-seitig blockierte `fetch`; bestehende Views behalten ihren Stand zur
  Erzeugung (UCM-Snapshot). usvg-Fallback `ImageLoadersFailed` zählt zu den
  Grenzen — eine eigene Raster-Routine ist bewusst nicht gebaut (Wartungs-
  last). Chromium löst externe `<use>` nativ auf, Gecko ebenso.
- **Nachzug 21.12.2026 (P37, Kern `1884f3b2cd8`):** SVG-Pfade (`components/svg`,
  `script/dom/svg`) sind seit `482d1b148b1` **unverändert**; `svguseelement.rs`
  enthält nach wie vor keine `href`-Auflösung (Referenzen löst allein
  `process_use_elements` im `<svg>`-Element, gleichdokument-intern). Die Grenze
  hält — an der Strategie (Polyfill an, Restfälle dokumentiert) ändert sich
  nichts.
- **Doku:** README (Schalter + Grenze auf „umgesetzt“), `docs/embedding.md`
  (Export-Tabelle + Abschnitt „Web-Kompatibilität“; dabei fehlende Zeile zu
  `set_svg_properties` aus P20 nachgetragen).
