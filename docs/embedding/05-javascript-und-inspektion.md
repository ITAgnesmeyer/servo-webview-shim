# 5 · JavaScript und Inspektion

[◀ 4 Seitenereignisse und Fenster](04-seitenereignisse-und-fenster.md) · [Inhaltsverzeichnis](../embedding.md) · [6 Featureschalter und Web-Kompatibilität ▶](06-featureschalter-und-web-kompatibilitaet.md)


## JS-Auswertung und Message-Kanal

**JS-Auswertung (P11).** `servo_webview_evaluate_js` lässt einen Script-Text
im Realm des aktiven Dokuments auswerten (Servo:
`WebView::evaluate_javascript`); das Ergebnis erreicht den Host
**genau einmal** in einem späteren `pump` über den mit
`servo_webview_set_eval_callback` registrierten Callback. Der JSON-Payload
(UTF-8, nur während des Callbacks gültig) hat zwei Formen:

```
Erfolg:  {"ok":true,"undefined":bool,"value":…}
Fehler:  {"ok":false,"kind":"document-not-found|compilation|evaluation|
          internal|webview-not-ready|serialization","message":…
          [,"filename":…,"line":…,"column":…,"stack":…]}
```

`value` serialisiert Servos `JSValue` WebDriver-artig: Primitive/Arrays/
Objekte als JSON, DOM-Knoten und Funktionen nur als Platzhalter
(`{"node":"…","reference":"…"}`), nicht-endlliche Zahlen als `null`.
Läuft während der Auswertung eine Navigation los, meldet der Callback
`webview-not-ready` (Konvention wie Servo selbst).

**Message-Kanal (P12).** Servo hat keinen Host↔Seite-Kanal; der Shim baut
ihn auf die Auswertung obendrauf. Bei `create` hängt der Shim ein
festes Brückenskript an den `UserContentManager` **vor** `build()` —
der Constellation-Snapshot der Skriptliste entsteht bei der Pipeline-Anlage,
nur so trifft die Brücke auch die Start-URL. Es definiert (idempotent) die
WebView2-Fassade `window.chrome.webview`: `postMessage(obj)` und
`postMessageAsJson(text)` legen `{"v":nachricht}` in eine Queue, `__drain()`
liefert sie als JSON-Text eines Arrays; `addEventListener("message", fn)`
nimmt Host-Nachrichten entgegen, `__hostMessage(json)` stellt den Umschlag
als Event zu.

- Host→Seite: der Host ruft `__hostMessage` über `evaluate_js` auf.
- Seite→Host: der Host pollt `__drain()` im Pump-Takt (Latenz = ein Tick;
  Stau nur, solange der Pump steht, z. B. in modalen Dialogen).
- Transport ist **JSON**, kein strukturiertes Klonen: Funktionen/undefined
  fallen weg, Datum wird String; iframes bekommen die Fassade ebenfalls,
  ohne Frame-Kennung in den Messages.
- `servo_webview_add_user_script`/`remove_user_script` tragen eigene
  Skripte nach; sie wirken (wie bei WebView2) erst ab der nächsten
  Navigation.

**Skripte abschalten (P32/P33).** Zwei Schalter je View:
`servo_webview_set_javascript_enabled(0)` lehnt **Host-Anfragen** ab —
`evaluate_js` liefert dann `0`, kein Callback — und entfernt zusätzlich alle
Shim-Brücken (Message-Kanal P12, Sprite-/HLS-Polyfills P23/P25/P26) aus dem
`UserContentManager` (P33): erst `remove_script` je Id, bei wieder `1` die
Liste in Ruhe-Reihenfolge neu `add_script`; wirksam jeweils ab der nächsten
Ladung, denn der Constellation-Snapshot entsteht bei der Pipeline-Anlage —
im offenen Dokument installierte Hooks bleiben dort stehen (kein
Kern-Hebel). Wirtsskripte aus `add_user_script` folgen dem Schalter nicht.
Seiten-Skripte laufen ohnehin weiter (dazu der zweite Schalter):
`servo_webview_set_scripts_blocked(1)` beantwortet im Delegate
`load_web_resource` jede Netzlast mit Destination `script` mit Abbruch
(`intercept(leere Antwort).cancel()`, im Kern sichtbar als „Load cancelled“,
wie ein blockierter Request). Grenzen, weil der Kern keinen Hebel bietet:
Inline-`<script>` und On-Attribute laufen ohne Netzlast; `javascript:`-Fahrte
löst Servo im Script-Thread auf, ohne den Host zu fragen (nur die CSP des
Dokuments greift dort); Worker tragen eine andere Destination.
`document.title`-Beobachtung: blockierte externer Code fehlt dessen
Seiteneffekt im Titel, der Inline-Taktgeber läuft weiter.

## Mini-DevTools (P13)

Servo hat keine DevTools-Oberfläche und kein CDP; die Bibliothek liefert
deshalb `ServoDevTools` — ein Mini-DevTools-Fenster **ohne neuen Shim-ABI**,
komplett auf Evaluation (P11) und Message-Kanal (P12) aufgebaut.

```csharp
// Beispiel: Taste ans Panel binden (im Control selbst steckt nur das Event)
webView.DevToolsRequested += () => ServoDevTools.Toggle(webView);
```

- **Anzeige:** ein eigenes `Form` mit einem zweiten `ServoWebViewControl`,
  das eine eingebettete Inspect-Seite (`data:text/html;base64,…`, als
  `EmbeddedResource` in der DLL) lädt. Pro Ziel-Control existiert höchstens
  ein Panel; `Open`/`Toggle`/`Close` sind statisch bzw. am Panel.
- **Konsole:** seit P31 über den nativen Kanal des Kerns (kein UserScript-Hook
  mehr): Das Panel abonniert das `ConsoleMessage`-Event des Ziel-Controls — der
  Kern meldet dort jede `console.*`-Ausgabe, jeden uncaught exception und jede
  unhandled rejection vorformatiert (Level-Code nach `ConsoleLogLevel`-
  Reihenfolge) — und speist sie als `{devtools:"log",level,args,url}` in seine
  Inspect-Seite. Einträge aus iframes bringt der Kern ebenfalls pro View;
  was in keinem View ankommt (prozessfremde Frames), fehlt auch hier.
- **Protokoll Seite↔Host:** Seite→Host `{cmd:"ready"|"eval"|"reload"}`,
  Host→Seite `{ev:"hello",url,title}`, `{ev:"eval",id,result}` (P11-Payload
  unverändert) und die Log-Umschläge; Reload ist eine Evaluation von
  `location.reload()`. Vor der `ready`-Meldung puffert das Panel bis zu 200
  Einträge. Schließt das Ziel (close/crash), zeigt das Panel einen Hinweis.
- **Alternative — echte Firefox-DevTools am eingebauten DevTools-Server
  (P31, live verifiziert):** libservo kann seinen DevTools-Server starten
  (Pref `devtools_server_enabled` vor der ersten View-Erzeugung,
  Cargo-Feature `devtools` der DLL — im Release-Bau an; Port-Default
  `127.0.0.1:7000`, änderbar nur über die Servo-Pref
  `devtools_server_listen_address`). Er lauscht dann auf
  `localhost:DevToolsPort` (Port: statische Property, aus der
  Kernel-Meldung gemerkt); der Host muss `DevToolsConnectionsAllowed` auf
  `true` setzen (Default `false` — der Server führt auf Verlangen beliebigen
  JS-Code in allen Seiten aus). Beides zusammen per Komfortschalter:
  `ServoWebViewControl.DevToolsServerEnabled = true` vor der ersten
  Control-Erzeugung (setzt die Pref und erlaubt Verbindungen; für einen
  abweisenden Server danach `DevToolsConnectionsAllowed` wieder auf `false`).
  Die Beispiel-App mappt den Umgebungs­schalter `SERVO_DEVTOOLS=1` auf diesen
  Schalter (zeigt den Port zusätzlich als Titel-Marke `D:<port>`). Client-Seite: ein beliebiges Firefox ab ~143
  öffnet `about:debugging#/setup`, legt unter „Netzwerk-Adresse“
  `localhost:7000` ab, verbindet (`Verbinden`) und öffnet pro Tab eine
  vollwertige Werkzeug-Box — ganz ohne CDP/Übersetzer, der RDP-Kanal ist
  Servo-eigen. Getestet mit Firefox 162 an `example.com`: **Inspektor**
  (DOM-Baum, Style-Regeln, Boxmodell), **Console** (JS-Auswertung im
  Seitenkontext, `console.*`-Meldungen, Navigation über die
  Werkzeug-Adressleiste) und die Laufzeit-Ansicht (Titel „Servo …“,
  Reload/Zurück) funktionieren. Grenzen: Style-Änderungen aus dem
  Inspektor heraus erreichen die Darstellung nicht verlässlich
  (Änderungen bleiben im Frontend), Debugger/Netzwerk sind je nach
  Servo-Stand unvollständig (book.servo.org führt nur Inspektor+Console
  als stabil), und `localhost:7000` im normalen Browser-Tab funktioniert
  nicht — der Kanal ist ein reiner TCP-JSON-Strom ohne HTTP, deshalb
  antwortet er auf URL-Zugriff mit „MALFORMED_STATUS_LINE“. Ein harter
  Abbruch des DevTools-Clients überlebt der Shim (getestet).
- **Inspektor im Panel selbst (P38):** hat der Host den DevTools-Server an
  (`DevToolsServerEnabled`, also z. B. `SERVO_DEVTOOLS=1` im Beispiel), zeigt
  das Mini-DevTools-Fenster einen zweiten Reiter „Inspektor“ (F2; F1 =
  Konsole): einen echten DOM-Baum aus dem Walker-Actor (Lazy-Expand,
  „ausgeblendet“-Marke) mit Eigenschaften, CSS-Regeln aus dem PageStyle-
  Actor (eigene + geerbte) und innerHTML-Auszug rechts — die Bibliothek
  spricht dafür selbst RDP über TCP (`ServoRdp`, intern, kein neuer ABI).
  Ohne Server bleibt das Fenster ein reines Konsolen-Panel. Der Inspektor
  verbindet sich gegen `localhost:DevToolsPort` **derselben** Instanz; ein
  zweiter externer Client (Firefox) kann gleichzeitig stören, weil der
  Kern pro Verbindung eigene Actor-Namen vergibt — nach „Neu verbinden“
  gehört der Baum wieder diesem Panel.
- **Grenzen:** Konsole beginnt erst mit dem Anhängen (der native Kanal läuft
  pro View dauernd, aber ohne Panel-Puffer davor),
  kein Netzwerk-/CSS-Panel, DOM ohne RDP-Verbindung nur als String-Snapshot
  (kein Knotenbaum-Inspect — DOM-Knoten/Funktionen bleiben P11-Platzhalter),
  im Inspektor keine Seite-Hervorhebung, keine Style-Bearbeitung und keine
  Live-Attributsanzeige (der Highlighter-Actor des Kerns panic-t bei toter
  Pipeline, und sein Mutations-Puffer überlebt Verbindungsende mit Bindungen
  ins alte Dokument — der Abruf panic-t; Stiländerungen erreichen die
  Darstellung nicht — P38-Befunde bzw. P31-Grenze),
  Einträge aus prozessfremden Frames können verloren gehen, und die Latenz
  beträgt ~ zwei Pump-Ticks. Das Panel teilt sich die Servo-Instanz mit dem
  Ziel (P8); ein hängendes Panel blockiert nicht das Ziel.

---

[◀ 4 Seitenereignisse und Fenster](04-seitenereignisse-und-fenster.md) · [Inhaltsverzeichnis](../embedding.md) · [6 Featureschalter und Web-Kompatibilität ▶](06-featureschalter-und-web-kompatibilitaet.md)
