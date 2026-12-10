namespace ServoWebViewExample
{
    /// <summary>
    /// Minimalbeispiel: ein WinForms-Formular, dessen Client-Bereich von Servo
    /// gerendert wird. Zeigt Lifecycle, Pump-Loop, Resize/DPI und Eingabe-Weiterleitung.
    /// </summary>
    public partial class MainForm : Form
    {
        private readonly string _initialUrl;
        private IntPtr _webView;
        private System.Windows.Forms.Timer? _pumpTimer;
        private NativeScrollBar? _vScroll;
        private NativeScrollBar? _hScroll;

        public MainForm(string initialUrl)
        {
            InitializeComponent();
            _initialUrl = initialUrl;
            KeyPreview = true; // Tastatur-Events an das Formular durchreichen
        }

        private bool HasWebView => _webView != IntPtr.Zero;

        protected override void OnShown(EventArgs e)
        {
            base.OnShown(e);
            // WinForms arbeitet in GDI-Geraetekreisen (physische Pixel);
            // DeviceDpi/96 ist zusaetzlich der HiDPI-Scale-Faktor.
            // Die Start-URL wird direkt dem Builder mitgegeben (race-frei, siehe lib.rs).
            _webView = NativeServo.servo_webview_create(
                Handle,
                (uint)Math.Max(1, ClientSize.Width),
                (uint)Math.Max(1, ClientSize.Height),
                DeviceDpi / 96f,
                _initialUrl);

            if (!HasWebView)
            {
                Text = "Servo konnte nicht initialisiert werden!";
                return;
            }

            // Servo malt selbst keine Scrollbars -> native Win32-Scrollbars als
            // Overlay rechts/unten; Metrik kommt per JS aus dem Dokument (Shim-API).
            CreateScrollbars();

            // Servo hat keinen eigenen EventLoop (kein winit): Der Host treibt ihn.
            _pumpTimer = new System.Windows.Forms.Timer();
            _pumpTimer.Interval = 16; // ~60 FPS
            _pumpTimer.Tick += (s, _) =>
            {
                if (HasWebView)
                {
                    NativeServo.servo_webview_pump(_webView);
                    UpdateScrollbars();
                }
            };
            _pumpTimer.Start();
        }

        private void CreateScrollbars()
        {
            DisposeScrollbars();
            _vScroll = new NativeScrollBar(Handle, vertical: true,
                NativeScrollBar.ThicknessForDpi(true, (uint)DeviceDpi));
            _hScroll = new NativeScrollBar(Handle, vertical: false,
                NativeScrollBar.ThicknessForDpi(false, (uint)DeviceDpi));
            _vScroll.ScrollRequested += RequestScroll;
            _hScroll.ScrollRequested += RequestScroll;
            LayoutScrollbars();
        }

        private void DisposeScrollbars()
        {
            if (_vScroll != null)
            {
                _vScroll.ScrollRequested -= RequestScroll;
                _vScroll.Dispose();
                _vScroll = null;
            }
            if (_hScroll != null)
            {
                _hScroll.ScrollRequested -= RequestScroll;
                _hScroll.Dispose();
                _hScroll = null;
            }
        }

        private void RequestScroll(float x, float y)
        {
            if (HasWebView)
            {
                NativeServo.servo_webview_scroll_to(_webView, x, y);
            }
        }

        /// <summary>Schiebt die native Scrollbar auf die aktuelle Dokumentposition.</summary>
        private void UpdateScrollbars()
        {
            var metrics = default(NativeServo.ScrollMetrics);
            if (NativeServo.servo_webview_scroll_metrics(_webView, ref metrics) != 0)
            {
                return; // Seite liefert noch keine Metrik
            }
            _vScroll?.SetRange(metrics.ContentHeight, metrics.ViewportHeight, metrics.ScrollY);
            _hScroll?.SetRange(metrics.ContentWidth, metrics.ViewportWidth, metrics.ScrollX);
        }

        private void LayoutScrollbars()
        {
            _vScroll?.Layout(ClientSize.Width, ClientSize.Height);
            _hScroll?.Layout(ClientSize.Width, ClientSize.Height);
        }

        // WM_VSCROLL/WM_HSCROLL der Kind-Scrollbars landen beim Parent-Fenster.
        protected override void WndProc(ref Message m)
        {
            if ((_vScroll?.ProcessMessage(ref m) ?? false) || (_hScroll?.ProcessMessage(ref m) ?? false))
            {
                return;
            }
            base.WndProc(ref m);
        }

        protected override void OnResize(EventArgs e)
        {
            base.OnResize(e);
            LayoutScrollbars();
            if (HasWebView)
            {
                NativeServo.servo_webview_resize(
                    _webView,
                    (uint)Math.Max(1, ClientSize.Width),
                    (uint)Math.Max(1, ClientSize.Height));
            }
        }

        protected override void OnDpiChanged(DpiChangedEventArgs e)
        {
            base.OnDpiChanged(e);
            if (HasWebView)
            {
                NativeServo.servo_webview_set_scale(_webView, e.DeviceDpiNew / 96f);
                NativeServo.servo_webview_resize(
                    _webView,
                    (uint)Math.Max(1, ClientSize.Width),
                    (uint)Math.Max(1, ClientSize.Height));
                // Scrollbar-Dicke ist dpi-abhaengig -> Kindfenster neu anlegen.
                CreateScrollbars();
            }
        }

        protected override void OnActivated(EventArgs e)
        {
            base.OnActivated(e);
            if (HasWebView)
                NativeServo.servo_webview_set_focused(_webView, 1);
        }

        protected override void OnDeactivate(EventArgs e)
        {
            base.OnDeactivate(e);
            if (HasWebView)
                NativeServo.servo_webview_set_focused(_webView, 0);
        }

        // -------------------------------------------------------------------
        // Maus
        // -------------------------------------------------------------------
        protected override void OnMouseMove(MouseEventArgs e)
        {
            base.OnMouseMove(e);
            if (HasWebView)
                NativeServo.servo_webview_notify_mouse_move(_webView, e.X, e.Y);
        }

        protected override void OnMouseDown(MouseEventArgs e)
        {
            base.OnMouseDown(e);
            if (HasWebView)
                NativeServo.servo_webview_notify_mouse_button(_webView, ButtonId(e.Button), e.X, e.Y, 1);
        }

        protected override void OnMouseUp(MouseEventArgs e)
        {
            base.OnMouseUp(e);
            if (HasWebView)
                NativeServo.servo_webview_notify_mouse_button(_webView, ButtonId(e.Button), e.X, e.Y, 0);
        }

        protected override void OnMouseLeave(EventArgs e)
        {
            base.OnMouseLeave(e);
            if (HasWebView)
                NativeServo.servo_webview_notify_mouse_leave(_webView);
        }

        protected override void OnMouseWheel(MouseEventArgs e)
        {
            base.OnMouseWheel(e);
            if (HasWebView)
            {
                // WinForms-Delta: 120 pro Raste; Servo erwartet Pixel (servoshell: 76 px/Zeile).
                float px = e.Delta / 120f * 76f;
                NativeServo.servo_webview_notify_wheel(_webView, e.X, e.Y, 0f, px);
            }
        }

        private static int ButtonId(MouseButtons b) => b switch
        {
            MouseButtons.Left => 0,
            MouseButtons.Middle => 1,
            MouseButtons.Right => 2,
            _ => 0,
        };

        // -------------------------------------------------------------------
        // Tastatur
        // -------------------------------------------------------------------
        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (HasWebView)
                NativeServo.servo_webview_notify_key(_webView, (uint)e.KeyCode, 1, 0, ModifierBits(e));
        }

        protected override void OnKeyUp(KeyEventArgs e)
        {
            base.OnKeyUp(e);
            if (HasWebView)
                NativeServo.servo_webview_notify_key(_webView, (uint)e.KeyCode, 0, 0, ModifierBits(e));
        }

        protected override void OnKeyPress(KeyPressEventArgs e)
        {
            base.OnKeyPress(e);
            if (HasWebView && !char.IsControl(e.KeyChar))
            {
                // Druckbare Zeichen inkl. Umlaute/IME -> als Text-Commit an Servo.
                NativeServo.servo_webview_notify_text_input(_webView, e.KeyChar.ToString());
                e.Handled = true;
            }
        }

        private static int ModifierBits(KeyEventArgs e)
        {
            int m = 0;
            if (e.Control) m |= 1;
            if (e.Shift) m |= 2;
            if (e.Alt) m |= 4;
            return m;
        }

        protected override void OnFormClosed(FormClosedEventArgs e)
        {
            _pumpTimer?.Stop();
            _pumpTimer?.Dispose();
            _pumpTimer = null;

            // Scrollbars zuerst: nach Destroy antwortet der Shim nicht mehr sauber.
            DisposeScrollbars();

            if (HasWebView)
            {
                NativeServo.servo_webview_destroy(_webView);
                _webView = IntPtr.Zero;
            }

            base.OnFormClosed(e);
        }
    }
}
