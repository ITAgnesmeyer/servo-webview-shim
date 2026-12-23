# P14 — Neues Fenster als eigenes Fenster (`window.open`, `target=_blank`) ✅

> Übersicht und Legende: [plans.md](../plans.md)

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
    (Groesse) ignoriert. **Nachzug 21.12.2026 (P37):** Der Kern meldet die
    Groesse jetzt in `CreateNewWebViewRequest` (Delegate-Methode
    `request_create_new`); der Interception-Pfad des Shims bleibt gueltig,
    eine Bruecke auf die neue API (inkl. Groesse) waere moeglich.
    **Korrektur 23.12.2026 (P40 Schritt 1, Baum `91b6a64324c`):** Diese
    Aussage war falsch — der Request traegt weiterhin nur `servo` +
    Responder, `new_for_create_request` setzt hoechstens den Responder;
    Groessen-Bruecke gibt es mangels Kern-Daten nicht, die Grenze bleibt
    wie im Ursprungstext stehen.
  - Kind-Fenster bleibt beim Schliessen des Oeffners erhalten (eigene
    Top-Level-View); `window.opener` funktioniert, solange das Oeffner-View
    lebt.
  - Kein Popup-Blocker: jede Anfrage erzeugt ein Fenster, ausser der Host
    setzt `Cancel`.
