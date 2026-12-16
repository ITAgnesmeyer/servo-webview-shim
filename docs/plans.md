# Arbeitsplan: Abarbeitung der „Bekannten Grenzen / To-dos“

Stand: jeweils aktuell gehalten; ✅-Einträge nennen den umsetzenden Commit.
Reihenfolge = Ausführungsreihenfolge; jeder Punkt = ein Commit (mit Doku-Freshhold).

Legende: ⬜ geplant · 🟨 in Arbeit · ✅ fertig · ⛔ nicht umsetzbar (Begründung im Punkt)

## P1 — Bridge: Seiten-Metadaten (URL/Titel/Ladestatus, window.close, Crash) ✅

Ziel: erster Teil des Delegate-Punkts — „Title/URL-Änderungen, close“.

- **Shim**: `FrameDelegate` erhält `HostMeta` (Muster = bestehende `HostStatus`-Bridge):
  puffert `url`/`title`/`load_status` und feuert bei jeder Änderung **synchron im
  `pump`** einen C-Callback. Exporte:
  - `servo_webview_set_page_info_callback(handle, cb, user_data)` mit
    `cb(user_data, url, title, load_status)` (`title` darf `NULL` sein; Status:
    0 Started, 1 HeadParsed, 2 Complete, 3 Stopped);
  - `servo_webview_set_close_callback(handle, cb, user_data)` mit
    `cb(user_data, reason)` — `notify_closed` (`reason = NULL`) und `notify_crashed`
    (Grund als UTF-8) laufen hier zusammen; der Host muss dann die WebView abbauen.
- **Host** (`ServoWebViewControl`): Events `PageInfoChanged` (kein Reload-Seiteneffekt:
  `Url` wird aus der Seite **nur nachgezogen**, navigiert nicht selbst) und
  `PageClosed(reason)`; `IsLoading`-Property. `MainForm` zeigt den Seitentitel im
  Fenstertitel. Abmeldung vor `destroy` wie bei Status.
- **Entfernt** die dokumentierte Grenze „`Url` ändert sich bei Seiten-Navigation nicht“.
- **Verifikation**: servo.org → Titel im Fenster; Klick auf Link → URL/Titel aktualisiert.
- Risiko: gering (Pattern existiert).
- Umsetzung: Commit `3f21bd4`.

## P2 — Zoom per Strg+Wheel ✅

- **Host nur**: `OnMouseWheel` mit `e.Control` → `ZoomIn`/`ZoomOut` nach Delta-Vorzeichen,
  Ereignis wird **nicht** an Servo weitergereicht (sonst doppelte Wirkung); Tastatur-Pfad
  bleibt. README-Featureliste + embedding.md-Zoom-Abschnitt nachziehen.
- Verifikation: automatisiert (Scrollbar-Range als Zoom-Beweis, wie bisher).
- Umsetzung: Commit `3eff496`.

## P3 — Bridge: Embedder-Controls (Select-Dropdown, Tooltip, JS-Dialoge) ✅

Ziel: zweiter Teil des Delegate-Punkts — „Dialoge … Dropdowns/Tooltips sind nicht gebridgt“.
Alle drei kommen über dasselbe `show_embedder_control`, das Kontextmenü-Muster wird
generalisiert:

- **Shim**: Registry offener Controls (Seriennummer → `EmbedderControl`; **Lebensdauer
  bis Antwort**, `Drop` antwortet automatisch mit „Abbruch“).
  - `SelectElement`: `ServoSelectCallback(id, options[], count, multiple, x, y, w, h)`;
     Optionen **flach** serialisiert (`ServoSelectOption { option_id, label, selected,
     enabled, group }`), Optgroup-Köpfe als nicht-wählbare Zeilen (`option_id =
     u32::MAX`). Export `servo_webview_select_response(handle, id, option_ids, count,
     commit)` — das `commit`-Flag trennt „Abbruch/unverändert“ (`commit = 0`) von
     „leere Auswahl bestätigen“ (`commit = 1`), weil `count = 0` beides bedeuten kann.
  - `Tooltip`: `ServoTooltipCallback(id, text)`; **text = NULL** heißt „schließen“
    (Servos `TooltipControl` trägt keine Position — Anzeige am Cursor).
  - `SimpleDialog`: `ServoDialogCallback(id, art, nachricht, default)` (art:
    0 alert, 1 confirm, 2 prompt); Export
    `servo_webview_dialog_response(handle, id, accepted, text)` (text nur bei prompt).
  - `hide_embedder_control(id)`: Eintrag entfernen; Select/Tooltip bekommen ihre
    Schließ-Notification (Dialoge haben keine Host-UI, die man schließen müsste).
  - ColorPicker/FilePicker/IME: bewusst nicht durchgereicht, Drop = Abbruch.
- **Host** (`ServoWebViewControl`): Dropdown = randlose OwnerDraw-ListBox im
  ToolStripDropDown-Popup am Elementrechteck; Tooltip = `ToolTip.Show` am Cursor;
  Dialoge = modale Mini-Forms (alert: OK; confirm: OK/Abbrechen; prompt:
  TextBox+OK/Abbrechen) — modal ist hier ok, der Antwort-Kanal ist der eigene
  Export, nicht der Pump. Der Pump pausiert während `ShowDialog` (`_modalDepth`).
- **Show/Hide-Race gelöst** (hostseitig, nicht in Servo): `WM_SETFOCUS`/
  `WM_KILLFOCUS` melden Fokus nur bei echten Übergängen an Servo; KILLFOCUS wird
  unterdrückt, solange Popup oder modaler Dialog offen ist. Damit bleibt das
  eben geöffnete Dropdown offen und die Antwort erreicht das Control.
- **Grenzen (upstream, dokumentiert)**: Servo bridgt Tooltips nur für `<img
  alt>` — das `title`-Attribut löst keinen Callback aus; und ein `<select>`
  schließt sich beim Öffnen selbst (focus-Step nach mousedown-show,
  servo/servo#50239) — das Beispiel öffnet per Zweit-Klick.
- **Verifikation**: Rauchtest (`p3_smoke.ps1`) mit daten-URL-Seite: `<select>`
  (mit Optgroup/deaktivierter Zeile) → Titel `S:0` (JS `change` feuert),
  `alert` → `A:ok`, `confirm` → `C:false`, `prompt` → `P:hi`,
  `<img alt>`-Hover → Tooltip-Fenster. Alle Punkte grün, Host danach lebend.
- Umsetzung: Commit `9340bf8`.

## P4 — Pump bedarfsgesteuert statt starr 60 Hz („vsync-artig“) ✅

- Ehrliche Einordnung: `spin_event_loop` bleibt der Taktgeber; einen echten
  vsync-Callback liefert Servos öffentliche API dem Embedder **nicht** — deshalb
  Adaptivität statt vsync, und die README-Grenze wird entsprechend umformuliert.
- **Shim**: `notify_animating_changed` → Flag; Export `servo_webview_animating(handle)`;
  `pump` malt ohnehin nur bei neuem Frame.
- **Host**: Timer-Intervall 16 ms wenn animierend oder kürzlich Eingabe, sonst 60 ms.
- Verifikation: CPU-Last im Idle messbar niedriger; CSS-Animation bleibt flüssig.
- Umsetzung: Rauchtest `p4_smoke.ps1` mit selbststeuernder Seite (CSS-Animation
  3 s nach Load, 16 s laufend, dann aus): ~76 ms CPU/s während Animation gegen
  ~5 ms/s danach (Faktor 15); Idle bleibt reaktiv, Eingabe setzt den Takt sofort
  zurück auf 16 ms (`MarkInput` an Maus/Rad/Tastatur/Scrollbar).
- Umsetzung: Commit `aaa07f4`.

## P5 — Tastatur/IME: Wiederholungen + Komposition ✅

- **Shim**: Export `servo_webview_notify_ime(handle, kind, text, sel_start,
  sel_end)` → `ImeEvent` (0 Update mit Byte-Offsets, 1 Commit, 2 Dismissed).
  `notify_key` hatte das `repeat`-Flag schon — es wurde nur nie gesetzt.
- **Host**: `WndProc` greift das lParam-Bit 30 (`KF_`-Wiederholung) ab, da
  WinForms' `KeyEventArgs` kein `IsRepeat` hat, und `OnKeyDown` reicht es an
  `notify_key` weiter (Autorepeat von Entf/Rücktasten). IME:
  `WM_IME_COMPOSITION` mit `ImmGetCompositionStringW` — `GCS_COMPSTR` +
  `GCS_CURSORPOS` → Update (UTF-16-Index auf UTF-8-Bytes umgerechnet),
  `GCS_RESULTSTR` → Commit (plus einmaliges `WM_CHAR`-Schlucken gegen
  Doppel-Eingabe), `lParam = 0` → Dismissed; während Komposition schweigt
  `OnKeyPress`. AltGr: WinForms meldet es in `ModifierKeys` bereits als
  Strg+Alt — keine Sonderbehandlung nötig.
- Verifikation: Rauchtest `p5_smoke.ps1` — Tippen in `<input>` (Werte-Marker im
  Titel), `WM_KEYDOWN` Backspace mit/ohne Repeat-Bit geparst (Seite sieht
  `event.repeat` false/true und löscht), Umlaute ä/ö als Unicode-Tasten.
  IME-Pfad rauchfrei: keine fernöstliche IME installiert (nur statische Prüfung).
- Risiko: mittel.
- Umsetzung: Commit `26514ce`.

## P6 — Vollbild (`notify_fullscreen_state_changed`) ✅

- **Shim**: `HostFullscreen`-Brücke (Flag + Callback, Muster `HostStatus`);
  Exporte `servo_webview_set_fullscreen_callback`, `servo_webview_fullscreen`
  und `servo_webview_exit_fullscreen` (→ `WebView::exit_fullscreen`).
- **Host**: Control blendet das Gastfenster randlos fullscreen um (alter
  Zustand = Rahmen/Bounds/Windowzustand wird gemerkt) und stellt bei `false`
  wieder her; Event `FullScreenToggled` informiert den Host. Zerstörung im
  Vollbild setzt das Fenster vorher zurück.
- Befund: Entgegen dem Plan behandelt Servo die Esc-Taste **nicht** selbst —
  der Exit ist Embedder-Aufgabe (`WebView::exit_fullscreen`). Das Control ruft
  den Export bei Esc im Vollbild, nachdem der Keydown die Seite erreicht hat
  (Seite sieht Escape wie im Browser).
- Verifikation: Rauchtest `p6_smoke.ps1` — Button-`requestFullscreen()` →
  Titel `F:true` + Fenster randlos auf Schirmbreite; Esc → Titel `F:false` +
  Breite zurück; Prozess lebt. P3/P5-Rauchtests gegenintestet (grün).
- Risiko: gering.
- Umsetzung: Commit `baf43cb`.

## P7 — `window.open` / `request_create_new` ✅

- **Shim**: `WebViewDelegate::request_create_new` implementiert — informiert
  den Host-Callback (`servo_webview_set_new_window_callback`) und lässt den
  Request dann verfallen (Responder antwortet `None`, Servo öffnet nichts).
- **Host**: Event `NewWindowRequested`; das Beispiel zählt die Anfragen im
  Titel (`N:<n>`). Abweichung vom Plan: **eine URL liefert Servo bei der
  Anfrage nicht mit** (`AllowOpeningWebView` enthält nur die Opener-ID), daher
  kein „öffnen im gleichen View“ — die Anfrage wird verworfen, der Host kann
  URL-los reagieren.
- Verifikation: Rauchtest `p7_smoke.ps1` — `target=_blank`-Link und
  `window.open()`-Button erhöhen den Zähler (N:1/N:2), `window.open()` gibt
  `null` zurück, es entsteht genau ein Fenster; P3-P6-Rauchtests grün.
- Doku: embedding.md (ABI-Zeile + Abschnitt), README-Grenze aktualisiert.
- Umsetzung: Commit `7882ef6`.

## P8 — Multi-WebView pro Prozess (getestet statt „ungetestet") ✅

- **Befund**: Ein zweites `ServoBuilder::build()` panics in Servos globalem
  `Opts`-OnceLock (`Already initialized`); `setup_logging`/TLS-Provider waren
  schon `Once`-geschützt. Lösung im Shim: **eine geteilte Servo-Instanz**
  (thread-lokales `OnceCell<Servo>`, Rc-Klon pro Handle); jedes WebView bringt
  seinen eigenen `WindowRenderingContext` + Delegate mit. Drop-Reihenfolge der
  Felder gedreht (WebView vor Servo), damit der gemeinsame Kern erst beim
  letzten Handle herunterfährt (`ServoInner::Drop` spinnt den Eventloop).
- **Beispiel**: Schalter `--two` baut `SplitContainer` mit zwei Controls;
  `window.close()` schließt dort nur die eine View.
- Verifikation: Rauchtest `p8_smoke.ps1` — beide Views tippen unabhängig
  (Werte akkumulieren getrennt), `window.close()` rechts lässt den Prozess
  leben und links weiter tippen; P3–P7-Rauchtests gegengeprüft (grün).
- Umsetzung: Commit `8e531d7`.

## P9 — CI 🟨 (Repo-Seite vorbereitet; `ci.yml` bewusst noch nicht)

- war „ready, untested" mit `.github/workflows/ci.yml` (Windows-Job:
  Servo-Checkout auf Pin via Junction, `target/`-Cache, `build.ps1`,
  `dotnet build`; Umsetzung Commit `c942a88`) — zurückgezogen, weil der
  nötige Servo-Checkout nicht im Repo lag und der Job so nie hätte bauen
  können (Commit `11d43bc`).
- Repo-Seite jetzt vorbereitet (Variante A, Commit `90b6ed5`): Servo liegt
  als Git-Submodule `external/servo` im Repo, festgenagelt auf Pin
  `5ea3cfe82a7` (Arbeitsbaum ohne `tests/wpt` per Sparse); `build.ps1`,
  csproj und Beispiel-App fallen automatisch auf den Submodule zurück, und
  `build.ps1` legt die Cargo-Junction `..\servo` selbst an, wenn der Pfad
  frei ist. Ein `actions/checkout` mit Submodules + Build-Job wäre damit
  sofort möglich.
- Bewusst noch nicht getan: die `ci.yml` selbst (Auftrag des Nutzers) — und
  vor dem Erstanlegen lohnt das Design von `target/`-Cache und
  Warmhalte-Schedule, weil ein Kaltstart praktisch ganz Servo baute.

## P10 — ServoWebViewControl als eigenes Projekt → NuGet-Paket 🟨

- Aufteilung umgesetzt: `ServoWebViewControl.cs`, `NativeServo.cs` und
  `NativeScrollBar.cs` leben im eigenen Bibliotheksprojekt `dotnet/ServoWebView/`
  (Namespace `ServoWebView`, `internal`-Kapselung der Bindungen beibehalten);
  die Beispiel-App nutzt es per `ProjectReference`, die neue Solution
  `servo-webview-shim.slnx` (Repo-Wurzel) baut beide. Umsetzung: Commit
  `7fa1f0a`.
- Für das NuGet-Paket (`PackageId ServoWebView`, MPL-2.0-Metadaten sind schon
  vormarkiert; `dotnet pack` läuft) stehen noch aus:
  - native `servo_webview_shim.dll` als Runtime-Asset (`runtimes/win-x64/native/`)
    mitgeben — Entscheidung nötig, denn sie ist ~113 MB: direkt im Paket
    (nuget.org erlaubt das, ist aber schwer) vs. separater
    Download/Release-Asset + `ServoWebView.Native`-Metapaket;
  - GStreamer-Runtime bei Laufzeit-Versorgung (README-Abschnitt oder
    eigenes Verteil-Paket);
  - Packaging-Test in CI (paketieren + Install in Frisch-Projekt), Feed-Wahl
    (nuget.org vs. GitHub Packages), Versionierung zusammen mit dem Shim-ABI.

## P11 — JavaScript aus dem Control auswerten ✅

- **Machbarkeit geklärt (Dez 2026, Quellenlage geprüft):**
  Servo liefert `WebView::evaluate_javascript(script, callback)` (webview.rs
  ~750) — asynchron per Closure, Ergebnis `Result<JSValue,
  JavaScriptEvaluationError>`. Identisch im Checkout-Pin `5ea3cfe82a7` wie im
  crates.io-Paket `servo-0.9.0` (`registry-dep`). Läuft im Realm des aktiven
  Dokuments; ein `alert()` dabei nutzt die bestehende Dialog-Pipeline.
- **Design (aus Quellenstudie constellation.rs:1665/script_thread.rs:4622/
  javascript_evaluator.rs):**
  - ABI: `servo_webview_evaluate_js(handle, script) -> u64` (Id, 0 =
    Ablehnung) und `servo_webview_set_eval_callback(handle, cb, user_data)`
    mit `cb(user_data, id, ok, json)`; `json` nur während des Callbacks
    gültig (Konvention wie Status/PageInfo).
  - Payloaddaten als JSON: Erfolg `{"ok":true,"undefined":bool,"value":…}`,
    Fehler `{"ok":false,"kind":"document-not-found|compilation|evaluation|
    internal|webview-not-ready|serialization","message":…,"filename":…,
    "line":…,"column":…,"stack":…}`; DOM-Referenzen `{"node":"…"}`.
    Mapping des `JSValue` von Hand serialisiert (kein `serde_json` im Shim).
  - Threads/Firing: Callback läuft im Engine-Eventloop, also während
    `pump` auf dem UI-Thread; der Abschluss erfolgt **genau einmal** (beide
    Fehlerpfade — keine Pipeline, toter Event-Loop — senden `Finish…` an den
    Evaluator zurück, der das Pending-entry entfernt).
  - .NET: `Task<ServoJsResult> EvaluateJavaScriptAsync(string script)`;
    `TaskCompletionSource` pro Id (Dictionary); beim Control-Abbau offene
    Tasks cancellen. `ServoJsResult`: `IsSuccess`, `IsUndefined`, `Value`
    (JsonElement), `ErrorKind`, `Message`, `Stack`.
- Umsetzung: Shim-Brücke (Commit `0538468`), .NET-Seite (Commit `f7f8a9b`;
  Rauchtest: `{t: document.title, n: 1 + 2, ok: true}` lieferte auf
  example.org korrekt als JSON zurück).

## P12 — Message-Kanal à la WebView2 (`chrome.webview`) ✅

- **Machbarkeit geklärt:** Servo hat keinen Host↔Seite-Message-Kanal;
  baubar auf P11 plus `UserContentManager.add_script(UserScript)` — Servos
  Script-Injection pro Dokument (Re-Exporte `servo::UserScript`,
  `servo::UserContentManager` bestätigt; `WebViewBuilder::user_content_manager`).
- **Design (Umsetzung leicht modifiziert, s. u.):**
  - ABI: `servo_webview_add_user_script(handle, source) -> u32` (Id; 0 =
    Fehler) und `servo_webview_remove_user_script(handle, id)`; Injection
    läuft zur Laufzeit des jeweiligen Dokuments an, sobald dessen `head`
    existiert (dom/userscripts.rs: `load_script` → Delayed-Task) —
    Skripte im `head` der Seite können der Fassade also zuvorkommen;
    Protokoll dazu: Brückenskript ist idempotent (`__servoBridge`-Flag).
  - Bridge-Skript: definiert `window.chrome.webview` mit
    `postMessage(object)` / `postMessageAsJson(string)` (legen `{"v":…}`
    in eine Queue; `__drain()` liefert sie als JSON-Text) sowie
    `addEventListener/removeEventListener` für den `message`-Event;
    Host→Seite stellt `__hostMessage(json)` das Event zu.
  - Host→Seite: `evaluate_js` mit Aufruf von `__hostMessage(<json>)`.
  - Seite→Host: Poll `__drain()` im Pump-Takt, ein offener Poller;
    Rückgabe = Array von Umschlägen → `WebMessageReceived` pro Eintrag.
    Latenz = ein Pump-Tick; Stau nur, solange der Pump steht (Modal-Dialoge).
  - Control-API: Event `WebMessageReceived` (Poll nur bei Abonnent),
    `PostWebMessage(object)` / `PostWebMessageAsJson(string)`,
    `AddUserScript`/`RemoveUserScript`; kein strukturiertes Klonen
    (JSON-Transport), Funktionen/Transferables/DOM-Knoten in Messages
    scheitern am `JSON.stringify` der Seite.
  - Frames: Injection gilt pro Window — iframes bekommen die Fassade
    ebenfalls; Messages kommen ohne Frame-Kennung an.
- Abweichung vom Erst-Design: Das Brückenskript liegt als Konstante im
  **Shim** und wird bei `create` vor `build()` an den UserContentManager
  gehängt — ein Nachreichen vom Control aus wäre dem Constellation-Snapshot
  (Pipeline-Anlage der Start-URL) ins Rennen gefallen. Property
  `EnableHostMessaging` entfällt (Poll-Pflicht bereits aus dem Event).
- Umsetzung: Shim (Commits `ffb626d`), Control + Demo im Beispiel
  (Commit `f4efddd`; Rauchtest: Echo-Roundtrip ergab
  `M:{"echo":{"hello":"world","n":7}}` im Fenstertitel).

## P13 — Mini-DevTools im Control (eigene Inspect-Seite) ✅

Motivation: Servo hat keine DevTools-Oberflaeche und kein CDP
(`components/devtools` ist nur der Server des alten Firefox-Protokolls,
fuer den es kein gepflegtes Frontend mehr gibt). Also: eine eigene
Inspect-Seite, gebaut auf P11/P12 - **ohne neuen Shim-ABI**.

- **Machbarkeit (Quellenpruefung Dez 2026):**
  - Alle Bausteine bestehen: Konsole/Befehle = P12-Nachrichtenkanal
    (`WebMessageReceived`/`PostWebMessageAsJson`), Auswertung = P11
    (`EvaluateJavaScriptAsync`), Panel-Ansicht = zweites Control
    (Multi-View getestet, P8), Taste = `OnKeyDown`-Muster der Zoom-Shortcuts.
  - Die Inspect-Seite laeuft in einem eigenen `ServoWebViewControl` und hat
    damit wie jede Seite die Bridge-Fassade schon bei `create` - die Seite
    spricht das P12-Protokoll direkt, der Host muss nichts extra einhaengen.
  - Seiten-Auslieferung: HTML als **EmbeddedResource** in der Bibliothek,
    geladen als `data:text/html;base64,...` (erster Rauchtest der Umsetzung
    prueft genau das; Fallback, falls data: haengt: `about:blank` +
    einmaliges `document.write` per Eval).

- **Design:**
  - Control: `public event Action? DevToolsRequested;` — ausgeloesst von
    **F12** und **Strg+Umschalt+I**; wie bei den Zoom-Tasten erhaelt die
    Seite dann weder KeyDown noch KeyUp. Ohne Abonnent laufen die Tasten
    normal an die Seite durch (Seiten koennen sie selbst belegen) - gleiche
    Regel wie bei `NewWindowRequested`. Das Control oeffnet selbst kein Fenster.
  - Bibliothek-Klasse `ServoDevTools`: `Open(ServoWebViewControl target)` /
    `Toggle(target)` / `Close()`; ein Panel pro Ziel (Woerterbuch target->Panel,
    Doppel-Attach verhindert). Beim Anhaengen: `AddUserScript(CONSOLE_HOOK)`
    (wirkt ab naechster Navigation) **plus** dieselbe Injection einmal per
    `EvaluateJavaScriptAsync` ins offene Dokument (Idempotenz-Flag macht das
    doppelt gefahrlos).
  - Konsole-Hook (JS-Konstante, idempotent ueber Flag `__servoDevtools`):
    umhuellt `console.log/info/warn/error/debug`, `window.onerror` und
    `unhandledrejection`; Argumente mit `String()`, Objekte mit
    `JSON.stringify` (Tiefen-/Laengenlimit), DOM-Knoten als
    Tagname-Platzhalter; Senden als `{devtools:"log",level,args,url}` ueber
    `chrome.webview.postMessage`. In iframes: Weiterleitungsversuch an
    `window.top` (gelingt prozessintern); sonst bleibt der Eintrag in der
    Frame-Queue liegen (Grenze).
  - Panel-Fenster (internes `Form` + dockendes Control): der Host leitet jede
    Ziel-Nachricht mit `devtools`-Eigenschaft als `{ev:...}` an die Seite;
    Befehle der Seite: `{cmd:"ready"}` -> `{ev:"hello",url,title}`,
    `{cmd:"eval",id,expr}` -> P11-Payload unveraendert als
    `{ev:"eval",id,result}`, `{cmd:"reload"}` -> Eval `location.reload()`.
    Stoeszt das Ziel zu (close/crash), zeigt das Panel einen Hinweis und die
    Eingabe liefert nur noch Fehler.
  - Inspect-Seite (eine HTML-Datei, dark, keine externen Assets): Konsole
    (Farben je Level, Zeit, Frame-URL), Eingabezeile (Enter = auswerten;
    Fehler zeigen `kind`/`message`/`stack`), Werkzeugleiste (URL, Neuladen,
    Leeren).

- **Schritte (je ein Commit):**
  1. Control: Event `DevToolsRequested` + Tastenverdrahtung (Down/Up-
     Unterdrueckung bei Abonnent); Build.
  2. Bibliothek: `ServoDevTools` + Hook-Skript + Inspect-Seite
     (EmbeddedResource-Eintrag in der csproj); Beispiel: Event auf `Toggle`
     verdrahtet. Rauchtest: panel geoffnet, `console.log` im Ziel erzeugt
     einen `devtools:"log"`-Umschlag (temporaerer Titel-Haken), F12 per
     SendKeys oeffnet ein zweites Fenster mit dem Seitentitel.
  3. Doku: `docs/embedding.md` (Abschnitt + Control-API-Zeile), README
     (Features/Grenzen), hier Status ✅ mit Commit-Verweisen.

- Umsetzung: Control-Event (Commit `9790938`); `ServoDevTools` +
  Inspect-Seite + Beispiel-Verdrahtung (Commit `dc75a1e`; Rauchtest: F12 per
  `SendMessage(WM_KEYDOWN)` an das Control-HWND — SendKeys braucht echten
  Vordergrund-Fokus und scheitert in Kopf-umgebungen —, Panel-Titel zeigte
  nach ready-Handshake die Ziel-URL, Toggle an/aus/an stabil; ein
  `console.log` im Ziel ergab den `devtools:"log"`-Umschlag beim Host;
  data:-Auslieferung funktionierte, der about:blank-Fallback war nicht
  noetig).

- **Grenzen (mit der Umsetzung zu dokumentieren):**
  - Konsole erst ab Anhaengen (keine Historie vorher), kein Netzwerk-/CSS-
    Panel, DOM nur als String-Snapshot (kein Knotenbaum-Inspect); DOM-Knoten/
    Funktionen in Eval-Ergebnissen bleiben P11-Platzhalter.
  - Eintraege aus prozessfremden Frames koennen verloren gehen; Latenz
    ~ zwei Pump-Ticks (Ziel-Queue -> Host -> Panel-Dokument).
  - Das Panel ist eine normale Seite: eigenes View, teilt Servo-Instanz und
    Pump-Prinzip mit dem Ziel (P8); Panel-Zu wirkt sich nicht auf das Ziel aus.

## P14 — Neues Fenster als eigenes Fenster (`window.open`, `target=_blank`) ✅

Motivation: Seiten, die ihre Demos in einem neuen Fenster oeffnen
(`window.open`, `target=_blank`), laufen heute ins Leere: der Shim laesst die
Anfrage verfallen (Antwort = `None`, `window.open()` ergibt `null`). Das war
P8 so dokumentiert, weil Servos Anfrage keine URL enthaelt.

- **Machbarkeit (Quellenpruefung am Pin 5ea3cfe82a7, Dez 2026):**
  - `CreateNewWebViewRequest` (components/servo/webview_delegate.rs) traegt
    nur `servo` + Responder, **keine URL und keinen Fenster-Typ**; die
    Ziel-URL bleibt im Constellation (`AuxiliaryWebViewCreationRequest::
    load_data`) und wird beim Anlegen der neuen Pipelines direkt gesetzt.
    Die URL taucht im Kind erst spaeter per `notify_url_changed` auf.
  - `handle_script_new_auxiliary` (components/constellation/constellation.rs)
    **blockiert den Constellation-Thread** auf `webview_id_receiver.recv()`,
    bis der Embedder antwortet. Die Anfrage kann also nicht aufspater
    delegiert werden: Entscheidung (annehmen oder ablehnen) muss
    synchron im Delegate-Callback fallen — servoshell genau so macht
    (`request_create_new` -> `request.builder(ctx)...build()`).
  - `CreateNewWebViewRequest::builder(ctx)` liefert einen
    `WebViewBuilder` mit Responder; `build()` antwortet mit den
    `NewWebViewDetails` und das Kind wird von Servo selbst zur Ziel-URL
    navigiert. `url()` darf am Builder nicht gesetzt werden (zwei Pfade,
    siehe webview.rs 225-247).

- **Weg (Servo-nativ, kein URL-Hook):** echtes Hilfs-`WebView` aus der
  Anfrage erzeugen — Opener-Beziehung, `window.close()`, spaetere
  Navigationen verhalten sich wie im Browser; dafuer keine Script-Injektion
  noetig. Eine "im selben Fenster oeffnen"-Option ist ohne URL nicht
  machbar (bleibt Grenze).

- **Shim (1 neuer Export):**
  - `HostNewWindow` erhaelt `pending: RefCell<Option<CreateNewWebViewRequest>>`;
    `fired(request)` legt die Anfrage hinein, ruft den Callback auf, und ein
    danach uebriggebliebenes Objekt faellt ins Leere (Drop = `None`). Die
    Delegate-Methode uebergibt das Request-Objekt an `fired` statt es selbst
    zu droppen.
  - `servo_webview_accept_new_window(parent, child_hwnd, width, height,
    scale) -> handle`: **nur waehrend des Callbacks gueltig**; holt die
    Anfrage und baut eine eigenstaendige View wie bei `create` (eigene
    `HostWindow`/`WindowRenderingContext`/Bridge-Objekte/UCM mit
    Brueckenskript), nur dass der Builder aus
    `request.builder(ctx).delegate(...).user_content_manager(...).
    hidpi_scale_factor(...).build()` kommt (kein `.url()`). Rueckgabe =
    Kind-Handle, `NULL` wenn keine Anfrage anhaengig (falscher Moment).
    Die Bauteil-Montage von `ServoWebView::new` dafuer wiederverwendbar
    machen; `SHARED_SERVO` bleibt die eine Instanz (P8).
  - Callback-Signatur `ServoNewWindowCallback` unveraendert (es gibt nichts
    sinnvolles durchzugeben).

- **Control:**
  - `OnNewWindowRequested` hebt das Event **synchron** (statt `BeginInvoke`) —
    die Entscheidung kann nicht vertagt werden; der nativ Callback laeuft
    bereits im Pump auf dem UI-Thread.
    `public event EventHandler<ServoNewWindowEventArgs>? NewWindowRequested;`
  - `ServoNewWindowEventArgs`: `Cancel` (Fenster unterdruecken,
    `window.open()` -> `null`) und `Handled` (Host ruft selbst an).
    Ohne Abonnent und ohne Cancel/Handled greift die **Bibliotheks-Default**:
    internes Popup-`Form` (Owner = Elternformular) mit eigenem
    `ServoWebViewControl`, Groesse ~80 % des Elternformulars (mind. 480x360),
    Fenstertitel folgt dem Kind, `PageClosed` schliesst es.
  - Kind-Bindung: interne zweite Initialisierung im Control
    (`AttachNewWindow(parent)` / statisch `ServoWebViewControl.
    AcceptNewWindow(parent, child)`) — Kind-Control muss vor dem Anruf
    sein HWND haben (versteckt `CreateControl()`), dann ubernimmt
    `accept_new_window` das Handle und die bestehende Verdrahtung
    (Callbacks, Pump, Scrollbars, Tastatur) laeuft wie bei `create`.

- **Beispiel:** nichts noetig (Default-Popup gilt out of the box); ein
  Kommentar zeigt `Cancel`.

- **Schritte:**
  1. Shim: Pending-Slot, `servo_webview_accept_new_window`, Montage-Teilen;
     `rust/build.ps1`; Code-Commit.
  2. Control: synchrones Event + Args, Attach-Pfad, Default-Popup;
     Code-Commit.
  3. Test + Doku: Rauchtest (Eval `window.open('https://example.org/')` ->
     neues sichtbares Prozessfenster mit Ziel-Titel; Cancel-Variante ->
     keins); `docs/embedding.md` (Abschnitt "Neues Fenster" umschreiben,
     ABI-Tabelle), README (Features/Grenzen), hier ✅. Doku-Commit.

- **Grenzen (mit der Umsetzung zu dokumentieren):**
  - Event traegt keine URL und keinen Typ (Dialog/Popup nicht
    durchgereicht); die URL erscheint spaeter ueber `PageInfoChanged` des
    Controls. Fenster-Features aus `window.open(url, name, features)`
    (Groesse) ignoriert.
  - Kind-Fenster bleibt beim Schliessen des Oeffners erhalten (eigene
    Top-Level-View); `window.opener` funktioniert, solange das Oeffner-View
    lebt.
  - Kein Popup-Blocker: jede Anfrage erzeugt ein Fenster, ausser der Host
    setzt `Cancel`.

## P15 - WebGPU optional aktivieren ✅

- **Machbarkeit geklaert (Dez 2026, Quellen- und Build-Check):** Servo bringt
  WebGPU mit (`components/webgpu` auf wgpu-Basis), aber zweifach abgestellt:
  (1) Cargo-Feature `webgpu` am `servo`-Crate — nicht in dessen `default`
  (checked per `cargo tree`: kein wgpu im Abhaengigkeitsbaum); (2) die
  prozess-weite Pref `dom_webgpu_enabled` (Standard `false`; kanonischer
  Key ist der Feldname, die servoshell-CLI zeigt ihn als
  `--pref dom.webgpu.enabled`). Die `navigator.gpu`-Bindings werden bei
  Dokumentanlage anhand der Pref exponiert. Build mit aktiviertem Feature
   gegen das geteilte target/-Verzeichnis getestet (wgpu-Stapel bereits im
  cacheffizient; DLL linkt, Export vorhanden).
- **Design:**
  - Shim: eigenes Cargo-Feature `webgpu` (in `default`, mappt auf
    `servo/webgpu`); Prozess-Static fuer den Schalter; Export
    `servo_webview_set_webgpu(int) -> int`. Wirkung in zwei Pfaden: vor dem
    ersten Start uebergibt `shared_servo()` Builder-Preferences mit der
    gesetzten Pref (`build()` setzt die globalen Preferences sonst auf
    Standard zurueck — Vorab-`set_preference` verpufft); im Betrieb sofort
    ueber `Servo::set_preference("dom_webgpu_enabled", Bool)` (neue
    Dokumente; geladene Seiten muessen neu laden).
  - .NET: statische Property `ServoWebViewControl.WebGpuEnabled` (die Pref
    ist prozess-global, daher keine Instanz-Property); Beispiel schaltet sie
    ueber die Umgebungsvariable `SERVO_WEBGPU=1`.
- **Schritte:**
  1. Shim: Feature + Static + Export + Builder-Prefs; `rust/build.ps1`;
     Code-Commit.
  2. .NET: Bindung, statische Property, Beispiel-Umgebungsschalter;
     Code-Commit.
  3. Test + Doku: Rauchtest (Probe `navigator.gpu` erst aus, Runtime-Toggle
     + Start-Pfad je `GPU-ON`; Canvas-Clear-Render -> `RENDER-OK-<format>`);
     README (Features/Grenzen), `docs/embedding.md` (ABI-Tabelle +
     Abschnitt), hier ✅. Doku-Commit.
- **Grenzen (mit der Umsetzung zu dokumentieren):**
  - Schalter wirkt prozess-weit fuer alle Views (Servo-Pref ist global);
    dokument-wechselnder Effekt erst nach Reload der Seite.
  - Backend-Wahl laeuft automatisch ueber wgpu; die Pref
    `dom_webgpu_wgpu_backend` ist nicht durchgereicht.
  - Kein Feature im Sinne einer ABI-Versionierung: ohne Cargo-Feature
    kompiliert der Shim ohne wgpu-Stapel (kleinere DLL), der Export bleibt
    dann folgenlos (Pref ohne Implementierung).

## P16 - Web-Kompatibilität: IndexedDB, `:has()` und IntersectionObserver ✅

- **Machbarkeit geklärt (Dez 2026, Quellen-Check):** Zwei gemeldete Lücken
  (tagesschau.de: `SyntaxError: 'a:has(>.header__logo)' is an invalid
  selector`; ardsounds.de: `Unable to use indexed DB`):
  - `:has()`: Stylo hat `:has()` vollständig (Parser-Variante `Has` +
    `relative_selector.rs`, Invalidation-Flags; Servos Layout-Elemente
    implementieren `has_selector_flags` u. a.). Gate ist aber **Stylos
    statische Pref `layout.css.has-selector.enabled`** (Standard `false`,
    stylo_static_prefs/preferences.toml:43), und Servos Brücke in
    `components/config/prefs.rs` (set(), Zeilen 50–95) mappt diesen Key
    **nicht** — in Servos Preferences gibt es kein Feld dazu,
    `set_preference` kommt also nicht dran. Der Shim kann die statische Pref
    selbst schreiben: direkte Abhängigkeit auf `stylo_static_prefs` (git,
    identische Rev wie in servo/Cargo.toml) — Cargo eint die Crate-Instanz,
    das `set_pref!`-Macro (macro_export) schreibt auf dasselbe prozessweite
    `AtomicBool`. Der Selektor-Parser prüft die Pref bei jedem Parse
    (`style/servo/selector_parser.rs:605`); Servos Parse-Cache speichert nur
    Erfolge, ein Umschalten wirkt also ab dem nächsten Parse.
  - IndexedDB: Komplett implementiert — DOM-Seite
    (`components/script/dom/indexeddb`: IDBFactory … IDBTransaction),
    Backend (`components/storage/indexeddb` mit SQLite-Engine, rusqlite ist
    unbedingte Abhängigkeit, kein Cargo-Feature-Gate). Es fehlt nur Servos
    Pref `dom_indexeddb_enabled` (Standard `false`): das WebIDL-Attribut
    `window.indexedDB` ist mit `[Pref="dom_indexeddb_enabled"]` gegatet
    (dann nicht exponiert), und `obtain_storage_key` versagt ebenfalls
    (globalscope.rs:387). Genau das Zwei-Pfade-Muster von P15
    (Builder-Preferences + `set_preference`), nur ohne Feature-Ebene.
    Daten landen ohne `storage_directory`-Opt im temporären Datenverzeichnis
    (`DataDirectory::temporary_with_fallback`, servo.rs:1092).
  - Ardsounds' `Cookie not found` ist eine Meldung der Token-Bibliothek der
    Seite (warn, nicht fatal); tödlich fürs Laden ist das IndexedDB-Fehlschlagen.
  - **Nachtrag (Live-Test ardsounds):** Nach IndexedDB + `:has()` bleibt als
    dritter Blocker `IntersectionObserver is not defined` (Next.js-Pfade
    der Seite crashen damit in einen "Application error"-Bildschirm). Auch
    das ist bei Servo fertig implementiert (`components/script/dom/
    intersectionobserver/`, Layout-Anbindung in `layout_impl.rs`) und nur
    per Pref `dom_intersection_observer_enabled` (Standard `false`)
    ausgeblendet — dasselbe Ein-Pref-Muster wie IndexedDB.
  - **Fund für später:** Servos `Preferences::default()` blendet etliche
    weitere implementierte APIs per Pref aus (`dom_web_animations_enabled`,
    `dom_webgl2_enabled`, `layout_css_container_queries_enabled`,
    `layout_css_backdrop_filter_enabled`, `dom_fontface_enabled`,
    `dom_adoptedstylesheet_enabled`, `dom_sanitizer_enabled`,
    `viewport_meta_enabled`, …). Bewusst NICHT pauschal angeschaltet: Servo
    gategt damit unfertige Features, pauschales Aktivieren droht Rendering-
    Regressionen. Kandidat für ein späteres P17 (generischer Pref-Schalter).
- **Design:**
  - Shim: prozessweite Exports (ohne Handle, analog
    `servo_webview_set_webgpu`):
    - `servo_webview_set_indexeddb(int) -> int`: statische Variable
      `INDEXEDDB_ENABLED` für den Startpfad (Builder-Preferences in
      `shared_servo()`) + `Servo::set_preference("dom_indexeddb_enabled",
      Bool)` für den Laufzeitpfad.
    - `servo_webview_set_has_selector(int) -> int`: Aufruf von
      `stylo_static_prefs::set_pref!("layout.css.has-selector.enabled", …)`;
      wirkt ab dem nächsten Selektor-Parse (kein Build-Pfad nötig —
      Atomics sind jederzeit gültig). Cargo.toml: neue Git-Dependency
      `stylo_static_prefs` mit demselben Rev-String wie servo/Cargo.toml,
      mit Sync-Hinweis im Kommentar.
    - `servo_webview_set_intersection_observer(int) -> int`: wie IndexedDB
      (Statik `IO_ENABLED` + Builder-Pref
      `dom_intersection_observer_enabled` + `set_preference`); ergänzt im
      Nachtrag, damit ardsounds.de durchstartet.
  - .NET: statische Properties `ServoWebViewControl.IndexedDbEnabled`,
    `ServoWebViewControl.CssHasSelectorEnabled` und
    `ServoWebViewControl.IntersectionObserverEnabled` (alle prozessweit,
    Standard `false` wie Servos Defaults); Bindungen in `NativeServo`.
    Beispiel: setzt **alle per Default an** (die gemeldeten Seiten sollen es
    zeigen), abschaltbar über `SERVO_INDEXEDDB=0` / `SERVO_CSS_HAS=0` /
    `SERVO_IO=0`.
- **Schritte:**
  1. Shim: Cargo-Dependency, Statik + zwei Exports, Builder-Pref;
     `rust/build.ps1`; Code-Commit. (fertig)
  2. .NET: Bindungen, Properties, Beispiel-Defaults; Code-Commit. (fertig)
  2b. Shim + .NET: IntersectionObserver-Schalter (Nachtrag, Pattern wie
     IndexedDB); je ein Code-Commit.
  3. Test + Doku: Rauchtests (Eval-Proben: `indexedDB.open`+`put` ->
     `IDB-OK`/Fehler; `querySelector('p:has(>b)')` -> `HAS-OK`;
     `new IntersectionObserver(...).observe(...)` -> `IO-OK`; je mit/ohne
     Schalter; danach tagesschau.de und ardsounds.de live, Fehlerfreiheit
     per UserScript-Fehler-Hook); README
     (Features/Grenzen), `docs/embedding.md` (ABI-Tabelle + Abschnitt
     „Web-Kompatibilität“), hier ✅. Doku-Commit.
- **Grenzen (mit der Umsetzung zu dokumentieren):**
  - Alle Schalter sind prozessweit für alle Views; bei geladenen Seiten
    wirken IndexedDB und IntersectionObserver erst ab dem nächsten
    Dokument (Bindings lesen die Pref bei Anlage), `:has()` ab dem
    nächsten Selektor-Parse — für ganze Seitenbilder ist je ein Neuladen
    nötig.
  - IndexedDB schreibt ins temporäre Datenverzeichnis (Servos
    `storage_directory`-Opt ist nicht durchgereicht) — persistence ist
    damit begrenzt und ein Profil gibt es nicht.
  - `:has()` bleibt nach Servo-Kriterien „experimentell“; der
    `stylo_static_prefs`-Rev im Shim muss mit dem Servo-Checkout
    übereinstimmen, sonst entstehen zwei Crate-Instanzen und der Schalter
    schreibt ins Leere.
  - Getestet wird über die beiden gemeldeten Seiten; generische
    Web-IDL-Konformität der Implementierungen ist nicht unser Maßstab.

## P17 - Generischer Pref-Schalter ✅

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

## P18 - storage_directory: persistente IndexedDB und Profilort ✅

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

## P19 - Prozess-Exit: keine Hängsleiche im Taskmanager ✅

- **Motivation (Nutzerbericht, Dez 2026):** Nach dem Schließen des Fensters
  bleibt `ServoWebViewExample.exe` in der Prozessliste stehen („wenn man in
  den Prozessen nachsieht, ist die Exe noch vorhanden“): Exit-Code 0, alle
  User-Mode-Threads weg, aber voller Working Set — der Prozess hängt in der
  Abschluss-Terminierung fest, `WaitForExit` läuft ins Leere.
- **Diagnose (Messthreads-Harness):** ~50 Threads überleben das Schließen —
  Constellation, ResourceManager, Script, FetchThread, IndexedDB/Cache/
  ClientStorage, WebStorageManager, StyleThreads, SystemFontService,
  MemoryProfiler, tokio-Runtime 0..5, GStreamer-GlobalPool/Appsrc.
  Seiten- und feature-unabhängig (example.com wie zdf.de); das
  `subtlecrypto`-Feature war verdächtigt, ist aber nicht der Auslöser.
- **Ursache (Quellen-Check):** `SHARED_SERVO` war ein thread-lokales
  `OnceCell<Servo>` (P8) — der Slot hält einen **starken** Rc, der nie
  geleert wird. Damit überlebt der Kern (`Servo` = `Rc<ServoInner>`) jedes
  `servo_webview_destroy`, `ServoInner::Drop` (components/servo/servo.rs:978:
  Exit an die Constellation + `while spin_event_loop() {}`) läuft **nie**,
  und die Servo-Threads blockieren beim `ExitProcess` die DLL-Abmeldung.
- **Design:**
  - Shim: Slot wird `RefCell<Option<Servo>>` plus `SERVO_BUILT`-Flag; neuer
    Export `servo_webview_shutdown() -> int` gibt den Anker per `take()`
    frei und lässt ihn außerhalb des TLS-Borrow fallen (der Drop spinnt die
    Eventloop; Exporte, die dabei auflaufen, sollen den Cell nicht belegt
    vorfinden). Ist das letzte Handle schon weg, fällt der Kern genau hier
    und der Exit-Handshake läuft auf dem UI-Thread durch; der Prozess endet
    danach sauber. Idempotent; solange Views leben, ist der Aufruf
    folgenlos. Nach einem Shutdown mit leerem Stand panikt ein neues
    `create` mit klarer Meldung als Fehlercode (Servos globales `Opts`
    verträgt genau ein `build()` pro Prozess — der Prozess ist fertig).
  - .NET: `ServoWebViewControl` zählt statisch die lebenden Handles
    (`_liveHandles`; `create`/`AcceptNewWindow` hoch, `DestroyWebView`
    runter) und ruft beim Übergang auf 0 `servo_webview_shutdown` — ein
    normaler Host (auch das Beispiel) muss dafür nichts tun.
- **Umsetzung und Test (Dez 2026):** Im Harness sind ~50 ms nach
  Fensterschluss sämtliche Servo-Threads weg (nur CLR-/GStreamer-Reste, die
  nachkonvergieren); die Beispiel-App endet jetzt mit `WaitForExit` true und
  Exit-Code 0 und ist in `tasklist` spurlos verschwunden — mit
  `https://example.com` (≈10 s) wie mit `https://www.zdf.de` (Video, ≈14 s).
  Auch die früheren Zombies waren beim nächsten Blick weg (ihre
  festgefahrene Terminierung löste sich mit der neuen DLL-Generation).
- **Grenzen:**
  - Der Shutdown läuft wie alle Exporte auf dem Thread der Handles (UI-
    Thread-Konvention); das `ServoWebViewControl` übernimmt Zähler und Aufruf.
  - Danach ist der Prozess „zu Ende“: neues `create` liefert nur NULL
    (Panic abgefangen), Abhilfe ist ein Prozessneustart.
  - GStreamer-`GlobalPool`/`appsrc0:src` brauchen nach Media-Nutzung
    Sekundenbruchteile; sie blockieren den Exit nicht mehr.

## P20 - `pointer-events` für ARD-/tagesschau-Bedienelemente ✅

- **Motivation (Nutzerbericht, Dez 2026):** Auf tagesschau.de reagiert der
  Video-Player auf Klicks in die untere Bedienleiste „als hätte man irgendwo in
  dem Videobereich geklickt“ — die Knöpfe (Play/Pause, Lautstärke, …) bekommen
  den Mauszeiger nie ab.
- **Diagnose (ClickLab-Repro, Dez 2026):** Kleinst-Repro mit der
  Player-Struktur (Footer `pointer-events: none`, darin Knöpfe
  `pointer-events: all`, wie beim ARD-Player im Hauptdokument): Shim-Klick auf
  den Knopf trifft dort `DIV#videoB` statt `BUTTON#btnB`;
  `getComputedStyle(knopf).pointerEvents` liefert `none` obwohl inline `all`
  steht. Chromium macht an derselben Stelle `pe=all` draus und trifft den
  Knopf.
- **Ursache (Quellen-Check):** `pointer-events: all` (und `visible*`, `fill`,
  `stroke`, …) sind die **SVG-Werte** des Eigentums. In Stylo sind sie an die
  statische Pref `layout.css.svg-properties.enabled` geknüpft
  (`style/values/specified/ui.rs`: `#[parse(condition =
  "svg_pointer_events_enabled")]`; Pref-Default `false` in
  `stylo_static_prefs/preferences.toml`, gecko = `true`). Ohne die Pref
  schlägt der Parse der Declaration fehl, sie fällt weg, und der **geerbte**
  Wert kommt durch — vom `none`-Footer also `none`. Servos Hit-Test
  (`components/layout/display_list/hit_test.rs`: `pointer_events ==
  PointerEvents::None -> false`) blendet das Fragment dann komplett aus, der
  Klick geht durch den Footer hindurch auf das Video dahinter. Dass Servo
  Mouse-Events zu `pointerdown`/`pointerup` normal weiterreicht, war vorher
  schon geprüft (komponente `script`: `document_event_handler.rs`).
- **Design:** analog P16s `:has()`-Schalter — die Pref ist kein Feld von Servos
  `Preferences` und damit auch dem generischen P17-Schalter unerreichbar:
  - Shim: `servo_webview_set_svg_properties(int) -> int` schreibt
    `stylo_static_prefs::set_pref!("layout.css.svg-properties.enabled", …)`
    (identische Git-Rev wie servo/Cargo.toml, Cargo eint die Crate-Instanz);
    wirkt ab dem nächsten Stylesheet-Parse, geladene Seiten brauchen Reload.
  - .NET: `ServoWebViewControl.CssSvgPropertiesEnabled` (prozessweit); das
    Beispiel setzt sie **per Default an** (Gecko-Verhalten, Web-Kompat),
    `SERVO_CSS_SVG=0` schaltet ab.
- **Umsetzung und Test (Dez 2026):** Release-Shim neu gebaut; ClickLab
  (WinForms-Harness mit Pump, Selector-Klicks und Capture-Logger) fährt die
  Variante B des Repros ohne Schalter auf `DIV#videoB` laufen, mit Schalter auf
  `BUTTON#btnB`; A und C bleiben unverändert. Auf der echten Seite
  (`tagesschau.de/video/video-…`) trifft der Klick in die Mitte des
  48×48-Knopfs `.ardplayer-button-playpause` ohne Schalter
  `VIDEO.ardplayer-mediacanvas` (gemeldetes Verhalten, `pe` berechnet `none`),
  mit Schalter `BUTTON.ardplayer-button-playpause` (`pe: all`). Belege:
  Chromium macht am Repro `pe=all` und trifft den Knopf; die Server-Auslieferung
  ist UA-unabhängig identisch. Nebenbefund fürs Harness: der Player erscheint
  im Shim nur, wenn auch die Beispiel-Defaults `:has()` und
  IntersectionObserver gesetzt sind (P16) — sonst bricht das Seiten-Skript
  vorher ab bzw. initialisiert das Control-Layout nie.
- **Grenzen:** Der Schalter aktiviert nicht nur die `pointer-events`-SVG-Werte,
  sondern Stylos ganze SVG-Eigenschaftsgruppe (`fill`, `stroke`, …) — wie in
  Gecko/Chrome standardmäßig an. Reine SVG-Rendering-Unterschiede sind danach
  eher Erwartungshaltung als Risiko; theoretisch kann eine Seite, die auf Servos
  `false`-Default gebaut hat, anders aussehen.

## P21 - MIME-Typ-Eingriff: Rohtext statt „Unknown content type" ✅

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

## P22 - Trefferquellen verbreitern: Query-Muster + Endungs-Registry (Nutzerbericht zu P21) ✅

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

## P23 - Externe SVG-Sprites: fehlende Icons/Buttons auf zdf.de (Nutzerbericht Dez 2026) ✅

- **Symptom:** Auf www.zdf.de fehlen in ServoWebViewExample Buttons
  (Suche/Menü/Play-Icons), die Edge zeigt; die Seite wirkt sonst geladen.
  Headless-Nachlauf gegen www.zdf.de (Dec 2026): KEINE JS-Fehler mehr, wenn die
  Schalter aus P16/P20 gelten (im Beispiel Standard) — ohne IO-Schalter stirbt
  ZDFs Bootstrap-Chunk mit `ReferenceError: IntersectionObserver is not defined`
  (`_next/static/chunks/3bpvr9a8-ntnk.js`), mit Schalter läuft alles durch.
  CSS-Restfälle (`:has()`-Regeln, `pointer-events:all`) werden von den
  P16/P20-Schaltern abgedeckt. usvg-Meldungen `Failed to parse
  width/height value: '1.5rem'` (56x) begleiten das Icon-Rasterizing.
- **Ursache (Quellen-Check + Kleinst-Repro mit Pixelanalyse):** ZDF (wie weitere
  ARD-Seiten) zeichnet seine Icons als Inline-SVG mit `<use>` auf eine
  **Sprite-Datei**: `<use href="/_next/static/media/mediathek-monochrome-icons-sprite…svg#leftMagnifyingGlass">`
  (92 Vorkommen im HTML der Startseite, alle Navigations-/Icon-Buttons).
  Servo serialisiert jedes Inline-SVG für die Rasterung und löst dabei in
  `components/script/dom/svg/svgsvgelement.rs` (`process_single_use_element`)
  nur `<use>`-hrefs als Gleichdokument-Fragment auf (`strip_prefix("#")`);
  externe Ziele bleiben als `use` stehen, und usvg
  (`components/net/image_cache.rs`) lädt extern gar nichts => nichts wird
  gezeichnet. Kleinst-Repro (`<use href="#g1">` gegen
  `<use href="sprite.svg#g2">`, servoshell --headless --output + Pixelzählung):
  Gleichdokument-Referenz färbt 40000 px, Sprite-Referenz 0 px. Edge zeichnet
  beides.
- **Einordnung:** Kein Schalter hilft: `layout.css.svg-properties.enabled` (P20)
  betrifft nur pointer-events/fill/stroke-Eigenschaften, nicht die
  Referenzauflösung; keine Servo-Pref steuert externes `<use>`.
- **Machbarkeit des Polyfills gesichert (Dez 2026, Drei-Test-Repro):**
  1. `<use href="#id">` auf ein per JS ergänztes `<defs>` im selben Dokument
    wird gerendert (Pixeltest: 40 000 px blau vs. 0 px bei externem Ziel).
  2. Servo invalidiert den SVG-Raster-Cache bei `children_changed` und
    `attribute_mutated` am `<svg>`-Element
    (`components/script/dom/svg/svgsvgelement.rs:253-322`) — ein nachträglich
    angehängtes `<defs>` löst also Neu-Serialisierung inkl.
    `process_use_elements` aus, auch nach dem ersten Paint.
  3. Randbefund Headless: `fetch()` von einer `file://`-Seite aus wird
    abgelehnt (Pixeltest rot); für HTTPS-Seiten wie zdf.de irrelevant, und der
    Host pumpt Frames ohnehin weiter (kein Screenshot-Timing-Problem).
- **Optionen (nach AGENTS.md, ohne Servo-Änderung):**
  1. **Host-Seite: Polyfill per `servo_webview_add_user_script`** — ein
    User-Script scannt (MutationObserver + initial) `<use href="datei.svg#id">`
    mit Gleichursprung-Ziel, holt die Sprite per `fetch`, kopiert das
    referenzierte Element in ein `<defs>` des Dokuments und schreibt den href
    auf das neue Gleichdokument-Fragment um — genau der Pfad, den Servo
    unterstützt. Als Polyfill klar zu dokumentieren und abschaltbar
    (analog `SERVO_CSS_HAS=0`). Grenzen: Cross-Origin-Sprites (Sicherheits-
    vorlage), Timing (UMschreiben muss vor der Rasterisierung landen; nach
    DOM-Change invalidiert Servo das SVG-Element neu), Shadow-DOM-Traversierung.
  2. Als Grenze dokumentieren (README) — mit dem Vermerk, dass Chromium
    externe `<use>`-Referenzen nativ auflöst.
- **Umsetzung (Dez 2026, Variante 1):** Option 1 gebaut; Option 2 entfällt als
  alleinige Dokumentation, die Grenze bleibt aber mit ihren Restfällen stehen.
  - **Schritt 1 (Shim):** UserScript `SVG_SPRITE_SCRIPT` in `rust/src/lib.rs`
    (Direkt-DOM, `importNode`, `fetch`): beim Anlegen einer View wird es in
    deren `UserContentManager` eingetragen, wenn der prozessweite Schalter
    `servo_webview_set_svg_sprite(1|0)` (Export, AtomicBool) steht. Es stellt
    jedes Sprite-Ziel in ein `<defs>` **desselben SVGs** (von Servo übersprin-
    gener Zielcontainer-Wechsel so vermieden); bei Kollision mit einer seitenei-
    genen ID wird die Kopie `servo-shim-N-…` umbenannt, `href` (und ein vorhan-
    denes `xlink:href`) auf das neue Fragment umgeschrieben, und ein Bump-
    Attribut am `<svg>` löst die Neu-Rasterisierung auch dann aus, wenn das
    `<defs>` schon bestand. Nachträgliche DOM-Änderungen erfasst ein Muta-
    tionObserver; verarbeitete `use` tragen `data-servo-shim-sprite` als
    Marker gegen Doppelverarbeitung; nur gleichursprüngliche http/https-Ziele,
    CSP-blockierte `fetch` laufen ins Leere.
  - **Schritt 2 (.NET + Beispiel):** `NativeServo.servo_webview_set_svg_sprite`
    (P/Invoke) und statische Property `ServoWebViewControl.SvgSpriteInli-
    ningEnabled` (Semantik: Stand pro View-Erzeugung, nicht pro Dokument);
    Beispiel defaultet **an**, `SERVO_SVG_SPRITE=0` aus.
  - **Schritt 3 (Test + Doku):** lokaler http-Test (Polyfill-Code als Inline-
    Script, `sprite.svg#g2` vom Server): 40 000 px blau, auch für das per
    `setTimeout` nachträglich eingefügte Icon (MutationObserver-Pfad). A/B am
    Control gegen http-Testseite: aus `stillExternal:3`/`marked:0`, an
    `fragHref:3`/`marked:3`. Live zdf.de mit Polyfill: `ran:true`, 91 `use`
    (alle extern im HTML) → `marked:91`, `fragHref:91`, `stillExternal:0`,
    91 Shim-`<defs>`; Screenshot-Diff der View-Kopfzeile: 123 901 helle
    Pixel (Icons auf dunklem Grund) vs. 44 155 ohne Polyfill.
- **Nachsteuerung (Nutzerbericht: „Uncaught Minified React error #418“ beim
  Laden von zdf.de im DevTools-Log, Dez 2026):** Die Startseite ist eine
  Next.js-App (App-Router, Flugdaten-Marker `self.__next_f` im HTML), und
  Reacts Hydration vergleicht Server-HTML mit Client-Render. Liegt da unser
  Sprite-Rewrite schon in den von React gerenderten `<svg>`-Bäumen, zählt
  das ergänzte `<defs>` als Struktur-Unterschied: React meldet #418
  („server rendered HTML didn't match the client“; Prod-Build,
  `_next/static/chunks/…:32`) und verwirft den Server-Baum. Ob man in die
  Welle läuft, ist Netzwerk-/Cache-Glück — im Default-Profil einmal
  beobachtet, in sieben folgenden Läufen nicht mehr; reproduzieren ließ
  sich der Fehler nicht zuverlässig, der Mechanik-Nachweis aber schon:
  - Variante „Kopien in zentralem, verstecktem Sprites-`<svg>` außerhalb
    jeder React-Box; im Baum nur `href`/MarkerAttribute“: **kein #418
    mehr**, selbst wenn der Rewrite vor der Hydration landet —
    Attribut-Diffs toleriert React im Prod-Build, keine Struktur-Diffs.
    Aber: Servo löst `use href="#id"` nur auf, wenn die Ziel-Defs im
    selben `<svg>`-Wurzelbaum sitzen (Quelle: `process_single_use_
    element`; Bildbefund: Logo/Spiel-Button/Lupe bleiben leer) — Variante
    tot, die `defs` müssen in die React-Box.
  - Variante „DOM-Eingriff wie bisher, aber Erstdurchsuchung und Observer
    erst ~5 s nach `load`“: **kein #418, Icons sichtbar** (Screenshot).
- **Umsetzung der Nachsteuerung:** Das Script prüft beim
  `DOMContentLoaded`, ob die Seite nach React-Hydration aussieht
  (`__NEXT_DATA__`-Global oder -Script, `self.__next_f`-Inline-Skripte,
  `data-reactroot`, `window.next`); nur dann beginnt es verzögert
  (`load` + 5 s, Obergrenze 15 s, falls `load` nie feuert), sonst wie
  bisher sofort zur Durchsuchung. Damit wartet keine nicht-Reaktive Seite
  länger auf Icons, und Reaktive bekommen die `defs` erst, nachdem die
  Hydrationswelle gelaufen ist. Nachweis mit dem Shim selbst (kein
  Host-Injektionspfad), `SERVO_SVG_SPRITE` an: warmes Default-Profil und
  frisches Profil, je ein Lauf von 25 s — kein Fehler, 95 `use`
  umgeschrieben, Erstumsetzung bei ~7,3–7,8 s (`load` bei ~2,3–2,8 s +
  5 s), Screenshots mit Logo/Spiel-Button/Lupe wie bisher.
  Restrisiko (Grenze): spät hydratisierte Grenzen (Interaktion triggert
  Hydration einer noch nicht verglichenen Box) können weiterhin #418
  auslösen; sichtbar ist der Fall nur im Log, der Baum regeneriert sich
  clientseitig wie bisher.
- **Grenzen:** Cross-Origin-Sprites (Sicherheitsvorlage, bewusst nicht umsetz-
  bar ohne Proxy im Host), Shadow-DOM (kein Zugriff auf `<use>` in Slots),
  CSP-seitig blockierte `fetch`; bestehende Views behalten ihren Stand zur
  Erzeugung (UCM-Snapshot). usvg-Fallback `ImageLoadersFailed` zählt zu den
  Grenzen — eine eigene Raster-Routine ist bewusst nicht gebaut (Wartungs-
  last). Chromium löst externe `<use>` nativ auf, Gecko ebenso.
- **Doku:** README (Schalter + Grenze auf „umgesetzt“), `docs/embedding.md`
  (Export-Tabelle + Abschnitt „Web-Kompatibilität“; dabei fehlende Zeile zu
  `set_svg_properties` aus P20 nachgetragen).

## P24 - `aspect-ratio` an nicht-ersetzten Boxen: ZDF-Rumpf kollabiert (Nutzerbericht Dez 2026) ✅

- **Symptom (Nutzerbericht):** Nach P23 ist das ZDF-Logo samt Icons sichtbar,
  „aber 90 % der Seite fehlen“ — unter dem Header nur dunkle Fläche. DOM-Probe
  im Control (45 s Lauf, zdf.de): 245 Bilder alle geladen (`imgBroken:0`),
  149 `h2/h3`, aber `docH` nur 4478 statt ~9500; Screenshot-Zeilentakt:
  fast der ganze View einfärbig (29/144 Inhaltszeilen).
- **Ursache (CSS-Quelle + DOM-Höhenkette + Kleinst-Repro, Pixelanalyse):**
  ZDF baut jede Teaser-Karte als `picture{height:auto;
  aspect-ratio:var(--ratio-desktop)} > img{position:absolute;inset:0;
  height:100%}`. Die Höhenkette im laufenden Dokument zeigt genau dort
  `rectH:0` (`PICTURE … ar:"16 / 9" => rectH 0`, Eltern-`div` 608 px hoch) —
  alle Teaser-Container kollabieren auf Höhe 0, die Karte ist weg, der Rest
  des Rumpfs rückt nach oben unter den Header. Servo unterstützt
  `aspect-ratio` an **nicht-ersetzten** Boxen erst seit upstream `a2c0d684`
  (24.11.2026, „Add experimental aspect-ratio support for non-replaced
  boxes“) und hinter der Pref `layout_css_aspect_ratio_enabled`
  (`components/layout/style_ext.rs` ~1040: `pref!(…)`; Default **aus**,
  `components/config/prefs.rs`). Ohne diese Pref gilt die Eigenschaft nur für
  ersetzte Boxen (Bild/Video) — Browser mit vollem Support (Edge/Chromium,
  Gecko) zeigen die Seiten deshalb korrekt. Kleinst-Repro aus fünf Mischungen
  (Kasten, `var()`-Ratio, absolut gesetztes Kind, Flex-Kind, `picture` in
  absolutem Container): aus liefert nur die inhalts-getriebene Box Höhe
  (Ratio-abhängig 1/5), an alle fünf mit 100 px bei 400 px Breite und Ratio
  4/1.
- **Einordnung:** Shim-Schalter (AGENTS-Reihenfolge 1) — der unveränderte
  Servo-Bau prüft die Pref an genau dieser Stelle; `servo_webview_set_pref`
  (P17) kann sie seit heute auch generisch setzen. Für einen dokumentierten,
  typfesten Hebel wie P16 gibt es zusätzlich einen dedizierten Export.
- **Umsetzung (Dez 2026):**
  - **Schritt 1 (Rust):** prozessweite Statik `ASPECT_RATIO_ENABLED` +
    Export `servo_webview_set_aspect_ratio(1|0)`; Startpfad über die
    Builder-Preferences in `shared_servo()`, Laufzeitpfad über
    `Servo::set_preference`; `sync_flag_statics` hält den generischen
    P17-Weg konsistent.
  - **Schritt 2 (.NET + Beispiel):** `NativeServo.servo_webview_set_aspect_ratio`
    (P/Invoke) und statische Property
    `ServoWebViewControl.CssAspectRatioEnabled`; Beispiel defaultet **an**
    (wie Gecko/Chromium-Verhalten), `SERVO_ASPECT_RATIO=0` schaltet ab.
  - **Schritt 3 (Test + Doku):** s. Abschnittsende.
- **Belege (Dez 2026, Control-Harness, DLL-Stand 16.12.):**
  - zdf.de A/B am laufenden Dokument: aus `docH:4478` mit kollabierten
    Höhenketten (`PICTURE ar:16/9 => rectH:0`), an `docH:9551`,
    Höhenkette leer (`chain:[]`), 144/159 Ratio-Boxen mit Höhe.
  - Pixeldichte des View-Schusses (Zeilen mit ≥10 % Nicht-Grundfarbe):
    aus 29/144, an 137/144 Inhaltszeilen — die gemeldeten „90 % fehlen“ sind
    damit nachgestellt und behoben.
  - Kleinst-Repro `ar.html` (5 Fälle) durch die Shim-DLL: aus 1/5, an 5/5
    Ratio-Boxen gerendert (Spalten-Farbscan: grün/rot/blau/gelb/orange
    je 100 px hoch).
  - Regression: ard.de unverändert (`docH:2885`, keine kollabierten Ketten,
    16 Ratio-Nutzungen neutral); de.wikipedia.org ohne Ratio-Nutzung
    unverändert. heise.de ist als Maßzahl unbrauchbar, weil dort im Harness
    der DSGVO-Dialog offen steht (docH wird von der Überlagerung dominiert) —
    kein Hinweis auf einen aspect-ratio-Effekt.
- **Grenzen:** Die Pref markiert bei Servo Unfertiges (upstream-Klassifikation
  „experimental“); Feinheiten der Spec (z. B. `min/max`-Interaktion in
  Flex-Containern) kann der neue Pfad noch falsch machen — deshalb
  abschaltbar. Prefs werden bei Dokumentanlage bzw. Layout gelesen, ohne
  Cargo-Feature immer einkompiliert; bestehende Seiten brauchen ein
  Neuladen. Ältere Shim-Builds (Servo-Checkout vor 24.11.2026) kennen die
  Pref nicht; dort wirkt der generische P17-Weg mit Rückgabe `1`
  (Name unbekannt), der dedizierte Export folgtlos.
  Nachlese (Dez 2026, Nutzerbericht „Bilder nach Resize weg“): Ein
  Kind-`<img>` mit `height:100%` in einer per `aspect-ratio` bestimmten Box
  löst die Prozenthöhe zu „auto“ (natürliche Größe) statt zur Boxhöhe auf —
  Kleinst-Repro: Box 902×387, `img` 902×507; mit Aspect AUS identisch zur
  Referenz, reiner Breitenwechsel ohne Ratio-Box korrekt (984→554,
  904→509). Genau diese Kante zeigt auf zdf.de die Überlappung nach Resize;
  als Unfertigkeit der neuen Pref dokumentiert.

## P25 - Videos auf zdf.de laufen gar nicht (Nutzerbericht Dez 2026) ✅

- **Symptom (Nutzerbericht):** Auf zdf.de startet kein Video — anders als auf
  tagesschau.de, wo progressive `<video>`-Quellen mit P20 schon liefen.
- **Untersuchung (Dez 2026, Mini-Harness off-screen, Consent-Klick vorher):**
  - Grundprinzip funktioniert: lokale, mit ffmpeg erzeugte `t.mp4`
    (h264+aac) in `<video autoplay muted>` spielt in der Shim-DLL —
    `readyState:4`, `currentTime` läuft, `canPlayType` sagt „probably“ für
    MP4 und WebM. Feature `media-gstreamer` ist Default in `rust/Cargo.toml`;
    das GStreamer-SDK bringt isomp4/matroska/hls/dash/adaptivedemux2/vpx/
    openh264 mit.
  - Die API fehlt: `window.MediaSource` und `window.ManagedMediaSource` sind
    in Servo `undefined`; der Checkout kennt keinerlei
    `MediaSource`/`SourceBuffer`-WebIDL/-Rust (in
    `components/script/dom/media/` liegen nur MediaStream/MediaSession & co).
    MSE-Player (dash.js/Shaka/HLS.js-Bauart) können damit prinzipbedingt nicht
    füttern.
  - ZDF-Mediathek-Artikel (video/dokus/wiso…): nach Navigation 22 s lang **kein
    `<video>`, kein IFrame, kein Player-Knoten** (`playerN:0`), alle
    Player-Bibliotheken (`jwplayer`,`Hls`,`dashjs`,`videojs`,`shaka`)
    `undefined`; Klick auf den Play-Knopf (`clicked:#playLarge`) plus weitere
    15 s ändert nichts — keine Konsole-Ausgaben (UserScript-Hook), keine
    `.mpd`/`.m3u8`/Media-API-Requests (nur `api.zdf.de/graphql` fürs EPG).
    Die Seite initialisiert ihren Player also gar nicht erst — plausibel eine
    capability-Gating (`MediaSource` vorhanden?) beim Modul-Import, aber
    Interpretation, nicht Beweis.
- **Einordnung (AGENTS-Reihenfolge):** Kein Shim-Schalter möglich (Servo-Pref
  existiert nicht, API fehlt komplett); Host-Polyfill verworfen — es hieße,
  DASH/HLS-Demuxing und MSE komplett neu zu bauen. Also Option 3: Grenze.
- **Grenze (in README dokumentiert):** Adaptive Ströme (DASH/HLS über MSE)
  spielen auf keiner Seite, deren Player MSE braucht — dazu zählt die
  ZDF-Mediathek; progressive `<video src>` (mp4/webm) funktionieren.
  Referenz: Firefox/Chrome implementieren MSE vollständig; im Servo-Kern
  fehlt es (bewusst nicht angefasst). Für die ZDF-Mediathek mildert P26.
- **Aufarbeitung (P25-Nachlese, 16.12.2026):**
  - Upstream-Lage: MSE ist in servo/servo als Issue
    [#22416](https://github.com/servo/servo/issues/22416) offen und seit
    30.11.2026 wieder aktiv (Label `B-roadmap`, `C-assigned`); zwei PRs
    (#47269, #40423 — letzterer gated hinter Pref
    `dom_media_source_extensions_enabled`, „Fixes #22416“) wurden ohne Merge
    geschlossen, servo/media#458 (MSE in libmedia) offen. An der Grenze
    ändert sich also nichts — aber sie hat einen Hebel.
  - **HLS-Befund (neu):** Servos *nativer* HLS-Pfad (`<video src=…m3u8>` →
    `playbin`/`hlsdemux`, ohne MSE!) funktioniert — **wenn die Playlist
    absolute Segment-URLs enthält**. Mit relativen URIs (Normalfall, auch bei
    ffmpeg-`-hls_playlist_type vod`-Ausgabe) stirbt er mit
    `Could not parse playlist … Invalid playlist`
    (`GstHLSDemux:hlsdemux0`). Root-Cause im unveränderten Kern: die
    `servosrc://`-Bridge (`components/media/backends/gstreamer/player.rs`,
    `source.rs`) gibt die Medien-URL als URI ohne Basis-URI weiter, `hlsdemux`
    kann relative Angaben daher nicht auflösen.
  - UserScript-Welttest: `servo_webview_add_user_script`-Skripte laufen in
    der **Hauptwelt** und **vor** den Page-Skripten (Sonde: alle Page-Marks
    sahen `typeof window.__us === "string"` bei 76 ms; Bestätigung im Kern:
    `components/script/dom/userscripts.rs` → `evaluate_js_on_global`).
    Host-seitige Workarounds im P13-/P23-Muster sind damit machbar.
  - **Umsetzung (AGENTS-Stufe 2 — Host-Seite, dokumentiert + abschaltbar):**
    `servo_webview_set_hls_fix(1|0)` /
    `ServoWebViewControl.HlsPlaylistFixEnabled` (prozessweit, Standard
    **aus**, UserScript `HLS_FIX_SCRIPT` am UserContentManager, Muster P23):
    fängt `HTMLMediaElement.src` auf `.m3u8` (http/https), holt die Playlist
    per `fetch`, ersetzt URI-Zeilen und `URI=`-Attribute
    (`EXT-X-STREAM-INF`/`MEDIA`/`MAP`/`I-FRAME-STREAM-INF`) gegen absolute
    URLs und setzt das Ergebnis als Blob unters Element (einmalig pro
    Element, `WeakSet`; danach natives `hlsdemux`-Demuxing). Ein `play()`
    direkt nach dem Blob-`src`-Wechsel verpufft in Servo manchmal
    (Element bleibt `paused` bei `readyState:2` — Load-Start-Race, im Test
    wiederholt beobachtet); das Script spielt deshalb eine Task-Runde
    spaeter erneut, falls das Element dann noch pausiert. Beispiel:
    `SERVO_HLS_FIX=1` schaltet es an.
  - **A/B-Beleg (Mini-Harness, ffmpeg-Fixture mit relativen URIs):** ohne
    Schalter `err:4` + `Invalid playlist`; mit Schalter (zuerst über das
    baugleiche UserScript extern, dann mit dem eingebauten Schalter):
    `src` = Blob-URL, `readyState:4`, `currentTime` bis 5,8 s bei
    `duration:5`, `timeupdate`×13, sauberes Ende. Grenzen:
    Live-Playlists ohne `EXT-X-ENDLIST` laden nicht nach; MSE-Player
    (hls.js/Shaka-Bauart) bleiben unberührt; ZDF-Mediathek bleibt wegen
    MSE-Gating eine Grenze.

## P26 - ZDF-Mediathek: natives HLS aus dem ld+json der Seite (Dez 2026) ✅

- **Auslöser (Nutzerbericht):** „`SERVO_HLS_FIX` bringt nichts bei ZDF.“ —
  Richtig, denn der Fix (P25-Nachlese) fängt native `.m3u8`-`src`-Angaben;
  der NGPlayer der Mediathek spielt aber über MSE und bleibt damit in der
  P25-Grenze. Die Suche nach dem nächsten Hebel förderte jedoch zutage, dass
  die Grenze für Mediathek-VOD doch eine Host-Brücke hat.
- **Befund (neu):** Die Videoseite liefert dasselbe Programm nativ mit: Die
  serverseitig gerenderten `ld+json`-Blöcke enthalten unter `contentUrl` ein
  öffentliches, DRM-freies `master.m3u8` (`zdfvod.akamaized.net`, MPEG-TS,
  `avc1.4d401f,mp4a.40.2`; alle Variant- und Segment-URIs absolut).
  Direkttest in einem lokalen `<video src=…m3u8>`: `readyState:4`,
  `currentTime` läuft (duration 1943 s). Zugleich bestätigte die Sonde den
  P25-Befund von der anderen Seite: das initiale HTML enthält **kein
  `<video>`** (`videoTagCount:0`, keine Player-Ids/-Klassen/-Custom-Elements),
  und auch der Chromium-Vergleich zeigt das Video nicht im Light-DOM — ein
  nur übernehmendes Script griffe also nie, nötig war ein Injektions-Zweig.
- **Einordnung (AGENTS-Reihenfolge):** Kein Kernhebel (MSE-Grenze bleibt);
  aber die Seite selbst stellt die abspielbare Quelle bereit → Stufe 2:
  Host-Seite. Polyfillartig und seitenbezogen, deshalb dokumentiert und
  per Default **abgeschaltet**.
- **Umsetzung:** Export `servo_webview_set_zdf_hls(1|0)` (prozessweit, zählt
  pro View-Erzeugung), Control-Schalter
  `ServoWebViewControl.ZdfHlsFallbackEnabled`, Beispiel-Env
  `SERVO_ZDF_HLS=1`. Das UserScript `ZDF_HLS_SCRIPT` (Hauptwelt, vor den
  Page-Scripts, Muster P23/P25) nimmt pro Dokument höchstens ein Video ins
  Spiel: taucht ein sichtbares, leeres `<video>` (kein `src`/`srcObject`,
  ≥200×80 px) auf, erhält es die Playlist; sonst zeigt es nach ~4 s
  Hydration-Frist ein eigenes `<video controls playsinline>` als festes
  Overlay oben am Fensterrand (zentriert, 90 % der Viewportbreite, max.
  920 px, 16:9; ein x-Knopf blendet es für dieses Dokument aus — zur
  Vorgeschichte der Kasten-Heuristik siehe „Nachsteuerung“). Anlauf zuerst
  ohne Ton, eine Runde später gemuteter
  Zweitanlauf, falls noch `paused` (Autoplay-Block, P25-Befund).
  SPA-Navigationen (`history.pushState`) entfernen das eigene Video und
  starten je Dokument neu. Der HLS-Fix (P25) ist nicht nötig — die
  ZDF-Manifests sind durchgehend absolut; mit ihm wandert die URL trotzdem
  korrekt durch den Blob-Rewrite.
- **Nachsteuerung (Nutzerbericht „funktioniert das nicht“, Dez 2026):** Die
  DOM-Sonde war grün — das Fenster selbst zeigte aber nichts. Der
  Selbst-Screenshot eines sichtbaren Harness-Fensters brachte den Befund:
  die Kasten-Heuristik (größter „player“-Treffer, sonst größtes 16:9-artiges
  Feld, top < 2000) landete auf einem Inhalts-`SECTION` (1084×1291 px, oben
  bei y≈590) — im 1100×760-Fenster lag die Video-Mitte bereits unter dem
  Viewport (`elementFromPoint` dort: nichts), im Beispiel-Fenster (Client
  1000×640) erst recht; clipping war es nicht (alle Vorfahren
  `overflow:visible`). Der echte Player-Kasten der Mediathek ist vor der
  Hydration zu flach für das 16:9-Raster (Höhe/Breite ≈ 0.24) und wurde
  darum nie gefunden. Seither ist das eigene Video ein festes Overlay oben
  am Rand — deterministisch sichtbar, mit x-Knopf statt Heuristik.
- **Nebenbefund (TLS für GStreamer-Unteranfragen):** https-HLS-Playlists
  scheiterten zunächst komplett — `hlsdemux` holt Unter-Playlists über
  GLib-Netzwerk statt Servos rustls-Stapel, und ohne auffindbares TLS-Modul
  heißt es „TLS/SSL support not available; install glib-networking“. Im
  GStreamer-SDK liegt das OpenSSL-Modul unter `lib\gio\modules`; die
  Beispiel-App setzt nun `GIO_MODULE_DIR` darauf (wie zuvor schon `PATH`,
  `GST_PLUGIN_PATH`, `GST_REGISTRY`). Ohne diese Variable findet ein Host
  kein https-HLS — in `docs/embedding.md` (Abschnitt „TLS“) dokumentiert.
- **Test (Dez 2026, Mini-Harness mit echtem Fenster + Selbst-Screenshot,
  echte ZDF-Seite, ~18 s):** mit `SERVO_ZDF_HLS=1` — mit *und* ohne
  `SERVO_HLS_FIX=1` — `videos:1`, eigenes Element (`ours:true`), Overlay bei
  y=8, 920×518, `readyState:4`, `currentTime` 10–16 s bei `duration`
  1943.3 s, `paused:false`, `error:0`; im Screenshot Bild der Sendung und
  Regiebalken („00:08 / 32:23“) klar sichtbar, x-Knopf oben rechts. Ohne
  Schalter weiterhin `videos:0` (reine P25-Grenze).
- **Grenzen (bewusst):** nur `*.zdf.de`/`*.zdfmedia.de`; höchstens ein Video
  pro Dokument; auth-pflichtige Beitrags-JSONs (FSK-/Geo-Sperren) werden
  nicht nachgebaut — eine gesperrte Sendung scheitert wie auf der Seite am
  CDN; kein Live, keine EME-verschlüsselten Filme; Injektionsort: festes
  Overlay oben am Rand (x-Knopf blendet es aus). Die MSE-Grenze selbst besteht weiter (upstream
  servo/servo#22416) und gilt für jede Seite, deren Player kein natives
  HLS-Angebot macht.

## P27 — Checkout-Update: Servo main 5ea3cfe82a7 → 482d1b148b1 ⬜

- **Ausgangslage (Stand 16.12.2026):** Unser Pin ist `5ea3cfe82a7` (10.12.,
  prefs-Cookiestore-Commit); upstream main steht bei `482d1b148b1` — 125
  Commits Abstand. Durchgesehen für alle Pfade, an denen der Shim hängt.
- **Gewinn (warum lohnend):**
  - `f414f44ac` ServiceWorker scharfgeschaltet (PWA-/Cache-Seiten laufen erst
    damit), `4c9f271b2`/`d10c00538` natives lazy loading für `<img>`/`<iframe>`,
    `de7fce6e8` `cursor: url(...)` (inkl. `.cur`), `3be6102d6` `<a>` in SVG
    relanded (Sprite-Icons als Links trafbar), `bcaf9e559` `window.close()` für
    noopener-Fenster.
  - Render-Treue: `5860b0cab` synthetisches Oblique, `6aefcb226`
    `FontFaceSet.load()` korrekt, Stylo-Bumps `f16003e2b`/`de6d36dc5`
    (transform-box alle Werte), Layout-Fixes `f34ce03e7` (Input-Zentrierung),
    `90ec579b0`/`b3c022226`/`9dc20c493` (Baselines), `6099a3518` (BFC bei
    writing-mode), `37769378d` (RTL); `af1bf7a38` getrennte Reference-Frames
    für HiDPI-Scale/Pinch (Zoom-Schärfe), `5e71552ec` Scroll-Markierung nur
    noch für Embedder-Events (berührt P3), `70d181a98` Touchmove-Slop.
- **Bruchstellen (Pflichtliste für Schritt 1/2):**
  1. **Stylo-Rev:** servo/Cargo.toml pinnt jetzt `f8f9c17694db…` (war
     `d363b07804a…`); unser `rust/Cargo.toml` (`stylo_static_prefs`) MUSS
     dieselbe Rev tragen, sonst zwei Crate-Instanzen und die Schalter P16
     (`:has()`) / P20 (svg-properties) schreiben ins Leere.
  2. **Cursor-API umgebaut** (`de7fce6e8`): flaches `enum Cursor` →
     `Cursor::Named(NamedCursor) | Cursor::Image(CursorId)` + Registry und
     Cleanup-Delegate-Methode; `components/servo/webview_delegate.rs`-Signatur
     bleibt, Typ aber nicht mehr `as u32`-tauglich. Zu treffen: `lib.rs`
     (Delegate Z.~97, C-ABI-Tabelle Z.~3904) und die .NET-Mapping-Tabelle;
     neuer NamedCursor `VerticalText` (`289e36225`) mitzählen, `Image` auf
     Host-Seite als Fallback (Default-Pfeil) bis evt. Custom-Cursor-Brücke.
  3. **Cargo.lock** auf Servos Auflösung nachziehen (u. a. ipc-channel
     0.23.2, brotli, serde-Gruppe, fontsan→crates.io `2ad3e207b`).
  4. README „Versionierung“/Submodule-Pin nachziehen (Pin-Angabe,
     Toolchain: `rust-toolchain.toml` upstream UNVERÄNDERT → 1.99.1 bleibt).
- **Unverändert (unsere Grenzen gelten weiter, Polyfills bleiben an):**
  externes `<use href="datei.svg#id">` (`svgsvgelement.rs` nicht angefasst →
  P23), HLS/`servosrc`-Basis-URI und MediaSource (kein media-Commit im
  Fenster → P25/P26), Shadow-DOM-Slots; usvg-`1.5rem`-Warnungen.
- **Schritte:**
  - **Schritt 1:** Checkout auf `482d1b148b1` (pull; Submodule-Pin mitziehen),
    Stylo-Rev + Cargo.lock in `rust/` angleichen, `rust/build.ps1` —
    Erwartung: Compile-Fehler nur an der Cursor-Stelle.
  - **Schritt 2:** Cursor-Adaption (Shim + `NativeServo.cs`/`ServoWebViewControl`
    Mapping inkl. VerticalText), Doku (README-Schaltertext, `docs/embedding.md`
    Cursor-Abschnitt, dieser Abschnitt).
  - **Schritt 3:** Regressions-Suite: zdf.de-Startseite (Icons + kein #418),
    Heute-Show-Videoseite (P25/P26-Schalter), tagesschau/ardsounds
    (P16/P20-Schalter), `cursor:url`-Testseite, lazy-loading-Seite, eine
    ServiceWorker-Seite, Prozess-Exit (RNG-Shutdown `482d1b148` berührt
    `servo.rs`); Schalter-Befund: welche Polyfills wären jetzt verzichtbar
    (bleiben an, nur dokumentieren).
  - **Abbruchkriterium:** wenn Schritt 1/2 nicht in einem Tag sitzt, bleibt der
    bewährte Pin stehen; Erkenntnisse hier eintragen (⛔ mit Begründung).
- Risiko: mittel — ServiceWorker und fontsan-Shaping sind neue Laufzeitflächen
  (Speicher/Fehlerbilder), und der Cursor-Eingriff ist ABI-sichtbar.

## Gesamt-Doku nach Abschluss ✅

- README „Bekannte Grenzen / To-dos" gelichtet: erledigte Punkte sind zu
  Verhaltensbeschreibungen mit Restgrenzen geworden (Tooltips nur via `alt`,
  Dropdown-Zweit-Klick, Fenster-Anfragen URL-los, IME-Pfad statisch geprüft);
  reine To-dos sind keiner mehr, CI ist als Grenze dokumentiert (P9 🟨);
- `docs/embedding.md`: alle neuen Exporte in der ABI-Tabelle mit eigenen
  Abschnitten (Seiten-Metadaten, Embedder-Controls, Pump-Takt, Tastatur/IME,
  Vollbild, Neues Fenster, Mehrere WebViews); dieses plans.md durchgängig ✅
  (P1–P8), P9 🟨 (Repo-Seite vorbereitet; `ci.yml` bewusst noch nicht),
  P10 🟨 (Aufteilung erfolgt, NuGet-Schritte offen), P11/P12 ✅ (JS-Eval
  und Message-Kanal sind fertig; Restgrenzen in `docs/embedding.md`),
  P13 ✅ (Mini-DevTools fertig; Grenzen in `docs/embedding.md`),
  P14 ✅ (echtes Hilfs-Fenster fertig; `servo_webview_accept_new_window`
  und synchrones `NewWindowRequested`; Grenzen in `docs/embedding.md`).
  P15 ✅ (WebGPU einkompiliert; prozessweiter Schalter
  `servo_webview_set_webgpu` / `ServoWebViewControl.WebGpuEnabled`;
  Grenzen in `docs/embedding.md`),
  P16 ✅ (Web-Kompatibilität: IndexedDB-, `:has()`- und
  IntersectionObserver-Schalter (`servo_webview_set_indexeddb` /
  `servo_webview_set_has_selector` /
  `servo_webview_set_intersection_observer` bzw.
  `ServoWebViewControl.IndexedDbEnabled` / `CssHasSelectorEnabled` /
  `IntersectionObserverEnabled`); tagesschau.de und ardsounds.de laufen
  fehlerfrei; Grenzen in `docs/embedding.md`),
  P17 ✅ (generischer Pref-Schalter `servo_webview_set_pref` /
  `servo_webview_get_pref` / `servo_webview_pref_exists` bzw.
  `ServoWebViewControl.SetPreference`/`GetPreference`/`PreferenceExists`;
  Präfs nach Feldname mit exists/type_of-Guards gegen die Panik-Gefahr der
  generierten Zugriffe, Startliste für den Kaltstart;
  `dom_webgpu_wgpu_backend` als String-Pref erreichbar; Grenzen in
  `docs/embedding.md`),
  P18 ✅ (persistentes Profil `servo_webview_set_storage_dir` bzw.
  `ServoWebViewControl.StorageDirectory`/`TrySetStorageDirectory`;
  IndexedDB überlebt Prozessneustarts, Beispiel-Defaultprofil unter
  `%LOCALAPPDATA%`; Grenzen in `docs/embedding.md`),
  P19 ✅ (Prozess-Exit ohne HÄngsleiche: `servo_webview_shutdown` gibt
  den Anker auf die geteilte Instanz frei, `ServoWebViewControl` zühlt
  die Handles und ruft es nach dem letzten `destroy`; Grenzen in
  `docs/embedding.md`).
  P20 ✅ (SVG-Werte von `pointer-events` über
  `servo_webview_set_svg_properties` bzw.
  `ServoWebViewControl.CssSvgPropertiesEnabled` prozessweit an; die
  ARD-/tagesschau-Bedienleiste ist damit trafbar; Grenzen in
  `docs/embedding.md`),
  P21 ✅ (MIME-Typ-Eingriff: Rohtext statt „Unknown content type“ bei
  Dokumenten mit bekannter Endung via `load_web_resource`-Interception;
  Schalter `servo_webview_set_mime_retype`/`..._set_mime_defaults` und
  `ServoWebViewControl.MimeRetypeEnabled`/`MimeDefaultsEnabled`, eigene Regeln
  per `servo_webview_add_mime_rule`; Grenzen in `docs/embedding.md`),
  P22 ✅ (Trefferquellen des MIME-Eingriffs verbreitert: Query-Muster
  (`?displayMode=plain`, `?plain=1`) und 51-Endungen-Registry aus
  `ITAgnesmeyer/MimeTypeExtension` (MIT) statt 9 starrer Defaults, dazu als
  dritte Quelle das Pfad-Muster `/api/article/body` nach Nutzerbericht),
  P23 ✅ (SVG-Sprite-Polyfill: externes `<use href="datei.svg#id">` wird per
  UserScript ins Dokument kopiert und auf den von Servo gerenderten
  Gleichdokument-Pfad `#id` umgeschrieben; Schalter
  `servo_webview_set_svg_sprite`/`ServoWebViewControl.SvgSpriteInliningEnabled`,
  im Beispiel default-an, `SERVO_SVG_SPRITE=0` aus; die zdf.de-Icons sind
  damit sichtbar; Grenzen in `docs/plans.md`/`docs/embedding.md`),
  P24 ✅ (aspect-ratio an nicht-ersetzten Boxen prozessweit an über
  `servo_webview_set_aspect_ratio` /
  `ServoWebViewControl.CssAspectRatioEnabled`, im Beispiel default-an,
  `SERVO_ASPECT_RATIO=0` aus; die zdf.de-Teaser-Wand kollabiert nicht mehr
  (docH 4478 → 9551, Inhaltszeilen 29 → 137 von 144); Grenzen in
  `docs/embedding.md`),
  P25 ✅ (Video/MSE: progressive Quellen spielen; der native HLS-Pfad ist
  vorhanden, scheitert aber an relativen Playlist-URIs (Basis-URI-Verlust der
  `servosrc://`-Bridge) — dafür prozessweiter Schalter
  `servo_webview_set_hls_fix` / `ServoWebViewControl.HlsPlaylistFixEnabled`
  (Playlist-Rewrite per UserScript, Blob statt relativer URI; Beispiel
  `SERVO_HLS_FIX=1`, Standard aus). MediaSource bleibt Grenze (upstream
  servo/servo#22416, offen); für die ZDF-Mediathek mildert P26; Grenzen
  in `docs/plans.md`/`docs/embedding.md`),
  P26 ✅ (ZDF-HLS-Fallback: Das UserScript
  `servo_webview_set_zdf_hls` / `ServoWebViewControl.ZdfHlsFallbackEnabled`
  (Beispiel `SERVO_ZDF_HLS=1`, Standard aus) legt das öffentliche
  `master.m3u8` aus dem `ld+json`-Block der Mediathekseite in ein
  Seitenvideo oder in ein eigenes `<video controls>` als festes Overlay;
  GStreamer-Unteranfragen
  über https brauchen dabei `GIO_MODULE_DIR` auf das SDK-Modulverzeichnis,
  das Beispiel setzt es; Grenzen in `docs/plans.md`/`docs/embedding.md`).
