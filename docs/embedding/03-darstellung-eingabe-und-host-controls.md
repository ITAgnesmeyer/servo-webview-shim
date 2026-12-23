# 3 · Darstellung, Eingabe und Host-Controls

[◀ 2 Umgebung und Fehlerbilder](02-umgebung-und-fehlerbilder.md) · [Inhaltsverzeichnis](../embedding.md) · [4 Seitenereignisse und Fenster ▶](04-seitenereignisse-und-fenster.md)


## Pump-Takt (adaptiv)

Der Shim hat keinen vsync — `spin_event_loop` braucht Aufrufe von außen, aber
gemalt wird ohnehin nur bei neuem Frame (`notify_new_frame_ready`). Starr 60 Hz
zu pumpen ist daher verschenkte CPU. Servo meldet über
`WebViewDelegate::notify_animating_changed`, ob die Seite gerade animiert
(CSS-Animationen, `requestAnimationFrame`, Videos); der Shim puffert das Flag
und gibt es mit `servo_webview_animating` billig lesbar zurück.

Das Beispiel fährt den Timer dadurch adaptiv: **16 ms** solange die Seite
animiert oder kürzlich Eingabe kam (Nachlauf 1 s, damit Navigation und
Eingaben reaktionsschnell bleiben), sonst im Idle-Takt (seit P29 **250 ms**,
vorher 60 ms — siehe nächsten Abschnitt). Im Idle mißt der Rauchtest
~1 % Kerndruck statt ~8 % (CSS-Animation an/aus); die Animation selbst bleibt
mit 16 ms flüssig.

## Wake-up-Signal (P29)

Seit P29 kommt der Host zusätzlich an den Takt-Aufruf heran: Der Shim übergibt
dem `ServoBuilder` einen `EventLoopWaker` (`servo_webview_shim::HostWaker`),
den Servo bei jeder anfallenden Eventloop-Arbeit ruft (Kanal-Sends sind
kernseitig mit ihm verdrahtet). `wake()` setzt eine prozess-globale Fahne und
weckt einen Dispatcher-Thread, der von dort — auf jedes Signal, also
mindestens-einmal — die Fenstermeldung **`WM_APP + 29`** auf das zuletzt
erzeugte Host-Fenster postet (in `wake()` selbst wird nicht gepostet: kein
Win32k-Call bei gehaltenen Engine-Locks). `pump` löscht die
Fahne vor dem Spin; mit `servo_webview_take_wakeup()` können Hosts, die keine
Meldungen fangen, beim nächsten Takt nachfragen (`1` = Arbeit signalisiert).

Das .NET-Control fängt `WM_APP + 29` im `WndProc` und holt den Tick sofort
nach; dadurch ist der Idle-Takt nur noch Sicherheitsnetz und wurde von 60 auf
**250 ms** angehoben — Latenz gemessen ~15–20 ms statt bis zu einem Idle-Tick.
Grenzen: Der Waker ist prozess-global (ein Servo-Kern); in die Kind-Fenster-
Pfade von `window.open` registriert er das zuletzt angelegte Fenster, und ein
tot/targetloses HWND wirft die Meldung weg — dann greift das Timer-Netz.

## Scrollbars

Servo malt selbst **keine** Scrollbars (Upstream: „Servo does not yet support
scrollbars“) und liefert den Scroll-Zustand nicht über die API. Der Shim fragt
ihn deshalb intern per JavaScript (`scrollWidth/Height`, `scrollX/Y`, ca. alle
100 ms während `pump`) ab und stellt ihn über `scroll_metrics`/`scroll_to` dem
Host bereit; das Beispiel zeigt die Umsetzung mit nativen
Win32-`ScrollBar`-Kindfenstern (`example/.../NativeScrollBar.cs`).

Diagnostik gibt der Shim auf `stderr` aus (Panic-Hook, Fehlermeldungen); Servos eigene
Logs aktiviert der erste `create`-Aufruf via `setup_logging()`. Logstufe über
`RUST_LOG` (z. B. `warn`).

## Mauszeiger (Hover-Cursor)

Welcher Mauszeiger über dem Inhalt passt, ermittelt Servo selbst (Treffer-Test
in `set_cursor` der Seite) und meldet Änderungen über
`WebViewDelegate::notify_cursor_changed` — z. B. Hand über Links, I-Beam über
Editierfeldern. Der Shim merkt sich den letzten Wert (Diskriminante des
`Cursor`-Enum) und gibt ihn mit `servo_webview_cursor` billig lesbar zurück;
ein Navigationswechsel setzt ihn auf `Default` zurueck.

Der Host wendet den Wert in seiner `WM_SETCURSOR`-Bearbeitung an (Client-Treffer
nur dort; Titel-Leiste des Gastfensters und Kindfenster wie die Overlay-Scrollbars
behalten ihr Standardverhalten). Da `WM_SETCURSOR` mit dem Stand **vor** dem aktuellen
Mouse-Move antwortet, prüft das Beispiel zusätzlich in jedem Pump-Tick, ob sich
der Code geändert hat, und ruft dann sofort `SetCursor` — so erscheint die Hand
ohne zweite Mausbewegung (siehe `ServoWebViewControl.cs`, `UpdateCursor`).

Codewerte (= Deklarationsreihenfolge von `embedder_traits::Cursor`; bei Servo-
Updates prüfen!): `0` None, `1` Default, `2` Pointer/Hand, `3` ContextMenu,
`4` Help, `5` Progress, `6` Wait, `7` Cell, `8` Crosshair, `9` Text,
`10` VerticalText, `11` Alias, `12` Copy, `13` Move, `14` NoDrop, `15` NotAllowed,
`16` Grab, `17` Grabbing, `18` EResize, `19` NResize, `20` NeResize, `21` NwResize,
`22` SResize, `23` SeResize, `24` SwResize, `25` WResize, `26` EwResize,
`27` NsResize, `28` NeswResize, `29` NwseResize, `30` ColResize, `31` RowResize,
`32` AllScroll, `33` ZoomIn, `34` ZoomOut.

## Zoom (Seitenzoom)

`WebView::set_page_zoom` ist die API der Wahl für Tastatur-Zoom (Layout ändert
sich, `devicePixelRatio` folgt; Pinch-Zoom wäre die rein visuelle Variante).
Servo klemmt intern auf 0.1..10.0; der Shim gibt den geltenden Wert zurück
(`servo_webview_zoom`/`servo_webview_set_zoom`). Der neue Frame erscheint mit
dem nächsten `pump`.

Das Beispiel belegt `Strg`+`+`/`-`/`0` (beide Varianten: `Oemplus`/`OemMinus`
und Ziffernblock `Add`/`Subtract`) sowie **Strg+Mausrad** (eine Stufe pro
Raste, das Rad erreicht die Seite dann nicht — sonst gäbe es Zoom *und*
Scrollen): das Control führt eine Stufenleiter
`1.2^n` (Firefox-Schritt), setzt den Sollwert absolut — so addiert sich kein
Rundungsfehler aus `×1.2`/`÷1.2` — und synchronisiert `n` aus dem von Servo
gemeldeten Wert. Die Tasten werden **verbraucht** (kein `notify_key` an die
Seite, wie im Browser). Menü-Einträge kann der Host über die öffentlichen
`ZoomIn/Out/Reset`-Methoden selbst bauen; für Pinch gab es früher die
Ereignis-Variante `InputEvent::Gesture` (in `91d61433b` entfernt, nie
gebridgt) — rein visuelles Kneif-Zoomen bridgt der Shim seit P40 als
`servo_webview_adjust_pinch_zoom(delta, x, y)` (+ Getter
`servo_webview_pinch_zoom`, C#: `AdjustPinchZoom`/`PinchZoom`); die
Gesten-Erkennung (Trackpad/Touch) bleibt Host-Aufgabe, im Beispiel
probieren **F4**/Umschalt+**F4** je eine Stufe. Der Zoom gilt pro WebView und
überlebt
Navigationen — wer „pro Seite 100 %“ will, setzt in seiner
`load_url`-Stelle `set_zoom(1.0)`.

## Tastatur: Wiederholung und IME

Reine Zeichen kommen als `ImeEvent::Commit` (über `notify_text_input`),
Sondertasten als `KeyboardEvent` aus der VK-Tabelle (`notify_key`). Das
Wiederholungs-Flag (`event.repeat` auf der Seite) speist der Host aus dem
lParam-Bit 30 von `WM_KEYDOWN` („Taste war schon unten“) — WinForms'
`KeyEventArgs` bietet dafür keine Property, also greift das Control die
Botschaft in `WndProc` ab und merkt sie sich für den `OnKeyDown`-Durchreich.

Für IME-Komposition (Fernost-Editoren, aber auch Totentasten mit Auswahl)
übersetzt der Host `WM_IME_COMPOSITION`: `GCS_COMPSTR` wird zu
`servo_webview_notify_ime(kind = 0)` (Caret-Position als UTF-8-Byte-Offset,
UTF-16-Index → Byte umgerechnet), `GCS_RESULTSTR` zu `kind = 1` (Commit) — der
direkt nachfolgende `WM_CHAR` wird unterdrückt, sonst wäre das Ergebnis
doppelt. Escape/Abbruch (`lParam = 0`) meldet `kind = 2`. Solange eine
Komposition läuft, lässt der Host `OnKeyPress` für Servo ruhen.
Grenze: Ohne installierte fernöstliche IME ist der Pfad nur statisch geprüft;
normales Tippen inkl. Umlaute und der Repeat-Pfad sind im Rauchtest abgedeckt.

## Kontextmenü (Rechtsklick)

Servo entscheidet pro Treffer-Test, ob die Seite das `contextmenu`-Event selbst
behandelt; sonst erzeugt sie einen `EmbedderControlRequest::ContextMenu` mit
fertiger Eintragsliste (Cut/Copy/Paste/Select All, Zurück/Vor/Neu laden,
Link-/Bild-Spezialfälle). Der Shim reicht sie im `pump`-Aufruf (UI-Thread!) als
Array von `ServoContextMenuItem { action_id, is_separator, is_enabled, title }`
an den registrierten Callback weiter; `title` ist **nur während des Callbacks**
gültig (kopieren!). `x`/`y` = Ankerpunkt in physischen Pixels, WebView-relativ.
`count == 0` signalisiert „Servo hat das Menü selbst beendet“ (z. B. Navigation)
— der Host schließt dann nur sein Popup. Auswahl beantwortet der Host mit
`context_menu_select(index)`, Abbruch mit `-1`; die Aktion führt Servo
selbst aus (Clipboard über `DefaultClipboardDelegate`/arboard). „In neuem
WebView öffnen“-Einträge lösen bei Auswahl Servos Fenster-Anfrage aus (siehe ["Neues Fenster"](04-seitenereignisse-und-fenster.md#neues-fenster-windowopen-target_blank)).
Ohne registrierten Callback antwortet der Shim automatisch mit dismiss.

Das Beispiel (`ServoWebViewControl.cs`) zeigt die Umsetzung als moduslose
`ContextMenuStrip`; sie wird per `BeginInvoke` **hinter** den laufenden
Maus-Event geschoben, damit das Rechtsklick-Mouse-Up nicht ins offene Menü
fällt, und nach dem `Show` an die Innenseite des Gastfensters geklemmt (Servos
Anker kann sonst über Scrollbar/Controlrand hinausragen). Die Overlay-Scrollbars
des Controls bleiben dabei einfach sichtbare Kindfenster: Das Popup ist ein eigenes
Top-Level-Fenster und überdeckt sie nur, wo es sie überdeckt.

## Embedder-Controls: Dropdown, Tooltip, Dialog

Servo meldet „Host-Controls" (`EmbedderControl`) über das Delegate; der Shim
übersetzt sie in drei Callbacks, die **synchron aus dem `pump`-Aufruf** (UI-Thread)
feuern, und puffert jedes offene Control in einer Registry, bis der Host
antwortet. Ein Control, das der Host nicht beantwortet, wird beim Verwerfen
(Server-Shutdown, Navigation) automatisch mit „Abbruch/unverändert" beantwortet.

- **Dropdown (`<select>`)** — `SelectCallback(userData, control_id, options,
  count, allow_multiple, x, y, w, h)`: `options` zeigt auf ein Array
  `ServoSelectOption { option_id, label (UTF-8), selected, enabled, group }`,
  gültig nur während des Callbacks. Optgroup-Köpfe kommen als nicht-wählbare
  Einträge (`option_id = u32::MAX`) in flacher Reihenfolge. Das Rechteck ist das
  Element in Geräte-Pixeln relativ zum WebView-Client. Antwort:
  `servo_webview_select_response` — das `commit`-Flag trennt „Abbruch"
  (`commit = 0`, Auswahl unverändert) von „leere Auswahl bestätigen".
- **Tooltip** — `TooltipCallback(userData, control_id, text)`: `text` = UTF-8
  oder `NULL` = Tooltip schließen. Servo liefert **kein Ankerrechteck**, der
  Host positioniert am Cursor. Grenze: Servo bridgt aktuell nur Alt-Texte von
  `<img>`-Elementen — das `title`-Attribut löst keinen Callback aus (upstream).
- **Dialoge (`alert`/`confirm`/`prompt`)** — `DialogCallback(userData,
  control_id, kind, message, default)`, `kind`: 0/1/2; Strings nur während des
  Callbacks gültig. Antwort über `servo_webview_dialog_response` — dieser
  Kanal läuft **nicht** über den `pump`, weil der Host den Dialog modal zeigt
  und der Pump währenddessen pausiert (im Beispiel via `_modalDepth`).
- **ColorPicker, FilePicker, IME** werden bewusst nicht durchgereicht: Die
  Registry beantwortet sie beim Drop mit Abbruch. Vollbild und neue Fenster
  haben eigene Abschnitte (["Vollbild"](04-seitenereignisse-und-fenster.md#vollbild), ["Neues Fenster"](04-seitenereignisse-und-fenster.md#neues-fenster-windowopen-target_blank)).

Zwei WinForms-Besonderheiten trägt das Beispiel in sich: Der Pump pausiert
während `ShowDialog` (sonst ruft ein Callback in den geschlossenen Dialog
zurück), und `WM_SETFOCUS`/`WM_KILLFOCUS` melden Fokuswechsel nur bei echten
Übergängen an Servo — sonst schließt ein Fokus-Step das eben geöffnete
Dropdown (Workaround für servo/servo#50239, das sich dort über einen
Zweit-Klick öffnet).

---

[◀ 2 Umgebung und Fehlerbilder](02-umgebung-und-fehlerbilder.md) · [Inhaltsverzeichnis](../embedding.md) · [4 Seitenereignisse und Fenster ▶](04-seitenereignisse-und-fenster.md)
