# P24 - `aspect-ratio` an nicht-ersetzten Boxen: ZDF-Rumpf kollabiert (Nutzerbericht Dez 2026) ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Symptom (Nutzerbericht):** Nach P23 ist das ZDF-Logo samt Icons sichtbar,
  „aber 90 % der Seite fehlen“ — unter dem Header nur dunkle Fläche. DOM-Probe
  im Control (45 s Lauf, zdf.de): 245 Bilder alle geladen (`imgBroken:0`),
  149 `h2/h3`, aber `docH` nur 4478 statt ~9500; Screenshot-Zeilentakt:
  fast der ganze View einfärbig (29/144 Inhaltszeilen).
- **Ursache (CSS-Quelle + DOM-Höhenkette + Kleinst-Repro, Pixelanalyse):**
  ZDF baut jede Teaser-Karte als `picture{height:auto;
  aspect-ratio:var(--ratio-desktop)} > img{position:absolute;inset:0;
  height:100%}`. Die Höhenkette im laufenden Dokument zeigt genau dort
  `rectH:0` (`PICTURE … ar:"16 / 9" => rectH 0`, Eltern-`div` 608 px hoch) —
  alle Teaser-Container kollabieren auf Höhe 0, die Karte ist weg, der Rest
  des Rumpfs rückt nach oben unter den Header. Servo unterstützt
  `aspect-ratio` an **nicht-ersetzten** Boxen erst seit upstream `a2c0d684`
  (24.11.2026, „Add experimental aspect-ratio support for non-replaced
  boxes“) und hinter der Pref `layout_css_aspect_ratio_enabled`
  (`components/layout/style_ext.rs` ~1040: `pref!(…)`; Default **aus**,
  `components/config/prefs.rs`). Ohne diese Pref gilt die Eigenschaft nur für
  ersetzte Boxen (Bild/Video) — Browser mit vollem Support (Edge/Chromium,
  Gecko) zeigen die Seiten deshalb korrekt. Kleinst-Repro aus fünf Mischungen
  (Kasten, `var()`-Ratio, absolut gesetztes Kind, Flex-Kind, `picture` in
  absolutem Container): aus liefert nur die inhalts-getriebene Box Höhe
  (Ratio-abhängig 1/5), an alle fünf mit 100 px bei 400 px Breite und Ratio
  4/1.
- **Einordnung:** Shim-Schalter (AGENTS-Reihenfolge 1) — der unveränderte
  Servo-Bau prüft die Pref an genau dieser Stelle; `servo_webview_set_pref`
  (P17) kann sie seit heute auch generisch setzen. Für einen dokumentierten,
  typfesten Hebel wie P16 gibt es zusätzlich einen dedizierten Export.
- **Umsetzung (Dez 2026):**
  - **Schritt 1 (Rust):** prozessweite Statik `ASPECT_RATIO_ENABLED` +
    Export `servo_webview_set_aspect_ratio(1|0)`; Startpfad über die
    Builder-Preferences in `shared_servo()`, Laufzeitpfad über
    `Servo::set_preference`; `sync_flag_statics` hält den generischen
    P17-Weg konsistent.
  - **Schritt 2 (.NET + Beispiel):** `NativeServo.servo_webview_set_aspect_ratio`
    (P/Invoke) und statische Property
    `ServoWebViewControl.CssAspectRatioEnabled`; Beispiel defaultet **an**
    (wie Gecko/Chromium-Verhalten), `SERVO_ASPECT_RATIO=0` schaltet ab.
  - **Schritt 3 (Test + Doku):** s. Abschnittsende.
- **Belege (Dez 2026, Control-Harness, DLL-Stand 16.12.):**
  - zdf.de A/B am laufenden Dokument: aus `docH:4478` mit kollabierten
    Höhenketten (`PICTURE ar:16/9 => rectH:0`), an `docH:9551`,
    Höhenkette leer (`chain:[]`), 144/159 Ratio-Boxen mit Höhe.
  - Pixeldichte des View-Schusses (Zeilen mit ≥10 % Nicht-Grundfarbe):
    aus 29/144, an 137/144 Inhaltszeilen — die gemeldeten „90 % fehlen“ sind
    damit nachgestellt und behoben.
  - Kleinst-Repro `ar.html` (5 Fälle) durch die Shim-DLL: aus 1/5, an 5/5
    Ratio-Boxen gerendert (Spalten-Farbscan: grün/rot/blau/gelb/orange
    je 100 px hoch).
  - Regression: ard.de unverändert (`docH:2885`, keine kollabierten Ketten,
    16 Ratio-Nutzungen neutral); de.wikipedia.org ohne Ratio-Nutzung
    unverändert. heise.de ist als Maßzahl unbrauchbar, weil dort im Harness
    der DSGVO-Dialog offen steht (docH wird von der Überlagerung dominiert) —
    kein Hinweis auf einen aspect-ratio-Effekt.
- **Grenzen:** Die Pref markiert bei Servo Unfertiges (upstream-Klassifikation
  „experimental“); Feinheiten der Spec (z. B. `min/max`-Interaktion in
  Flex-Containern) kann der neue Pfad noch falsch machen — deshalb
  abschaltbar. Prefs werden bei Dokumentanlage bzw. Layout gelesen, ohne
  Cargo-Feature immer einkompiliert; bestehende Seiten brauchen ein
  Neuladen. Ältere Shim-Builds (Servo-Checkout vor 24.11.2026) kennen die
  Pref nicht; dort wirkt der generische P17-Weg mit Rückgabe `1`
  (Name unbekannt), der dedizierte Export folgtlos.
  Nachlese (Dez 2026, Nutzerbericht „Bilder nach Resize weg“): Ein
  Kind-`<img>` mit `height:100%` in einer per `aspect-ratio` bestimmten Box
  löst die Prozenthöhe zu „auto“ (natürliche Größe) statt zur Boxhöhe auf —
  Kleinst-Repro: Box 902×387, `img` 902×507; mit Aspect AUS identisch zur
  Referenz, reiner Breitenwechsel ohne Ratio-Box korrekt (984→554,
  904→509). Genau diese Kante zeigt auf zdf.de die Überlappung nach Resize;
  als Unfertigkeit der neuen Pref dokumentiert.
