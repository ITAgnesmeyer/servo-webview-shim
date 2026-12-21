# P22 - Trefferquellen verbreitern: Query-Muster + Endungs-Registry (Nutzerbericht zu P21) ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Motivation (Nutzerbericht, Dez 2026):** Der Klickpfad „Als Markdown
  anzeigen" in der GitHub-Doku erzeugt keine `.md`-URL, sondern
  `/pfad?displayMode=plain` — ohne Endungs-Treffer wird durchgelassen und es
  bleibt bei „Unknown content type (text/markdown)". Außerdem: die starren
  9 Default-Endungen kann eine echte Registry ersetzen; der Nutzer besitzt mit
  `ITAgnesmeyer/MimeTypeExtension` (MIT) eine 894-Einträge-Tabelle.
- **Diagnose/Entscheid „warum nicht `application/octet-stream` als Ziel?"
  (Gedanke des Nutzers, Servo-Quelle gelesen, Checkout unverändert):**
  - mimesniff Schritt 9 (`mime_classifier.rs:140`): bei **geliefertem** Typ
    bleibt der im Browsing-Kontext der Compute-Typ — octet-stream greift dort
    nur als Ersatz für „Server sendet gar keinen Typ" (`:92-94`, `:542`).
  - `get_media_type` (`:340-362`) kennt octet-stream in keiner Liste → mit
    umbenannter Last erschiene **dieselbe** Fallbackseite, nur mit anderer
    Überschrift. Einen Download-Zweig für Navigationen gibt es in Servo nicht
    (einzige Fundstelle: Fetch-Fehler `script_runtime.rs:1298`). Also bleibt
    `text/plain` (Rohtext-Ansicht, Firefox-Verhalten) das richtige Ziel.
- **Design:**
  - **Query-Muster als zweite Trefferquelle in den Defaults:** Paar-Tabelle
    `DEFAULT_QUERY_FLAGS` (Parameter klein, Wert klein): `displaymode=plain`
    (docs.github.com) und `plain=1` (github.com-Blob-Ansicht). Treffer nur bei
    exaktem Parameter=Wert-Paar, ebenso nur bei `defaults_on`; die
    Type-Prüfung nach dem Vorabruf bleibt die Gate-Instanz, also kein Risiko
    für HTML-Seiten mit `?plain=1` (Typ verdaulich → durchlassen).
  - **Endungs-Defaults aus der Registry:** Generator-Skript liest die
    vendorierte `otherTypes.json` (MIT-Lizenz daneben, Quell-URL + sha ins
    Skript) und erzeugt `rust/src/mime_defaults.gen.rs` (include!): alle
    Endungen, deren Typ-Essenz mit `text/` beginnt, die Servo **nicht** schon
    versteht (`servo_understands`-Liste, kein `+xml`) — Vereinigungsmenge mit
    den 9 bekannten Defaults (`.md`, `.markdown`, `.csv`, `.tsv`, `.yaml`,
    `.yml`, `.log`, `.ini`, `.toml`) ⇒ 51 Endungen. Filtergründe: Endungen,
    die auf verdauliche Typen gemappt sind (`.txt`, `.html`, `.js`, `.css`,
    `.xml`, Bilder …), würden nur nutzlose Vorabrufe erzeugen; Binär-Typen
    (`application/*`, `image/*`) wären als Rohtext Unsinn. Kuriosität der
    Registry: `.rs` → `application/rls-services+xml` — fällt raus, gut so.
  - Host-API unverändert (Regeln, Schalter); keine neuen Exporte, keine
    .NET-Änderung — **Schritt 2 entfällt**.
- **Umsetzung (Schritte):**
  1. Rust: `rust/vendor/mimetypes/` (JSON + LICENSE),
     `rust/tools/gen_mime_defaults.ps1`, `include!` in `mime_retype`,
     `DEFAULT_QUERY_FLAGS` + Abgleich in `match_rule` (Query-Paare der URL).
  2. — (kein .NET-Schritt) —
  3. Test und Doku: Harness mit Routen `.rtx`/`.ics` (neue Endungen) und
     `?displayMode=plain`/`?plain=1` (Query-Treffer, gelieferter Typ
     `text/markdown`); HTML-Kontrolle mit `?plain=1` muss unverändert
     durchgelassen werden; live die gemeldete
     `docs.github.com/.../hello-world?displayMode=plain`; README und
     `docs/embedding.md` auf die 51 Defaults + Query-Muster aktualisieren,
     MIT-Attribution.
- **Ergebnis (Dez 2026):** Harness gegen Mock-Server grün: neue Registry-Endung
  `.rtx` (`text/richtext`) und `.ics` (`text/calendar`) → Rohtext; Query-Treffer
  `?displayMode=plain` und `?plain=1` (gelieferter Typ `text/markdown`) →
  Rohtext; HTML-Kontrolle mit `?plain=1` bleibt unverändert gerendert
  (Durchlassen, Gate „Typ verdaulich" greift vor dem Umbenennen); `.rtx`-URL mit
  Binär-Körper bleibt Fallbackseite (Text-Gate hält); `MimeDefaultsEnabled=false`
  deaktiviert die neuen Treffer wieder. Feldaufklärung: Das Klick-Ziel der
  GitHub-Doku ist nicht die Seiten-URL selbst, sondern
  `/api/article/body?pathname=…&displayMode=plain` (die Dokumentseite kündigt es
  mit `<link rel="alternate" type="text/markdown">` an); live zeigt der Shim dort
  jetzt den Rohtext statt „Unknown content type". Randbefund beim Live-Test:
  Die normale Dokumentseite (ohne `pathname`-Endpunkt) antwortet Servo
  aktuell mit GitHubs „Ooops"-Fehlerseite - identisch mit ausgeschaltetem
  Eingriff (`SERVO_MIME=0`), also eine Servo↔CDN-Edge-Baustelle, keine
  P22-Wirkung. Generator liefert 51 Endungen
  (`rust/src/mime_defaults.gen.rs`); Query-Paare in `DEFAULT_QUERY_FLAGS`.
- **Nachtrag (Nutzerbericht, zweiter Anschein):** Der Nutzer sah den Fehler
  weiterhin - Ursache war nicht der Code, sondern eine **veraltete Beispiel-DLL**:
  das Beispiel kopiert `servo_webview_shim.dll` nur beim `dotnet build` in seinen
  Output-Ordner, sein Build lief aber vor dem P22-`build.ps1`. Nach erneutem
  `dotnet build` ist der gemeldete Klickpfad
  `/api/article/body?pathname=/de&displayMode=plain` (200, `text/markdown`) live
  grün: Rohtext statt Fallbackseite. README-Bauhinweis entsprechend ergänzt.
- **Zweiter Nachtrag (Nutzerhypothese „2. Fenster"):** Berechtigt, aber anders
  als vermutet: Der built-in Popup-Pfad (`CreateForNewWindow` +
  `AcceptNewWindow` → `WireWebView`) setzt die Kind-View per .NET-Default auf
  an/an, Mock- und Live-Popup zeigen dort Rohtext. Die echte Lücke: eigene
  Regeln (`AddMimeRule`) und zur Laufzeit geänderte Schalter der Eltern-View
  galten im neuen Fenster nicht, denn der Kind-`Assembly` bekam einen frischen
  `MimePool`. Beoben im Shim: `MimePool::inherit_from` kopiert beim
  `servo_webview_accept_new_window` Schalter und Regeln der Eltern-View
  (Host-Thread), .NET zieht die Control-Felder nach, damit `WireWebView` sie
  nicht überschreibt. Harness-Fälle: Popup mit geerbter Regel `.myext` bei
  aus Defaults → Rohtext; Eltern-Eingriff aus → Kind zeigt bewusst wieder
  Fallbackseite; Kontroll- und Live-Fälle bleiben grün.
- **Dritter Nachtrag (Nutzerbericht: „funktioniert immer noch nicht“):** Live-
  Repro des echten Klickpfads (Eltern: `docs.github.com/de`, Klick auf den
  `link rel=alternate`-Ziel im Popup) zeigt: das Klick-Ziel der Doku-Seite
  lautet `/api/article/body?pathname=/de/` - ohne `displayMode`-Parameter,
  ohne Endung, damit an beiden Trefferquellen von P22 vorbei; ein Vorabruf
  wurde nie ausgelöst, der Verdaulichkeits-Check kam nie zum Zug. Dritte
  Trefferquelle eingebaut: Pfad-Muster `DEFAULT_PATH_ENDINGS`
  (`/api/article/body`) in `match_rule`. Repro danach grün (Popup und Direkt-
  Navigation). Randbefund: ein einzelner Direktlauf landete trotzdem auf der
  Fallbackseite - Durchlass-Grenze (Vorabruf-Fehler/-Redirect => durchlassen),
  in zwei Kontrolläufen nicht reproduzierbar.
