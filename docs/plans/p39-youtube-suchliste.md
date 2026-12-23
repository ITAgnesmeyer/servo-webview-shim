# P39 — YouTube: Suchergebnis-Liste bleibt leer (Grenze, Fall 3)

Status: ✅ (eingegrenzt und als Grenze dokumentiert; keine Shim-Änderung —
kein Kern-Hebel, kein tragfähiger Host-Hebel; Servo-Seite unangetastet)

## Ausgangslage

Die YouTube-Ergebnisseite (`/results?search_query=…`) zeigt Kopfzeile,
Chips-Leiste („Alle / Nicht angesehen / …“) und seitlichen Rail, aber die
eigentliche Videoliste bleibt leer. Die früher vermutete Erklärung
„Layout-Kollaps wegen html/body-Höhe 0“ ist widerlegt: die Inhalte liegen
über eine `position:absolute`-Kette und werden unabhängig von der
Root-Höhe gemalt und getroffen (`elementsFromPoint` liefert die Titel-Links,
solange die Liste nicht per Attribut versteckt ist).

## Befund: `hidden` am Ergebnis-Container, das nie weggeht

Die Liste steckt in
`ytd-two-column-search-results-renderer#contents` im Light-DOM von
`ytd-search`. Der Server schickt dieses Element mit Attribut `hidden`
(mobiles/narrow-CSR-Muster: „Client entfernt es nach der Datenübergabe“).
Gemessen (1280×640-Viewport, DevTools-Console via P38):

| Messstelle | Wert |
|---|---|
| `two-column…renderer` | `hidden` gesetzt, **trotz** `tc.data` gefüllt (`contents.length` vorhanden) |
| `ytd-video-renderer` (SSR-Klon, 3 Kinder) | `h:0`, `offsetParent:null`, `shadowRoot:null` |
| Klassenkette `ytd-page-manager` | `w‹HTMLElement` (Platzhalter!), `properties` fehlen |
| `isOwnerDocumentActive` (page-manager) | `undefined` |
| `dontShowTwoColumnRenderer_` | `undefined` → die `hidden$`-Bindung läuft nie |
| `yt.pmf.updateDocumentActive` | fehlt komplett |
| `customElements.get('ytd-page-manager')` | registriert (nur der Stub-Klasse) |
| geliefertes Hauptbündel | `ytmainappweb.base_module_set…2021.O br=1` (Legacy-Zweig), dazu `webcomponents-sd.js` + `scheduler.js` |

Entscheidender Gegenbeweis: wird `hidden` per Hand entfernt, **layourt die
gesamte Kette sofort sauber** — `ytd-video-renderer h:242`,
`item-section h:6652`, `two-column h:6728`, Links per
`elementsFromPoint` treffbar. DOM und CSS können es also; es fehlt einzig
die Client-Logik, die das Attribut je entfernt hätte.

## Einkreisung: keine CSS-Technik ist schuld (Repro-Serien A–Z)

13 lokale Sonden-Seiten, selbstmessend (PASS/FAIL im DOM, per Screenshot
abgelesen), jeweils in identischer Anker-Kette wie YouTube
(`html → body → #app{position:absolute;100%} → scrollbarer Container`):

| Runde | Fälle | Prüfumfeld | Ergebnis |
|---|---|---|---|
| 1 | A–K | float, flex+`min-width:0`, Custom-Element-/Unbekannt-Tag-Kinder, ytd-Klon, `.style-scope`-Polymer-Muster, `padding-bottom`-Aspektrate, flex-Kurzformen, auto-Höhe | alle PASS |
| 2 | L–T | `height:100%`-Ketten, `ytd-thumbnail`-Klon, dynamische flex-Items, innerHTML-unbekannte Tags, Custom Elements mit `attachShadow`+`connectedCallback`, echtes Shadow-DOM mit slot, img absolut | keine Kollapse |
| 3 | U1–U4 | Custom-Element-Upgrade-Matrix (parse, define später, ohne ausdrückliches `upgrade()`) | Auto-Upgrade läuft (`ctor:1 conn:1 sr:1 h:98`) |
| 4 | V–Z | `display:contents` (Block/flex), `<slot>` im Light-DOM, Shadow mit slot (einfach, flex-Spalte = `#items`-Muster, benannt+Fallback, Slot-Kette über 2 Ebenen), `content-visibility:auto` | alle `ok`, h 94–108 (erw >80) |
| 5–6 | Root-Höhe | `html{height:640px/100vh/100%/auto/+body500px}` | alle korrekt (640) |
| 7 | Viewport-meta | exaktes meta `width=device-width, initial-scale=1.0, viewport-fit=cover` + `html{height:100%}` | OK (640) |
| 8 | Root-overflow | `html{height:100%;overflow-y:scroll}` (YouTube-Muster) | OK (640) |
| 9 | hidden-Attribut | `el.hidden=true`→`false` in der Kette + `removeAttribute('hidden')` | kollabiert und expandiert korrekt (0→120) |

## Abgrenzung: ZDF war derselbe Augenschein, aber ein anderer Fall

Das frühere „90 % der Seite fehlen“ auf zdf.de ([P24](p24-aspect-ratio.md))
war ein echtes CSS-Layout-Problem (`aspect-ratio` an nicht-ersetzten Boxen
hinter `layout_css_aspect_ratio_enabled`, Pref-Hebel, gelöst). Hier lagert
der Fall eine Ebene tiefer: Die Boxen sind bei intaktem Binding voll
gelayoutet, es fehlt die Klassen-Maschinerie, die das `hidden` je
abgenommen hätte — ein Pref-Hebel existiert dafür nicht. Die ZDF-**Videos**
([P25](p25-videos-zdf-mse.md)/[P26](p26-zdf-hls-fallback.md)) sind ein
dritter, unabhängiger Fall (fehlendes MediaSource im Kern).

## Weitere widerlegte Kandidaten

- **UA-Sniffing**: mit `SERVO_PREF="user_agent=…Chrome/131…"` liefert
  YouTube trotzdem dieselbe Seite; Klassenkette bleibt `w‹HTMLElement`,
  `hidden` bleibt. (Nebenbefund: `SERVO_PREF` trennt Paare an `,` **und**
  `;`, ein UA-Wert darf also keine Semikolons enthalten — im Test zuerst
  stillschweigend auf „Mozilla/5.0 (Windows NT 10.0“ gekürzt.)
- **`meta viewport` / ICB**: oben, Runde 7/8.
- **BFCache-/Tamoinkanäle** (`isOwnerDocumentActive`-Trick): Experimente
  mit `document.hidden`/Focus brachten nie einen Umschwung.

## Was Firefox/Chrome an der Stelle tun

Identisches SSR-Markup mit `hidden`; das Client-Bündel upgraded
`ytd-two-column-search-results-renderer` auf die echte Polymer-Klasse,
`dontShowTwoColumnRenderer_` wird aus `isOwnerDocumentActive` +
Schmalbild-Logik berechnet, die `hidden$`-Bindung entfernt das Attribut,
die Liste erscheint. Der Unterschied liegt also im **Ablauf der
Lazy-Registrierung/Upgrade-Maschinerie**, nicht in der Darstellung.

## Einordnung und Grenze

Der Fehler entsteht, bevor irgendetwas Layout-Relevantes passiert: YouTube
registriert benannte Custom Elements zunächst mit einer Stub-Klasse und
tauscht sie später im Zuge seiner Modul-Maschinerie gegen die echten
Polymer-Klassen (Lazy-Upgrade). Auf Servo bleibt genau dieser zweite
Schritt aus — alle ytd-Elemente behalten ihre Stub-Klasse, jede davon
abgeleitete Bindung (u. a. das `hidden` der Ergebnisliste) friert ein.
Welches interne Signal dafür ausbleibt (ein Ereignis, eine Mikrotask- oder
Import-Maschinerie im Zusammenspiel mit `webcomponents-sd.js`), ist von
außen nicht mehr einzugrenzen; ein Pref-Hebel dafür existiert im Kern
nicht, und der Kern wird hier nicht angefasst.

Ein Shim-Schalter wäre zwar möglich (UserScript, das `hidden` am
Ergebnis-Container entfernt), wäre aber kein Fix: die Seite bliebe
statisch — Navigation, Filter, „Mehr laden“, Player-Steuerung würden
weiterhin fehlen, weil die Element-Klassen selbst nicht leben. Das wäre
eine irrelevende Teilreparatur; deshalb bewusst **Fall 3: dokumentierte
Grenze** und kein Schalter.

## Upstream-Tracking (Nachschau 23.12.2026)

- **Custom-Element-Maschinerie (dieser Befund):** kein offenes Upstream-Issue
  dazu; im Dezember berührten nur [#50427](https://github.com/servo/servo/pull/50427)
  (Name-Validierung) und [#50893](https://github.com/servo/servo/pull/50893)
  (`[CEReactions]` nur am Attribut-Setter, 16.12.) die Registry-Pfade —
  beides nebensächlich und gegen unseren Checkout-Stand (21.12.) schon enthalten.
- **Videowiedergabe:** MSE bleibt offen ([#22416](https://github.com/servo/servo/issues/22416),
  betreut, Roadmap-Label); letzte Aktivität war das Schließen des Unter-Issues
  #40749 als „not planned“ (2.12.). Der offene Issue
  [#49396](https://github.com/servo/servo/issues/49396) („Youtube content works
  intermittently“, jdm, 29.10.) sollte u. a. durch [#47611](https://github.com/servo/servo/pull/47611)
  (GStreamer-Registry-Rescan) adressiert werden — der PR wurde am 2.12.
  **ohne Merge** geschlossen.

Fazit der Nachschau: ein frisches Checkout würde am YouTube-Befund nichts ändern;
beim nächsten P27-Update wird trotzdem neu gemessen. **Nachgemessen am 23.12.**
gegen Stand `91b6a64324c` (45 Commits jünger als der alte Build-Stand, Shim neu
gebaut): Kopfzeile, Chips-Leiste und „Filter“ erscheinen, die Ergebnisliste bleibt
leer — Befund unverändert, wie die Pfad-Inspektion (keine Commits an Registry/MSE)
es vorhersagte.

Kurzpunkt in README „Bekannte Grenzen“: vorhanden.
