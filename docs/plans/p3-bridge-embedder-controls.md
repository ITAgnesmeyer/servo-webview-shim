# P3 — Bridge: Embedder-Controls (Select-Dropdown, Tooltip, JS-Dialoge) ✅

> Übersicht und Legende: [plans.md](../plans.md)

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
