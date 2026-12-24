using ServoWebView;

namespace ServoWebViewExample
{
    /// <summary>
    /// Beispiel-Host mit Browser-Rahmen (P43): oben die <see cref=
    /// "ServoNavigationBar"/> (Zurück/Vor/Stopp/Neu laden + Adresse), unten eine
    /// Statusleiste mit der aktuellen Adresse bzw. dem Link-Ziel unterm Zeiger.
    /// Die Leiste ist ein eigenes Steuerelement im ServoWebView-Paket und wird
    /// nur an die View angehängt; der Host bleibt sonst dünn. Der Fenstertitel
    /// zeigt weiterhin die Test-Marken (Hover, Titel, Zähler) wie vor P43.
    /// </summary>
    public partial class MainForm : Form
    {
        private readonly ServoWebViewControl _webView;
        private readonly ServoWebViewControl? _webView2;
        private readonly string _baseTitle;
        private readonly ServoNavigationBar _navBar = new();
        private readonly StatusStrip _statusStrip = new();
        private readonly ToolStripStatusLabel _statusLabel = new() { Spring = true };

        public MainForm(string initialUrl, bool two = false)
        {
            InitializeComponent();
            _baseTitle = Text;

            _webView = new ServoWebViewControl
            {
                Dock = DockStyle.Fill,
                Url = initialUrl, // vor dem Handle-Aufbau gesetzt -> Start-URL
            };
            // P21: MIME-Typ-Eingriff ("Unknown content type" -> Rohtext) ist
            // ein View-Schalter; standardmaessig AN, SERVO_MIME=0 schaltet ab.
            _webView.MimeRetypeEnabled = Environment.GetEnvironmentVariable("SERVO_MIME") != "0";
            // P32: Skripte abschalten - SERVO_JS=0 verbietet Host-Auswertungen,
            // SERVO_SCRIPTS_BLOCKED=1 blockiert externe Skript-Lasten (Netzfehler).
            _webView.IsJavaScriptEnabled = Environment.GetEnvironmentVariable("SERVO_JS") != "0";
            _webView.ScriptsBlocked = Environment.GetEnvironmentVariable("SERVO_SCRIPTS_BLOCKED") == "1";
            Control fillTarget;
            if (two)
            {
                // Zwei unabhaengige Views (P8): je ein Control in den Split-Paneelen,
                // beide mit eigener Servo-Instanz im selben Prozess.
                var split = new SplitContainer { Dock = DockStyle.Fill };
                _webView2 = new ServoWebViewControl { Dock = DockStyle.Fill, Url = initialUrl };
                split.Panel1.Controls.Add(_webView);
                split.Panel2.Controls.Add(_webView2);
                fillTarget = split;
            }
            else
            {
                fillTarget = _webView;
            }

            // Browser-Rahmen (P43): Kanten zuerst, Fill zuletzt dazu und nach
            // vorn holen — so bleibt der Restplatz garantiert bei der View.
            _statusStrip.Items.Add(_statusLabel);
            _navBar.WebView = _webView;              // Leiste steuert die Haupt-View
            _navBar.StatusTextChanged += SetStatus;  // Adresse/Hover -> Statuszeile
            Controls.Add(_navBar);                   // Dock=Top
            Controls.Add(_statusStrip);              // Dock=Bottom
            Controls.Add(fillTarget);                // Dock=Fill
            fillTarget.BringToFront();

            if (_webView2 is not null)
            {
                // Statuszeile folgt in der Split-Form auch der zweiten View
                // (wer zuletzt hovert/ladet, bestimmt den Text).
                var w2 = _webView2;
                w2.LinkHovered += u => SetStatus(u ?? w2.Url);
                w2.PageInfoChanged += (_, e) => SetStatus(e.Url);
            }

            // Beispiel-Abnehmer der Events: Link-Ziel bzw. Seitentitel im Titel.
            // window.close()/Crash schliesst das Fenster (Einzelfall) bzw. nur die
            // View (Multi-Fall, browserueblich); so bleibt die andere View leben.
            WireEvents(_webView);
            if (_webView2 is not null)
            {
                WireEvents(_webView2);
            }
        }

        /// <summary>Statuszeile: aktuelle Adresse oder Link-Ziel (P43).</summary>
        private void SetStatus(string? text) => _statusLabel.Text = text ?? "";

        private void WireEvents(ServoWebViewControl w)
        {
            w.LinkHovered += url => { _hoverUrl = url; RefreshTitle(); };
            w.PageInfoChanged += (_, e) => { _pageTitle = e.Title; _loadStatus = e.LoadStatus; RefreshTitle(); };
            w.PageClosed += reason =>
            {
                if (reason is not null)
                {
                    MessageBox.Show(this, reason, "Seitenprozess abgestuerzt",
                        MessageBoxButtons.OK, MessageBoxIcon.Warning);
                }
                if (_webView2 is null)
                {
                    Close();
                }
                else if (!w.IsDisposed)
                {
                    w.Dispose(); // nur diese View schliessen, die andere lebt weiter
                }
            };
            w.InitializationFailed += (_, _) =>
                Text = "Servo konnte nicht initialisiert werden!";
            // Fenster-Anfrage (window.open/_blank): Zähler im Titel; das Control
            // öffnet selbst das Standard-Popup (P14) — mit e.Cancel wäre es still.
            w.NewWindowRequested += (_, _) => { _newWindowCount++; RefreshTitle(); };
            // DevTools-Anfrage (P13): F12 oder Strg+Umschalt+I oeffnet/schliesst
            // das Mini-DevTools-Panel; ohne Abonnent ginge die Taste an die Seite.
            w.DevToolsRequested += () => ServoDevTools.Toggle(w);
            // Favicon (P34): das Fenster-Icon folgt dem Seiten-Icon; I:<n> im
            // Titel zählt die Meldungen (Test-Marke).
            w.FaviconChanged += () => { _faviconCount++; ApplyFavicon(w); RefreshTitle(); };
            // Message-Kanal-Demo (P11/P12): nach dem ersten Complete eine
            // Echo-Anhörerin in der Seite installieren und eine Nachricht
            // hinschicken; die Antwort erscheint als M:... im Titel.
            bool echoArmed = false;
            w.PageInfoChanged += (_, e) =>
            {
                if (e.LoadStatus == 2 && !echoArmed)
                {
                    echoArmed = true;
                    _ = DemoMessageRoundtripAsync(w);
                }
            };
            w.WebMessageReceived += m => { _lastMessage = m.Body.GetRawText(); RefreshTitle(); };
            // Navigation/Verlauf (P30): V: zeigt die Button-Zustaende zurueck/vor,
            // L:<n> zaehlt Navigations-Anfragen. SERVO_DENY_NAV=<teil> laesst
            // Anfragen auf URLs mit diesem Teil abbrechen (Test des Cancel-Pfads).
            w.HistoryChanged += () => RefreshTitle();
            w.NavigationStarting += (_, e) =>
            {
                _navRequestCount++;
                if (_denyNavPart is not null && e.Url.Contains(_denyNavPart,
                        StringComparison.OrdinalIgnoreCase))
                {
                    e.Cancel = true;
                    _navBlockedCount++;
                }
                RefreshTitle();
            };
        }

        private async Task DemoMessageRoundtripAsync(ServoWebViewControl w)
        {
            await w.EvaluateJavaScriptAsync(
                "window.chrome && window.chrome.webview && window.chrome.webview.addEventListener("
                + "'message', e => window.chrome.webview.postMessage({ echo: e.data }))");
            if (!w.IsDisposed)
            {
                w.PostWebMessage(new { hello = "world", n = 7 });
            }
        }

        protected override void OnShown(EventArgs e)
        {
            base.OnShown(e);
            // Tastatur landet direkt in der View (Control ist sonst unfokusiert).
            _webView.Focus();
        }

        /// <summary>Startet die App mit minimiertem Anzeige-Hinweis — z. B. per
        /// `dotnet run` oder aus einer Verknüpfung mit „Ausführen:
        /// Minimiert“ — bleibt ein WinForms-Fenster sonst in der
        /// Taskbar unsichtbar. Die Beispiel-App soll man sehen: beim ersten
        /// Sichtbar-Setzen immer auf normales Fenster wechseln und nach vorn
        /// holen.</summary>
        protected override void SetVisibleCore(bool value)
        {
            base.SetVisibleCore(value);
            if (value && WindowState == FormWindowState.Minimized)
            {
                WindowState = FormWindowState.Normal;
                Activate();
            }
        }

        /// <summary>F2 oeffnet den Prefs-Dialog (P28-Nachtrag), F3 bricht eine
        /// laufende Fahrt ab und F4 / Umschalt+F4 geben eine Pinch-Zoom-Stufe
        /// (P40; Gesten-Erkennung waere Host-Aufgabe — die Tasten machen den
        /// Hebel ohne Touchscreen messbar). ProcessCmdKey greift auch, wenn
        /// der Fokus in der View liegt — die Tasten erreichen die Seite dann
        /// nicht.</summary>
        protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
        {
            if (keyData == Keys.F2)
            {
                using var dlg = new PrefsForm();
                dlg.ShowDialog(this);
                return true;
            }
            if (keyData == Keys.F3)
            {
                _stopResult = _webView.Stop(); // Titel-Marke R: (P40)
                RefreshTitle();
                return true;
            }
            if (keyData is Keys.F4 or (Keys.F4 | Keys.Shift))
            {
                bool raus = (keyData & Keys.Shift) != 0;
                _webView.AdjustPinchZoom(raus ? 1f / 1.1f : 1.1f);
                return true;
            }
            return base.ProcessCmdKey(ref msg, keyData);
        }

        private string? _pageTitle;
        private string? _hoverUrl;
        private int _newWindowCount;
        private string? _lastMessage;
        private int _faviconCount; // Anzahl Favicon-Meldungen (P34, Titel-Marke)
        private Icon? _pageIcon; // aus dem Favicon gebaut (P34), Besitz beim Fenster
        private int _navRequestCount; // Navigations-Anfragen (P30, Titel-Marke L:)
        private int _navBlockedCount; // davon abgelehnte (P30, Titel-Marke X:)
        private int _loadStatus = -1; // letzter Ladestatus (P40, Titel-Marke S:; 2 = Complete bleibt unsichtbar)
        private bool? _stopResult; // Rueckgabe von Stop() beim letzten F3 (P40, Titel-Marke R:)
        private static readonly string? _denyNavPart =
            Environment.GetEnvironmentVariable("SERVO_DENY_NAV"); // URL-Teil, der abbrechen laesst (P30)

        /// <summary>Fenster-Icon aus dem Seiten-Icon bauen (P34); null = Hausicon.</summary>
        private void ApplyFavicon(ServoWebViewControl w)
        {
            _pageIcon?.Dispose();
            _pageIcon = null;
            if (w.Favicon is { } bmp)
            {
                // GetHicon liefert einen nicht verwalteten Handle — nach dem
                // Clone(= Kopie in verwalteten Bitmap-Daten) sofort freigeben.
                IntPtr hicon = bmp.GetHicon();
                try
                {
                    using var tmp = Icon.FromHandle(hicon);
                    _pageIcon = (Icon)tmp.Clone();
                }
                finally
                {
                    DestroyIcon(hicon);
                }
            }
            Icon = _pageIcon;
        }

        [System.Runtime.InteropServices.DllImport("user32.dll")]
        private static extern bool DestroyIcon(IntPtr handle);

        /// <summary>Titel-Show: Hover-URL vor Seitentitel vor Basis-Titel; N:&lt;n&gt; = verworfene Fenster-Anfragen, M:... = letzte Message-Kanal-Antwort, I:&lt;n&gt; = Favicon-Meldungen (P34), V:&lt;bz&gt; = Verlauf-Button-Zustaende, L:&lt;n&gt;/X:&lt;n&gt; = Navigations-Anfragen/abgewehrte Fahrten (P30), D:&lt;port&gt; = laufender DevTools-Server (P31), S:&lt;n&gt; = Ladestatus waehrend/abgebrochen (P40; 0/1 = waehrend, 3 = Stopped nach Stop per F3; Complete unsichtbar).</summary>
        private void RefreshTitle()
        {
            string marker = (_newWindowCount > 0 ? $"N:{_newWindowCount} " : "")
                + (_lastMessage is not null ? $"M:{_lastMessage} " : "")
                + (_faviconCount > 0 ? $"I:{_faviconCount} " : "")
                + (_navRequestCount > 0
                    ? $"V:{(_webView.CanGoBack ? "1" : "0")}{(_webView.CanGoForward ? "1" : "0")} "
                        + $"L:{_navRequestCount} "
                    : "")
                + (_navBlockedCount > 0 ? $"X:{_navBlockedCount} " : "")
                + (ServoWebViewControl.DevToolsPort > 0
                    ? $"D:{ServoWebViewControl.DevToolsPort} " : "")
                + (_stopResult is not null ? $"R:{(_stopResult == true ? "ok" : "fail")} " : "") // Letzter Stop()-Erfolg (P40)
                + (_loadStatus != 2 ? $"S:{_loadStatus} " : ""); // Laedt/Abgebrochen/kein Event (P40)
            Text = _hoverUrl is not null ? $"{_baseTitle} - {marker}{_hoverUrl}"
                : _pageTitle is not null ? $"{_baseTitle} - {marker}{_pageTitle}"
                : $"{_baseTitle}{(marker.Length > 0 ? " - " + marker.TrimEnd() : "")}";
        }
    }
}
