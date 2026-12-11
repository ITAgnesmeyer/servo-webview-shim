using System.Runtime.InteropServices;

namespace ServoWebViewExample
{
    /// <summary>
    /// Native Win32-Scrollbar (Kindfenster der Systemklasse "ScrollBar") als Overlay
    /// über dem Client-Bereich. Servo malt selbst keine Scrollbars; Grösse und
    /// Position kommen aus <c>servo_webview_scroll_metrics</c> (CSS-Pixel).
    ///
    /// Die Scrollbar schickt WM_VSCROLL/WM_HSCROLL an ihr Parent-Fenster (Form
    /// oder UserControl); dessen <c>WndProc</c> muss sie an
    /// <see cref="ProcessMessage"/> weitergeben.
    /// </summary>
    internal sealed class NativeScrollBar : IDisposable
    {
        private const string ScrollBarClass = "ScrollBar";

        private const int WS_CHILD = 0x40000000;

        private const int SBS_HORZ = 0x00000000;
        private const int SBS_VERT = 0x00000001;
        private const int SBS_BOTTOMALIGN = 0x00000002;

        private const int SW_HIDE = 0;
        private const int SW_SHOW = 5;

        private const int SB_CTL = 2;

        // loword(wParam) von WM_[HV]SCROLL, siehe winuser.h
        private const int SB_LINEUP = 0;
        private const int SB_LINEDOWN = 1;
        private const int SB_PAGEUP = 2;
        private const int SB_PAGEDOWN = 3;
        private const int SB_THUMBPOSITION = 4;
        private const int SB_THUMBTRACK = 5;
        private const int SB_TOP = 6;
        private const int SB_BOTTOM = 7;
        private const int SB_ENDSCROLL = 8;

        private const int SM_CXVSCROLL = 2;
        private const int SM_CYHSCROLL = 3;

        private const uint SIF_RANGE = 0x0001;
        private const uint SIF_PAGE = 0x0002;
        private const uint SIF_POS = 0x0004;
        private const uint SIF_TRACKPOS = 0x0010;
        private const uint SIF_ALL = SIF_RANGE | SIF_PAGE | SIF_POS | SIF_TRACKPOS;

        /// <summary>Ein Zeilenschrith (Pfeil-Klick) in CSS-Pixeln.</summary>
        private const int LineStep = 30;

        [StructLayout(LayoutKind.Sequential)]
        private struct SCROLLINFO
        {
            public uint cbSize;
            public uint fMask;
            public int nMin;
            public int nMax;
            public uint nPage;
            public int nPos;
            public int nTrackPos;
        }

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr CreateWindowExW(
            uint exStyle, string className, string windowName, uint style,
            int x, int y, int width, int height,
            IntPtr parent, IntPtr menu, IntPtr instance, IntPtr param);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool DestroyWindow(IntPtr hWnd);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool MoveWindow(IntPtr hWnd, int x, int y, int width, int height,
            [MarshalAs(UnmanagedType.Bool)] bool repaint);

        [DllImport("user32.dll")]
        private static extern int ShowWindow(IntPtr hWnd, int command);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool SetScrollInfo(IntPtr hWnd, int bar, ref SCROLLINFO info,
            [MarshalAs(UnmanagedType.Bool)] bool repaint);

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool GetScrollInfo(IntPtr hWnd, int bar, out SCROLLINFO info);

        [DllImport("user32.dll")]
        private static extern int GetSystemMetrics(int index);

        [DllImport("user32.dll")]
        private static extern int GetSystemMetricsForDpi(int index, uint dpi);

        /// <summary>Standarddicke einer Scrollbar in physischen Pixeln fuer den gegebenen DPI-Wert.</summary>
        public static int ThicknessForDpi(bool vertical, uint dpi)
        {
            int index = vertical ? SM_CXVSCROLL : SM_CYHSCROLL;
            try
            {
                int v = GetSystemMetricsForDpi(index, dpi);
                if (v > 0)
                {
                    return v;
                }
            }
            catch (EntryPointNotFoundException)
            {
                // Vor Windows 10 1607:Fallback unten.
            }
            return Math.Max(1, GetSystemMetrics(index));
        }

        public NativeScrollBar(IntPtr parent, bool vertical, int thickness)
        {
            _vertical = vertical;
            // Scrollbar-Fenster (kein Non-Client-Bereich): Range immer via SB_CTL.
            _bar = SB_CTL;
            _thickness = Math.Max(1, thickness);
            uint style = WS_CHILD | (uint)(vertical ? SBS_VERT : SBS_HORZ | SBS_BOTTOMALIGN);
            _hwnd = CreateWindowExW(0, ScrollBarClass, "", style,
                0, 0, _thickness, _thickness, parent, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
            if (_hwnd == IntPtr.Zero)
            {
                throw new InvalidOperationException(
                    $"ScrollBar-Klassensfenster konnte nicht erzeugt werden ({Marshal.GetLastWin32Error()}).");
            }
        }

        private readonly IntPtr _hwnd;
        private readonly bool _vertical;
        private readonly int _bar;
        private readonly int _thickness;

        private bool _visible;
        private bool _dragging;
        private int _lastMax = -1, _lastPage = -1;

        public IntPtr Handle => _hwnd;

        /// <summary>Der Host soll auf diese absolute Position (CSS-Pixel) scrollen.</summary>
        public event Action<float, float>? ScrollRequested;

        /// <summary>
        /// Passt Grösse/Lage an den Client-Bereich an; die Scrollbar liegt als
        /// Overlay rechts (vertikal) bzw. unten (horizontal) darin.
        /// </summary>
        public void Layout(int clientWidth, int clientHeight)
        {
            MoveWindow(_hwnd,
                _vertical ? clientWidth - _thickness : 0,
                _vertical ? 0 : clientHeight - _thickness,
                _vertical ? _thickness : clientWidth,
                _vertical ? clientHeight : _thickness,
                repaint: true);
        }

        /// <summary>
        /// Setzt Bereich, Page-Grösse und Position. Sichtbar nur, wenn das Dokument
        /// in dieser Achse über den Viewport hinausreicht. Alle Werte in CSS-Pixeln.
        /// </summary>
        public void SetRange(float documentExtent, float viewportExtent, float position)
        {
            bool shouldShow = documentExtent > viewportExtent + 0.5f;
            if (shouldShow != _visible)
            {
                _visible = shouldShow;
                ShowWindow(_hwnd, shouldShow ? SW_SHOW : SW_HIDE);
                if (!shouldShow)
                {
                    _lastMax = -1;
                }
            }
            if (!shouldShow)
            {
                return;
            }

            int max = Math.Clamp((int)Math.Ceiling(documentExtent), 1, int.MaxValue / 2);
            int page = Math.Clamp((int)Math.Ceiling(viewportExtent), 1, max);
            int pos = Math.Clamp((int)Math.Round(position), 0, max);

            // Waehrend eines Thumb-Draggens führt Windows den Daumen selbst; ein
            // geschriebenes nPos wuerde damit konkurrieren -> nur Bereich aktualisieren.
            uint mask = SIF_RANGE | SIF_PAGE | (_dragging ? 0u : SIF_POS);

            // Vergleich mit dem echten nPos des Controls (kein Schattenwert):
            // Click-/Drag-Pfade schreiben das Control nur teilweise selbst; an einem
            // Schattenwert wuerde ein Metrik-Echo uebersprungen und der Daumen bliebe
            // auf einem veralteten Standpunkt stehen.
            bool unchanged = max == _lastMax && page == _lastPage;
            if (unchanged && !_dragging)
            {
                var cur = new SCROLLINFO { cbSize = (uint)Marshal.SizeOf<SCROLLINFO>(), fMask = SIF_POS };
                unchanged = GetScrollInfo(_hwnd, _bar, out cur) && cur.nPos == pos;
            }
            if (unchanged)
            {
                return; // unveraendert -> kein Neuzeichnen
            }

            var info = new SCROLLINFO
            {
                cbSize = (uint)Marshal.SizeOf<SCROLLINFO>(),
                fMask = mask,
                nMin = 0,
                nMax = max,
                nPage = (uint)page,
                nPos = pos,
            };
            SetScrollInfo(_hwnd, _bar, ref info, repaint: true);
            _lastMax = max;
            _lastPage = page;
        }

        /// <summary>
        /// Behandelt WM_[HV]SCROLL-Nachrichten des Kindfensters; Aufruf aus dem
        /// WndProc des Parent-Fensters. true, wenn die Nachricht gehoert wurde.
        /// </summary>
        public bool ProcessMessage(ref Message m)
        {
            if (m.Msg != WM_VSCROLL && m.Msg != WM_HSCROLL)
            {
                return false;
            }
            if (m.LParam != IntPtr.Zero && m.LParam != _hwnd)
            {
                return false; // gehoert einer anderen Scrollbar
            }

            int request = (short)((ulong)m.WParam & 0xFFFF);
            if (request == SB_ENDSCROLL)
            {
                _dragging = false;
                return true;
            }

            // Die Daumenposition liefert Windows nur über GetScrollInfo (nTrackPos),
            // das HIWORD von wParam ist auf 16 Bit beschraenkt.
            var info = new SCROLLINFO { cbSize = (uint)Marshal.SizeOf<SCROLLINFO>(), fMask = SIF_ALL };
            if (!GetScrollInfo(_hwnd, _bar, out info))
            {
                return true;
            }

            int scrollableMax = Math.Max(0, info.nMax - (int)info.nPage + 1);
            int pageStep = Math.Max(1, (int)info.nPage);
            int target;
            switch (request)
            {
                case SB_LINEUP: target = info.nPos - LineStep; break;
                case SB_LINEDOWN: target = info.nPos + LineStep; break;
                case SB_PAGEUP: target = info.nPos - pageStep; break;
                case SB_PAGEDOWN: target = info.nPos + pageStep; break;
                case SB_THUMBTRACK: _dragging = true; target = info.nTrackPos; break;
                case SB_THUMBPOSITION: target = info.nTrackPos; break;
                case SB_TOP: target = 0; break;
                case SB_BOTTOM: target = scrollableMax; break;
                default: return true; // unbekanntes Kommando
            }

            target = Math.Clamp(target, 0, scrollableMax);

            // Kommandos ohne laufendes Daumen-Tracking (Track-Klick, Pfeiltasten,
            // Top/Bottom und die Drag-Endposition) bewegen den Daumen einer
            // Kind-Scrollbar NICHT selbst; ihr nPos muss sofort geschrieben werden,
            // sonst bleibt das Control auf einem veralteten Standpunkt stehen.
            if (request != SB_THUMBTRACK)
            {
                var set = new SCROLLINFO
                {
                    cbSize = (uint)Marshal.SizeOf<SCROLLINFO>(),
                    fMask = SIF_POS,
                    nPos = target,
                };
                SetScrollInfo(_hwnd, _bar, ref set, repaint: true);
            }

            ScrollRequested?.Invoke(_vertical ? 0f : target, _vertical ? target : 0f);
            return true;
        }

        public void Dispose()
        {
            if (_hwnd != IntPtr.Zero)
            {
                DestroyWindow(_hwnd);
            }
        }

        // WM-Nummern fuer ProcessMessage
        private const int WM_HSCROLL = 0x0114;
        private const int WM_VSCROLL = 0x0115;
    }
}
