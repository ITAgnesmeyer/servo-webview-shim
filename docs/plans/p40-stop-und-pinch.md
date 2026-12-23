# P40 — Stop: laufende Fahrt abbrechen + Pinch-Zoom-Brücke

Status: ✅ (abgeschlossen 23.12.2026; Umsetzung `c676cc8`, Nachweis Schritt 4)

## Ausgangslage

P37 hat zwei Kandidaten für einen „kleinen P14/P2-Nachfolger“ vermerkt
(Nachschau 21.12.): eine Shim-Brücke für `WebView::adjust_pinch_zoom` und
den Abbruch laufender Navigationen, der kernseitig lange ohne
Embedder-Eingang war. Der Checkout-Pull vom 23.12. (`91b6a64324c`) ändert
an der zweiten Lage grundlegend: **`WebView::stop()` ist seit #51027
(22.12.) öffentlich** — Nachschlageweg:
`webview.stop() → EmbedderToConstellationMessage::Stop(id)` ins Constellation,
spec-konformer Load-Stopping-Pfad. Der Shim-Kommentar bei
`servo_webview_reload` („ein Abbrechen bietet der Kern nicht an“) ist damit
veraltet, die README-Grenze „Eine laufende Fahrt abbrechen kann der Host
nicht“ fällt.

## Fakten aus dem Quellcheck (23.12., Baum `91b6a64324c`)

- Kern-APIs: `pub fn stop(&self)` (webview.rs:614),
  `pub fn adjust_pinch_zoom(&self, delta: f32, center: DevicePoint)`
  (webview.rs:748), `pub fn pinch_zoom(&self) -> f32` (webview.rs:755).
  Pinch klemmt auf [1.0, 10.0]; ein Setzen/Reset gibt es nicht (nur Delta
  und Getter).
- DevicePoint = physikalische Pixel; die Shim-Eingabefunktionen
  (`servo_webview_notify_mouse_*`) behandeln x/y genauso — Konvention wird
  übernommen, das Control rechnet DIP × (DeviceDpi/96) um (wie bei `set_scale`).
- **Richtigstellung zu P37/README:** `CreateNewWebViewRequest` enthält
  *keine* Popup-Größe (nur `servo` + `responder`; `builder()`-Pfad), und
  `WindowFeatures` kommt in `components/` nirgends vor — die Bulle „Popup-
  Größen meldet der Kern inzwischen in CreateNewWebViewRequest“ ist falsch
  und wird in Schritt 1 berichtigt (Grenze bleibt, Begründung korrigiert).
  Der „Ladestatus“ Pfad #51007 (einheitliches Load-Status-Setzen) hilft beim
  Stop-Signalisieren, ändert nichts an der Bridge.
- Die Shim-Brücke `LoadStatus::Stopped => 3` existiert schon (P1) — ein
  Stop sollte also über das bestehende Status-Ereignis sichtbar werden.

## Umsetzung

### Schritt 1 — Doku-Korrektur (allein, vor dem Code)

README-Grenzen: Popup-Bulle auf „Größen werden kernseitig nicht übertragen“
ziehen; Pinch- und Stop-Bullen entfernen (sie durch Schritt 2/3 hinfällig).
In `p14-neues-fenster.md` und `p37-grenzen-nachziehen.md` Nachzugs-Vermerk.

### Schritt 2 — Rust (`rust/src/lib.rs`)

- `servo_webview_stop(handle) -> i32` — Muster `servo_webview_reload`
  (null = -1, catch_unwind, 0/-3); Reload-Kommentar auf die neue Lage drehen.
- `servo_webview_adjust_pinch_zoom(handle, delta: f32, x: f32, y: f32) -> i32`
  — x/y in physikalischen Pixeln (dokumentiert wie bei Maus).
- `servo_webview_pinch_zoom(handle) -> f32` (1.0 = keiner) — Muster `servo_webview_zoom`.

### Schritt 3 — C# (`dotnet/ServoWebView`, Beispiel)

- `NativeServo.cs`: drei DllImports bei den Zoom-/Navigations-Blöcken.
- `ServoWebViewControl.cs`: `bool Stop()` (Muster `Reload()`);
  `float PinchZoom` (Getter); `AdjustPinchZoom(float factor, Point mittig)`
  mit DIP→Physikalisch-Umrechnung über den bestehenden DeviceDpi-Faktor.
- Beispiel `MainForm.cs` (`ProcessCmdKey`, F2-Muster): **F3 = Stop**
  (nur wirksam während Ladevorgang), **F4 / Umschalt+F4 = Pinch-Stufe**
  (Delta 1.1/0.9 um Viewport-Mitte) — Gesten-Erkennung bleibt Host-Aufgabe;
  die Tasten machen den Hebel ohne Touchscreen messbar.

### Schritt 4 — Test + Doku

- Stop: langsame Seite (testweise `example.com`-Drossel o. ä.) laden, F3 —
  erwartbar: `LoadStatusChanged`→`Stopped(3)`, Titel-Diagnose, Render bleibt
  bedienbar; Gegenprobe ohne Stop als Kontrolle.
- Pinch: per F4/Screenshot (Seite wird sichtbar größer, `pinch_zoom` liest
  >1), Reset durch Gegenzoom; Werte in Doku-Tabelle.
- Doku-Kette beim Abschluss: README-Featureliste (neue Exporte + Tasten),
  Export-Tabelle `docs/embedding/01`, Zoom-Abschnitt `docs/embedding/03`
  (Pinch-Hinweis von „Brücke fehlt“ auf vorhanden), `docs/plans.md` ✅,
  CHANGELOG-Punkt.

## Grenzen danach

- Touch-/Trackpad-Gesten erkennt weiter der Host (das Control liefert nur
  den Hebel); Popup-Größen aus `window.open`-Features bleiben kernseitig
  nicht übertragbar (Korrektschritt 1).

## Risiko

- `stop()` ins Constellation ist feuer-und-vergiss; Kante gegen
  bereits abgeschlossene Fahrten ist unkritisch (upstream durch
  `LoadStatus::Stopped`-Idempotenz abgefangen — im Test zu bestätigen).
- Pinch auf Desktop-Profil: Kern klemmt und zeichnet Layout-Hardware-Layer
  — kein Pref-Abhängigkeits­risiko, aber Sichtprüfung nötig, ob der
  Pinch-Layer im Shim-Renderpfad (Software-Bitmap) korrekt auftaucht.

## Befunde aus Schritt 4 (Nachweis, 23.12.2026)

Messumbau: Beispiel-App gegen lokalen Delay-Server (127.0.0.1:8765, C#-
Harness, liefert `/fast` sofort und `/slowimg` nach 25 s) und Datei-Seite;
Tasten per `PostMessage(WM_KEYDOWN/UP)` ans Formular-Fenster, Wirkung am
Fenstertitel abgelesen (Temporär-Marken `K:`/`Z:` für die Messung, danach
entfernt; `R:`/`S:` bleiben als Beispiel-Diagnose).

- **Stop funktioniert dokumentseitig:** F3 gegen `/fast` (Titel `R:ok
  S:3`): die Seite wird nie fertig — die nach dem Stop eintreffende
  `/slowimg`-Antwort erzeugt **keine** Favicon-Anfrage mehr (Gegenprobe ohne
  F3: Auslieferung + Favicon bei t≈26). Die HTTP-Verbindung selbst trennt
  der Kern dabei **nicht** (bleibt bis Prozessende offen): exakt das
  upstream-TODO in `Window::stop_loading` („should also send a
  `AbortLoadUrl` message“) — als Rest-Grenze in README/01 vermerkt.
  Gegen eine bereits fertige Fahrt meldet `stop()` `ok`, ohne Sichtbares zu
  ändern (Idempotenz wie vermutet; `set_webview_load_status` sendet kein
  zweites `Stopped`).
- **Pinch-Brücke wirkt:** 3×/5× F4 → `PinchZoom`-Readback 1.21/1.46
  (1.1ⁿ, letzte Stufe liest oft einen Takt hinterher — der Paint-Thread
  verarbeitet `pending_scroll_zoom_events` asynchron); Shift+F4 senkt
  wieder; Screenshot der Streifen-Seite bei Z≈1.4 zeigt die Bänder klar
  größer (grünes Band 50→75 px, Text mitskaliert) — der Pinch-Layer
  taucht im Shim-Renderpfad korrekt auf.
- **Messgruben (für künftige Tasten-Tests):** VK-Nummern nicht raten —
  F3 = 0x72, F4 = 0x73 (ein 0x73-Lauf war stets Pinch, nie Stop, das
  erklärt die früheren „Wirkung losen“ Läufe); WinForms-Modifier kommen
  aus `GetKeyState`, also braucht Injizierung von Shift echten
  `keybd_event`-Scan-Code (0x2A, nicht 0); Fenster-Fang per
  `CopyFromScreen` zeichnet verdeckte Fenster falsch — erst
  `SetWindowPos(HWND_TOPMOST)` (ohne Aktivierung) stellen, dann ablichten.
