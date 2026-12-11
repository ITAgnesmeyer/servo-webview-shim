using System.Runtime.InteropServices;

namespace ServoWebViewExample
{
    /// <summary>
    /// WinForms-WebView auf Basis von servo_webview_shim.dll: rendert eine Seite
    /// direkt in das eigene Fenster-Handle (HWND) und laeuft daher in beliebigen
    /// Containern (Form-Client, Panel, SplitContainer, TabPage, ...).
    ///
    /// Enthalt den kompletten Betrieb: Servo-Erzeugung an das eigene Handle,
    /// Pump-Loop, Resize/DPI, Maus/Tastatur/Rad, Overlay-Scrollbars,
    /// Kontextmenue, Hover-Cursor, Zoom (Strg +/-/0) und Link-Hover-Event.
    ///
    /// Hinweis Lifecycle: Das Handle eines Controls kann von WinForms neu
    /// erzeugt werden (Sichtbarkeit, Parent-Wechsel, einige Style-Aenderungen).
    /// Die WebView haengt an genau einem HWND, deshalb wird sie bei
    /// HandleCreated/HandleDestroyed jeweils aufgebaut/abgebaut; Url-Angaben
    /// vor dem ersten Aufbau wirken als Start-URL (race-frei, siehe lib.rs),
    /// danach als Navigation.
    /// </summary>
    public sealed class ServoWebViewControl : UserControl
    {
        private IntPtr _webView;
        private readonly System.Windows.Forms.Timer _pumpTimer;
        private NativeScrollBar? _vScroll;
        private NativeScrollBar? _hScroll;
        // Kontextmenue/Status: Die Delegate muessen Lebenszeit haben (Funktionspointer im Shim).
        private NativeServo.ContextMenuCallback? _contextMenuCallback;
        private ContextMenuStrip? _contextMenu;
        private bool _contextMenuAnswered;
        private NativeServo.StatusCallback? _statusCallback;
        private NativeServo.PageInfoCallback? _pageInfoCallback;
        private NativeServo.CloseCallback? _closeCallback;
        private string? _url;
        private string? _pageTitle;
        // Zoom-Stufenleiter (Firefox-artig): Faktor = 1.2^_zoomStep; dient als
        // Rundungsanker, der Sollwert wird immer direkt aus der Stufe berechnet.
        private int _zoomStep;
        private const float ZoomFactor = 1.2f;
        private int _lastCursorCode = int.MinValue;

        /// <summary>
        /// Feuert beim Hover ueber einen Link: Argument = Link-Ziel als URL,
        /// null wenn die Maus den Link verlaesst. Laeuft auf dem UI-Thread.
        /// </summary>
        public event Action<string?>? LinkHovered;

        /// <summary>Servo konnte nicht initialisiert werden (WebView erzaehlt nicht).</summary>
        public event EventHandler? InitializationFailed;

        /// <summary>
        /// Feuert bei Aenderungen von URL, Titel oder Ladestatus der geladenen
        /// Seite (Args = aktueller Gesamtstand). Laeuft auf dem UI-Thread.
        /// </summary>
        public event PageInfoChangedEventHandler? PageInfoChanged;

        /// <summary>
        /// Die Seite hat sich per window.close() geschlossen (Grund null) oder
        /// der Inhalts-Prozess ist abgestuerzt (Grund = Meldung). Der Host soll
        /// daraufhin das Control entsorgen; Standard: Fenster schliessen.
        /// </summary>
        public event Action<string?>? PageClosed;

        /// <summary>Seitentitel der aktuell geladenen Seite (null = noch keiner).</summary>
        public string? PageTitle => _pageTitle;

        /// <summary>True, waehrend die Seite laedt (bis Complete/Stopped).</summary>
        public bool IsLoading => _loadingState is 0 or 1;

        private byte _loadingState;

        /// <summary>Args fuer <see cref="PageInfoChanged"/> (Gesamtstand, kein Delta).</summary>
        public sealed class PageInfoChangedEventArgs : EventArgs
        {
            /// <summary>URL der Seite (null = noch nicht bekannt).</summary>
            public string? Url { get; init; }
            /// <summary>Seitentitel (null = keiner).</summary>
            public string? Title { get; init; }
            /// <summary>Ladestatus: 0 Started, 1 HeadParsed, 2 Complete, 3 Stopped.</summary>
            public int LoadStatus { get; init; }
        }

        public delegate void PageInfoChangedEventHandler(
            object? sender, PageInfoChangedEventArgs e);

        public ServoWebViewControl()
        {
            // Tastatur/Fokus landen direkt beim Control (nicht beim Parent-Form).
            TabStop = true;
            _pumpTimer = new System.Windows.Forms.Timer { Interval = 16 }; // ~60 FPS
            _pumpTimer.Tick += PumpTick;
        }

        /// <summary>True, sobald die WebView laeuft (nach Handle-Aufbau).</summary>
        public bool IsReady => _webView != IntPtr.Zero;

        /// <summary>
        /// zuletzt gesetzte URL. Setzt man sie, bevor das Control sichtbar war,
        /// dient sie als Start-URL; spaetere Aenderungen navigieren (load_url).
        /// Der Getter liefert die URL der aktuell geladenen Seite — Seitenna-
        /// vigationen (Linksklick, Redirect) werden ueber notify_url_changed
        /// nachgezogen und loesen dabei selbst keine Navigation aus.
        /// </summary>
        [System.ComponentModel.Browsable(false)] // kein Designer-Eintrag; Laufzeit-API
        [System.ComponentModel.DesignerSerializationVisibility(
            System.ComponentModel.DesignerSerializationVisibility.Hidden)]
        public string? Url
        {
            get => _url;
            set
            {
                _url = value;
                if (IsReady && value is not null)
                {
                    NativeServo.servo_webview_load_url(_webView, value);
                }
            }
        }

        private bool HasWebView => _webView != IntPtr.Zero;

        // -------------------------------------------------------------------
        // Lifecycle (handle-fest: uebersteht Handle-Neuerzeugung durch WinForms)
        // -------------------------------------------------------------------

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            CreateWebView();
            _pumpTimer.Start();
        }

        protected override void OnHandleDestroyed(EventArgs e)
        {
            // Vor dem base-Aufruf: mit dem Handle sterben auch die Kindfenster
            // (Scrollbars) und Servo verliert sein Surface.
            _pumpTimer.Stop();
            DestroyWebView();
            base.OnHandleDestroyed(e);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                _pumpTimer.Stop();
                DestroyWebView();
                _pumpTimer.Dispose();
            }
            base.Dispose(disposing); // zerstoert das Handle -> OnHandleDestroyed (idempotent)
        }

        private void CreateWebView()
        {
            if (HasWebView)
            {
                return;
            }
            // WinForms arbeitet in GDI-Geraetekreisen (physische Pixel);
            // DeviceDpi/96 ist zusaetzlich der HiDPI-Scale-Faktor.
            _webView = NativeServo.servo_webview_create(
                Handle,
                (uint)Math.Max(1, ClientSize.Width),
                (uint)Math.Max(1, ClientSize.Height),
                DeviceDpi / 96f,
                _url);

            if (!HasWebView)
            {
                InitializationFailed?.Invoke(this, EventArgs.Empty);
                return;
            }

            // Servo malt selbst keine Scrollbars -> native Win32-Scrollbars als
            // Overlay rechts/unten im Control; Metrik per JS aus dem Dokument.
            CreateScrollbars();

            // Kontextmenue (Rechtsklick): Servo liefert die Eintraege, wir zeigen
            // sie als moduslose ContextMenuStrip und antworten mit der Auswahl.
            _contextMenuCallback = OnContextMenuRequested;
            NativeServo.servo_webview_set_context_menu_callback(_webView, _contextMenuCallback, IntPtr.Zero);

            // Link-Hover: Servo meldet das Link-Ziel als Status-Text (und null beim
            // Verlassen); ueber das Event LinkHovered an den Host.
            _statusCallback = OnStatusText;
            NativeServo.servo_webview_set_status_callback(_webView, _statusCallback, IntPtr.Zero);

            // Seiten-Metadaten (URL/Titel/Ladestatus) + close/crash als Events.
            _pageInfoCallback = OnPageInfo;
            NativeServo.servo_webview_set_page_info_callback(_webView, _pageInfoCallback, IntPtr.Zero);
            _closeCallback = OnPageClosed;
            NativeServo.servo_webview_set_close_callback(_webView, _closeCallback, IntPtr.Zero);
        }

        private void DestroyWebView()
        {
            if (!HasWebView)
            {
                return;
            }
            // Scrollbars zuerst: nach Destroy antwortet der Shim nicht mehr sauber.
            CloseContextMenu();
            DisposeScrollbars();
            NativeServo.servo_webview_set_status_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_page_info_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_close_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_destroy(_webView);
            _webView = IntPtr.Zero;
            _lastCursorCode = int.MinValue;
            _zoomStep = 0;
            _pageTitle = null;
            _loadingState = 0;
        }

        private void PumpTick(object? sender, EventArgs e)
        {
            if (HasWebView)
            {
                NativeServo.servo_webview_pump(_webView);
                UpdateScrollbars();
                UpdateCursor();
            }
        }

        // -------------------------------------------------------------------
        // Scrollbars (Overlay-Kindfenster des Controls)
        // -------------------------------------------------------------------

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

        // -------------------------------------------------------------------
        // Mauszeiger
        // -------------------------------------------------------------------

        /// <summary>
        /// Setzt den Mauszeiger sofort, wenn die Seite ihren Wunsch aendert (Hover
        /// ueber Links/Text) - WM_SETCURSOR kommt sonst erst mit der naechsten
        /// Bewegung und zeigt dann den Stand des letzten Events.
        /// </summary>
        private void UpdateCursor()
        {
            int code = NativeServo.servo_webview_cursor(_webView);
            if (code == _lastCursorCode)
            {
                return;
            }
            _lastCursorCode = code;
            // Nur innerhalb des Client-Bereichs eingreifen; Fuehren des Zeigers von
            // aussen (ander Control/Forms) uebernimmt Windows selbst.
            var clientPoint = PointToClient(Cursor.Position);
            if (clientPoint.X >= 0 && clientPoint.Y >= 0
                && clientPoint.X < ClientSize.Width && clientPoint.Y < ClientSize.Height)
            {
                SetCursor(ServoCursorToWinForms(code).Handle);
            }
        }

        // -------------------------------------------------------------------
        // Kontextmenue (Rechtsklick)
        // -------------------------------------------------------------------

        /// <summary>
        /// Laeuft aus dem pump-Aufruf heraus auf dem UI-Thread: Menue aufbauen und
        /// moduslos anzeigen (der Pump laeuft weiter). Das Anzeigen wird per
        /// BeginInvoke hinter den laufenden Eingabe-Event geschoben — sonst wuerde
        /// das Rechtsklick-Mouse-Up sofort in das gerade geoeffnete Menue fallen.
        /// Ein Vorgaengermenue wird kommentarlos geschlossen; Servo hat dafuer
        /// schon der Drop von HostMenu::show beantwortet (rust/src/lib.rs).
        /// </summary>
        private void OnContextMenuRequested(IntPtr userData, IntPtr items, uint count, int x, int y)
        {
            // Niemals eine Ausnahme zurueck in Rust-Code lassen.
            try
            {
                CloseContextMenu();
                if (count == 0 || !HasWebView)
                {
                    return; // Servo hat das Menue geschlossen.
                }

                int stride = Marshal.SizeOf<NativeServo.ContextMenuItem>();
                var strip = new ContextMenuStrip { ShowImageMargin = false };
                for (uint i = 0; i < count; i++)
                {
                    var entry = Marshal.PtrToStructure<NativeServo.ContextMenuItem>(items + (int)i * stride);
                    if (entry.IsSeparator != 0)
                    {
                        strip.Items.Add(new ToolStripSeparator());
                        continue;
                    }
                    // Titel kopieren: der Zeiger gilt nur waehrend des Callbacks.
                    string? title = entry.Title != IntPtr.Zero
                        ? Marshal.PtrToStringUTF8(entry.Title)
                        : null;
                    var menuItem = new ToolStripMenuItem(
                        string.IsNullOrEmpty(title) ? "(leer)" : title)
                    {
                        Enabled = entry.IsEnabled != 0,
                        Tag = (int)entry.ActionId,
                    };
                    menuItem.Click += ContextMenuItem_Click;
                    strip.Items.Add(menuItem);
                }
                strip.Closed += ContextMenu_Closed;

                _contextMenuAnswered = false;
                _contextMenu = strip;
                // x/y sind physische Pixels relativ zum Control-Client.
                Point screen = PointToScreen(new Point(x, y));
                BeginInvoke(new Action(() =>
                {
                    if (_contextMenu != strip || strip.IsDisposed)
                    {
                        return;
                    }
                    // Wie native Kontextmenues innerhalb des Controls halten. Die
                    // Groesse kennt WinForms erst nach dem Show, also erst zeigen
                    // und dann ggf. zurueckziehen (Servos Ankerpunkt kann nahe der
                    // Kante sonst ueber Scrollbar und Controlrand hinausragen).
                    var cs = RectangleToScreen(ClientRectangle);
                    strip.Show(screen);
                    var b = strip.Bounds;
                    int sx = b.X, sy = b.Y;
                    if (b.Right > cs.Right)
                    {
                        sx = Math.Max(cs.Left, cs.Right - b.Width);
                    }
                    if (b.Bottom > cs.Bottom)
                    {
                        sy = Math.Max(cs.Top, cs.Bottom - b.Height);
                    }
                    if (sx != b.X || sy != b.Y)
                    {
                        strip.Location = new Point(sx, sy);
                    }
                }));
            }
            catch
            {
                _contextMenu = null;
            }
        }

        private void ContextMenuItem_Click(object? sender, EventArgs e)
        {
            if (sender is ToolStripMenuItem { Tag: int actionId } && HasWebView)
            {
                _contextMenuAnswered = true;
                NativeServo.servo_webview_context_menu_select(_webView, actionId);
            }
        }

        private void ContextMenu_Closed(object? sender, ToolStripDropDownClosedEventArgs e)
        {
            if (e.CloseReason == ToolStripDropDownCloseReason.ItemClicked)
            {
                // WinForms schliesst vor dem Klick-Handler; der beantwortet selbst.
                return;
            }
            if (!_contextMenuAnswered && HasWebView)
            {
                _contextMenuAnswered = true;
                NativeServo.servo_webview_context_menu_select(_webView, -1);
            }
        }

        /// <summary>Schliesst ein offenes Menue, ohne Servo zu antworten.</summary>
        private void CloseContextMenu()
        {
            var strip = _contextMenu;
            if (strip == null)
            {
                return;
            }
            _contextMenu = null;
            strip.Closed -= ContextMenu_Closed;
            strip.Close();
            strip.Dispose();
        }

        // -------------------------------------------------------------------
        // Link-Hover (Status-Text)
        // -------------------------------------------------------------------

        /// <summary>Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf.</summary>
        private void OnStatusText(IntPtr userData, IntPtr statusUtf8)
        {
            string? url = statusUtf8 == IntPtr.Zero ? null : Marshal.PtrToStringUTF8(statusUtf8);
            if (IsDisposed || !IsHandleCreated)
            {
                return;
            }
            // Aus dem Shim-Callback heraus nichts synchron zurueck aufrufen: asynchron.
            try
            {
                BeginInvoke(() => LinkHovered?.Invoke(url));
            }
            catch (InvalidOperationException)
            {
                // Handle wurde gerade zerstoert.
            }
        }

        // -------------------------------------------------------------------
        // Seiten-Metadaten (URL/Titel/Ladestatus) + close/crash
        // -------------------------------------------------------------------

        /// <summary>Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf.</summary>
        private void OnPageInfo(IntPtr userData, IntPtr urlUtf8, IntPtr titleUtf8, uint loadStatus)
        {
            // Strings nur innerhalb dieses Aufrufs gueltig -> sofort kopieren.
            string? url = urlUtf8 == IntPtr.Zero ? null : Marshal.PtrToStringUTF8(urlUtf8);
            string? title = titleUtf8 == IntPtr.Zero ? null : Marshal.PtrToStringUTF8(titleUtf8);
            if (IsDisposed || !IsHandleCreated)
            {
                return;
            }
            try
            {
                BeginInvoke(() =>
                {
                    if (url is not null)
                    {
                        _url = url; // nachziehen, NICHT uber den Setter (keine Ruecknavigation)
                    }
                    _pageTitle = title;
                    _loadingState = (byte)(loadStatus <= 3 ? loadStatus : 0);
                    PageInfoChanged?.Invoke(this, new PageInfoChangedEventArgs
                    {
                        Url = _url,
                        Title = title,
                        LoadStatus = (int)loadStatus,
                    });
                });
            }
            catch (InvalidOperationException)
            {
                // Handle wurde gerade zerstoert.
            }
        }

        /// <summary>Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf.</summary>
        private void OnPageClosed(IntPtr userData, IntPtr reasonUtf8)
        {
            string? reason = reasonUtf8 == IntPtr.Zero ? null : Marshal.PtrToStringUTF8(reasonUtf8);
            if (IsDisposed || !IsHandleCreated)
            {
                return;
            }
            try
            {
                // Kein synchroner Rueckruf in den Shim hinein (soll Destroy folgen koennen).
                BeginInvoke(() => PageClosed?.Invoke(reason));
            }
            catch (InvalidOperationException)
            {
            }
        }

        // -------------------------------------------------------------------
        // Fenster-/Nachrichtenbehandlung
        // -------------------------------------------------------------------

        private const int WM_SETCURSOR = 0x0020;
        private const int WM_SETFOCUS = 0x0007;
        private const int WM_KILLFOCUS = 0x0008;
        private const int WM_DPICHANGED = 0x02E0;
        private const int HTCLIENT = 1;

        [DllImport("user32.dll")]
        private static extern IntPtr SetCursor(IntPtr hCursor);

        protected override void WndProc(ref Message m)
        {
            // WM_SETCURSOR: Die Seite wuenscht einen Zeiger (Hand ueber Links,
            // I-Beam ueber Text, ...); der Shim reicht ihn per notify_cursor_changed
            // durch. Ohne WebView Standard zeigen.
            if (m.Msg == WM_SETCURSOR && (m.LParam.ToInt64() & 0xFFFF) == HTCLIENT)
            {
                if (HasWebView)
                {
                    _lastCursorCode = NativeServo.servo_webview_cursor(_webView);
                    SetCursor(ServoCursorToWinForms(_lastCursorCode).Handle);
                    m.Result = 1; // TRUE; verarbeitet, kein base.WndProc
                    return;
                }
            }
            if ((_vScroll?.ProcessMessage(ref m) ?? false) || (_hScroll?.ProcessMessage(ref m) ?? false))
            {
                return;
            }
            if (m.Msg == WM_DPICHANGED)
            {
                // PerMonitorV2 liefert die Nachricht auch an Kindfenster; base
                // aktualisierte DeviceDpi/Geometrie, danach Shim + Scrollbars anpassen.
                base.WndProc(ref m);
                if (HasWebView)
                {
                    NativeServo.servo_webview_set_scale(_webView, DeviceDpi / 96f);
                    NativeServo.servo_webview_resize(
                        _webView,
                        (uint)Math.Max(1, ClientSize.Width),
                        (uint)Math.Max(1, ClientSize.Height));
                    // Scrollbar-Dicke ist dpi-abhaengig -> Kindfenster neu anlegen.
                    CreateScrollbars();
                }
                return;
            }
            // Fokus: WinForms hebt GotFocus/LostFocus bei App-Wechsel nicht zuverlaessig
            // auf, die Botschaften aber kommen am Control an (PerMonitorV2-Hosts).
            if (m.Msg is WM_SETFOCUS or WM_KILLFOCUS && HasWebView)
            {
                NativeServo.servo_webview_set_focused(_webView, m.Msg == WM_SETFOCUS ? 1 : 0);
            }
            base.WndProc(ref m);
        }

        /// <summary>
        /// Mappt Servos Cursor-Codes (Diskriminanten von embedder_traits::Cursor,
        /// Reihenfolge: None, Default, Pointer, ContextMenu, Help, Progress, Wait,
        /// Cell, Crosshair, Text, VerticalText, Alias, Copy, Move, NoDrop,
        /// NotAllowed, Grab, Grabbing, EResize ... WResize, EwResize, NsResize,
        /// NeswResize, NwseResize, ColResize, RowResize, AllScroll, ZoomIn, ZoomOut)
        /// auf die naechsten Windows-Systemzeiger.
        /// </summary>
        private static Cursor ServoCursorToWinForms(int code) => code switch
        {
            2 => Cursors.Hand,            // Pointer - Links
            4 => Cursors.Help,           // Help
            5 => Cursors.AppStarting,    // Progress
            6 => Cursors.WaitCursor,    // Wait
            7 => Cursors.Cross,          // Cell
            8 => Cursors.Cross,          // Crosshair
            9 or 10 => Cursors.IBeam,    // Text, VerticalText
            13 => Cursors.SizeAll,       // Move
            14 or 15 => Cursors.No,      // NoDrop, NotAllowed
            16 or 17 => Cursors.Hand,    // Grab, Grabbing
            18 or 25 or 26 or 30 => Cursors.SizeWE,  // EResize, WResize, EwResize, ColResize
            19 or 22 or 27 or 31 => Cursors.SizeNS,  // NResize, SResize, NsResize, RowResize
            20 or 23 or 28 => Cursors.SizeNESW,      // NeResize, SeResize, NeswResize
            21 or 24 or 29 => Cursors.SizeNWSE,      // NwResize, SwResize, NwseResize
            32 => Cursors.SizeAll,       // AllScroll
            33 or 34 => Cursors.Cross,   // ZoomIn, ZoomOut
            _ => Cursors.Arrow,          // Default, None und unbekannte Codes
        };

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
            if (!HasWebView)
            {
                return;
            }
            if ((ModifierKeys & Keys.Control) != 0)
            {
                // Browser-Konsens: Strg+Wheel zoomt (eine Stufe pro Raste) und
                // erreicht die Seite nicht — sonst gab es Zoom UND Scrollen.
                if (e.Delta > 0)
                {
                    ZoomIn();
                }
                else if (e.Delta < 0)
                {
                    ZoomOut();
                }
                return;
            }
            // WinForms-Delta: 120 pro Raste; Servo erwartet Pixel (servoshell: 76 px/Zeile).
            float px = e.Delta / 120f * 76f;
            NativeServo.servo_webview_notify_wheel(_webView, e.X, e.Y, 0f, px);
        }

        private static int ButtonId(MouseButtons b) => b switch
        {
            MouseButtons.Left => 0,
            MouseButtons.Middle => 1,
            MouseButtons.Right => 2,
            _ => 0,
        };

        // -------------------------------------------------------------------
        // Tastatur + Zoom
        // -------------------------------------------------------------------

        /// <summary>Eine Zoom-Stufe rein (oeffentlich, z. B. fuer einen Toolbar-Button).</summary>
        public void ZoomIn() => ApplyZoom(_zoomStep + 1);

        /// <summary>Eine Zoom-Stufe raus.</summary>
        public void ZoomOut() => ApplyZoom(_zoomStep - 1);

        /// <summary>Zurueck auf 100 %.</summary>
        public void ZoomReset() => ApplyZoom(0);

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            // Browser-Shortcut: Strg +/-/0 zoomt die View (Stufe bleibt im
            // Control, damit kein Rundungs-Drift entsteht); die Taste erreicht
            // die Seite nicht.
            if (e.Control && !e.Alt && ZoomKeyStep(e.KeyCode) is int step)
            {
                ApplyZoom(step == 0 ? 0 : _zoomStep + step);
                e.Handled = e.SuppressKeyPress = true;
                return;
            }
            if (HasWebView)
                NativeServo.servo_webview_notify_key(_webView, (uint)e.KeyCode, 1, 0, ModifierBits(e));
        }

        protected override void OnKeyUp(KeyEventArgs e)
        {
            base.OnKeyUp(e);
            // Zu den unterdrueckten Zoom-Tasten gehoert kein KeyUp an die Seite.
            if (ZoomKeyStep(e.KeyCode) is not null)
            {
                return;
            }
            if (HasWebView)
                NativeServo.servo_webview_notify_key(_webView, (uint)e.KeyCode, 0, 0, ModifierBits(e));
        }

        /// <summary>
        /// +1 = eine Stufe rein, -1 = raus, 0 = zurueck auf 100 %; null =
        /// keine Zoom-Taste. VK_OEM_PLUS (Oemplus) liegt auf DE-Tastaturen
        /// auch auf der +-Taste (ohne Shift), VK_ADD auf der Zifferntaste.
        /// </summary>
        private static int? ZoomKeyStep(Keys key) => key switch
        {
            Keys.OemMinus or Keys.Subtract => -1,
            Keys.Add or Keys.Oemplus => 1,
            Keys.D0 or Keys.NumPad0 => 0,
            _ => null,
        };

        /// <summary>Setzt die Zoom-Stufe (1.2^step, in Servos Bereich 0.1..10 geklemmt).</summary>
        private void ApplyZoom(int step)
        {
            float target = MathF.Pow(ZoomFactor, step);
            float applied = NativeServo.servo_webview_set_zoom(_webView, target);
            if (applied > 0f)
            {
                // Tatsaechlich gesetzten Wert (nach Servos Clamping) zuruecklesen.
                _zoomStep = (int)Math.Round(MathF.Log(applied) / MathF.Log(ZoomFactor));
            }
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
    }
}
