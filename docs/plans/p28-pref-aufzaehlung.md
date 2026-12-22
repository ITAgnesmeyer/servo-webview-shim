# P28 — Pref-Aufzählung: alle Schalter der servoshell-Config auslesbar und setzbar ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** servoshells Config-Seite (`resources/resource_protocol/config.html`)
  zeigt jede Servo-Pref mit Name, Typ, aktuellem Wert und Default. Der Shim
  deckt diese Menge seit P17 bereits dem *Namen* nach ab
  (`servo_webview_set_pref` / `servo_webview_get_pref` / `servo_webview_pref_exists`
  bzw. `ServoWebViewControl.SetPreference`/`GetPreference`/`PreferenceExists`) —
  es fehlt nur die **Auffindbarkeit**: ohne Aufzählung muss der Host die
  Feldnamen kennen. Die Seite selbst einzubetten fällt aus zwei Gründen aus:
  das `resource:`-Protokoll ist servoshell-Port-Code (in libservo nicht
  vorhanden, `ports/servoshell/protocols/`), und `navigator.servo` ist per
  WebIDL-Gate `Func="ServoInternals::is_servo_internal"` gesperrt
  (`components/script_bindings/webidls/ServoInternals.webidl`,
  `components/script/dom/servointernals.rs` — sichtbar nur für `about:memory`,
  von Protokollhandler-Lockern als `privileged_paths()` angemeldete URLs oder
  die Pref `expose_servointernals_globally`, die die API **allen** Webseiten
  zeigen würde — genau das wollen wir nicht).
- **Ziel:** Hostseitige Equivalent zur Config-Seite: aufzählbar, typfest,
  mit Default — ohne Sicherheitsabwägung, ohne Pflege eines
  Property-Katalogs (die Liste synchronisiert sich automatisch mit dem
  Checkout, passt also zu P27).
  - **Nachtrag 21.12.2026 (P37-Delta-Check `482d1b148b1..HEAD`):** Genau **ein**
    neuer Feldschalter ist im Fenster dazugekommen:
    `layout.css.math-properties.enabled` (in `components/config/prefs.rs` per
    `stylo_static_prefs::set_pref!` an Stylo weitergereicht, Default `false`,
    MathML-Kern) — die angestrebte Aufzählung über `all_fields()` erfasst ihn
    automatisch. An den Grenzpfaden (MSE, Clipboard, `stop_load`, Animationen,
    `paint_with_damage`, DevTools) hat das Update dagegen nichts geändert.
- **Was der Kern liefert (verifiziert, ohne Servo-Änderung):**
  - `Preferences::all_fields()` (macro-generiert,
    `components/config/macro/lib.rs:99`) = genau die Liste aus
    `preferenceList()`;
  - `Preferences::type_of(name)` nutzt der Shim für `set_pref` schon intern;
  - Defaults wie in `DefaultPreferenceValue` (`servointernals.rs`):
    `Preferences::default().get_value(name)`.
- **Bruchstellen/Grenzen (bewusst):**
  - **Stylos statische Prefs** (`layout.css.has-selector.enabled`,
    `layout.css.svg-properties.enabled`) sind keine Felder von Servos
    `Preferences` — Aufzählung endet an dieser Grenze; sie bleiben bei den
    Spezial-Exporten P16/P20 (die Config-Seite von servoshell zeigt sie
    genauso nicht).
  - Servo-**Opts** (DevTools-Port u. ä.) sind keine Prefs — wie gehabt.
  - „wirkt bei Start vs. wirkt live“ ist aus dem Kern nicht maschinenlesbar
    abfragbar; für unsere dokumentierten Schalter gilt die bekannte
    Timing-Tabelle (README-Schalterliste, `docs/embedding.md`).
- **Schritte:**
  - **Schritt 1 (Rust):** Exporte
    `servo_webview_pref_count() -> i32`,
    `servo_webview_pref_name(index, buf, buf_len) -> int`,
    `servo_webview_pref_type(name, buf, buf_len) -> int` und
    `servo_webview_pref_default(name, buf, buf_len) -> int`
    (Rückgabe-Konventionen wie `servo_webview_get_pref`: `0` OK, `1`
    ungültig, `2` Puffer zu klein, `3` interner Fehler; Array-Werte bei
    Default wie beim Current-Wert als `3`); Name/Typ aus denselben guards
    wie `set_pref` (`exists`/`type_of` + `catch_unwind`).
  - **Schritt 2 (.NET + Beispiel):** P/Invokes + Komfortseite auf
    `ServoWebViewControl`: statisch `PreferenceNames()` (Enumerable),
    `GetPreferenceType(name)`, `GetPreferenceDefault(name)`; Beispiel:
    Dump aller Namen/Werte/Defaults auf Wunsch (z. B. `SERVO_PREF_DUMP=1`
    in die Console) als Nachweis.
  - **Schritt 3 (Test + Doku):** gegen den laufenden Pin: Anzahl > 0,
    Roundtrip Name→Typ→Wert→Default, bekanntes Feld
    (`layout_css_aspect_ratio_enabled`) mit erwartetem Typ `Bool`;
    README-Schaltertext zu P17 erweitern, `docs/embedding.md`
    (Export-Tabelle + Pref-Abschnitt), dieser Abschnitt ✅.
- **Abbruchkriterium:** keins — rein additive, nur lesende Exporte.
- Risiko: gering — keine neuen Servo-APIs jenseits der P17-Muster, kein
  ABI-Bruch, alles processweite Lesezugriffe auf dieselbe Static.
- **Umsetzung (22.12.2026, alle drei Schritte):**
  - Rust: `servo_webview_pref_count`/`_pref_name`/`_pref_type`/
    `_pref_default` (lib.rs, direkt nach `pref_exists`); Name/Typ hinter
    denselben Guards wie `set_pref` (`exists`/`type_of` + `catch_unwind`,
    auch `all_fields` selbst ist gefangen), Puffer-Helper geteilt.
  - .NET: die vier P/Invokes in `NativeServo.cs`; Komfortseite in
    `ServoWebViewControl`: `PreferenceCount()`, `PreferenceNames()`
    (lazily), `GetPreferenceName(index)`, `GetPreferenceType(name)`,
    `GetPreferenceDefault(name)`; die geteilte Pufferlogik steckt im neuen
    `PrefRead`-Helper, den `GetPreference` jetzt mitbenutzt.
  - Beispiel: `SERVO_PREF_DUMP=1` schreibt vor dem ersten Fenster eine
    Zeile pro Feld (`name | typ | aktuell | default`) nach stderr
    (182 Zeilen am aktuellen Pin) — Nachweis, dass auch die
    `SERVO_PREF`-Startliste sichtbar wird.
  - Test gegen den laufenden Pin (`1884f3b2cd8`): 181 Felder, alle
    eindeutig, Index-/Namensfehler rc 1 (auch NULL), Zwergpuffer rc 2,
    Roundtrip Name→Typ→aktuell→Default über alle Felder ohne Panik;
    `layout_css_aspect_ratio_enabled` → `bool`, default `false`;
    `shell_background_color_rgba` → Typ `[f64; 4]`, Wert rc 3 (wie
    `get_pref`); Dump mit `SERVO_PREF=dom_webgpu_enabled=true`: aktuell
    `true`, default `false` — Startliste und Defaultquelle sauber
    getrennt. Typ-Verteilung: 119 bool, 34 u64, 18 String, 5 f64, 4 i64,
    1 Array.
  - Grenzen (wie geplant): die Stylo-Schalter (P16/P20) sind keine Felder
    und fehlen hier wie auf servoshells Config-Seite; „wirkt bei Start vs.
    wirkt live“ ist nicht maschinenlesbar (Timing-Tabelle in README/06);
    die Reihenfolge ist innerhalb eines Checkouts stabil, kann über
    Checkouts wandern.
- **Nachtrag (22.12.2026) — interaktiver Prefs-Dialog im Beispiel:** der
  Wunsch war, die Aufzählung nicht nur zu dumpen, sondern auch zum Setzen
  zu benutzen. Das Beispiel bekommt dafür `PrefsForm` (nur die
  P28-Komfortmethoden, kein neuer Export): ListView `Name|Typ|aktuell|
  default` über alle Felder, Filterfeld (Name oder Typ, Entf leert),
  Doppelklick/Enter auf eine Zeile öffnet den Setzen-Dialog mit
  Name/Typ/Default als Kontext und vorbelegtem aktuelle Wert; Menü
  „Werte neu lesen“ (Komplett-Neulesen), „Wert setzen…“, „auf Default
  zurück“; die Statusleiste meldet jede Änderung samt
  Neuladen-Hinweis (F5). Aufgerufen wird der Dialog mit **F2** über
  `MainForm.ProcessCmdKey` (greift auch bei Fokus in der View; F12 bleibt
  DevTools). Gleich mit drin: anwendungsweiter Fehlerabfang in
  `Program.cs` (`ThreadException` + `AppDomain.UnhandledException` →
  stderr + Rückmeldung) — ohne ihn war ein UI-Baukastenfehler
  (`Keys.Return` als `ShortcutKeys`) nur an einem Absturz erkennbar.
  Verifiziert per UI-Automation gegen die laufende App: F2 öffnet, Liste
  zeigt 181 Zeilen mit vier Spalten, Filter „webgpu“ → 2 Zeilen (Status
  „2 von 181“), Doppelklick/Enter → „Pref setzen“ (Vorbelegung = aktuell),
  Setzen false↔true in der Liste bestätigt, X lässt den Wert unverändert,
  ein `bool`-Wert auf ein `u64`-Feld wird typfest abgewiesen,
  „auf Default zurück“ und „Werte neu lesen“ wirken; Nebenbefund:
  String-Prefs nehmen beliebiges Roh-Textgut an (Typ ist dort ja
  `alloc::string::String`) — Setzen ist so generisch wie geplant.
