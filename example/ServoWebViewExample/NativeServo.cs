using System.Runtime.InteropServices;

namespace ServoWebViewExample
{
    /// <summary>
    /// P/Invoke-Deklarationen fuer <c>servo_webview_shim.dll</c> (siehe rust/src/lib.rs
    /// und docs/embedding.md). Alle Aufrufe müssen vom UI-Thread des Fensters kommen,
    /// alle Größen/Positionen sind physische Pixel.
    /// </summary>
    internal static class NativeServo
    {
        private const string Dll = "servo_webview_shim.dll";

        // --- Lifecycle ---
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern IntPtr servo_webview_create(
            IntPtr hwnd, uint width, uint height, float scale,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? initialUrl);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_destroy(IntPtr handle);

        // --- Eventloop / Geometrie ---
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_pump(IntPtr handle);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_resize(
            IntPtr handle, uint width, uint height);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_set_scale(IntPtr handle, float scale);

        // --- Navigation ---
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_load_url(
            IntPtr handle,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string url);

        // --- Eingabe (Positionen in Gerätekoordinaten / physical pixels) ---
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_set_focused(IntPtr handle, int focused);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_notify_mouse_move(
            IntPtr handle, float x, float y);

        /// <summary>button: 0 = Primär, 1 = Mitte, 2 = Sekundär; down: 1/0.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_notify_mouse_button(
            IntPtr handle, int button, float x, float y, int down);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_notify_mouse_leave(IntPtr handle);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_notify_wheel(
            IntPtr handle, float x, float y, float deltaX, float deltaY);

        /// <summary>vk = Win32 Virtual-Key-Code; modifiers: 1=Strg, 2=Shift, 4=Alt, 8=Win.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_notify_key(
            IntPtr handle, uint vk, int down, int repeat, int modifiers);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_notify_text_input(
            IntPtr handle,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string text);

        // --- Scrollbar-Metrik (Servo malt selbst keine Scrollbars) ---
        /// <summary>Mirror von <c>ServoScrollMetrics</c> (rust/src/lib.rs, #[repr(C)]).</summary>
        [StructLayout(LayoutKind.Sequential)]
        public struct ScrollMetrics
        {
            public float ScrollX;
            public float ScrollY;
            public float ContentWidth;
            public float ContentHeight;
            public float ViewportWidth;
            public float ViewportHeight;
            public int Valid;
        }

        /// <summary>0 = Daten gültig, 1 = noch keine (Seite lädt), &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_scroll_metrics(
            IntPtr handle, ref ScrollMetrics metrics);

        /// <summary>Scrollt absolut in CSS-Pixeln. 0 = ok.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_scroll_to(IntPtr handle, float x, float y);
    }
}
