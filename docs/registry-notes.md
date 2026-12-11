# Zweig `registry-dep`: Servo als crates.io-Paket statt Quell-Checkout

Experimentzweig (abgeleitet von `main@a2adb28`). Frage aus der Arbeit an P9:
Braucht der Shim überhaupt die Servo-Quellen, oder genügt das veröffentlichte
Paket [`servo`](https://crates.io/crates/servo)? Kurzfassung der Antwort:
**fürs Bauen nicht** — details unten. `main` bleibt bis auf Weiteres der
Quellpfad (Submodule `external/servo`, Pins); dieser Zweig zeigt die
Alternative.

## Befunde (Dezember 2026)

- **Das Paket.** `servo = 0.9.0` (crates.io, TrustPub aus servo/servo,
  10.12.2026) ist die libservo-Fassade aus `components/servo` (~177 KB,
  16 Quelldateien inkl. `servo.rs`, `webview*.rs`, Embedder-Beispiel und
  Servos eigenem libservo-Testsatz). Die eigentliche Engine kommt als ~84
  Registry-Abhängigkeiten (`servo-constellation`, `script`, `paint`, `stylo`,
  `webrender`, `mozjs` …); aufgelöst sind ~1039 Pakete. Veröffentlicht wird im
  Monatsrhythmus direkt aus `main`.
- **Kompatibilitätsprobe.** Shim-Crates nach `%TEMP%\…\reg_probe\shim` kopiert,
  Pfad-Dependency durch `servo = { version = "=0.9.0" }` ersetzt,
  `cargo check --no-default-features`: komplette Graf hochgeprüft, **ein
  einziger Fehler**, im Shim selbst:
  `error[E0599]: no variant ... named 'Update' found for enum ImeEvent`.
- **Ursache.** Die IME-Erweiterung (`ImeEvent::Update(text, Option<(usize,usize)>)`
  + `DeleteSurrounding`, PR #49443) wurde am 01.12.2026 11:50 UTC gemergt; der
  0.9.0-Snapshot (`main@d3c09dcb1e3`) entstand am selben Tag 07:53 UTC — die
  API ist genau **einen Tag** neuer als das Paket. In 0.9.0 heißt der Zweig
  `ImeEvent::Composition(keyboard_types::CompositionEvent)`; der Typ kommt aus
  crates.io und ist von uns konstruierbar.
- **Fix in diesem Zweig.** `servo_webview_notify_ime` (kind 0) mappt auf
  `Composition(CompositionState::Update)`. Kompositionstext erscheint damit
  wie bisher; die **Caret-/Selection-Hervorhebung** (P5-Feinheit) fehlt, bis
  0.10.0 (~Anfang Januar) da ist. C-ABI und Host-Code sind unverändert.
- **Restliche API-Fläche.** Diff der `pub`-Signaturen in
  `components/servo/{servo,lib,webview}.rs` zwischen Release-sha und unserem
  Pin: leer; alle 34 Shim-Importe kompilierten gegen 0.9.0.
- **Build.** `cargo build --release` (ohne Media-Feature) lief nach dem
  Check-Cache in 3:27 min durch; ein Kaltbau kompiliert MozJS/SpiderMonkey
  und die Engine-Crates selbst (Größenordnung: Stunden, hardwareabhängig) —
  das ist ein Cache-/Schedule-Thema, kein Quellen-Thema. Die geteilten
  `target/`-Artefakte eines Servo-Checkouts (Komfort des main-Zweigs) entfallen.
- **Media.** `media-gstreamer` ist im Paket als Feature vorhanden, aber nicht
  in Servos Default und **ohne** Servos `x.py`-Lieferung des GStreamer-SDKs:
  Build braucht ein separat installiertes SDK (`PKG_CONFIG`), Laufzeit die DLLs
  (`GSTREAMER_ROOT`). Deshalb ist Media hier opt-in (`build.ps1 -GStreamer`),
  nicht Default wie in `main`.

## Was der Zweig dafür wegräumt

Submodule `external/servo` + `.gitmodules`, die `SERVO_ROOT`-/Junction-/
Rückfallketten in `build.ps1`, csproj und `Program.cs`, sowie die
Artefakt-Wiederverwendungs-Kopplung der Toolchain an den Checkout. CI wäre nur
noch `cargo build` + `dotnet build` mit Registry-Cache.

## Entscheidungsstand

| | `main` (Quelle) | `registry-dep` (Paket) |
|---|---|---|
| Checkout/Submodule nötig | ja | nein |
| Erstbau | Minuten (geteiltes `target/`) | Stunden ohne Cache |
| Media out of the box | ja (SDK via x.py) | opt-in, SDK/DLLs separat |
| IME-Caret-Anzeige | ja (ab PR #49443) | ab Paket 0.10.0 |
| API-Fixierung | Pin `5ea3cfe82a7` | `=0.9.0` (`d3c09dcb1e3`) |

Empfehlung zur Prüf-Reihenfolge: Anfang Januar gegen **0.10.0** neu auspinnen
(`cargo update -p servo` + IME-Mapping zurück auf `ImeEvent::Update`); dann ist
der Paketweg funktional gleichauf und `main` kann je nach CI-/Media-Bedarf
folgen oder bleiben.
