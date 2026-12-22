# 4 · Seitenereignisse und Fenster

[◀ 3 Darstellung, Eingabe und Host-Controls](03-darstellung-eingabe-und-host-controls.md) · [Inhaltsverzeichnis](../embedding.md) · [5 JavaScript und Inspektion ▶](05-javascript-und-inspektion.md)


## Link-Hover (Status-Text)

Bewegt sich die Maus über einen Link, meldet Servo das Ziel als **Status-Text**
(`EmbedderMsg::Status`, `WebViewDelegate::notify_status_text_changed`) — wie bei
klassischen Browsern in der Statusleiste; verlässt der Zeiger den Link, kommt
`None`. Der Shim reicht das 1:1 an den registrierten
`ServoStatusCallback(user_data, status)` weiter, **synchron während `pump`**
(UI-Thread); `status` ist null-terminiertes UTF-8 und nur während des Callbacks
gültig (kopieren), `NULL` = „kein Link mehr überfahren“. Ohne registrierten
Callback fällt der Hinweis unter den Tisch.

Das Beispiel zeigt zwei Verwendungen: den Callback als .NET-Event
`ServoWebViewControl.LinkHovered` (`Action<string?>`, null beim Verlassen) und,
als Beispiel-Abnehmer im dünnen Host-Formular, den Fenstertitel, der beim Hover
die Link-URL anhängt
(`_baseTitle` + `" - " + url`). Eine Statusleiste (`StatusStrip`) wäre die
alternativ übliche Stelle. Der Callback wird vor `servo_webview_destroy` mit
`NULL` abgemeldet; der Host-Handler ruft aus dem Callback-Stack heraus nur
asynchron (`BeginInvoke`) zurück in die Fensterverwaltung.

Hinweis: Auch `window.status` (JS) läuft über denselben Kanal; Seiten, die
davon Gebrauch machen, erscheinen im Event ebenfalls.

## Seiten-Metadaten (URL/Titel/Ladestatus) + close/crash

Zwei weitere Delegate-Brücken, Muster wie beim Status-Text: Der Shim puffert den
letzten Stand und ruft den registrierten Callback **synchron während `pump`**
(UI-Thread); Strings sind null-terminiertes UTF-8 und nur während des Callbacks
gültig (kopieren).

- `ServoPageInfoCallback(user_data, url, title, load_status)` feuert bei jeder
  Änderung von `notify_url_changed`, `notify_page_title_changed` oder
  `notify_load_status_changed` mit dem **Gesamtstand** (`title` = `NULL` bei
  „kein Titel“; `load_status`: 0 Started, 1 HeadParsed, 2 Complete, 3 Stopped).
  Die URL kann der Host also als Adressleisten-Wert nachziehen, ohne selbst zu
  navigieren.
- `ServoCloseCallback(user_data, reason)` bündelt `notify_closed`
  (`window.close()`, `reason = NULL`) und `notify_crashed` (Inhalts-Prozess
  tot, `reason` = Meldung). Der Host soll daraufhin `servo_webview_destroy`
  aufrufen — von selbst baut der Shim nichts ab.

Das Beispiel spiegelt beides in `ServoWebViewControl`: Events `PageInfoChanged`
(Args mit `Url`/`Title`/`LoadStatus`; die `Url`-Property wird daraus nur
nachgezogen, der Setter navigiert wie gehabt), `PageClosed(reason)` sowie die
Property `IsLoading`; `MainForm` zeigt den Seitentitel im Fenstertitel (Hover-
URL hat Vorrang) und schließt bei `PageClosed` das Fenster. Beide Callbacks
werden vor `servo_webview_destroy` mit `NULL` abgemeldet.

## Seiten-Icon (Favicon)

Servo dekodiert das Seiten-Icon selbst (`notify_favicon_changed`,
`WebView::favicon()`) — der Shim reicht die fertigen RGBA8-Pixel über
`ServoFaviconCallback(user_data, rgba, width, height)` weiter, **synchron
während `pump`** (UI-Thread). Der Puffer (`width * height * 4` Bytes, dicht
gepackt) ist nur während des Callbacks gültig; der Host muss kopieren. Andere
Farbmodelle als RGBA8 (selten) werden nicht durchgereicht.

In .NET baut das Control daraus ein `Bitmap` (Property `Favicon`, Besitz beim
Control; bei neuer Ladung auf null gesetzt) und feuert das Event
`FaviconChanged`; das Beispiel-Formular macht mit `GetHicon`/`DestroyIcon` ein
Fenster-`Icon` daraus. Abmeldung wie gehabt mit `NULL` vor `destroy`.

## Konsole

Servo meldet jede `console.*`-Ausgabe der Seite schon vorformatiert dem Host
(`WebViewDelegate::show_console_message`) — der Shim reicht sie pro View über
`ServoConsoleCallback(user_data, level, message)` weiter, **synchron während
`pump`** (UI-Thread). `message` (UTF-8) ist nur während des Callbacks gültig;
`level` folgt Servos `ConsoleLogLevel`-Reihenfolge (0 Log, 1 Debug, 2 Info,
3 Warn, 4 Error, 5 Trace, 6 Dir, 7 Table). Uncaught exceptions und unhandled
rejections laufen über denselben Kanal — der Kern meldet sie selbst als
Fehler, ein Skript-Hook ist dafür nicht nötig (P31; ersetzt den
UserScript-Hook aus P13).

In .NET wird daraus das Event `ConsoleMessage(level, message)` pro Control,
per `BeginInvoke` in den UI-Thread gehopft (Konvention: Handler laufen nicht
synchron im Shim-Callback). Das Panel von `ServoDevTools` abonniert dieses
Event; Hosts können die Konsole damit auch ohne Panel mitschneiden oder
aufbereiten.

Ohne View-Bezug bleiben die reinen Kernel-Fehler des `ServoDelegate`
(Verbindungsverlust zum Backend, DevTools-Server-Start fehlgeschlagen, Antwort
nicht zustellbar): Sie melden prozessweit über das statische Event
`ServoWebViewControl.KernelError(code, message)` (Code 0/1/2). Der Kern meldet
sie aus einem beliebigen Servo-Thread; die Bibliothek hüpft, wenn möglich, in
den UI-Thread des zuletzt erzeugten Controls, sonst feuert der Handler auf dem
Melde-Thread (P31).

## Navigation und Verlauf

Vier libservo-Hooks brückt der Shim für Verlaufssteuerung und abbrechbare
Fahrten (P30). Die Anfrage-Hooks laufen **synchron im `pump`**, während die
Constellation auf die Antwort wartet — der Host entscheidet innerhalb des
Callbacks; antwortet er nicht, gibt der Shim das Request zurück und Servos
`Drop`-Antwort lässt es durch („erlauben“). Ein Zeitfenster oder asynchrone
Antwort gibt es nicht (würde den Eventloop blockieren).

- `ServoHistoryCallback(user_data, can_go_back, can_go_forward)` meldet bei
  jeder Historien-Änderung die Button-Zustände (0/1) — der Host fragt die
  Einzelwerte zweckmäßigerweise direkt über `servo_webview_can_go_back`/
  `_can_go_forward` ab.
- `ServoTraversalCallback(user_data)` meldet abgeschlossene Geschichts-Fahrten
  (`go_back`/`go_forward`-Zieleinlage); das neue Ziel kommt wie immer über
  `page_info`.
- `ServoNavigationCallback(user_data, url)` kündigt jede geplante Fahrt an
  (`url` UTF-8, nur während des Callbacks gültig); mit
  `servo_webview_deny_navigation` innerhalb des Callbacks abgesagt, bleibt die
  Seite stehen (Servo legt dann auch keinen Historien-Eintrag an und meldet
  nichts weiter). Die Ziel-*Art* (Link, Adressleiste …) exponiert der Kern
  nicht — nur die URL.
- `ServoUnloadCallback(user_data)` fragt vor dem Entladen eines Dokuments;
  `servo_webview_deny_unload` verhindert es.

In .NET: Properties `CanGoBack`/`CanGoForward` (fragen den Shim direkt, kein
Cache), Methods `GoBack()/GoForward()/Reload()` (`true` = Fahrt gestartet/ok),
Events `HistoryChanged`, `TraversalCompleted`, `NavigationStarting`
(`ServoNavigationEventArgs` mit `Url`, abbrechbar über `Cancel` —
WebView2-Vorbild) und `Unload` (abbrechbar). Die Control-Tastatur belegt
Alt+←/Alt+→ (zurück/vor) und F5 (neu laden) ohne Abonnenten-Vorbedingung —
die Seite sieht diese Tasten nicht (wie im Browser). **Grenze:** ein Host-„Ladevorgang
abbrechen“ existiert kernseitig nicht — absagen kann der Host nur *vor* der
Fahrt, nicht eine laufende beenden (seitean: `window.stop()`).

## Vollbild

Ruft eine Seite `requestFullscreen()` auf (oder verlässt das Vollbild per
`document.exitFullscreen()`), meldet Servo das über
`WebViewDelegate::notify_fullscreen_state_changed`; der Shim hält den Zustand
als Flag (`servo_webview_fullscreen`) und feuert den mit
`servo_webview_set_fullscreen_callback` registrierten Callback auf dem
Host-Thread. Das Beispiel-Control blendet daraufhin sein Gastfenster randlos
auf den Bildschirm und merkt den vorigen Zustand (Rahmen, Position,
Windowzustand) zum Zurücksetzen; über das Event `FullScreenToggled` kann der
Host zusätzlich selbst reagieren (z. B. Menüleiste ausblenden).

Die Esc-Taste ist Sache des Hosts: Servo belegt sie im Vollbild nicht selbst,
das Beispiel ruft bei Esc im Vollbild `servo_webview_exit_fullscreen()` auf —
das löst auf der Seite das normale `fullscreenchange`-Event und dem Host-
Callback `false` aus. Das Control stellt beim Verlassen (auch beim Abbau im
Vollbild) exakt den vorigen Fensterzustand wieder her.

## Neues Fenster (`window.open`, `target=_blank`)

Will die Seite ein neues Fenster öffnen (JS `window.open` oder ein
`target=_blank`-Link), ruft Servo `WebViewDelegate::request_create_new` mit
einem Eröffnungs-Request. Der Shim hält die Anfrage bereit und ruft den mit
`servo_webview_set_new_window_callback` registrierten Callback auf —
**synchron mitten im `pump`-Aufruf**, denn Servos Constellation blockiert bis
zur Antwort und lässt sich nicht nachträglich entscheiden. Holt der Host die
Anfrage im Callback nicht mit `servo_webview_accept_new_window` ab (oder antwortet
gar nicht erst), verfällt sie beim Verlassen des Callbacks: der Responder
liefert „kein neues WebView“, `window.open()` ergibt `null`.

`servo_webview_accept_new_window(parent, child_hwnd, width, height, scale)`
baut aus der Anfrage ein echtes Hilfs-WebView — dieselbe Montage wie bei
`servo_webview_create`, nur dass der Builder die Anfrage trägt und Servo das
Kind selbst zur Ziel-URL navigiert (Opener-Beziehung, `window.close()` und
spätere Navigationen verhalten sich wie im Browser). Das zurückgegebene
Handle ist danach ein gewöhnlicher Handle: eigene Callbacks registrieren,
periodisch `pump`en, am Ende `destroy`en.

**Grenzen:** Servos Nachricht trägt keine Ziel-URL und keinen Fenster-Typ
(„Dialog“/„Popup“ aus `window.open`-Features); die URL erscheint erst später
über den URL-Callback des Kind-Handles, und Größenangaben aus
`window.open(url, name, features)` sind nicht durchgereicht. Ein „im selben
Fenster öffnen“ ist mangels URL bei der Anfrage nicht machbar. Ohne
Entscheidung des Hosts entsteht pro Anfrage ein Fenster — einen Popup-Blocker
gibt es nicht. `AcceptNewWindow`-Handle und New-Window-Event des WinForms-
Controls kapseln genau diesen Vertrag: Das Event läuft synchron, `Cancel`
unterdrückt das Fenster, und ohne Abonnenten öffnet das Control selbst ein
Standard-Popup (eigenes `Form` mit eigenem `ServoWebViewControl`, Größe ~80 %
des Elternformulars, Titel folgt dem Kind, `window.close` schließt es).

---

[◀ 3 Darstellung, Eingabe und Host-Controls](03-darstellung-eingabe-und-host-controls.md) · [Inhaltsverzeichnis](../embedding.md) · [5 JavaScript und Inspektion ▶](05-javascript-und-inspektion.md)
