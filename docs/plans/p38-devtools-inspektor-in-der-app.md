# P38 — Echter DevTools-Inspektor in der App (RDP-clientseitig)

Status: ✅ (fertig; Servo-Seite unangetastet — Seiten-Highlighting und
Live-Mutationsanzeige bleiben Grenzen, siehe die beiden „Befund“-Abschnitte)

## Ausgangslage

P31/Nachtrag hat gezeigt: Servos eingebauter DevTools-Server spricht das
Firefox-Remote-Debugging-Protokoll (RDP), und ein echter Firefox kann sich
daran anhängen (`about:debugging` → `localhost:7000`). Der Umweg ist aber ein
zweites Programm mit eigenem Fenster. Die Frage war, ob „echte DevTools“ auch
**in** der App gehen — die Firefox-Werkzeugoberfläche ist Chrome-Code und nicht
extrahierbar; ein eigener Client auf demselben Protokoll dagegen sehr wohl.

## Idee

Die Bibliothek bekommt einen schlanken RDP-Client (nur TCP + JSON-Packete,
kein Firefox-Code) und erweitert das bestehende Mini-DevTools-Fenster (P13)
um einen **Inspektor**: DOM-Baum aus dem Walker-Actor, Style-Regeln aus dem
PageStyle-Actor. Ein Seiten-Highlight über den Highlighter-Actor war geplant,
muss aber entfallen (upstream-Panic, siehe „Befund“-Abschnitte). Die Konsole bleibt wie
sie ist (nativer P31-Kanal — der ist schneller als jeder RDP-Umweg).

## Protokoll-Realität (aus dem unveränderten Servo-Checkout, Lesestoff)

- **Transport** (`components/devtools/protocol.rs`): TCP, Pakete als
  `ByteLaenge:JSON` (ASCII-Dezimalzahl, Doppelpunkt, UTF-8-JSON). Kein HTTP.
  Beim Verbinden sendet der Server unaufgefordert das `root`-Form.
- **Handshake** (`actors/root.rs`, `actors/tab.rs`): `root.connect` (leere
  Antwort) → `root.listTabs` → `{tabs:[{actor,url,title,selected,…}]}` →
  `tab.getTarget` → `frame`-Form mit `inspectorActor`/`consoleActor`.
- **Inspektor** (`actors/inspector.rs`): `getWalker` → `{walker:{actor}}`,
  `getPageStyle` → `{pageStyle:{actor}}`, `getHighlighterByType` (Typ wird
  ignoriert) → `{highlighter:{actor}}`, `supportsHighlighters` → `true`.
- **Walker** (`actors/inspector/walker.rs`): `documentElement` → `{node}`,
  `children {node}` → `{nodes[],hasFirst,hasLast}`, `querySelector
  {node,selector}` → `{node,newParents}`, `innerHTML`/`outerHTML {node}` →
  `{value:{type:"longString",actor,length,initial}}` (Fortsetzung über
  LongString `substring`), `watchRootNode` → Antwort + `root-available`-
  Meldung, Mutationen: `newMutations`-Meldung → `getMutations` →
  `{mutations:[{type:"attributes",target,attributeName,newValue}]}` —
  **nur Attributänderungen** (Kernseite noch binär), kein Kind-Zuwang.
- **Knotenform** (`actors/inspector/node.rs`): `actor,nodeName,nodeType,
  nodeValue,attrs[],numChildren,inlineTextChild,isDisplayed,…` — direkt
  verwertbar.
- **Style** (`actors/inspector/page_style.rs`, `style_rule.rs`):
  `pageStyle.getApplied {node}` → `{entries:[{rule:{actor,selectors[],
  declarations:[{name,value,priority,isUsed}],type:100,traits},inherited}]}`;
  `getComputed {node}` ebenfalls. `styleRule.setRuleText` existiert,
  erreicht aber (P31-Grenze) die Darstellung nicht ⇒ **v1 zeigt Regeln,
  editiert sie nicht**.
- **Highlighter** (`actors/inspector/highlighter.rs`): `show {node}` /
  `hide` — nach Datei-Kopf zeichne der Actor „derzeit nichts“ auf Servo-Seite
  (er antwortet nur); der tatsächliche Kern-Pfad `HighlightDomNode` endet in
  einem `.unwrap()` und **panickt** bei toter Pipeline — siehe nächsten
  Abschnitt.

## Befund: Highlighter-Panic (warum `show`/`hide` nicht gerufen werden)


Im UI-Smoke panizierte der DevTools-Server nach dem ersten `highlighter.show`:

```
panicked at components/devtools/actors/inspector/highlighter.rs:141:
called `Result::unwrap()` on an `Err` value: Disconnected
```

Kette (alles im unveränderten Kern gelesen): `HighlighterActor::show` →
`instruct_script_thread_to_highlight_node` → `BrowsingContextActor::script_chan()`
→ IPC-Sendeversuch `DevtoolScriptControlMsg::HighlightDomNode`; ist der
Empfänger dieser Pipeline bereits weg (Navigation/Tab-Leben), liefert der
`send` `Err(Disconnected)` und das `.unwrap()` tötet den **Client-Thread des
 Servers** (`lib.rs::handle_client`) — das Socket bleibt offen stehen, und von
da an timeoutet **jeder** RDP-Call, ohne dass der Client es merkt.
Reproduziert: derselbe Call funktioniert direkt nach frischem Verbindungsaufbau
und stirbt nach einer Navigation („Neu laden“). Da der Actor laut eigenem
Datei-Kopf oberflächlich ohnehin *nichts* hervorhebt („it only replies and
changes nothing on Servo’s side“), ist der Verzicht verlustfrei:

- `ServoDevTools.cs` ruft `show`/`hide` nie; die Panel-Kommandos
  `select`/`unselect`/`hover` sind bewusst antwortlose No-ops (Kommentar im
  Code), `DevTools.html` sendet kein hover mehr und markiert die Auswahl nur
  im eigenen Baum (`selrow`).
- Zur Härtung meldet `RdpAsync` jeden RDP-Fehler jetzt als `ev:rdperror` ins
  Panel und macht bei Timeout genau **eine** Neueinwahl (`ProbeRdpAsync` mit
  Re-Attach, per `_probing`-Flag gegen Selbstauslösung geschützt) samt einem
  Wiederholungsversuch des Kommandos.
- **Tab-Zuordnung**: `browserId` im Tab-Form ist eine verbindungsisolierte
  Zahl (`id.rs`), kein WebViewId-Durchgriff — deshalb **Token-Sonde**: das
  Panel setzt per P11-Eval `window.__servoDtProbes[token]=1` ins Ziel und
  liest den Schlüssel über `frame.consoleActor.evaluateJS` pro Tab zurück;
  bei mehreren gleichartigen Tabs ist nur der Ziel-Tab eindeutig.
  Fallback: URL-Vergleich, dann `selected`.

## Befund: Mutations-Bindung nach Verbindungsende (warum kein `getMutations` mehr gerufen wird)

Der zweite Panic derselben Klasse trat im finalen Smoke auf — **ohne** jeden
Highlighter-Einsatz, nur aus „Neu laden“ + „Neu aufbauen“ + Klick:

```
panicked at components/devtools/actor.rs:382:  No script id for actor NodeActor44
panicked at components/devtools/actor.rs:370:  No actor for script id b4fd80e5…
```

Kette (im unveränderten Kern gelesen): Beim **Verbindungsende** räumt der
Server seine Zuordnungen beider Richtungen leer
(`purge_client_session_actors`, actor.rs:423–429), der Walker-Actor aber
behält seine **Mutations-Warteschlange** mit Knoten-Script-IDs des alten
Dokuments (walker.rs:399–403, Ablage ohne Übersetzung). Das nächste
`getMutations` nach einer (Wieder-)Verbindung übersetzt diese Einträge und
panic-t dabei auf der leeren Registry — wieder stirbt der Client-Thread des
Servers, das Socket hängt, der nächste Call läuft in den 20-s-Timeout
(der `RdpAsync`-Selbstheilungspfad funktioniert hier, kostet aber die
Wartezeit). Derselbe stale-Gedanke steckt auch hinter dem
`documentElement`-Panic, wenn man nach einer Navigation den Baum nur auf der
**alten** Connection neu abfragt.

Konsequenz (Host-Seite, Kern unangetastet):

- `OnRdpNotification` ignoriert `newMutations` jetzt bewusst (Kommentar im
  Code); ein Abruf erfolgt nie mehr, die Warteschlange läuft unverändert ins
  Leere. Verlust: die (neue) Live-Attributanzeige im Baum — der Baum selbst
  zeigt nach Expand ohnehin den aktuellen Zustand.
- „Neu aufbauen“ im Panel löst jetzt `rdp.retry` aus (komplette
  **Neuverbindung** samt frischem Walker), statt den Baum auf der alten
  Connection neu abzufragen; der ok-Pfad des Panels lädt den Baum danach
  selbst nach. Damit bleibt im regulären Betrieb kein stale-Actor-Pfad mehr
  übrig, und die automatische Neueinwahl in `RdpAsync` nutzt denselben
  frischen Verbindungsweg.

Nach beiden Umstellungen: „Neu laden“ + „Neu aufbauen“ + Expand + Auswahl
ohne jeden Timeout-Eintrag und **panic-frei** im stderr-Log (verifiziert
23.12.2026).

## Schritte

1. **Schritt 1 — `dotnet/ServoWebView/ServoRdp.cs`** (intern): connect +
   Framing + serialisierte Requests + Notification-Event; Fehler als
   Exception, EOF = geschlossen.
2. **Schritt 2 — `ServoDevTools.cs`**: RDP-Zweig beim Öffnen (nur wenn
   `DevToolsPort > 0`): Handshake, Tab-Sonde, Actor-Namen walker/pageStyle
   merken; neue Panel-Kommandos `tree.root/tree.children/style.applied/
   node.html/rdp.retry` (`select/unselect/hover` bleiben als antwortlose
   No-ops stehen — Begründung im ersten „Befund“-Abschnitt); `root-available`
   an die Seite melden, `newMutations` bewusst ignorieren (zweiter Befund);
   Token beim Schließen entfernen; `RdpAsync` mit Fehlermeldung + einer
   Neueinwahl über frische Connection.
3. **Schritt 3 — `DevTools.html`**: Reiter „Inspektor“ (Taste F2, F1 =
   Konsole): DOM-Baum mit Lazy-Expand, Klick = Auswahl (nur im Panel
   markiert), Reiter-Wechsel lädt den Baum automatisch, wenn die Verbindung
   steht; rechts Eigenschaften + CSS-Regeln (eigene und geerbte) +
   innerHTML-Auszug (`initial`); Statuszeile ohne Server („SERVO_DEVTOOLS=1
   …“), „Neu aufbauen“ nach Navigation, „Neu verbinden“ bei abgerissener
   Verbindung.
4. **Schritt 4 — Test + Doku**: Build 0 Warnungen/0 Fehler; UI-Smoke mit
   `SERVO_DEVTOOLS=1` über UIAutomation (maximiertes Panel, 1:1-Koordinaten):
   Reiter-Wechsel ⇒ Baum; head/div#box/body ausgewählt ⇒ Eigenschaften +
   CSS-Regeln (inkl. `.headline`, Vererbungskette) + innerHTML complete
   longString; Expand/Collapse per Pfeil; „Neu laden“ + „Neu aufbauen“ +
   Expand + Auswahl ⇒ alles ohne `RDP […]-Timeout`-Eintrag und panic-frei
   im stderr-Log (dieser Pfad panic-tete vor dem Mutations-Fix noch in
   actor.rs:382); Konsole danach blank. Doku-Kette (README-Grenze,
   embedding/05, CHANGELOG) + Plan auf ✅.

## Grenzen (bewusst)

- Keine Stylesheet-Verwaltung, kein Debugger, keine Netzwerk-Timeline
  (diese Actoren sind in Servo teils nur Stubs; Firefox zeigt dort dasselbe).
- Style-**Änderungen** bieten wir nicht an, weil sie (P31-Beobachtung) die
  Darstellung nicht erreichen — Anzeige ist ehrlich, Bearbeitung wäre Schein.
- **Kein Hervorheben in der echten Seite** (Auswahl/Hover): der Highlighter-
  Actor hebt laut Kern nichts hervor und panic-t bei toter Pipeline (Befund
  oben) — Markierung nur im Panel-Baum.
- **Keine Live-Mutationsanzeige**: der Mutations-Abruf muss entfallen, weil
  die Warteschlange des Walkers Verbindungsende mit Bindungen ins alte
  Dokument überlebt und die Übersetzung panic-t (zweiter Befund oben);
  Structural-Changes und Attributänderungen sieht man nach „Neu aufbauen“
  oder Reload des Baums.
- Der RDP-Client braucht den Kernel-DevTools-Server (`DevToolsServerEnabled`);
  ohne ihn bleibt das Fenster ein reines Konsolen-Panel wie bisher (P13).
