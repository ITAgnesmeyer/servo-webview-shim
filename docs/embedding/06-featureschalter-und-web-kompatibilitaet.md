# 6 · Featureschalter und Web-Kompatibilität

[◀ 5 JavaScript und Inspektion](05-javascript-und-inspektion.md) · [Inhaltsverzeichnis](../embedding.md) · [7 Die .NET-Hostbibliothek ▶](07-net-hostbibliothek.md)


## WebGPU

Servo bringt WebGPU (`navigator.gpu`, Rechen- und Rendering-Aufrufe direkt auf
die GPU) als `components/webgpu` auf wgpu-Basis mit, aber zweifach
abgestellt. Erstens: Servos Cargo-Feature `webgpu` steckt nicht in den
Standard-Features – der Shim schaltet es über sein gleichnamiges Feature ein
(das in `default` liegt; ohne dieses wäre der wgpu-Stapel gar nicht
einkompiliert und der Schalter wirkungslos). Zweitens: Servos Pref
`dom_webgpu_enabled` ist standardmäßig `false`; der Export
`servo_webview_set_webgpu(1|0)` setzt sie prozess-weit. Vor dem ersten
`servo_webview_create` gesetzt wirkt er beim Start (als Builder-Preferences –
`build()` setzt die globalen Preferences sonst zurück), danach sofort für neue
Dokumente: Die Bindings prüfen die Pref bei Dokumentanlage, geladene Seiten
müssen also neu geladen werden. Weiteres braucht es nicht – ein `<canvas>` mit
`getContext("webgpu")` läuft wie üblich; das Backend (Direct3D 12, Vulkan, …)
wählt wgpu selbst, Servos Pref `dom_webgpu_wgpu_backend` ist nicht
durchgereicht — sie ist es aber über den generischen Pref-Schalter (unten).

Das WinForms-Control stellt den Schalter als statische Property
`ServoWebViewControl.WebGpuEnabled` bereit (statisch, weil Servos Pref
prozess-global ist); das Beispiel setzt sie über `SERVO_WEBGPU=1`.

## Web-Kompatibilität (IndexedDB, `:has()`, IntersectionObserver)

Wenn moderne Seiten bei Servo scheitern, liegt das meist nicht an fehlendem
Code, sondern an Servos Freigabe-Schaltern: Die API ist implementiert, aber
standardmäßig aus. Mehrere davon hat der Shim als prozessweite Schalter (alle
standardmäßig aus, Muster wie WebGPU: vor dem ersten `create` über die
Builder-Preferences, danach über `set_preference`); bestehende Seiten brauchen
dafür je ein Neuladen. Der Zeitpunkt, wann ein Umschalten im laufenden Dokument
sichtbar wird, unterscheidet sich pro API (getestet):

- `servo_webview_set_indexeddb(1|0)` (Pref `dom_indexeddb_enabled`): exponiert
  `window.indexedDB` und erlaubt den Storage-Key für IDB-Transaktionen; ohne
  Profilangabe (siehe ["Persistente Profile"](06-featureschalter-und-web-kompatibilitaet.md#persistente-profile-storage_directory)) landen die Daten im
  temporären Servo-Verzeichnis und überleben keinen Prozessneustart.
  Wirkt erst ab dem nächsten Dokument — in einem geladenen bleibt das
  Attribut `undefined`.
- `servo_webview_set_intersection_observer(1|0)` (Pref
  `dom_intersection_observer_enabled`): exponiert die
  `IntersectionObserver`-Schnittstelle; im Test war der Konstruktor auch im
  offenen Dokument sofort erreichbar. Die Einträge rechnen die Schnittmenge
  gegen das Viewport-Rechteck (`window.innerWidth`/`innerHeight`), das
  Control-speist die Größe über `resize`/`set_scale` ein.
- `servo_webview_set_has_selector(1|0)`: schreibt Stylos statische Pref
  `layout.css.has-selector.enabled` direkt — Servo bridged diesen Key nicht in
  seine `Preferences`, `set_preference` kommt also nicht daran. Der Shim hängt
  dafür selbst an `stylo_static_prefs` (git, **dieselbe Rev** wie in
  `servo/Cargo.toml`; Cargo eint beide zu einer Crate-Instanz, nur dann
  schreibt `set_pref!` auf dasselbe Atomic, das `style` beim Selektor-Parse
  liest — bei abweichender Rev schreibt der Schalter ins Leere). Da die Pref
  bei jedem Parse geprüft wird und Servos Parse-Cache nur Erfolge speichert,
  wirkt das Umschalten ab dem nächsten Selektor-Parse (`querySelector` sofort,
  ganze Seitenbilder nach Neuladen). Nach Servo-Kriterien bleibt `:has()`
  experimentell.
- `servo_webview_set_svg_properties(1|0)`: schreibt Stylos statische Pref
  `layout.css.svg-properties.enabled` direkt (gleiche Rev-Mechanik wie beim
  `:has()`-Schalter). Sie schaltet neben den SVG-CSS-Eigenschaften (`fill`,
  `stroke`, …) vor allem die **SVG-Werte von `pointer-events`** an (`all`,
  `visible*`, `fill`, `stroke`): ohne sie parst Stylo diese Werte nicht, die
  Declaration fällt weg und der berechnete Wert erbt — ein
  `pointer-events: all`-Knopf in einem `pointer-events: none`-Container ist
  dann im Hit-Test unsichtbar und Klicks fallen auf dahinterliegende Elemente
  durch (so bauen der ARD- und der tagesschau-Player ihre Bedienleiste). In
  Gecko und Chrome ist die Pref an; der Shim liefert sie daher standardmäßig
  an aus (Web-Kompatibilität), wirkt ab dem nächsten Stylesheet-Parse (Seiten
  neu laden).
- `servo_webview_set_svg_sprite(1|0)`: **kein Pref** — Servo hat keinen Hebel
  für externe `<use href="datei.svg#id">`-Ziele (`svgsvgelement.rs` akzeptiert
  nur Gleichdokument-Fragmente `#id`, der usvg-Loader in `image_cache.rs` holt
  nichts Externes). Der Export steuert ein UserScript, das beim Anlegen einer
  View in deren `UserContentManager` eingetragen wird (P23): Es sucht `use`-
  Elemente mit externer `href`, holt das Sprite per `fetch` (nur gleichur-
  sprünglich, http/https), kopiert das referenzierte Element in ein `<defs>`
  desselben SVGs und schreibt `href` auf `#id` um — der in HEAD-Tests belegte
  Pfad, den Servo rendert. Ein MutationObserver erfasst dynamisch eingefügte
  Icons (zdf.de lädt sie per JS); Ziel-IDs werden bei Kollisionen umbenannt,
  verarbeitete Marker tragen `data-servo-shim-*`-Attribute gegen Doppel-
  verarbeitung. Der Stand zählt pro View-Erzeugung (UCM-Snapshot), bestehende
  Views ändern sich nicht — anders als die Pref-Schalter, die pro Dokument
  wirken. Grenzen: Cross-Origin-Sprites, Shadow-DOM, CSP-blockierte `fetch`.
- `servo_webview_set_aspect_ratio(1|0)` (Pref `layout_css_aspect_ratio_enabled`,
  P24): schaltet Servos seit 24.11.2026 experimentellen Support für
  `aspect-ratio` an **nicht-ersetzten** Boxen an (das Layout liest die Pref bei
  der Größenberechnung, `style_ext.rs` — bestehende Seiten neu laden). Ohne ihn
  gilt die Eigenschaft nur für ersetzte Boxen (Bild/Video); Container-Höhen
  aus `height:auto` + Verhältnis bleiben bei 0. Moderne Teaser-Baukästen
  (`picture{aspect-ratio} > img{position:absolute;inset:0}`, so baut zdf.de
  jede Karte) kollabieren damit komplett — der Nutzerbericht „Logo sichtbar,
  90 % der Seite fehlen" war genau dieses Muster (Belege in `docs/plans/p24-aspect-ratio.md`).
  Die Pref markiert bei Servo Unfertiges; Feinheiten wie die min/max-
  Interaktion in Flex-Containern bleiben experimentell, deshalb abschaltbar.
- `servo_webview_set_hls_fix(1|0)`: **kein Pref** — Servos nativer HLS-Pfad
  (`<video src=…m3u8>` → `playbin`/`hlsdemux`, ohne MSE) scheitert an
  relativen Segment-URLs, weil die `servosrc://`-Bridge
  (`components/media/backends/gstreamer/source.rs`, `player.rs`) die
  Basis-URI der Playlist nicht durchreicht; `hlsdemux` meldet dann
  „Invalid playlist“ (absolute Playlists und progressive Dateien spielen;
  Belege und A/B-Test in `docs/plans/p25-videos-zdf-mse.md`, P25-Nachlese). Der Export steuert
  ein UserScript, das beim Anlegen einer View in deren `UserContentManager`
  eingetragen wird (Muster wie P23): Es fängt das Setzen von
  `HTMLMediaElement.src` auf eine `.m3u8`-URL (http/https, einmalig pro
  Element) ab, holt die Playlist per `fetch`, ersetzt URI-Zeilen und die
  `URI=`-Angaben von `EXT-X-STREAM-INF`/`EXT-X-MEDIA`/`EXT-X-MAP`/
  `EXT-X-I-FRAME-STREAM-INF` gegen absolute URLs und legt das Ergebnis als
  Blob unters Element — danach arbeitet das unveränderte `hlsdemux` mit
  absoluten Angaben. Der Stand zählt pro View-Erzeugung, bestehende Views
  ändern sich nicht. Grenzen (bewusst): Live-Playlists ohne
  `#EXT-X-ENDLIST` werden nicht nachgeladen; MediaSource/EME bleibt
  unangetastet (Grenze P25, upstream servo/servo#22416); CORS gilt wie bei
  einem Seiten-Fetch.
- `servo_webview_set_zdf_hls(1|0)`: **kein Pref** — der NGPlayer der
  ZDFmediathek spielt über MediaSource (Grenze P25, servo/servo#22416) und
  legt in Servo gar kein `<video>`-Element an (P25-Sonde: `videos: 0`). Die
  Beitragsseiten selbst bieten dieselben Videos aber nativ an: die
  serverseitig gerenderten `ld+json`-Blöcke enthalten unter `contentUrl` ein
  öffentliches, DRM-freies `master.m3u8` (MPEG-TS, H.264/AAC; URIs
  durchgehend absolut, also ohne den HLS-Rewrite oben). Das UserScript läuft
  auf `*.zdf.de`/`*.zdfmedia.de` und nimmt pro Dokument höchstens ein Video
  ins Spiel: taucht ein sichtbares, leeres `<video>` (kein `src`/`srcObject`)
  auf, bekommt es die Playlist unters `src`; sonst wartet es ~4 s
  Hydration ab und zeigt dann ein eigenes `<video controls>` als festes
  Overlay oben am Fensterrand (zentriert, max. 920 px breit, x-Knopf blendet
  es für dieses Dokument aus). Die frühere Kasten-Heuristik (größter
  player-artiger Container) warf das Video in einen Inhalts-Block unterhalb
  der Falz — im Beispiel-Fenster unsichtbar; deshalb nach Screenshot-Befund
  auf Overlay umgestellt.
  Anlauf zuerst ohne Ton, eine Runde später gemuteter Zweitanlauf
  (Autoplay-Block, Muster wie P25). SPA-Navigationen (`history.pushState`)
  setzen die Übernahme zurück; ein eigenes, nicht übernommenes Video wird dann
  entfernt. Grenzen (bewusst): nur ZDF-Hosts, kein Live, keine
  EME-verschlüsselten Filme, auth-pflichtige Beitrags-JSONs werden nicht
  nachgebaut — eine gesperrte Sendung scheitert wie auf der Seite am CDN.

Das WinForms-Control stellt die Schalter als statische Properties
`ServoWebViewControl.IndexedDbEnabled`,
`ServoWebViewControl.CssHasSelectorEnabled`,
`ServoWebViewControl.IntersectionObserverEnabled` und
`ServoWebViewControl.CssSvgPropertiesEnabled` bereit; das Beispiel setzt
alle vier **per Default an** (dafür ist die Web-Kompatibilität da), abschaltbar
über `SERVO_INDEXEDDB=0` / `SERVO_CSS_HAS=0` / `SERVO_IO=0` /
`SERVO_CSS_SVG=0`. Hinzu kommt `ServoWebViewControl.SvgSpriteInliningEnabled`
(SVG-Sprite-Polyfill, P23 — ein polyfillartender UserScript-Einsatz, deshalb
als solcher dokumentiert und abschaltbar; auf Seiten mit React-Hydration-
Anzeichen greift er verspätet ~5 s nach `load`, damit die Hydration keinen
#418 meldet); das Beispiel setzt auch ihn per
Default an, `SERVO_SVG_SPRITE=0` aus. Ebenso `ServoWebViewControl.CssAspectRatioEnabled`
(aspect-ratio an nicht-ersetzten Boxen, P24 — eine Servo-Pref, immer
einkompiliert, kein Cargo-Feature nötig): das Beispiel setzt ihn per Default
an, `SERVO_ASPECT_RATIO=0` aus. Und `ServoWebViewControl.HlsPlaylistFixEnabled`
 (HLS-Playlist-Rewrite, P25-Nachlese — ein polyfillartender UserScript-Einsatz
 gegen eine Kern-Lücke, deshalb dokumentiert und abschaltbar): anders als die
 Kompatibilitäts-Schalter standardmäßig **aus**; `SERVO_HLS_FIX=1` schaltet
 ihn im Beispiel an. Ebenso `ServoWebViewControl.ZdfHlsFallbackEnabled`
 (ZDF-HLS-Fallback, P26 — ebenfalls ein polyfillartender, zudem
 seitenbezogener UserScript-Einsatz): standardmäßig **aus**;
 `SERVO_ZDF_HLS=1` schaltet ihn im Beispiel an.

Es gibt weitere implementierte, aber per Pref ausgeschaltete APIs bei Servo
(z. B. `dom_web_animations_enabled`, `dom_webgl2_enabled`,
`layout_css_container_queries_enabled`, `layout_css_backdrop_filter_enabled`,
`dom_fontface_enabled`); diese Pref-Gates markieren nach Servos Kriterien
Unfertiges, ein pauschales Anschalten droht Rendering-Regressionen — sie bleiben
per Default aus. Seit P17 sind sie einzeln über einen **generischen
Pref-Schalter** erreichbar, der jede Pref von Servos `Preferences`-Struct
namentlich setzt:

- `servo_webview_set_pref(name, value)` (Export, prozessweit, ohne Handle):
  `name` ist der **Feldname** (`dom_web_animations_enabled`), nicht der
  Punktstil der servoshell-CLI — stylo-statische Keys wie
  `layout.css.has-selector.enabled` sind keine Felder und bleiben dem
  dedizierten Export vorbehalten. Der String-Wert wird nach dem Feldtyp
  geparst (bool aus `true|false|1|0`, sonst Zahlen-Text, String-Felder roh);
  Rückgabe `0` OK, `1` Name unbekannt, `2` Wert passt nicht zum Typ, `3`
  interner Fehler. Die zeitliche Wirkung folgt dem bekannten Muster: vor dem
  ersten `create` über die Builder-Preferences, danach sofort für neue
  Dokumente — wann sie sichtbar wird, hängt pro Pref ab, wo Servo sie liest
  (DOM-Bindungen bei Dokumentanlage → Neuladen; anderes sofort).
- `servo_webview_get_pref(name, buf, buf_len)` liest den aktuellen Wert als
  Text zurück (`0`/`1`/`2` Puffer zu klein/`3` nicht darstellbar),
  `servo_webview_pref_exists(name)` prüft den Namen panikfrei (`1`/`0`).
- **Aufzählung (P28):** `servo_webview_pref_count()` liefert die Zahl der
  Felder (am aktuellen Pin 181), `servo_webview_pref_name(index, buf,
  buf_len)` die Namen in Struct-Reihenfolge, `servo_webview_pref_type(name,
  ...)` den Feldtyp und `servo_webview_pref_default(name, ...)` den
  Ausgangswert aus `Preferences::default()` — alles nur lesend,
  prozessweit, panikfrei, Konventionen wie `get_pref`. Die Menge ist
  identisch mit dem, was servoshells Config-Seite zeigt (beide lesen
  `Preferences::all_fields()`, derive-generiert — synchronisiert sich
  automatisch mit jedem Checkout); die Stylo-Schalter (P16/P20) fehlen hier
  wie dort, da sie keine Felder sind.
- Servos generierte Zugriffe paniken bei unbekannten Namen und Typ-Mismatch —
  über FFI ein Prozess-Abort des Hosts. Der Export prüft darum vor jedem
  Zugriff `exists`/`type_of` und fängt Restfälle mit `catch_unwind` ab; ein
  Fehlaufruf kehrt mit Fehlercode zurück, statt den Host zu töten (getestet).

Das WinForms-Control reicht den Schalter als statische Methods durch:
`ServoWebViewControl.SetPreference(name, value)` (plus Komfort-Überladungen
mit `bool`/`long`/`double`, die invariant formatieren),
`GetPreference(name)` (`null` = unbekannt/nicht darstellbar) und
`PreferenceExists(name)`; seit P28 ergänzend `PreferenceCount()`,
`PreferenceNames()` (Enumerable, lazily), `GetPreferenceName(index)`,
`GetPreferenceType(name)` und `GetPreferenceDefault(name)`. Das Beispiel
wirft zusätzliche Paare aus der Umgebungsvariable `SERVO_PREF` (komma- oder
semikolon-getrennte `name=value`-Paare) vor der ersten Control-Erzeugung an;
mit `SERVO_PREF_DUMP=1` dumpet es vor dem ersten Fenster eine Zeile pro Feld
(`name | typ | aktuell | default`) in die Console; mit **F2** öffnet es
dasselbe interaktiv als Dialog (Liste mit Filterfeld, Setzen per
Doppelklick/Enter, „auf Default zurück"). Nur die Typen
bool/i64/u64/f64/String werden unterstützt — die eine Array-Pref
(`[f64; 4]`) wird mit Typfehler abgewiesen. Ob eine so aktivierte API
funktioniert, bleibt Servos „experimentell“-Urteil: das ist ein Hebel zum
Experimentieren, keine Kompatibilitätszusage.

## MIME-Typ-Eingriff (Rohtext statt „Unknown content type")

Servo klassifiziert gelieferte Content-Typen gegen eine feste Liste und kennt
als **Text** nur `text/plain` und `text/vtt` (`components/shared/net/
mime_classifier.rs`); ein `text/markdown` von der „Als Markdown anzeigen"-
Funktion der GitHub-Doku (wie CSV, YAML oder Logs) landet deshalb auf der
Fallbackseite „Unknown content type (…)". Das kann man ohne Kernänderung auf
der Embedder-Seite lösen: `WebViewDelegate::load_web_resource` läuft bei jedem
HTTP-Load, und `WebResourceLoad::intercept(WebResourceResponse)` ersetzt
Status, Header — also auch den `Content-Type` — und Body; eine unbeantwortet
gelassene Last beantwortet ihren Drop selbst mit `DoNotIntercept`, Durchlassen
ist also kostenlos und servo-seitig unversioniert vorgesehen.

Der Shim nutzt den Haken für eine **Regel-Tabelle nach URL-Endung,
Query- und Pfad-Muster**:

- Eingebaute Defaults (abschaltbar; P21, in P22 verbreitert): die 51 Endungen
  der MimeTypeExtension-Registry (MIT, https://github.com/ITAgnesmeyer/MimeTypeExtension,
  vendoriert unter `rust/vendor/mimetypes/`, generiert mit
  `rust/tools/gen_mime_defaults.ps1`), deren text/*-Typ Servo nicht selbst
  versteht - darunter `.md`, `.markdown`, `.csv`, `.tsv`, `.yaml`, `.yml`,
  `.log`, `.ini`, `.toml`, `.rtx`, `.ics`, `.vcf` - sowie die Query-Muster
  `?displayMode=plain` (Klickpfad "Als Markdown anzeigen" der GitHub-Doku) und
  `?plain=1` (github.com-Rohansicht) und das Pfad-Muster `/api/article/body`
  (der Rohtext-Endpunkt der GitHub-Doku, den deren `link rel=alternate` ohne
  jeden Parameter nennt - Nachtrag 2, an ihm scheiterten sowohl Endung als
  auch Query); alle mit Zieltyp `text/plain`. Muster sind nur der Auslöser -
  der Verdaulichkeits-Check nach dem Vorabruf hält HTML-Seiten mit solchen
  URLs weiterhin unangetastet.
- Der Host legt eigene Regeln dazu (`servo_webview_add_mime_rule`), auch mit
  anderem Zieltyp; als Zieltypen sind nur Servo-verdauliche Typen erlaubt
  (`text/plain`, `text/html`, `text/xml`, `application/xml`,
  `application/json`, `text/css`).
- Ein neu erzeugtes Fenster (`window.open`/`target=_blank`, also jeder
  Kind-View aus `servo_webview_accept_new_window`) **erbt** die Schalter und
  Host-Regeln der Eltern-View (P22-Nachtrag); ohne Vererbung stünde im zweiten
  Fenster nur die Defaults-Konfiguration.

Passt eine Dokument-Last (nur `GET`, nur Hauptnavigation/Popup, nur
`http`/`https`, keine Unter-Ressource) auf eine Regel **und** wäre ihr
gelieferter Typ für Servo unverstanden, beantwortet der Shim die Last mit dem
Zieltyp; sonst lässt er Servo selbst laden. Weil die Last nicht `Send` ist,
parkt sie der Delegate in einer Map auf dem Host-Thread; ein eigener Worker-
Thread (HTTP/1.1 auf `rustls` mit System-Roots plus `webpki-roots`, gzip/
deflate über `flate2`, 8 s Gesamtbudget, folgt bis zu 3 Redirects) ruft die
URL vor und liefert Status/Typ/Body; beantwortet wird im nächsten `pump`-Tick,
nichts blockiert den Event-Loop. Ausstiegsgründe (dann Durchlassen):
Abruffehler, nicht-2xx nach Redirects, Body über 8 MiB, `Content-Encoding`
`br`/`zstd`/`compress`, oder der gelieferte Typ ist für Servo ohnehin verdaulich
(html/xhtml/`+xml`/css/plain/vtt/js/json/font/Bild/Media) — den Typ erfährt der
Shim aber erst durch den Vorabruf, also folgt dann ein zweiter Load durch Servo
selbst (Nebeneffekt im Server-Log; das Ergebnis bleibt korrekt).

- `servo_webview_set_mime_retype(handle, 1|0)`: Master-Schalter je View
  (Default an), wirkt ab der nächsten Navigation.
- `servo_webview_set_mime_defaults(handle, 1|0)`: Defaults an/aus.
- `servo_webview_add_mime_rule(handle, suffix, target)` → Id (`0` = abgelehnt),
  `servo_webview_remove_mime_rule` (`0`/`1`/`-3`), `servo_webview_clear_mime_rules`.

Im WinForms-Control entsprechen `ServoWebViewControl.MimeRetypeEnabled` und
`MimeDefaultsEnabled` (dürfen schon vor der Erzeugung gesetzt werden und werden
dann beim Verdrahten nachgetragen), `AddMimeRule`/`RemoveMimeRule`/
`ClearMimeRules`; das Beispiel hält den Eingriff standardmäßig an,
`SERVO_MIME=0` schaltet ihn ab.

Grenzen der Bauart: Auslöser ist die URL-Endung oder ein Query-Muster — den
gelieferten Typ kennt man erst nach dem Vorabruf; was von beidem nicht getroffen
wird, bleibt Servo selbst überlassen (das Klick-Ziel der GitHub-Doku heißt
übrigens `/api/article/body?pathname=…&displayMode=plain` und trifft über das
Muster). Und der Vorabruf führt nur
die Cookie-Zeile der Originalanfrage mit, tauscht aber keinen Vorrat mit Servo
— bei Fehler oder Redirect-Kette ohne Ziel wird deshalb lieber durchgelassen
als falsch umbenannt (Login-geschützte Rohtexte erscheinen also weiterhin als
Servo-Fallbackseite, aber nicht kaputter).

## Async Clipboard (`dom_async_clipboard_enabled`)

Die Clipboard-API der Seite (`navigator.clipboard.readText/writeText`) versteckt
Servo hinter einer Pref, die per Default **aus** ist (`components/config/
prefs.rs:479`). Die Einbettungsseite ist dagegen fertig: `ClipboardDelegate`
hat eine Default-Implementierung über `arboard` (Feature `clipboard` ist im
servo-Crate Standard), die Embedder-Brücken `GetClipboardText`/
`SetClipboardText`/`ClearClipboard` bedient der Kern bereits (`servo.rs:637`).
Der Shim braucht deshalb **keinen neuen Code** — nur den Hebel aus P17:

```csharp
// vor der ersten Ladung setzen (Beispiel: SERVO_PREF="dom_async_clipboard_enabled=true")
ServoWebViewControl.SetPreference("dom_async_clipboard_enabled", "true");
```

Wirkt für neue Dokumente (DOM-Bindung bei Dokumentanlage — nachsetzen mit
Neuladen). Getestet: Sonde mit `writeText('P35')` + `readText()` → Pref aus:
`navigator.clipboard` fehlt (`undefined`); Pref an: Roundtrip über die
Windows-Zwischenablage (`R:P35`).

Grenzen: Die Spec-Berechtigungsprüfung (Schritte „check clipboard read/write
permission“) ist im Kern als TODO angelegt (`components/script/dom/clipboard/
clipboard.rs:110/137`) — die API hängt aktuell **allein an der Pref**. Sollte
der Kern sie nachrüsten, läuft sie über `request_permission`
(`webview_delegate.rs:1049`), das der Shim nicht beantwortet (Default: Deny);
nachrüstbar auf der Delegate-Basis von P30 ([P35](../plans/p35-async-clipboard-pref.md)).

## Persistente Profile (`storage_directory`)

Servo sammelt **alles Persistent eines Laufs in einem Zielverzeichnis** —
dem Profil: IndexedDB (unter `client-storage-v1\` als SQLite-Dateien pro
Origin-„Bottle“), Web Storage, HTTP-Caches, Cookies (`cookie_jar.json`),
HSTS-Liste (`hsts_list.json`) und `auth_cache.json`. Ohne Angabe ist das ein
**temporäres** Verzeichnis (tempfile), das Servo beim Beenden löscht — der
Hintergrund der P16-Anmerkung zu IndexedDB.

- `servo_webview_set_storage_dir(path)` (Export, prozessweit, ohne Handle,
  P18) setzt Servos `Opts.storage_directory` auf einen persistenten Pfad:
  Das Verzeichnis wird beim Aufruf sofort angelegt (`fs::create_dir_all`),
  ungültige Pfade kehren mit Fehlercode zurück, statt spät in `build()`
  zu panicen. Wirksam nur **vor dem ersten `create`** — Servo initialisiert
  die globalen `Opts` einmalig aus dem Builder (OnceLock, dasselbe Muster
  wie bei den Builder-Preferences in P15–P17); danach meldet der Export
  `3` (zu spät) — das angeforderte Verzeichnis wird dabei allerdings
  trotzdem schon angelegt, nur ohne jede Wirkung.
- Das WinForms-Control stellt dazu die statischen Properties
  `ServoWebViewControl.StorageDirectory` (get: gesetzter Pfad oder `null` =
  temporär) und `bool TrySetStorageDirectory(path)` (Rückgabe: wurde die
  Setzung wirksam?) bereit.
- Die Beispiel-App nutzt per Default `%LOCALAPPDATA%\ServoWebViewExample\profile`;
  `SERVO_DATA_DIR` übersteuert den Pfad, mit `SERVO_DATA_DIR=""` bleibt es
  beim temporären Verzeichnis.

Grenzen: ein Profil pro Prozess (alle Views teilen die eine Instanz, P8);
zwei Prozesse parallel auf demselben Profilord sind ungetestet
(SQLite-Sperrfragen); der private Modus bleibt immer temporär; das Profil
löscht niemand von selbst — Aufräumen ist Aufgabe des Hosts. Getestet:
IndexedDB-Schreiben, **Prozessneustart**, Wert wieder gelesen; Cookies und
HSTS Liste liegen danach ebenfalls im Profilord.

## Cache-Ziel, Root-Zertifikate, hosts-Datei (`Opts`-Nachbarn)

P36 hat die drei übrigen Dateipfad-Felder von Servos `Opts`
(`components/config/opts.rs:71-78`) nach demselben Muster exponiert wie
P18 das Speicherziel — alle **vor dem ersten `create`**, prozessweit, Codes
wie `set_storage_dir`:

- `servo_webview_set_cache_dir(path)` → `Opts.cache_directory`: der
  HTTP-Disk-Cache (`cache.sqlite3` samt `-shm`/`-wal`, `net/disk_cache.rs:85`)
  landet dort statt in einem beim Beenden gelöschten Temp. **Achtung:**
  geschrieben wird nur, wenn die Pref `network_http_disk_cache_enabled` an
  ist (P17-Hebel, Default **aus**, `config/prefs.rs:635`) — der kleine
  Memory-Cache (`network_http_cache_size`, Default 5000) verdichtet bei
  Verdrängung aufs Disk-Cache-Backend. Servoshell ruft ergänzend beim
  Herunterfahren `store_http_cache_to_disk` auf (`ports/servoshell/desktop/
  app.rs:266`); der Shim nicht — bei Kill bleiben die letzten Einträge im
  Memory-Anteil. Getestet: Pref an + `SERVO_CACHE_DIR` → Dateien im Zielord.
- `servo_webview_set_certificate_path(path)` → `Opts.certificate_path`
  (PEM-Datei, übersteuert die Plattform-Roots) und
  `servo_webview_set_host_file(path)` → `Opts.host_file` (eigene
  Namensauflösung; Details und Grenzen im [TLS-Kapitel](02-umgebung-und-fehlerbilder.md#tls)).
  Beide prüfen auf Dateivorhandensein (`2`), weil der Kern eine fehlende
  Datei stillschweigend ignorieren würde; funktional ausgetestet sind sie
  wie in P19 vereinbart nicht. `ignore_certificate_errors` ist bewusst
  nicht exponiert (Sicherheit).
- .NET: `CacheDirectory`/`CertificatePath`/`HostFile` (statische Properties)
  und `TrySetCacheDirectory`/`TrySetCertificatePath`/`TrySetHostFile` wie
  bei `StorageDirectory`. Beispiel: die Umgebungsvariablen
  `SERVO_CACHE_DIR`, `SERVO_CERT_FILE`, `SERVO_HOST_FILE` (_unset_ =
  Servo-Default).

---

[◀ 5 JavaScript und Inspektion](05-javascript-und-inspektion.md) · [Inhaltsverzeichnis](../embedding.md) · [7 Die .NET-Hostbibliothek ▶](07-net-hostbibliothek.md)
