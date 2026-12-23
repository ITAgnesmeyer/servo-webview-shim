# P41 — Wikipedia-Crash im Script-Thread (Upstream-Beobachtung)

Status: ✅ (abgeschlossen 23.12.2026 — hermetischer Repro, Mechanik
charakterisiert; keine Shim-Änderung, Grenze dokumentiert)

## Beobachtung

Der Beispiel-Host mit aktuellem Checkout (`D:\servo\servo` @ `91b6a64324c`)
crasht beim Laden von **wikipedia.org** hart:

- Exit-Code `0xc0000409`, Subcode 0x39 = **FAST_FAIL_CONTROL_INVALID_RETURN_ADDRESS**
  (Shadow-Stack-Verletzung: Rückadresse passt nicht — Stack-/Callflow-Korruption,
  kein Heap-Befund).
- Thread: *Script*. Mit passender PDB zeigt der Dump oben `ntdll!RtlFreeHeap`
  (direkt am `ret`) herauskommend aus `script::dom::node::Node::insert`,
  darunter JS-Ketten: `js::jit::DoCallFallback → js::RunScript/Interpret →
  js::InternalCallOrConstruct → generic_method` (DOM-Binding-Methode) — ein von
  Page-JS aufgerufener DOM-API-Aufruf läuft in einen defekten Rückkehrpfad.
- `de.wikipedia.org` crasht **nicht**, `en.wikipedia.org` crasht (2–4 s);
  servo.org, Datei-Seiten, Delay-Server laufen im selben Binary stabil.
- Crash-Dumps: `%LOCALAPPDATA%\CrashDumps\ServoWebViewExample.exe.*.dmp`;
  Lesart: `cdb -z <dmp> -y <target>\release -c ".ecxr; k 40; q"`
  (`C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe`).

## Bisect — Regression ausgeschlossen

- Eltern-Rev `8582d8f4ab0` (vor `2780941c4bc` „rooted_vec in Node::insert“):
  crasht ebenfalls → #51025 entlastet; der ursprüngliche heiße Verdacht ist tot.
- Baseline `1884f3b2cd8` (21.12., letzter guter Checkout): **crasht auch** →
  **kein Regressionsthema der Dezember-Pulls**, Bisect-Ast verworfen.
- Hauptstrang `6966f3f` mit Primär-Profil (debug_assertions + overflow_checks):
  crasht nach 3,5 s → Profil-/UBSan-Hypothese tot.

## Lokales Repro — der Durchbruch

Volles Repro **ohne Live-Zugriff auf den Trigger** (Harness im Repo-Arbeitsverzeichnis
`D:\servo-p41\`: `p41-staticsrv.ps1`/`p41-rec.py` + `p41-swaprun.ps1`):

| Konfiguration | Ergebnis |
|---|---|
| Mirror `mp.html` + echtes CSS, ohne JS | läuft |
| Mirror + echtes `startup.js` (71 KB) | **crasht** (1,7–5,4 s) |
| … + zweiter Startup-Fetch als 404 (`-JsOnce`) | läuft |
| … + Startup als `text/plain`+`nosniff` (Fetch ja, Ausführung nein) | läuft |
| … + Startup als leerer Stub | läuft |
| nur minimales HTML (ein `<script async>`) + startup.js | läuft |
| … + `SERVO_SCRIPTS_BLOCKED=1` (Skript-Fetches canceln) | läuft |
| h2/TLS-Server + Mirror | läuft (h2 braucht es nicht) |
| hermetisch: Startup umgebogen, **Modul-JS nur als Stub** | läuft |
| hermetisch: Startup umgebogen, Modul-Cache **echter centralNotice-Payload** | **crasht** (3/3, 1,4–1,9 s) |

Wichtige Klarstellungen:

- `SERVO_JS=0` verhindert den Crash **nicht und kann es nicht**: Der Schalter
  regelt im Shim nur host-seitiges `evaluate_script`/Brückenscript (P32/P33),
  nicht Page-JS. Echter Page-Hebel ist `SERVO_SCRIPTS_BLOCKED` (blockt Fetches
  mit `Destination::Script`; Inline-Skripte laufen weiter).
- Der MediaWiki-Loader in `startup.js` verbiegt Modul-Nachläufe über
  `addSource({"local":"https://en.wikipedia.org/w/load.php",…})` auf **live** —
  deshalb crashte auch das vermeintlich „lokale“ Repro erst über echte
  Wikimedia-Antworten. Hermetisch wird es erst, wenn der `load.php`-Verweis auf
  den lokalen Server umgeschrieben wird (`p41-hermetic.py`) und die
  Modul-Antworten aus einem lokalen Cache kommen (`p41-rec.py`).
- Ohne Cache-Header holt Servo jede Ressource **zweimal** (spekulativ +
  Parser). Doppel-Fetch allein ist nicht der Trigger (tritt auch in
  absturzfreien Läufen auf).

## Modul-Bisect — centralNotice-Payload als Auslöser

Der crashende Payload ist die Misch-Antwort `modules=ext.centralNotice.…`
(~859 KB, 73 `mw.loader.impl`-Sektionen inkl. jquery, oojs, mediawiki-Kern,
Vector-Skin, wikimediaEvents). Systematisches Tauschen von Sektionen gegen
Stubs/Weglassen (`p41-cnparse.py` → `cn/modNN.js`, `p41-cnvar.py`, Serve-Zweig
in `p41-rec.py`) ergibt:

| Variante | Ergebnis |
|---|---|
| ganzer Payload (Serve-Datei = Cache-Inhalt) | **crasht** |
| jede Hälfte für sich (0–36 / 37–72), Rest fehlt | läuft |
| eine ganze Gruppe ersetzt (centralNotice 00–08 oder 00–04) | läuft |
| Einzelmodul weggelassen oder als Stub (z. B. `centralNotice.display`) | **crasht weiter** |
| Payload + ~150 KB String-Füllmaterial (Masse wie voll) | läuft |
| 300 leere `impl()`-Registrierungen (Struktur ohne Inhalt) | läuft |
| reale Gruppen 00–36 **12× dupliziert** (6,2 MB Parse-Last) | läuft |
| ganzer Payload 2×/3× dupliziert | **crasht** (5,9 s / 1,6 s) |

Mechanik danach: **weder Inhalt noch Menge, sondern ein Timing-Fenster.**
Der Crash braucht reale Arbeit aus *allen* Gruppen des Payloads
(banner-Kaskade, jquery/mediawiki-Kern, Seite/Skin, `page.ready`/toc/util);
fällt eine ganze Gruppe weg, schließt sich das Fenster, ein fehlendes
Einzelmodul oder Mehrlast verschieben es nur in der Zeit. Das Bild passt zum
Dump: DOM-Insertions-Kaskade aus Modul-Fabriken/Ready-Callbacks, die
parser-seitige `Node::insert`-Arbeit überlappt — die Shadow-Stack-Verletzung
sitzt genau an dieser Insert-Stelle. Der Halbierungsbaum (Läufe R3–R24 im
Protokoll) trägt diese Charakterisierung; weiter als bis auf „volle
Gruppen-Anwesenheit“ lässt sich der Payload nicht isolieren, ohne die Kaskade
selbst zu unterbrechen (jede Einzelentfernung schließt das Fenster wieder).

**Dump-Gegenprobe:** Der hermetische Crash (Dup-Lauf) zeigt mit passender PDB
dieselbe Signatur wie der Live-Crash (`ntdll!RtlFreeHeap+0x202` aus
`script::dom::node::Node::insert+0x11df`, darunter `generic_method`/JS-Kette)
→ lokales Repro und Live-Phänomen sind derselbe Fehler.

## Reproduktions-Rezept (hermetisch, ohne Wikipedia-Zugriff)

1. `python D:\servo-p41\p41-rec.py --port 8801 --seconds 300` (ein Aufnahme-Lauf
   gegen live baut `cache\` inkl. centralNotice-Payload; danach `--serve`-Zweig).
2. `python D:\servo-p41\p41-hermetic.py <port>` biegt `startup.js` →
   `startup-local.js` (load.php-URL auf localhost).
3. Serve: `… --serve centralNotice=D:\servo-p41\cn\full.js`.
4. `.\p41-swaprun.ps1 -Dll <shim> -Url http://127.0.0.1:8801/ -Secs 40`
   → `EXITED code=0xc0000409 nach ~1,5 s`, Titelmarke bleibt stehen.

## Einordnung und Grenze (AGENTS-Option 3)

- Kein Shim-Hebel: der Fehler entsteht im **unveränderten** Servo-Kern
  (script-rs `Node::insert` + SpiderMonkey-Aufrufpfad) unter Wikipedia-typischer
  Modul-Kaskade. Upstream-Kommunikation ist hier bewusst nicht vorgesehen.
- Shim-/Host-seitige Linderung existiert bereits: `SERVO_SCRIPTS_BLOCKED=1`
  (P32) verhindert den Crash, weil die Skript-Kaskade gar nicht erst anläuft —
  um den Preis fehlender Skripte. Das Beispiel kann den Schalter setzen;
  eine automatische Wikipedia-Ausnahme wäre Polyfill-Archäologie und bleibt
  daher aus.
- Fürs Auge: `en.wikipedia.org` ist mit aktuellem Checkout als **hardcrashend**
  zu betrachten (nicht „nur“ fehlerhaft gerendert).

## Bisect-Methodik (bewährt, ohne Servo-Änderung)

- Worktree des Checkouts: `git -C servo worktree add --detach D:\servo-p41\servo <rev>`
  (Hauptbaum unangetastet).
- Shim-Kopie mit identischer Pfadkonvention (`../../servo` relativ zu `rust/`):
  `D:\servo-p41\shim\rust` — Build gegen geteiltes `D:\servo\servo\target`
  (`CARGO_TARGET_DIR`); ≈ 13 min pro Datenpunkt.
- Achtung: `target\release\servo_webview_shim.dll` wird überschrieben — jede
  Datenpunkt-DLL sofort wegsichern; vor dem Dump-Lesen das **PDB backuppen**
  (PDBs altern mit jedem Build, sonst ist der Dump offset-verschmiert).
- Ältere Revs brauchen den Shim-Stand vor P40 (`a348ba6`, Worktree
  `D:\servo-p41\shim-at-p39`) — `webview.stop()` fehlt dort noch.
- WER drosselt Dumps bei schnellen Crash-Folgen — Abstände einplanen.

## Randnotiz

Während der Isolierung entstand die Mess-Infrastruktur für P40-Schritt 4
(Delay-Server, Tasten-Harness); deren Gruben (VK-Nummern, Shift-Scan-Code,
TopMost vor Screen-Capture) stehen in `p40-stop-und-pinch.md` unter
„Befunde aus Schritt 4“.
