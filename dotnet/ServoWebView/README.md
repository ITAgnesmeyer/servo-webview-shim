# ServoWebView

WinForms-WebView auf Basis von [Servo](https://servo.org) (libservo): ein
`UserControl`, das eine Seite direkt in sein eigenes Fenster-Handle rendert —
in jedem Container nutzbar (Form, Panel, SplitContainer, TabPage, …).

Enthalten: Pump-basierter Eventloop, Maus/Tastatur/IME, Overlay-Scrollbars,
Kontextmenü, Hover-Zeiger, Zoom (Strg +/−/0 und Strg+Mausrad), Resize/DPI,
Vollbild, `<select>`-Dropdowns, HTML-Tooltips, `alert`/`confirm`/`prompt`
sowie mehrere unabhängige Views in einem Prozess. Dazu `ServoNavigationBar`
(P43): fertige Browser-Leiste (Icon-Knöpfe Zurück/Vor/Stopp/Neu laden +
Adressfeld mit URL-/Pfad-/Such-Normalisierung, Favicon, `StatusTextChanged`
für die Statuszeile).

## Status dieses Pakets

Dieses Paket enthält nur die **verwaltete** Seite. Die native
`servo_webview_shim.dll` (libservo, ~113 MB) wird noch nicht mitgeliefert —
bis dahin gilt:

1. Shim aus dem Quellrepo bauen: <https://github.com/ITAgnesmeyer/servo-webview-shim>
   (`rust/build.ps1`),
2. `servo_webview_shim.dll` (und bei Media-Bedarf das GStreamer-`bin` im
   `PATH`) neben die eigene App legen,
3. `ServoWebViewControl` aus diesem Paket platzieren — alles andere erledigt
   das Control selbst.

```csharp
var view = new ServoWebViewControl { Dock = DockStyle.Fill, Url = "https://servo.org/" };
view.PageInfoChanged += (_, e) => Text = e.Title;
form.Controls.Add(view);

// optional: fertige Browser-Leiste obendrauf (P43)
var bar = new ServoNavigationBar { WebView = view };
form.Controls.Add(bar); // Kanten zuerst, Fill zuletzt — dann BringToFront auf die View
```

Lizenz: MPL-2.0.
