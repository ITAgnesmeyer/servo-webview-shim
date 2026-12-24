# P43 — Browser-Leiste und Statusleiste (Navigations-Header als eigenes Steuerelement)

**Status:** ✅ abgeschlossen (24.12.2026)

## Ziel

Aus der Beispiel-App soll ein „vollständiger Browser im kleinen Format“
werden: ein Navigations-Header mit **Zurück / Vor / Stopp / Neu laden** (rein
als Icons, ohne Text) und **Adress-Eingabefeld**, dazu eine **Statusleiste**
mit der aktuellen Adresse und dem Link-Ziel beim Überfahren von Links. Die
Leiste soll nicht im Beispiel-Formular gebaut werden, sondern als **eigenes
Steuerelement im ServoWebView-Paket** — andere Hosts können es ebenso
verwenden.

## Umsetzung

### Neues Steuerelement `ServoNavigationBar` (`dotnet/ServoWebView/ServoNavigationBar.cs`)

- `ToolStrip` (Dock=Top, browserüblicher Streifen): vier `ToolStripButton`
  mit **vektorisierten GDI+-Icons** (Pfeile, Quadrat, Kreis-Pfeil; 16 px,
  4×-Überzeichnung — bewusst keine Font-Glyphen, weil Fluent/MDL2 nicht
  überall gleich sind). Kein sichtbarer Text; Name steckt in `Text` +
  `DisplayStyle=Image` (= Tooltip + Barrierefreiheit).
- `Favicon`-Kästchen (Label mit Bild, folgt `FaviconChanged`) und ein
  **Adressfeld**, das in `OnLayout` den Restplatz federt (bei
  `AutoSize=false` fragt ToolStrip `Size` ab, nicht `GetPreferredSize` —
  der erste Entwurf mit Override blieb deshalb 100 px breit).
- Zustand aus den View-Events: `PageInfoChanged` (Adresse),
  `HistoryChanged`/`TraversalCompleted` (Knopf-Paare), `NavigationStarting`
  (Ziel sofort zeigen), `LinkHovered` (Status), `FaviconChanged`. Knöpfe:
  Zurück/Vor nach `CanGoBack`/`CanGoForward`, **Stopp** nur während
  `IsLoading`, **Neu laden** nur, wenn fertig und bereit — das Paar verhält
  sich wie im Browser.
- `WebView`-Eigenschaft hängt an/ab (symmetrisch, Dispose löst alles); ohne
  View ist die Leiste stumpf deaktiviert.
- Ausgabe für die Statuszeile des Hosts: Event `StatusTextChanged`
  (Link-Ziel > Seitenadresse > leer). Der Host braucht dafür nichts außer
  einem Label.
- Adress-Normalisierung (`NormalizeInput`): absolute Schemata durch,
  `//host` → https:, Windows-Pfade (Laufwerk/UNC/Trenner) → `file:`-URL,
  punkthaltige Wörter → https:, sonst Suchmaschine über `SearchUrlFormat`
  (opt-in, Default null). Enter fährt, Esc verwirft; während die Eingabe
  fokussiert ist, schreibt kein Seitenereignis ins Feld.

### Beispiel-App (`MainForm.cs`)

- Oben `ServoNavigationBar` (Dock=Top, `WebView = _webView`), unten
  `StatusStrip` mit Text-Label (`Spring=true`), dessen Text allein aus
  `StatusTextChanged` kommt; die View füllt den Rest.
- Dock-Reihenfolge: Kanten zuerst dazu, Fill zuletzt + `BringToFront()` —
  garantiert Restplatz bei der View.
- `--two`-Modus: die Leiste steuert die Haupt-View; die Statuszeile folgt
  zusätzlich den Events der zweiten View (zuletzt aktiv bestimmt den Text).
- Am Fenstertitel (Test-Marken `V:`/`L:`/`S:` …) wurde nichts geändert —
  alle bestehenden Harnesses bleiben gültig. F3 (Stop) bleibt wie gehabt.

## Befunde beim Bauen

- **`WFO1000`:** öffentliche Properties an `ToolStrip`-Erben müssen dem
  Designer-Codeserializer erklärbar sein — `SearchUrlFormat` bekam
  `[DesignerSerializationVisibility(Hidden)]`.
- **Laufwerksbuchstaben-Falle:** `Uri.TryCreate("C:\\…", Absolute)` parst in
  .NET **als `file:`-URI** — ein „Schema-Länge>1“-Test allein ließ den rohen
  Windows-Pfad durch und Servo zeigte „Error loading page“. Korrektur:
  `!abs.IsFile` vor dem Schema-Durchreichen, danach Pfad-Zweig → aus
  `C:\pfad\datei.html` wird `file:///c:/pfad/datei.html`.
- **ToolStrip-Layout:** `GetPreferredSize`-Override reicht für die Breite
  eines `ToolStripTextBox` nicht (Size-Auspfad dominiert) — Federung gehört
  in `OnLayout` des Bars; dazu `Overflow=Never` für alle festen Items, sonst
  wandert bei schmalen Fenstern der erste Knopf in die Overflow-Palette.

## Test (UIA, 24.12.2026)

Beispiel-App gegen lokale Testseite (`index.html` mit zwei Links), geprüft
über den UIA-Stack:

| Prüfung | Ergebnis |
|---|---|
| Baum:ToolBar mit Buttons „Zurück/Vor/Stopp/Neu laden“, Edit, StatusBar mit Text | ✅ |
| Startzustand: Zurück/Vor/Stopp `isEnabled=false`, Neu laden `true` | ✅ |
| Adressfeld federt (100 px → 868 px nach OnLayout-Korrektur) | ✅ |
| Eingabe `C:\…\zweite.html` + Enter → lädt, Adresse/Status zeigen `file:///…`, Titel „Zweite Seite“ | ✅ |
| „Zurück“ per Invoke → zurück auf `index.html`, `V:01` im Titel (vor verfügbar) | ✅ |
| Klick auf Seitenlink (Koor. 534/330) → Adresse folgt in Leiste und Status | ✅ |
| Link-Hover → Status | ⚠️ in dieser Sitzung nicht prüfbar (siehe Grenze); Verdrahtung per Reflexions-Harness bewiesen: `LinkHovered` → `StatusTextChanged` mit Ziel-URL, Maus-Leave zurück auf Seiten-URL (Test `.tmp-p43`, nach Lauf gelöscht) |

## Nachsteuerung (24.12.): deutliches Ausgrauen der Knöpfe

Nutzerbefund: Zurück/Vor wirkten „immer ausgegraut, obwohl aktiv“. Zwei Ursachen:

1. **Vertauschter Hell/Dunkel-Zweig in `Ink`:** die Farbwahl prüfte die Luma
   von `SystemColors.ControlText` — bei dunkler Textfarbe (helles Theme) muss
   die Tinte **dunkel** sein; der Code gab dort helles Grau (212/225) zurück.
   Aktive Icons waren auf heller Leiste also selbst schon „ausgegraut“.
   Jetzt: hell → `24,24,24`, dunkel → `236,236,236`.
2. **Kein separater Inaktiv-Look:** `ToolStripButton` (anders als
   `ToolStripMenuItem`) kennt **kein `DisabledImage`**, und der
   Professional-Renderer wusht nur fast-schwarze Pixel — ein graues Icon blieb
   in beiden Zuständen gleich. Jetzt zeichnet die Leiste jedes Icon zweimal
   (voll → aktiv, 30-%-Alpha → inaktiv) und tauscht es per `EnabledChanged`
   am Knopf — der Tausch greift damit auch bei Enabled-Änderung durch den Host.

Nachweis: Render-Harness (off-screen `DrawToBitmap`, dunkelster Pixel pro
Zustand) — Zurück/Vor/Neu laden delta 157–175, Stopp 194 Luma-Punkte. Live
per UIA-Screenshots gegengeprüft: Start (alle aus, Neu laden an) →
Linknavigation (Zurück an) → Zurück-Knopf (Zurück aus, Vor an) →
langsame Navigation (`http://10.255.255.1/`, Titelmarke `S:0`): Stopp
schwarz, Neu laden blass. Hinweis: der UIA-Baum meldet `isEnabled` hier gar
nicht erst — Screenshots sind die verlässliche Zustandsableitung.

## Nachsteuerung 2 (24.12.): App startet sichtbar, nicht minimiert

Nutzerbefund: die Beispiel-App komme beim Start „immer minimiert“. Ursache ist
WinForms-Standardverhalten: beim ersten Sichtbar-Setzen ruft das Formular
`ShowWindow(SW_SHOWDEFAULT)` — der Startzeiger kommt dann vom Aufrufer (Verknüpfung
mit „Ausführen: Minimiert“, `dotnet run`, manche Shell-Starts) und das Formular
foliert ihm. Im Repo-Baum minimiert nichts (kein `WindowState`, kein `SW_*` am
Main-Fenster; die einzige ShowWindow-Nutzung gehört der Host-Scrollbar P3).

Fix auf Host-Seite im Beispiel: `MainForm.SetVisibleCore` erzwingt beim ersten
Sichtbar-Setzen `FormWindowState.Normal` und holt das Fenster nach vorn
(`Activate`). Manuelles Minimieren bleibt unberührt — `SetVisibleCore` läuft dabei
nicht erneut mit `true`, und auch die Taskleisten-Wiederherstellung ändert nur den
Zustand, nicht die Sichtbarkeit. Gemessen: Start mit `Start-Process -WindowStyle
Minimized` endet bei `IsIconic=false` (vorher wäre das Fenster in der Taskbar
untergegangen); normaler Start unverändert.

## Grenze

- **Hover live unbestätigt:** in der fernbedienten/sitzungslosen Umgebung
  erzeugen weder `SetCursorPos` noch `SendInput` (absolut/relativ) echte
  `WM_MOUSEMOVE`-Kaskaden im Testfenster — physische Mäuse erzeugten den
  Link-Hover in früheren Sitzungen (P-Titel-Demo). Die Bar konsumiert nur
  dasselbe Event; sie kann daran nichts verschlechtern. Wer die Status-Show
  live prüfen will: App mit echter Maus öffnen, über einen Link fahren.
- Tabs/Lesezeichen/Downloads: weiterhin keine Browser-Shell — die Leiste ist
  ein Einzel-View-Rahmen, kein Tab-Management.

## Abgrenzung

Keine Servo-Änderung, keine neuen nativen Exporte: die Leiste nutzt
ausschließlich die bestehende Control-API (`Url`, `GoBack`, `GoForward`,
`Stop`, `Reload`, `CanGoBack/Forward`, `IsLoading`, `Favicon` und die
Events aus P30/P34/P40).
