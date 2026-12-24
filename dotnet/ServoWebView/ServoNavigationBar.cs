using System.ComponentModel;
using System.Drawing.Drawing2D;

namespace ServoWebView
{
    /// <summary>
    /// Browser-Leiste (P43): Zurück / Vor / Stopp / Neu laden plus Adressfeld —
    /// als eigenes Steuerelement, das an eine <see cref="ServoWebViewControl"/>
    /// angehängt wird (Eigenschaft <see cref="WebView"/>). Alle Knöpfe sind reine
    /// Icons (vektorisierte GDI+-Zeichenflächen, keine Font- oder Bilddateien);
    /// der Name steckt im Tooltip und in der Barrierefreiheit. Die Leiste zieht
    /// ihren Zustand aus den Events der View (<see cref=
    /// "ServoWebViewControl.PageInfoChanged"/>, <see cref="ServoWebViewControl
    /// .HistoryChanged"/>, <see cref="ServoWebViewControl.NavigationStarting"/>)
    /// und liefert für die Statuszeile eines Hosts über
    /// <see cref="StatusTextChanged"/> die aktuelle Adresse bzw. das Link-Ziel
    /// unter dem Mauszeiger.
    /// </summary>
    public sealed class ServoNavigationBar : ToolStrip
    {
        // Icons einmal pro Prozess zeichnen und teilen (Billigkeit + Dispose-
        // Fragen entfallen; ToolStripItem disposed eigene Bilder nicht). Jedes
        // Icon in zwei Tonwerten: aktiv fast Schwarz, deaktiviert dieselbe
        // Tinte mit 30-%-Deckkraft — der Default-Wash des Renderers reicht
        // nicht für ein deutliches Ausgrauen (P43-Nachtrag).
        private static readonly Bitmap GlyphBack = GlyphArrow(forward: false, Ink);
        private static readonly Bitmap GlyphForward = GlyphArrow(forward: true, Ink);
        private static readonly Bitmap GlyphStop = GlyphStopSquare(Ink);
        private static readonly Bitmap GlyphReload = GlyphReloadCircle(Ink);
        private static readonly Bitmap GlyphBackOff = GlyphArrow(forward: false, InkOff);
        private static readonly Bitmap GlyphForwardOff = GlyphArrow(forward: true, InkOff);
        private static readonly Bitmap GlyphStopOff = GlyphStopSquare(InkOff);
        private static readonly Bitmap GlyphReloadOff = GlyphReloadCircle(InkOff);

        private readonly ToolStripButton _backButton = IconButton(GlyphBack, GlyphBackOff, "Zurück");
        private readonly ToolStripButton _forwardButton = IconButton(GlyphForward, GlyphForwardOff, "Vor");
        private readonly ToolStripButton _stopButton = IconButton(GlyphStop, GlyphStopOff, "Stopp");
        private readonly ToolStripButton _reloadButton = IconButton(GlyphReload, GlyphReloadOff, "Neu laden");
        private readonly ToolStripLabel _faviconBox = new()
        {
            AutoSize = false,
            Size = new Size(16, 20),
            Margin = new Padding(2, 0, 2, 0),
            ToolTipText = "",
        };
        private readonly SpringTextBox _address = new();

        private ServoWebViewControl? _webView;
        private bool _editing;        // Adresse in Bearbeitung -> nicht ueberschreiben
        private string? _pageUrl;     // zuletzt gemeldete Adresse der Seite

        /// <summary>
        /// Die View, deren Zustand die Leiste zeigt und deren Knöpfe sie steuert.
        /// Setzen hängt an/ab; ohne View ist alles deaktiviert, nichts crasht.
        /// </summary>
        [Browsable(false), DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
        public ServoWebViewControl? WebView
        {
            get => _webView;
            set
            {
                if (ReferenceEquals(_webView, value)) return;
                if (_webView is not null)
                {
                    _webView.PageInfoChanged -= OnPageInfoChanged;
                    _webView.HistoryChanged -= OnHistoryChanged;
                    _webView.TraversalCompleted -= OnHistoryChanged;
                    _webView.NavigationStarting -= OnNavigationStarting;
                    _webView.FaviconChanged -= OnFaviconChanged;
                    _webView.LinkHovered -= OnLinkHovered;
                }
                _webView = value;
                if (_webView is not null)
                {
                    _webView.PageInfoChanged += OnPageInfoChanged;
                    _webView.HistoryChanged += OnHistoryChanged;
                    _webView.TraversalCompleted += OnHistoryChanged;
                    _webView.NavigationStarting += OnNavigationStarting;
                    _webView.FaviconChanged += OnFaviconChanged;
                    _webView.LinkHovered += OnLinkHovered;
                }
                _pageUrl = _webView?.Url;
                RefreshState();
            }
        }

        /// <summary>
        /// Text für eine Statuszeile des Hosts: Ziel des Links unter dem
        /// Mauszeiger, sonst die Adresse der geladenen Seite, sonst leer.
        /// Läuft auf dem UI-Thread.
        /// </summary>
        public event Action<string?>? StatusTextChanged;

        /// <summary>
        /// Suchmaschine für Adress-Eingaben, die keine URLs sind ({0} =
        /// Suchbegriff, URL-codiert). Null (Default) = keine Suche — Nicht-URLs
        /// bekommen dann https:// vorangestellt.
        /// </summary>
        [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
        public string? SearchUrlFormat { get; set; }

        /// <summary>Erzeugt die Leiste ohne View; Knöpfe zunächst deaktiviert.</summary>
        public ServoNavigationBar()
        {
            Dock = DockStyle.Top;
            GripStyle = ToolStripGripStyle.Hidden;
            ImageScalingSize = new Size(16, 16);
            ShowItemToolTips = true;
            Padding = new Padding(4, 2, 4, 2);

            _backButton.Click += (_, _) => _webView?.GoBack();
            _forwardButton.Click += (_, _) => _webView?.GoForward();
            _stopButton.Click += (_, _) => _webView?.Stop();
            _reloadButton.Click += (_, _) => _webView?.Reload();
            _address.KeyDown += OnAddressKeyDown;
            _address.GotFocus += (_, _) => { _editing = true; _address.SelectAll(); };
            _address.LostFocus += (_, _) => { _editing = false; RefreshState(); };

            Items.AddRange(new ToolStripItem[]
            {
                _backButton, _forwardButton, _stopButton, _reloadButton,
                new ToolStripSeparator(), _faviconBox, _address,
            });
            foreach (ToolStripItem it in Items) it.Overflow = ToolStripItemOverflow.Never;
            RefreshState();
        }

        // Federn: Das Adressfeld bekommt in jedem Layout den Restplatz — bei
        // AutoSize=false fragt ToolStrip naemlich Size ab, nicht GetPreferredSize.
        private bool _springing;
        /// <summary>Legt die Adressfeld-Breite (Restplatz) vor jedem Layout fest.</summary>
        protected override void OnLayout(LayoutEventArgs e)
        {
            if (!_springing)
            {
                _springing = true;
                try
                {
                    int used = Padding.Horizontal + 6;
                    foreach (ToolStripItem it in Items)
                    {
                        if (it != _address && it.Available) used += it.Width + it.Margin.Horizontal;
                    }
                    _address.Width = Math.Max(140, ClientSize.Width - used);
                }
                finally
                {
                    _springing = false;
                }
            }
            base.OnLayout(e);
        }

        /// <summary>Wie Enter im Adressfeld: Eingabe normalisieren und fahren.</summary>
        public void Navigate(string urlOrSearch)
        {
            if (_webView is null) return;
            var target = NormalizeInput(urlOrSearch);
            if (target is null) return;
            _pageUrl = target;      // Vorgriff; Redirects meldet die Seite nach
            SetAddress(target);
            _webView.Url = target;
            RefreshButtons();
        }

        /// <summary>Knopf-Zustände und Statustext neu abfragen (nach event-
        /// losen Zustandsänderungen, z. B. View-Wechsel im Host).</summary>
        public void RefreshState()
        {
            if (!_editing) SetAddress(_pageUrl);
            RefreshButtons();
            StatusTextChanged?.Invoke(_pageUrl);
        }

        // -------------------------------------------------------------------
        // Event-Annahme (UI-Thread, aus dem Pump des Controls)
        // -------------------------------------------------------------------

        private void OnHistoryChanged() => RefreshState();

        private void OnPageInfoChanged(object? sender,
            ServoWebViewControl.PageInfoChangedEventArgs e)
        {
            if (e.Url is not null) _pageUrl = e.Url;
            RefreshState();
        }

        private void OnNavigationStarting(object? sender,
            ServoWebViewControl.ServoNavigationEventArgs e)
        {
            _pageUrl = e.Url;
            if (!_editing) SetAddress(e.Url);  // browserueblich: Ziel sofort zeigen
            StatusTextChanged?.Invoke(_pageUrl);
        }

        private void OnFaviconChanged()
        {
            _faviconBox.Image?.Dispose();
            _faviconBox.Image = _webView?.Favicon is { } bmp ? new Bitmap(bmp) : null;
        }

        private void OnLinkHovered(string? url)
            => StatusTextChanged?.Invoke(url ?? _pageUrl);

        private void RefreshButtons()
        {
            var w = _webView;
            _backButton.Enabled = w is { IsReady: true } && w.CanGoBack;
            _forwardButton.Enabled = w is { IsReady: true } && w.CanGoForward;
            var loading = w is { IsLoading: true };
            _stopButton.Enabled = loading;
            _reloadButton.Enabled = w is { IsReady: true } && !loading;
        }

        private void SetAddress(string? url) => _address.Text = url ?? "";

        private void OnAddressKeyDown(object? sender, KeyEventArgs e)
        {
            if (e.KeyCode == Keys.Enter)
            {
                Navigate(_address.Text);
                e.Handled = e.SuppressKeyPress = true;
            }
            else if (e.KeyCode == Keys.Escape)
            {
                _editing = false;
                SetAddress(_pageUrl);       // Eingabe verwerfen
                e.Handled = true;
            }
        }

        /// <summary>
        /// Rohinput -&gt; fahrbare URL: absolute Schemata unverändert, "host/pfad"
        /// und Punktwörter mit https:, existente Dateipfade als file:, "//host"
        /// als https:, alles andere über <see cref="SearchUrlFormat"/> (oder
        /// notfalls https:-Präfix). null = nichts Sinnvolles drin.
        /// </summary>
        private string? NormalizeInput(string raw)
        {
            raw = raw.Trim();
            if (raw.Length == 0) return null;
            if (raw.StartsWith("//", StringComparison.Ordinal)) return "https:" + raw;
            if (raw.StartsWith("file:", StringComparison.OrdinalIgnoreCase)) return raw;
            if (Uri.TryCreate(raw, UriKind.Absolute, out var abs)
                && abs.Scheme.Length > 1 && !abs.IsFile)
            {
                // Echtes Schema (http/https/ftp/data/about/…). Achtung: .NET
                // parst "C:\ordner\datei.html" absolut ALS file:-URI — der Fall
                // erkennung (IsFile) mit — dann liegt ein Windows-Pfad an.
                return raw;
            }
            // Windows-Pfad-artig (Laufwerksbuchstabe, UNC, Trenner) -> file:-URL
            if (raw.Contains('\\') || (raw.Length > 1 && raw[1] == ':'))
            {
                try
                {
                    var path = Path.GetFullPath(raw);
                    return new Uri(path.TrimEnd('\\') + (Directory.Exists(path) ? "\\" : "")).AbsoluteUri;
                }
                catch
                {
                    return null;  // "a:b" ohne Sinn — nicht fahrbar
                }
            }
            if (!raw.Contains(' ') && raw.Length > 1
                && (raw.Contains('.') || raw.Equals("localhost", StringComparison.OrdinalIgnoreCase)))
            {
                return "https://" + raw;    // punkthaltiges Wort = Hostname
            }
            return SearchUrlFormat is { } fmt
                ? string.Format(fmt, Uri.EscapeDataString(raw))
                : "https://" + Uri.EscapeDataString(raw);
        }

        /// <summary>Löst die Event-Abonnements der View und gibt das Favicon-Bild frei.</summary>
        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                WebView = null;   // Event-Abonnements der View loesen
                _faviconBox.Image?.Dispose();
            }
            base.Dispose(disposing);
        }

        // -------------------------------------------------------------------
        // Icons: 16-px-Zeichenflächen mit 4x-Ueberzeichnung (weiche Kanten),
        // bewusst ohne Font-Glyphen — Fluent/MDL2 sind nicht überall gleich.
        // -------------------------------------------------------------------

        private static ToolStripButton IconButton(Image glyph, Image disabledGlyph, string name)
        {
            var b = new ToolStripButton
            {
                Image = glyph,
                Text = name,   // unsichtbar dank DisplayStyle=Image, aber Tooltip + a11y
                DisplayStyle = ToolStripItemDisplayStyle.Image,
                AutoToolTip = true,
                ImageScaling = ToolStripItemImageScaling.None,
            };
            // Eigenes Aus-grauen: der Default-Renderer dimmt nur dezent, bei
            // einem Icon-Knopf will man Aktiv/Inaktiv deutlich sehen.
            b.EnabledChanged += (_, _) => b.Image = b.Enabled ? glyph : disabledGlyph;
            return b;
        }

        /// <summary>Strichfarbe fuer aktive Icons: auf hellem System (dunkle
        /// Textfarbe) fast Schwarz, auf dunklem System fast Weiss — vorher
        /// waren die Zweige verwechselt, womit aktive Icons hellgrau und damit
        /// "dauernd ausgegraut" wirkten.</summary>
        private static Color Ink
        {
            get
            {
                var c = SystemColors.ControlText;
                bool textDark = 0.299 * c.R + 0.587 * c.G + 0.114 * c.B < 140;
                return textDark ? Color.FromArgb(24, 24, 24) : Color.FromArgb(236, 236, 236);
            }
        }

        /// <summary>Halbtransparenter Tonwert fuer deaktivierte Icons:
        /// gleiches RGB, aber deutlich blasser auf jeder Toolbar.</summary>
        private static Color InkOff => Color.FromArgb(70, Ink.R, Ink.G, Ink.B);

        private static Bitmap DrawGlyph(Action<Gdi> paint)
        {
            const int s = 4; // 4x Super-Sampling
            using var big = new Bitmap(16 * s, 16 * s);
            using (var g = Graphics.FromImage(big))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.Clear(Color.Transparent);
                paint(new Gdi(g));
            }
            var small = new Bitmap(16, 16);
            using (var g = Graphics.FromImage(small))
            {
                g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                g.DrawImage(big, new Rectangle(0, 0, 16, 16),
                            new Rectangle(0, 0, 16 * s, 16 * s), GraphicsUnit.Pixel);
            }
            return small;
        }

        /// <summary>Zeichen-Helfer: Koordinaten in 16er-Einheiten, intern 4x.</summary>
        private sealed class Gdi
        {
            private readonly Graphics _g;
            public Gdi(Graphics g) => _g = g;

            public void Line(double x1, double y1, double x2, double y2, double w, Color c)
            {
                using var p = new Pen(c, (float)(w * 4))
                { StartCap = LineCap.Round, EndCap = LineCap.Round };
                _g.DrawLine(p, (float)(x1 * 4), (float)(y1 * 4), (float)(x2 * 4), (float)(y2 * 4));
            }

            public void Arc(double cx, double cy, double r, double startDeg, double sweepDeg,
                             double w, Color c)
            {
                using var p = new Pen(c, (float)(w * 4)) { EndCap = LineCap.Round };
                _g.DrawArc(p, (float)((cx - r) * 4), (float)((cy - r) * 4),
                           (float)(2 * r * 4), (float)(2 * r * 4), (float)startDeg, (float)sweepDeg);
            }

            public void Triangle(double x1, double y1, double x2, double y2, double x3, double y3,
                                 Color c)
            {
                using var b = new SolidBrush(c);
                _g.FillPolygon(b, new[]
                {
                    new PointF((float)(x1 * 4), (float)(y1 * 4)),
                    new PointF((float)(x2 * 4), (float)(y2 * 4)),
                    new PointF((float)(x3 * 4), (float)(y3 * 4)),
                });
            }

            public void RoundRect(double x, double y, double w2, double h, double rad, Color c)
            {
                using var path = new GraphicsPath();
                var r = new RectangleF((float)(x * 4), (float)(y * 4), (float)(w2 * 4), (float)(h * 4));
                float d = (float)(rad * 8);
                path.AddArc(r.X, r.Y, d, d, 180, 90);
                path.AddArc(r.Right - d, r.Y, d, d, 270, 90);
                path.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
                path.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
                path.CloseFigure();
                using var b = new SolidBrush(c);
                _g.FillPath(b, path);
            }
        }

        /// <summary>Gerader Pfeil, Spitze nach rechts (forward) bzw. links.</summary>
        private static Bitmap GlyphArrow(bool forward, Color ink) => DrawGlyph(g =>
        {
            double dir = forward ? 1 : -1;
            double tip = forward ? 12.8 : 3.2;
            double barb = tip - 4.6 * dir;
            g.Line(tip - 9.6 * dir, 8, tip, 8, 1.7, ink);   // Schaft
            g.Line(tip, 8, barb, 3.4, 1.7, ink);            // obere Barbe
            g.Line(tip, 8, barb, 12.6, 1.7, ink);           // untere Barbe
        });

        private static Bitmap GlyphStopSquare(Color ink) => DrawGlyph(g =>
            g.RoundRect(3.6, 3.6, 8.8, 8.8, 1.6, ink));

        private static Bitmap GlyphReloadCircle(Color ink) => DrawGlyph(g =>
        {
            const double cx = 8, cy = 8, r = 5.2;
            g.Arc(cx, cy, r, 60, 265, 1.7, ink);            // offener Kreis
            double end = (60 + 265) * Math.PI / 180;       // Bogenende
            double ex = cx + r * Math.Cos(end), ey = cy + r * Math.Sin(end);
            double tx = -Math.Sin(end), ty = Math.Cos(end); // Tangente (Fahrtrichtung)
            g.Triangle(ex + tx * 3.4, ey + ty * 3.4,       // Spitze
                       ex - ty * 2.0 + tx * -1.4, ey + tx * 2.0 + ty * -1.4,
                       ex + ty * 2.0 + tx * -1.4, ey - tx * 2.0 + ty * -1.4, ink);
        });

        /// <summary>Adressfeld, das den ganzen Restplatz der Leiste bekommt
        /// (Breite setzt die Leiste in ihrem Layout, siehe OnLayout).</summary>
        private sealed class SpringTextBox : ToolStripTextBox
        {
            public SpringTextBox()
            {
                AutoSize = false;
                BackColor = Color.White;
                ForeColor = Color.Black;
                Font = new Font("Segoe UI", 9.5f);
                Size = new Size(320, 22);
                ToolTipText = "Adresse oder Suchbegriff — Enter faehrt los";
                AutoToolTip = false;
            }
        }
    }
}
