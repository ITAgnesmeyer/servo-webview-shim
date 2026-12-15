using ServoWebView;

namespace ServoWebViewExample
{
    /// <summary>
    /// Minimalbeispiel als duenner Host: zeigt, wie <see cref="ServoWebViewControl"/>
    /// in ein Formular eingebettet wird. Das Control fuellt hier den Client-Bereich,
    /// ebenso moeglich: Panels, SplitContainer, TabPage, docking-faehige Fenster.
    /// Fenstertitel-Show des Link-Hover-Ereignisses ist Beispiel-Fensterlogik und
    /// bewusst nicht im Control.
    /// </summary>
    public partial class MainForm : Form
    {
        private readonly ServoWebViewControl _webView;
        private readonly ServoWebViewControl? _webView2;
        private readonly string _baseTitle;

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
            if (two)
            {
                // Zwei unabhaengige Views (P8): je ein Control in den Split-Paneelen,
                // beide mit eigener Servo-Instanz im selben Prozess.
                var split = new SplitContainer { Dock = DockStyle.Fill };
                _webView2 = new ServoWebViewControl { Dock = DockStyle.Fill, Url = initialUrl };
                split.Panel1.Controls.Add(_webView);
                split.Panel2.Controls.Add(_webView2);
                Controls.Add(split);
            }
            else
            {
                Controls.Add(_webView);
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

        private void WireEvents(ServoWebViewControl w)
        {
            w.LinkHovered += url => { _hoverUrl = url; RefreshTitle(); };
            w.PageInfoChanged += (_, e) => { _pageTitle = e.Title; RefreshTitle(); };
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

        private string? _pageTitle;
        private string? _hoverUrl;
        private int _newWindowCount;
        private string? _lastMessage;

        /// <summary>Titel-Show: Hover-URL vor Seitentitel vor Basis-Titel; N:&lt;n&gt; = verworfene Fenster-Anfragen, M:... = letzte Message-Kanal-Antwort.</summary>
        private void RefreshTitle()
        {
            string marker = (_newWindowCount > 0 ? $"N:{_newWindowCount} " : "")
                + (_lastMessage is not null ? $"M:{_lastMessage} " : "");
            Text = _hoverUrl is not null ? $"{_baseTitle} - {marker}{_hoverUrl}"
                : _pageTitle is not null ? $"{_baseTitle} - {marker}{_pageTitle}"
                : $"{_baseTitle}{(marker.Length > 0 ? " - " + marker.TrimEnd() : "")}";
        }
    }
}
