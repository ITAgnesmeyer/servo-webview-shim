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

            // Beispiel-Abnehmer des Link-Hover-Events: Ziel-URL im Titel.
            _webView.LinkHovered += ShowLinkInTitle;
            _webView.InitializationFailed += (_, _) =>
                Text = "Servo konnte nicht initialisiert werden!";
        }

        protected override void OnShown(EventArgs e)
        {
            base.OnShown(e);
            // Tastatur landet direkt in der View (Control ist sonst unfokusiert).
            _webView.Focus();
        }

        private void ShowLinkInTitle(string? url)
        {
            Text = url is null ? _baseTitle : $"{_baseTitle} - {url}";
        }
    }
}
