# P21 - MIME-Typ-Eingriff: Rohtext statt „Unknown content type" ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Motivation (Nutzerbericht, Dez 2026):** `docs.github.com/.../what-is-github`
  hat das Menü „Markdown kopieren" / „Als Markdown anzeigen". Firefox zeigt das
  Ergebnis als Rohtext, ServoWebViewExample zeigt in einem neuen Fenster nur
  „Unknown content type (text/markdown;charset=utf-8)." Weitere Fälle derselben
  Art (CSV, YAML, Logs, …) soll der Shim gleich mit abdecken — dafür bekommt
  er Standardregeln.
- **Diagnose (Quellen-Check, Servo-Checkout unverändert):**
  - `components/shared/net/mime_classifier.rs:340` `get_media_type()` prüft eine
    feste Liste (xml/html/bild/audio-video/js/font/json/text/css); `is_text()`
    (Zeile 332) kennt **nur** `text/plain` und `text/vtt`. Für `text/markdown`
    gibt es `None`.
  - `components/script/dom/servoparser/mod.rs:1141`: `None` bedeutet direkt die
    Fallback-Seite — der Body wird verworfen, `X-Content-Type-Options`-Sniffing
    hilft nicht, denn bei geliefertem Typ gilt „computed = supplied"
    (`mime_classifier.rs:122`-141). Nur wenn der Server **keinen** Typ schickt,
    wird gesnifft und daraus `text/plain` (was Servo rendert).
  - Kein Pref und keine Build-Option für diese Liste (prefs-Datei: nichts zu
    `mime`/`sniff`). `http`/`https` lassen sich als Protokoll-Handler nicht
    registrieren (`components/net/protocols/mod.rs:36` `FORBIDDEN_SCHEMES`).
  - Bleibt als Hebel im unveränderten Kern: **Response-Interception**.
    `WebViewDelegate::load_web_resource` (`components/servo/webview_delegate.rs:1080`)
    läuft bei jedem HTTP-Load; `WebResourceLoad::intercept(WebResourceResponse)`
    plus `send_body_data()`/`finish()` (Zeilen 269-314) ersetzen Status, Header
    (also `Content-Type`) und Body. Eine unbeantwortet gelassene Last schickt im
    Drop `DoNotIntercept` (Zeile 254) — Durchlassen ist kostenlos.
  - Feldtest: `https://docs.github.com/de/get-started/start-your-journey/what-is-github.md`
    liefert 200 mit `text/markdown; charset=utf-8` (5195 B) — der Ziel-Pfad hat
    eine Endung, über die wir ihn vor dem Abruf erkennen.
- **Design:**
  - Shim-Seitige Regel-Tabelle mit eingebauten Defaults: URL-Endungen
    `.md`, `.markdown`, `.csv`, `.tsv`, `.yaml`, `.yml`, `.log`, `.ini`, `.toml`
    → Zieltyp `text/plain`. Der Host kann Regeln ergänzen und die Defaults
    abschalten.
  - Der Delegate parkt die Last (sie ist **nicht `Send`**, `responders.rs:64`) in
    einer Map auf dem Host-Thread und gibt den Abruf an einen Worker-Thread
    (eigener HTTP/1.1-Client auf `rustls` + `rustls-native-certs` +
    `webpki-roots`, `flate2`; kein `ureq` — das sonst nur in Servo-Dev-Tools
    liegt und dort nicht Teil des Builds ist). Beantwortet wird im nächsten
    `servo_webview_pump`-Tick, damit der Event-Loop nicht blockiert wird.
  - Ausstieg über `DoNotIntercept`: Abruffehler, Status nicht 2xx, mehr als 3
    Redirects im Vorabruf, Body über 8 MiB, `Content-Encoding` br/zstd/compress,
    oder der gelieferte Typ für Servo schon verdaulich ist
    (html/xhtml/`+xml`/css/plain/vtt/js/json/font/Bild/Media) — dann holt
    Servo die Seite selbst, mit eigenem Cookie-Vorrat.
  - Eingriff nur bei `GET` und `is_for_main_frame` (Navigation und Popup),
    Unter-Ressourcen bleiben unberührt.
  - Grenzen der Bauart: Der Abgleich läuft **vor** dem Netzwerk-Request, wir
    kennen den Typ also noch nicht — die URL-Endung ist der Auslöser, der
    tatsächliche Typ die Bedingung. Und der Vorabruf führt nur die Cookie-Zeile
    der Anfrage mit, tauscht aber keinen Vorrat — bei 301/401/403 lieber durchlassen als falsch antworten.
- **Umsetzung (Schritte):**
  1. Rust: `servo_webview_set_mime_retype` (Schalter, Default an),
     `servo_webview_set_mime_defaults`, `servo_webview_add_mime_rule`
     (URL-Endung, optional Zieltyp; gibt Id zurück), `servo_webview_remove_mime_rule`;
     Delegate-Haken `load_web_resource`, Worker mit `ureq`, Abholen im `pump`.
  2. .NET: `NativeServo`-Imports, `ServoWebViewControl.MimeRetypeEnabled`,
     `MimeDefaultsEnabled`, `AddMimeRule`/`RemoveMimeRule`; Beispiel-Default an,
     `SERVO_MIME=0` schaltet ab.
  3. Test und Doku: Harness gegen einen lokalen Server (text/markdown,
     text/plain, text/html) und gegen die echte GitHub-Doku-URL; A/B mit und ohne
     Schalter; README-Schaltertabelle, `docs/embedding.md`, Gesamt-Doku.
- **Umsetzung und Test (Dez 2026):** Rust: Modul `mime_retype` in
  `rust/src/lib.rs`: Regel-Tabelle (Defaults + Host-Regeln mit Id),
  Delegate-Haken `load_web_resource` (nur GET, Hauptrahmen,
  `Destination::Document | Frame`, http/https, Endung passt), Park-Map auf dem
  Host-Thread (Last ist nicht `Send`; max. 64 Entries, 20 s alt), Worker-Thread
  mit eigenem HTTP/1.1-Client (`rustls` + `rustls-native-certs` +
  `webpki-roots`, `flate2`; 8 s Gesamtbudget, folgt bis zu 3 Redirects);
  Antwort im `pump`-Tick, Durchlassen per Drop. Der Verdaulichkeits-Check läuft
  nach dem Vorabruf — ist der Typ für Servo ohnehin genießbar, lädt Servo
  ein zweites Mal (Nebeneffekt im Server-Log, Ergebnis korrekt). Exporte:
  `servo_webview_set_mime_retype`, `servo_webview_set_mime_defaults`,
  `servo_webview_add_mime_rule` (Id >= 1, 0 = abgelehnt),
  `servo_webview_remove_mime_rule` (0/1/-3), `servo_webview_clear_mime_rules`.
  .NET: `ServoWebViewControl.MimeRetypeEnabled`/`MimeDefaultsEnabled`
  (View-Schalter, dürfen schon vor der Erzeugung gesetzt werden und werden beim
  Verdrahten nachgetragen), `AddMimeRule`/`RemoveMimeRule`/`ClearMimeRules`;
  Beispiel: Default an, `SERVO_MIME=0` schaltet ab.
  Harness (lokaler MIME-Server, feste Routen): `.md` mit `text/markdown` und
  `.md`-Endung mit exotischem Typ → Rohtext; `text/plain` und `text/html` →
  unverändert; `.mdblock` (Endung ohne Regel) → Servo-Fallback. A/B: mit
  Eingriff Rohtext, ohne Eingriff in beiden `.md`-Fällen
  „Unknown content type“. Live: `docs.github.com/.../what-is-github.md` zeigt
  den Markdown-Rohtext, `https://example.com/` unverändert. Grenzen in
  `docs/embedding.md`.
