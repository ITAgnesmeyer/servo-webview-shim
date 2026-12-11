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

## P2 — Zoom per Strg+Wheel ✅

- **Host nur**: `OnMouseWheel` mit `e.Control` → `ZoomIn`/`ZoomOut` nach Delta-Vorzeichen,
  Ereignis wird **nicht** an Servo weitergereicht (sonst doppelte Wirkung); Tastatur-Pfad
  bleibt. README-Featureliste + embedding.md-Zoom-Abschnitt nachziehen.
- Verifikation: automatisiert (Scrollbar-Range als Zoom-Beweis, wie bisher).

## P3 — Bridge: Embedder-Controls (Select-Dropdown, Tooltip, JS-Dialoge) ⬜

Ziel: zweiter Teil des Delegate-Punkts — „Dialoge … Dropdowns/Tooltips sind nicht gebridgt“.
Alle drei kommen über dasselbe `show_embedder_control`, das Kontextmenü-Muster wird
generalisiert:

- **Shim**: Registry offener Controls (id → Control-Handle; **Lebensdauer bis Antwort!**).
  - `SelectElement`: Callback (id, Optionen-Array `{label, disabled, is_group}`,
    vorselectierte Indizes, Rechteck in WebView-Pixeln, multiple-Flag);
    Export `servo_webview_select_response(handle, id, indicies, count)` (leer = abbrechen).
  - `Tooltip`: Callback (id, text, Anker-Rechteck); `hide_embedder_control(id)` schließt ihn.
  - `SimpleDialog` (alert/confirm/prompt): Callback (id, art, nachricht, default);
    Export `servo_webview_dialog_response(handle, id, accepted, text)` (text nur für prompt).
- **Host**: Dropdown = randlose Popup-Liste über dem Control (Auswahl → Antwort bei
  MouseUp/Enter; Abbruch außen/Escape); Tooltip = `ToolTip.Show`; Dialoge = eigene
  Mini-Forms (Botschaft fett, Origin_site im Titel — „nicht als Browser-UI verwechselbar“).
- Verifikation: lokale Testseite mit `<select>` (einfach/mehrfach/optgroup/disabled),
  `title`-Tooltip, `alert()/confirm()/prompt()`.
- Risiko: mittel (Control-Lebenszyklus, Positionen). Größter Punkt des Plans.

## P4 — Pump bedarfsgesteuert statt starr 60 Hz („vsync-artig“) ⬜

- Ehrliche Einordnung: `spin_event_loop` bleibt der Taktgeber; einen echten
  vsync-Callback liefert Servos öffentliche API dem Embedder **nicht** — deshalb
  Adaptivität statt vsync, und die README-Grenze wird entsprechend umformuliert.
- **Shim**: `notify_animating_changed` → Flag; Export `servo_webview_animating(handle)`;
  `pump` malt ohnehin nur bei neuem Frame.
- **Host**: Timer-Intervall 16 ms wenn animierend oder kürzlich Eingabe, sonst 60 ms.
- Verifikation: CPU-Last im Idle messbar niedriger; CSS-Animation bleibt flüssig.

## P5 — Tastatur/IME: Wiederholungen + Komposition ⬜

- **Shim**: Export `servo_webview_notify_ime(handle, kind, text)` → `ImeEvent`
  (0 Update, 1 Commit, 2 Dismissed).
- **Host**: `WM_IME_STARTCOMPOSITION`/`COMPOSITION`/`ENDCOMPOSITION`/`CHAR` mit
  `ImmGetCompositionStringW` (GCS_COMPSTR inkl. Auswahl, GCS_RESULTSTR); `OnKeyDown`
  nutzt `KeyEventArgs.IsRepeat` für den repeat-Flag (Autorepeat von Backspace!).
  AltGr korrekt als Strg+Alt (VK_RCONTROL-Mapping prüfen).
- Verifikation: Textfeld-Tippen inkl. Umlaute, Halten von Entf/Rücktasten,
  IME-Pfad rauchfrei (Windows-Standard-IME, z. B. Japanisch ist nicht installiert —
  dann Unit-Sicht auf WndProc-Pfad + normale Eingabe als Smoke).
- Risiko: mittel.

## P6 — Vollbild (`notify_fullscreen_state_changed`) ⬜

- **Shim**: Flag + Callback-Export (wie Status).
- **Host**: Control blendet das Gastfenster randlos fullscreen um (alter Zustand wird
  gemerkt); Verlassen kommt als `false` vom Page (Esc/CSS), Host stellt wieder her.
- Verifikation: Testseite mit `requestFullscreen()`-Button.

## P7 — `window.open` / `request_create_new` ⬜

- **Shim**: Delegate-Methode → Host-Callback (URL); Request wird bewusst **ignoriert**
  (Servo öffnet dann kein zweites WebView), Export `servo_webview_set_new_window_callback`.
- **Host**: Event `NewWindowRequested(url)`; Control öffnet standardmäßig im **gleichen**
  View (Browser-„Tab verwerfen“-äquivalent), Host kann verwerfen/extern öffnen.
- Verifikation: `target=_blank`-Link auf Testseite.

## P8 — Multi-WebView pro Prozess (getestet statt „ungetestet“) ⬜

- **Beispiel**: Schalter `--two` baut `SplitContainer` mit zwei Controls.
- Erwartete Stolpersteine: doppelte `setup_logging`/TLS-Provider-Installation (Err ignorieren),
  Clipboard-/Global-Singletons in Servo. Findings im Shim beheben oder Grenze dokumentieren.
- Verifikation: beide Views independent; eine schließen, andere lebt.

## P9 — CI ⬜

- `.github/workflows/ci.yml`: Windows-Jobs (sparse Servo-Checkout auf Pin,
  `actions/cache` auf `target/`, `build.ps1`, `dotnet build`, optional `cargo clippy`
  im Shim-Crate); Trigger: push/PR + wöchentlich + `workflow_dispatch`.
- Repo hat **kein Remote** — Workflow ist damit unbelegt; als „ready, untested“
  in README kennzeichnen (ehrliche Grenze statt „CI ist fertig“).

## Gesamt-Doku nach Abschluss

- README „Bekannte Grenzen / To-dos“ lichten: erledigte Punkte streichen, Rest standsfest.
- `docs/embedding.md`: neue Exporte in der ABI-Tabelle + eigene Abschnitte (wie bei
  Kontextmenü/Status üblich); `docs/plans.md` final ✅/⛔.
