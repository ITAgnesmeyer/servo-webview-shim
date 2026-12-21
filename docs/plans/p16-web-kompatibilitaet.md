# P16 - Web-Kompatibilität: IndexedDB, `:has()` und IntersectionObserver ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Machbarkeit geklärt (Dez 2026, Quellen-Check):** Zwei gemeldete Lücken
  (tagesschau.de: `SyntaxError: 'a:has(>.header__logo)' is an invalid
  selector`; ardsounds.de: `Unable to use indexed DB`):
  - `:has()`: Stylo hat `:has()` vollständig (Parser-Variante `Has` +
    `relative_selector.rs`, Invalidation-Flags; Servos Layout-Elemente
    implementieren `has_selector_flags` u. a.). Gate ist aber **Stylos
    statische Pref `layout.css.has-selector.enabled`** (Standard `false`,
    stylo_static_prefs/preferences.toml:43), und Servos Brücke in
    `components/config/prefs.rs` (set(), Zeilen 50–95) mappt diesen Key
    **nicht** — in Servos Preferences gibt es kein Feld dazu,
    `set_preference` kommt also nicht dran. Der Shim kann die statische Pref
    selbst schreiben: direkte Abhängigkeit auf `stylo_static_prefs` (git,
    identische Rev wie in servo/Cargo.toml) — Cargo eint die Crate-Instanz,
    das `set_pref!`-Macro (macro_export) schreibt auf dasselbe prozessweite
    `AtomicBool`. Der Selektor-Parser prüft die Pref bei jedem Parse
    (`style/servo/selector_parser.rs:605`); Servos Parse-Cache speichert nur
    Erfolge, ein Umschalten wirkt also ab dem nächsten Parse.
  - IndexedDB: Komplett implementiert — DOM-Seite
    (`components/script/dom/indexeddb`: IDBFactory … IDBTransaction),
    Backend (`components/storage/indexeddb` mit SQLite-Engine, rusqlite ist
    unbedingte Abhängigkeit, kein Cargo-Feature-Gate). Es fehlt nur Servos
    Pref `dom_indexeddb_enabled` (Standard `false`): das WebIDL-Attribut
    `window.indexedDB` ist mit `[Pref="dom_indexeddb_enabled"]` gegatet
    (dann nicht exponiert), und `obtain_storage_key` versagt ebenfalls
    (globalscope.rs:387). Genau das Zwei-Pfade-Muster von P15
    (Builder-Preferences + `set_preference`), nur ohne Feature-Ebene.
    Daten landen ohne `storage_directory`-Opt im temporären Datenverzeichnis
    (`DataDirectory::temporary_with_fallback`, servo.rs:1092).
  - Ardsounds' `Cookie not found` ist eine Meldung der Token-Bibliothek der
    Seite (warn, nicht fatal); tödlich fürs Laden ist das IndexedDB-Fehlschlagen.
  - **Nachtrag (Live-Test ardsounds):** Nach IndexedDB + `:has()` bleibt als
    dritter Blocker `IntersectionObserver is not defined` (Next.js-Pfade
    der Seite crashen damit in einen "Application error"-Bildschirm). Auch
    das ist bei Servo fertig implementiert (`components/script/dom/
    intersectionobserver/`, Layout-Anbindung in `layout_impl.rs`) und nur
    per Pref `dom_intersection_observer_enabled` (Standard `false`)
    ausgeblendet — dasselbe Ein-Pref-Muster wie IndexedDB.
  - **Fund für später:** Servos `Preferences::default()` blendet etliche
    weitere implementierte APIs per Pref aus (`dom_web_animations_enabled`,
    `dom_webgl2_enabled`, `layout_css_container_queries_enabled`,
    `layout_css_backdrop_filter_enabled`, `dom_fontface_enabled`,
    `dom_adoptedstylesheet_enabled`, `dom_sanitizer_enabled`,
    `viewport_meta_enabled`, …). Bewusst NICHT pauschal angeschaltet: Servo
    gategt damit unfertige Features, pauschales Aktivieren droht Rendering-
    Regressionen. Kandidat für ein späteres P17 (generischer Pref-Schalter).
- **Design:**
  - Shim: prozessweite Exports (ohne Handle, analog
    `servo_webview_set_webgpu`):
    - `servo_webview_set_indexeddb(int) -> int`: statische Variable
      `INDEXEDDB_ENABLED` für den Startpfad (Builder-Preferences in
      `shared_servo()`) + `Servo::set_preference("dom_indexeddb_enabled",
      Bool)` für den Laufzeitpfad.
    - `servo_webview_set_has_selector(int) -> int`: Aufruf von
      `stylo_static_prefs::set_pref!("layout.css.has-selector.enabled", …)`;
      wirkt ab dem nächsten Selektor-Parse (kein Build-Pfad nötig —
      Atomics sind jederzeit gültig). Cargo.toml: neue Git-Dependency
      `stylo_static_prefs` mit demselben Rev-String wie servo/Cargo.toml,
      mit Sync-Hinweis im Kommentar.
    - `servo_webview_set_intersection_observer(int) -> int`: wie IndexedDB
      (Statik `IO_ENABLED` + Builder-Pref
      `dom_intersection_observer_enabled` + `set_preference`); ergänzt im
      Nachtrag, damit ardsounds.de durchstartet.
  - .NET: statische Properties `ServoWebViewControl.IndexedDbEnabled`,
    `ServoWebViewControl.CssHasSelectorEnabled` und
    `ServoWebViewControl.IntersectionObserverEnabled` (alle prozessweit,
    Standard `false` wie Servos Defaults); Bindungen in `NativeServo`.
    Beispiel: setzt **alle per Default an** (die gemeldeten Seiten sollen es
    zeigen), abschaltbar über `SERVO_INDEXEDDB=0` / `SERVO_CSS_HAS=0` /
    `SERVO_IO=0`.
- **Schritte:**
  1. Shim: Cargo-Dependency, Statik + zwei Exports, Builder-Pref;
     `rust/build.ps1`; Code-Commit. (fertig)
  2. .NET: Bindungen, Properties, Beispiel-Defaults; Code-Commit. (fertig)
  2b. Shim + .NET: IntersectionObserver-Schalter (Nachtrag, Pattern wie
     IndexedDB); je ein Code-Commit.
  3. Test + Doku: Rauchtests (Eval-Proben: `indexedDB.open`+`put` ->
     `IDB-OK`/Fehler; `querySelector('p:has(>b)')` -> `HAS-OK`;
     `new IntersectionObserver(...).observe(...)` -> `IO-OK`; je mit/ohne
     Schalter; danach tagesschau.de und ardsounds.de live, Fehlerfreiheit
     per UserScript-Fehler-Hook); README
     (Features/Grenzen), `docs/embedding.md` (ABI-Tabelle + Abschnitt
     „Web-Kompatibilität“), hier ✅. Doku-Commit.
- **Grenzen (mit der Umsetzung zu dokumentieren):**
  - Alle Schalter sind prozessweit für alle Views; bei geladenen Seiten
    wirken IndexedDB und IntersectionObserver erst ab dem nächsten
    Dokument (Bindings lesen die Pref bei Anlage), `:has()` ab dem
    nächsten Selektor-Parse — für ganze Seitenbilder ist je ein Neuladen
    nötig.
  - IndexedDB schreibt ins temporäre Datenverzeichnis (Servos
    `storage_directory`-Opt ist nicht durchgereicht) — persistence ist
    damit begrenzt und ein Profil gibt es nicht.
  - `:has()` bleibt nach Servo-Kriterien „experimentell“; der
    `stylo_static_prefs`-Rev im Shim muss mit dem Servo-Checkout
    übereinstimmen, sonst entstehen zwei Crate-Instanzen und der Schalter
    schreibt ins Leere.
  - Getestet wird über die beiden gemeldeten Seiten; generische
    Web-IDL-Konformität der Implementierungen ist nicht unser Maßstab.
