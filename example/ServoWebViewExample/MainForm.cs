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
        private readonly string _baseTitle;

        public MainForm(string initialUrl)
        {
            InitializeComponent();
            _baseTitle = Text;

            _webView = new ServoWebViewControl
            {
                Dock = DockStyle.Fill,
                Url = initialUrl, // vor dem Handle-Aufbau gesetzt -> Start-URL
            };
            Controls.Add(_webView);

            // Beispiel-Abnehmer der Events: Link-Ziel bzw. Seitentitel im Titel,
            // window.close()/Crash schliesst das Fenster (browserueblich).
            _webView.LinkHovered += url => { _hoverUrl = url; RefreshTitle(); };
            _webView.PageInfoChanged += (_, e) => { _pageTitle = e.Title; RefreshTitle(); };
            _webView.PageClosed += reason =>
            {
                if (reason is not null)
                {
                    MessageBox.Show(this, reason, "Seitenprozess abgestuerzt",
                        MessageBoxButtons.OK, MessageBoxIcon.Warning);
                }
                Close();
            };
            _webView.InitializationFailed += (_, _) =>
                Text = "Servo konnte nicht initialisiert werden!";
        }

        protected override void OnShown(EventArgs e)
        {
            base.OnShown(e);
            // Tastatur landet direkt in der View (Control ist sonst unfokusiert).
            _webView.Focus();
        }

        private string? _pageTitle;
        private string? _hoverUrl;

        /// <summary>Titel-Show: Hover-URL vor Seitentitel vor Basis-Titel.</summary>
        private void RefreshTitle()
        {
            Text = _hoverUrl is not null ? $"{_baseTitle} - {_hoverUrl}"
                : _pageTitle is not null ? $"{_baseTitle} - {_pageTitle}"
                : _baseTitle;
        }
    }
}
