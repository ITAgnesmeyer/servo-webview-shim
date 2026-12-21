# P5 — Tastatur/IME: Wiederholungen + Komposition ✅

> Übersicht und Legende: [plans.md](../plans.md)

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
