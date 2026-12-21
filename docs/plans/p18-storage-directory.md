# P18 - storage_directory: persistente IndexedDB und Profilort ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Motivation (aus P16, Grenze 3):** IndexedDB-Daten landen bisher im
  temporären Servo-Verzeichnis und überleben keinen Prozessneustart, weil
  der Shim Servos `Opts.storage_directory` nie setzt. Der Nutzerwunsch:
  nachziehen — und damit die freie Wahl, wo das Profil liegt.
- **Machbarkeit geklärt (Dez 2026, Quellen-Check am Pin):**
  - `Servo::new` baut das Speicherziel aus den Opts
    (components/servo/servo.rs:1092): `Some(pfad)` →
    `DataDirectory::from_path` (persistent, Verzeichnis wird beim Drop
    NICHT gelöscht), `None` → `temporary_with_fallback` (tempfile::TempDir,
    beim Drop gelöscht). Das ist genau die P16-Grenze.
  - `Opts` ist über `servo` re-exportiert (`servo::Opts`,
    lib.rs:94) und hat `Default`; `ServoBuilder::opts` existiert
    (servo.rs:1604); `Servo::new` ruft `opts::initialize_options(opts)`
    (OnceLock + expect) — dasselbe Prozess-einmal-Muster wie bei
    Preferences und `build()`: gesetzt werden muss der Pfad VOR dem
    ersten `servo_webview_create`, danach ist er wirkungslos.
  - Ohne unser Zutun gilt `Opts::default()` (servo.rs:
    `builder.opts…unwrap_or_default()`), `storage_directory: None`
    (opts.rs:263) → heutiges Verhalten bleibt identisch, wenn der
    Schalter nie genutzt wird.
  - Das private Ziel (`private_storage_directory`, servo.rs:1100) bleibt
    immer temporär — privates Surfen profilecht, wie bei servoshell.
- **Design:**
  - Shim (prozessweit, ohne Handle, Stringzeiger = NUL-terminiertes UTF-8):
    - `servo_webview_set_storage_dir(path) -> int`: merkt den Pfad in
      einer Statik `STORAGE_DIR` (Mutex<Option<PathBuf>>) und versucht
      sofort `fs::create_dir_all` (frühe Rückmeldung statt Panic beim
      ersten `build()`). Rückgabe: `0` OK, `1` Pfad leer/NULL/ungültiges
      UTF-8, `2` Verzeichnis nicht anlegbar, `3` bereits gebaut (erster
      `create` lief — wie bei den Präfs: zu spät, aber ungefährlich).
      Spätere Aufrufe mit anderem Pfad ersetzen die Statik, wirken aber
      erst im nächsten Prozess.
    - `shared_servo()`: bei gesetztem Pfad `Opts { storage_directory:
      Some(..), ..Default::default() }` und `ServoBuilder::default()
      .opts(opts)`; sonst nichts (Default wie bisher).
    - Kein Getter-Export nötig (Pfad ist Host-Wissen); die Statik kann
      über `servo_webview_get_pref`-Artige Abfragen später ergänzt werden.
  - .NET: `static bool ServoWebViewControl.TrySetStorageDirectory(string)`
    (setzt die Statik nur bei Erfolg) und statische Property
    `StorageDirectory` (Pattern wie P15/P16 — bewusst KEIN Instanz-Property,
    weil der Pfad VOR der ersten Instanz gesetzt sein muss; get = gesetzter
    Pfad oder `null`), plus Beispiel-Anwendung.
  - Beispiel: Profilord `%LOCALAPPDATA%\ServoWebViewExample\profile`,
    Umgebungsvariable `SERVO_DATA_DIR` übersteuert; gesetzt VOR der
    ersten Control-Erzeugung (Builder-Phase im Form-Konstruktor).
- **Schritte:**
  1. Shim: `STORAGE_DIR`-Statik + Export + `Opts`-Anwendung in
     `shared_servo()`; `rust/build.ps1`, Export-Check; Code-Commit.
  2. .NET: Bindung, `TrySetStorageDirectory`/`StorageDirectory`,
     Beispiel (`SERVO_DATA_DIR`); Build; Code-Commit.
  3. Test + Doku: Rauchtest — Profilord gesetzt, IDB-Schalter an, Seite
     mit IDB-Schreiben (Konsole: `indexedDB.open` + `put`, oder
     ardsounds.de), Neustart, Daten noch da (Datei im Profilord +
     `indexedDB.databases()`); Fehlerfälle (leerer Pfad, nach create);
     README, `docs/embedding.md` (P16-Grenze 3 auf „persistent möglich“
     aktualisieren, neuer Export in der ABI-Tabelle), hier ✅.
     Doku-Commit.
- **Grenzen (mit der Umsetzung zu dokumentieren):**
  - Ein Profil pro Prozess (eine Servo-Instanz, P8); zwei Prozesse
    parallel auf demselben Profilord sind ungetestet (SQLite-Locks).
  - Wirksam nur vor dem ersten `create` (Opts sind OnceLock); Reload
     genügt nicht, Prozessneustart tut es.
  - Der Pfad enthält alles Persistente von Servo (IDB, Web Storage,
     Caches, Cookies), nicht nur IndexedDB — er ist das Profil, nicht
     ein IDB-Sonderord. Verzeichnisse löscht der Host selbst.
- **Umsetzung und Test (Dez 2026):** Rauchsatz
  `p18smoke.ps1` (P/Invoke-Direktharness, Schreib- und Lese-Lauf in
  getrennten Prozessen): Fehlercodes `1` (leerer Pfad), `0` (Setzung,
  Verzeichnis existiert danach), `3` (nach dem ersten `create`) korrekt;
  IDB-`put` in Lauf 1, **Prozessneustart**, Wert in Lauf 2 wieder gelesen
  (`value:wert123`); im Profilord liegen
  `client-storage-v1\...\indexeddb.sqlite` sowie `cookie_jar.json`,
  `hsts_list.json`, `auth_cache.json`. Beispiel startet mit
  Default-Profilord unter `%LOCALAPPDATA%`. Nebenbefund: ein
  `db.transaction()` innerhalb von `onupgradeneeded` wirft
  `InvalidStateError`, das Servos Open-Request in einen `AbortError`
  umbiegt — Spec-konform, die Sonde muss den Upgrade-Transaction aus dem
  Event nutzen.
