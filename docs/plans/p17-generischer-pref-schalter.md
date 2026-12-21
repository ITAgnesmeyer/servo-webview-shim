# P17 - Generischer Pref-Schalter ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Motivation (aus P16):** Servos `Preferences` blenden ~90 implementierte
  APIs per Pref aus (Web Animations, WebGL2, Container Queries,
  backdrop-filter, …). P16 schaltet davon nur drei gezielt an, weil die
  Flags Servos "experimentell"-Marker sind. Ein generischer Schalter
  überlässt dem Host die Auswahl, statt sie vorab zu treffen — inklusive
  Strings wie `dom_webgpu_wgpu_backend` (P15-Grenze, dort jetzt
  erreichbar).
- **Machbarkeit geklärt (Dez 2026, Quellen-Check):**
  - `Servo::set_preference` (components/servo/servo.rs:1229) ist exakt
    `prefs::get().clone()` + `Preferences::set_value` + `prefs::set` —
    prozessweit, ohne Handle; der Shim kann das direkt über die
    Re-exports `servo::prefs`/`servo::Preferences` nachbauen. Key ist der
    **Feldname** (das Derive-Macro baut die match-Arme aus
    `stringify!(#name)`); der Punktstil der servoshell-CLI ist unbekannt.
  - **Panik-Gefahr:** `set_value`/`get_value`/`type_of` panicen bei
    unbekannten Namen, `set_value` zusätzlich bei Typ-Mismatch
    (`try_into().unwrap()`), macro/lib.rs:72-91. Panik über FFI =
    Prozess-Abort des Hosts. Schutz: das generierte
    `Preferences::exists(name)` panicft nie (`_ => false`), und
    `type_of(name)` liefert `type_name` des Feldtyps — beides vor jedem
    Zugriff prüfen und nur die variantenrichtige PrefValue setzen.
    Zusätzlich
    `catch_unwind` wie bei den P15/P16-Exports als Auffangnetz.
  - Feldtypen im Checkout: 120 bool, 34 u64, 19 String, 5 f64, 4 i64 und
    genau 1 Array (`[f64; 4]`) — die fünf Skalarmtypen werden unterstützt
    (182/183 Felder), Arrays mit Typfehler abgewiesen. `TryFrom` ist
    variantentreu (Int→bool geht nicht), nur u64 akzeptiert zusätzlich
    nichtnegative Int (pref_util.rs); der Shim erzeugt für u64-Präfs
    `UInt`.
  - Vor dem ersten `create` gilt der P15-Fund: `build()` setzt die
    globalen Preferences zurück — Vorab-Einträge kommen in eine
    Startliste und werden in `shared_servo()` per `set_value` in die
    Builder-Prefs geschrieben (nach den P16-Feldstatiken; wer zuletzt
    setzt, gewinnt).
  - Testbeobachtung: `Animatable.webidl`/`Animation.webidl` gaten
    `[Pref="dom_web_animations_enabled"]` auf dem Feldnamen (kein
    Punktstil) — `typeof Element.prototype.animate` geht von
    `undefined` zu `function`. Dafür existiert kein dedizierter
    Shim-Export, ideal als Beweis für den generischen Pfad.
- **Design:**
  - Shim (prozessweit, ohne Handle; Stringzeiger = NUL-terminiertes
    UTF-8):
    - `servo_webview_set_pref(name, value) -> int`: Wert wird nach
      `type_of` geparst: bool ← `true|false|1|0`, i64/u64 ← Ganzzahl,
      f64 ← Fließkommazahl (auch `2`), String ← roher Text. Speichert in
      die Startliste `PREF_OVERRIDES` (Mutex-Vec, ersetzt pro Name),
      schreibt sofort in die globalen Prefs, und bei laufender Instanz
      zusätzlich über den `set_preference`-Pfad (identisches Ergebnis,
      Constellation-Pfad wie P16). Rückgabe: `0` OK, `1` unbekannter
      Name (oder NULL/ungültiges UTF-8), `2` Wert passt nicht zum
      Feldtyp (oder Typ nicht unterstützt), `3` intern (gefangene Panik).
    - `servo_webview_get_pref(name, buf, buf_len) -> int`: schreibt den
      aktuellen Wert NUL-terminiert in `buf` (bool → `true|false`,
      Zahlen kürzeste Darstellung, String roh). Rückgabe: `0` OK,
      `1` unbekannter Name, `2` Puffer zu klein, `3` Typ nicht
      darstellbar (Array).
    - `servo_webview_pref_exists(name) -> int`: `1`/`0`, niemals Panik.
  - .NET (statische Methods auf `ServoWebViewControl`, Bindungen in
    `NativeServo`): `bool SetPreference(string name, string value)` als
    String-Durchreichung (`true` = OK) plus Komfort-Überladungen mit
    `(string, bool)`, `(string, long)`, `(string, double)`, die
    invariant formatieren; `string? GetPreference(string name)`
    (`null` = unbekannt/Fehler); `bool PreferenceExists(string name)`.
    Wann ein Umschalten sichtbar wird, hängt pro Pref ab, wo Servo sie
    liest (DOM-Bindings bei Dokumentanlage → Neuladen; andere bei jeder
    Benutzung sofort) — das kann auch dieser Schalter nicht ändern.
  - Beispiel: Umgebungsvariable `SERVO_PREF` mit komma- oder
    semikolon-getrennten `name=value`-Paaren, vor der ersten
    Control-Erzeugung angeworfen (Builder-Pfad); Default leer —
    Experimentalhebel, kein Kompatibilitäts-Default.
- **Schritte:**
  1. Shim: `PREF_OVERRIDES`-Statik + Anwendung in `shared_servo()` +
     drei Exports; `rust/build.ps1`, Export-Check; Code-Commit.
  2. .NET: Bindungen, `SetPreference`/`GetPreference`/
    `PreferenceExists`, Beispiel-`SERVO_PREF`; Build; Code-Commit.
  3. Test + Doku: Rauchtest — `dom_web_animations_enabled` generisch
     aus→an (`typeof Element.prototype.animate`, Sofort- und
     Reload-Probe), get/exists, Fehlerfälle (unbekannter Name,
     Typ-Mismatch, Puffer zu klein); README (Grenzen),
     `docs/embedding.md` (ABI-Tabelle + Erweiterung des Abschnitts
     „Web-Kompatibilität“), hier ✅. Doku-Commit.
- **Grenzen (mit der Umsetzung zu dokumentieren):**
  - Nur Feldnamen, nicht der CLI-Punktstil; `layout.css.has-selector.enabled`
    bleibt über `set_pref` unerreichbar (stylo-statische Pref, dafür
    existiert P16s dedizierter Export).
  - Ob eine so aktivierte API funktioniert, ist Servos
    "experimentell"-Urteil — Hebel zum Experimentieren, keine
    Kompatibilitätszusage; Effekte pro Pref unterschiedlich
    (Dokumentanlage vs. jede Benutzung).
  - Werttypen: bool/i64/u64/f64/String; die eine Array-Pref wird
    abgewiesen.
