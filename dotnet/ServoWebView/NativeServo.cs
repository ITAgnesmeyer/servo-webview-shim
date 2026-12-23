using System.Runtime.InteropServices;

namespace ServoWebView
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

        /// <summary>
        /// Laesst die prozessweite Anker-Referenz des Shims auf Servo los; der
        /// Kern faellt danach, wenn das letzte Handle weg ist, und Servo laeuft
        /// seinen Exit-Handshake aus (alle Threads enden sauber vor
        /// ExitProcess). Idempotent; nur vom UI-Thread aufrufen.
        /// </summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_shutdown();

        /// Prozessweiter WebGPU-Schalter (Servo-Pref `dom_webgpu_enabled`):
        /// 1 = an, 0 = aus. Vor dem ersten Control gesetzt wirkt er beim Start,
        /// danach sofort fuer neue Dokumente (Seiten neu laden). Braucht einen
        /// Shim-Build mit Cargo-Feature "webgpu" (Standard).
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_webgpu(int enabled);

        /// Prozessweiter IndexedDB-Schalter (Servo-Pref `dom_indexeddb_enabled`):
        /// 1 = an, 0 = aus. Wie WebGPU, aber ohne Cargo-Feature (die
        /// Implementierung ist immer einkompiliert).
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_indexeddb(int enabled);

        /// Prozessweiter IntersectionObserver-Schalter (Servo-Pref
        /// `dom_intersection_observer_enabled`): 1 = an, 0 = aus. Wie
        /// IndexedDB (kein Cargo-Feature; Exposition bei Dokumentanlage).
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_intersection_observer(int enabled);

        /// Prozessweiter Schalter fuer CSS aspect-ratio an nicht-ersetzten
        /// Boxen (Servo-Pref `layout_css_aspect_ratio_enabled`): 1 = an,
        /// 0 = aus. Wie IntersectionObserver (Layout liest die Pref bei der
        /// Berechnung; bestehende Seiten neu laden). Aus kollabieren
        /// Container-Hoehen aus `height:auto` + Verhaeltnis auf 0 - das
        /// Teaser-Muster von zdf.de (`picture{aspect-ratio} &gt; img{absolut}`)
        /// wird ohne diesen Schalter vollstaendig unsichtbar (P24).
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_aspect_ratio(int enabled);

        /// Prozessweiter :has()-Schalter (stylo_static_prefs
        /// `layout.css.has-selector.enabled`): 1 = an, 0 = aus. Servos
        /// Preferences kennen den Key nicht, der Export schreibt Stylos
        /// statische Pref direkt; wirkt ab dem naechsten Selektor-Parse.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_has_selector(int enabled);

        /// Prozessweiter Schalter fuer Stylos SVG-Eigenschaften
        /// (stylo_static_prefs `layout.css.svg-properties.enabled`; in Gecko
        /// an). Schaltet vor allem die SVG-Werte von `pointer-events` an
        /// (`all`, `visible*`, ...): sonst parst Servo sie nicht und Knopfe
        /// mit `pointer-events: all` in `none`-Containern sind nicht trafbar
        /// (ARD-/tagesschau-Player). Wirkt ab dem naechsten Stylesheet-Parse.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_svg_properties(int enabled);

        /// Prozessweiter Schalter fuer den SVG-Sprite-Polyfill (P23): 1 = an,
        /// 0 = aus. Kein Servo-Pref — der Hebel ist ein UserScript, das beim
        /// Anlegen einer View eingetragen wird und externe, gleichurspruengliche
        /// &lt;use href="datei.svg#id"&gt;-Referenzen durch Kopie ins Dokument in
        /// den von Servo unterstuetzten Gleichdokument-Pfad zwingt (sonst
        /// bleiben z. B. die Icon-Buttons von zdf.de leer). Stand zur
        /// View-Erzeugung zaehlt; bestehende Views aendern sich nicht.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_svg_sprite(int enabled);

        /// Prozessweiter Schalter fuer den HLS-Playlist-Workaround
        /// (P25-Nachlese): 1 = an, 0 = aus. Servos `hlsdemux` verliert ueber
        /// die `servosrc://`-Bridge die Basis-URI der Playlist; relative
        /// Segment-Angaben fuehren zu "Invalid playlist". Der Hebel ist ein
        /// UserScript, das beim Anlegen einer View eingetragen wird und
        /// `HTMLMediaElement.src` auf `.m3u8` faengt: Playlist per `fetch`,
        /// URIs absolut machen, Resultat als Blob unters Element. Stand zur
        /// View-Erzeugung zaehlt; bestehende Views aendern sich nicht.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_hls_fix(int enabled);

        /// Prozessweiter Schalter fuer den ZDF-HLS-Fallback (P26):
        /// 1 = an, 0 = aus. Die ZDFmediathek spielt MSE-basiert (NGPlayer,
        /// P25-Grenze) und legt in Servo gar kein video-Element an;
        /// dieselben Beiträge stehen nativ im ld+json der Seite als
        /// oeffentliche master.m3u8 (MPEG-TS, ohne DRM, URIs absolut). Ein
        /// UserScript uebernimmt ein sichtbares, leeres video-Element oder
        /// setzt nach vier Sekunden ein eigenes mit controls als festes
        /// Overlay oben am Fensterrand (x-Knopf blendet es aus). Nur auf
        /// *.zdf.de/*.zdfmedia.de; Stand zur View-Erzeugung zaehlt;
        /// bestehende Views aendern sich nicht.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_zdf_hls(int enabled);

        /// Generisches prozessweites Pref-Schalten (P17) nach Servo-Feldnamen
        /// (nicht der Punktstil der CLI). Der Wert wird nach dem Feldtyp
        /// geparst. Rueckgabe: 0=OK, 1=Name unbekannt, 2=Wert passt nicht zum
        /// Feldtyp (oder Typ nicht unterstuetzt), 3=interner Fehler.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_pref(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string name,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string value);

        /// Liest den aktuellen Wert einer Pref als NUL-terminiertes UTF-8 in
        /// den Buffer. Rueckgabe: 0=OK, 1=Name unbekannt, 2=Buffer zu klein,
        /// 3=Werttyp nicht darstellbar.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_get_pref(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string name,
            byte[] buffer, int bufferLength);

        /// Ist der Name ein Feld von Servos Preferences? 1=ja, 0=nein.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_pref_exists(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string name);

        // --- Pref-Aufzaehlung (P28): dieselbe Menge wie servoshells
        // Config-Seite (Preferences::all_fields); Stylos statische Prefs
        // (P16/P20) sind keine Felder und fehlen hier wie dort. ---

        /// Anzahl der aufzaehlbaren Pref-Felder.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_pref_count();

        /// Name des index-ten Pref-Felds (Reihenfolge wie im Struct).
        /// Rueckgabe: 0=OK, 1=Index ungueltig, 2=Buffer zu klein,
        /// 3=interner Fehler.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_pref_name(
            int index, byte[] buffer, int bufferLength);

        /// Feldtyp einer Pref (bool, i64, u64, f64, alloc::string::String,
        /// [f64; 4]) — dieselbe Darstellung, die servo_webview_set_pref
        /// intern parst. Rueckgabe wie bei servo_webview_get_pref.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_pref_type(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string name,
            byte[] buffer, int bufferLength);

        /// Default-Wert einer Pref (gelesen aus Preferences::default(),
        /// unabhaengig von bisherigen Setzern). Rueckgabe wie bei
        /// servo_webview_get_pref.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_pref_default(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string name,
            byte[] buffer, int bufferLength);

        /// Persistentes Speicherziel (Profil) vor dem ersten Control setzen
        /// (Servos Opts.storage_directory, P18): IndexedDB, Web Storage,
        /// Caches und Cookies ueberleben dort den Prozessneustart. Das
        /// Verzeichnis wird beim Aufruf angelegt. Rueckgabe: 0=OK,
        /// 1=ungueltiger Pfad, 2=Verzeichnis nicht anlegbar, 3=zu spaet
        /// (Servo schon gebaut).
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_storage_dir(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string path);

        /// Cache-Ziel vor dem ersten Control setzen (Servos
        /// Opts.cache_directory, P36): der HTTP-Disk-Cache landet dort statt
        /// in einem temporären Verzeichnis, das beim Beenden geloescht wird.
        /// Rueckgabe wie bei servo_webview_set_storage_dir.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_cache_dir(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string path);

        /// Eigene Root-Zertifikate (PEM-Datei) vor dem ersten Control setzen
        /// (Servos Opts.certificate_path, P36); ungueltige Dateien ignoriert
        /// der Kern stillschweigend, der Export prueft auf Existenz.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_certificate_path(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string path);

        /// Eigene hosts-Datei vor dem ersten Control setzen (Servos
        /// Opts.host_file, P36); ignoriert, wenn die Umgebungsvariable
        /// HOST_FILE steht.
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_host_file(
            [MarshalAs(UnmanagedType.LPUTF8Str)] string path);

        // --- Eventloop / Geometrie ---
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_pump(IntPtr handle);

        /// <summary>1 = Servo hat seit dem letzten pump/Abfragen Arbeit
        /// signalisiert (P29; loescht die Fahne), 0 = nichts. Prozess-global.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_take_wakeup();

        /// <summary>Malt den aktuellen Frame erneut ins Fenster (P29-Nachtrag);
        /// noetig bei Fenster-Invalidation ohne neuen Servo-Frame.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_repaint(IntPtr handle);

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

        /// <summary>IME-Ereignis: kind 0 = Update (Kompositionstext, sel-Byte-
        /// Offsete, -1 = Caret am Ende), 1 = Commit, 2 = Dismissed. text = NUL-
        /// terminiertes UTF-8 (byte[]), bei Dismissed null.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern void servo_webview_notify_ime(
            IntPtr handle, int kind, byte[]? text, int selStart, int selEnd);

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

        /// <summary>
        /// Aktueller Mauszeiger-Code der Seite (Diskriminante von Servos Cursor-Enum:
        /// 1 = Default, 2 = Pointer/Hand (Links), 9 = Text/I-Beam, ...). &lt;0 = Fehler.
        /// </summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_cursor(IntPtr handle);

        /// <summary>1 = Seite animiert (schnell pumpen), 0 = idle, &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_animating(IntPtr handle);

        /// <summary>1 = Seite will Vollbild (`notify_fullscreen_state_changed`), &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_fullscreen(IntPtr handle);

        /// <summary>Seite verlaesst Vollbild (Esc-Aequivalent); Rueckgabe: 0 = ok.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_exit_fullscreen(IntPtr handle);

        // --- Zoom (Seitenzoom) ---
        /// <summary>Aktueller Seitenzoom (1.0 = 100 %); &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern float servo_webview_zoom(IntPtr handle);

        /// <summary>
        /// Setzt den Seitenzoom absolut; Servo klemmt auf 0.1..10.0.
        /// Rueckgabe: tatsaechlich gesetzter Faktor, &lt;0 = Fehler.
        /// </summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern float servo_webview_set_zoom(IntPtr handle, float scale);

        // --- Pinch-Zoom (P40; Gesten-Erkennung bleibt beim Host) ---
        /// <summary>Aktueller Pinch-Zoom (1.0 = keine Stufe); &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern float servo_webview_pinch_zoom(IntPtr handle);

        /// <summary>
        /// Pinch-Zoom-Stufe (Faktor) um einen Punkt in PHYSIKALISCHEN Pixeln;
        /// Kern klemmt auf 1.0..10.0. 0 = ok, &lt;0 = Fehler.
        /// </summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_adjust_pinch_zoom(IntPtr handle, float delta, float x, float y);

        // --- Kontextmenue (Rechtsklick) ---
        /// <summary>Mirror von <c>ServoContextMenuItem</c> (rust/src/lib.rs, #[repr(C)]).</summary>
        [StructLayout(LayoutKind.Sequential)]
        public struct ContextMenuItem
        {
            public uint ActionId;     // Identifikator fuer context_menu_select
            public byte IsSeparator;  // 1 = Trennlinie (Title null)
            public byte IsEnabled;    // 0 = ausgegraut
            public IntPtr Title;      // UTF-8, NUR waehrend des Callbacks gueltig
        }

        /// <summary>
        /// Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen. count == 0
        /// bedeutet "Servo hat das Menue geschlossen"; x/y = Ankerpunkt in
        /// physischen Pixels, relativ zum Fenster-Client.
        /// </summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void ContextMenuCallback(
            IntPtr userData, IntPtr items, uint count, int x, int y);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_context_menu_callback(
            IntPtr handle, ContextMenuCallback? callback, IntPtr userData);

        /// <summary>Antwort auf das offene Menue; action_id &lt; 0 = abgebrochen. 0 = ok.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_context_menu_select(IntPtr handle, int actionId);

        // --- Status-Text (Link-Hover) ---
        /// <summary>
        /// Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen. statusUtf8
        /// ist der UTF-8-Text (z. B. Link-Ziel beim Hover), gueltig NUR innerhalb
        /// des Callbacks; IntPtr.Zero = Status zurueckgesetzt.
        /// </summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void StatusCallback(IntPtr userData, IntPtr statusUtf8);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_status_callback(
            IntPtr handle, StatusCallback? callback, IntPtr userData);

        // --- Konsole nativ (P31) ---
        /// <summary>
        /// Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen, fuer jede
        /// console.*-Ausgabe der Seite und Kern-eigene Fehlermeldungen. level
        /// folgt Servos ConsoleLogLevel-Reihenfolge: 0 Log, 1 Debug, 2 Info,
        /// 3 Warn, 4 Error, 5 Trace, 6 Dir, 7 Table. messageUtf8 ist UTF-8,
        /// gueltig NUR innerhalb des Callbacks.
        /// </summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void ConsoleCallback(IntPtr userData, int level, IntPtr messageUtf8);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_console_callback(
            IntPtr handle, ConsoleCallback? callback, IntPtr userData);

        /// <summary>Prozessweiter Kernel-Fehler-Callback (P31): code 0 =
        /// Backend-Verbindung verloren (endgueltig), 1 = DevTools-Server startet
        /// nicht, 2 = Antwort an Servo nicht zustellbar. Kann aus einem
        /// beliebigen Servo-Thread feuern — der Handler muss in den UI-Thread
        /// hoepfen. messageUtf8 gilt nur waehrend des Callbacks.</summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void ErrorCallback(IntPtr userData, int code, IntPtr messageUtf8);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_error_callback(
            ErrorCallback? callback, IntPtr userData);

        /// <summary>P31: 1 = externe Verbindungen zum eingebauten DevTools-Server
        /// erlauben, 0 = abweisen (Default). Der Server startet nur, wenn die
        /// Servo-Pref devtools_server_enabled vor der ersten View gesetzt
        /// wurde (SetPref); ohne Server ist der Schalter gegenstandslos.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_devtools_connections_allowed(int allowed);

        /// <summary>P31: Port des laufenden DevTools-Servers, 0 = nicht
        /// gestartet. Firefox-DevTools verbindet sich dann auf localhost:Port.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern uint servo_webview_devtools_port();

        // --- Favicon (P34) ---
        /// <summary>
        /// Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen. rgba zeigt auf
        /// ein dicht gepacktes RGBA8-Bild (width*height*4 Bytes), gueltig NUR
        /// innerhalb des Callbacks — der Handler muss die Pixel kopieren.
        /// </summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void FaviconCallback(
            IntPtr userData, IntPtr rgba, uint width, uint height);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_favicon_callback(
            IntPtr handle, FaviconCallback? callback, IntPtr userData);

        // --- Navigation und Verlauf (P30) ---
        /// <summary>1 = zurueck moeglich, 0 = nein, &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_can_go_back(IntPtr handle);

        /// <summary>1 = vor moeglich, 0 = nein, &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_can_go_forward(IntPtr handle);

        /// <summary>Ein Schritt zurueck; 0 = Fahrt gestartet, 1 = nichts gehend, &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_go_back(IntPtr handle);

        /// <summary>Ein Schritt vor; Werte wie bei go_back.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_go_forward(IntPtr handle);

        /// <summary>Aktuelle Seite neu laden; 0 = ok, &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_reload(IntPtr handle);

        /// <summary>Laufende Fahrt abbrechen (Kern-API stop); 0 = ok, &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_stop(IntPtr handle);

        /// <summary>
        /// Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen; meldet die
        /// Button-Zustaende (canGoBack/canGoForward als 0/1).
        /// </summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void HistoryCallback(IntPtr userData, int canGoBack, int canGoForward);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_history_callback(
            IntPtr handle, HistoryCallback? callback, IntPtr userData);

        /// <summary>Wird aus dem Pump-Aufruf (UI-Thread) nach einer beendeten
        /// Geschichts-Fahrt aufgerufen.</summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void TraversalCallback(IntPtr userData);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_traversal_callback(
            IntPtr handle, TraversalCallback? callback, IntPtr userData);

        /// <summary>
        /// Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen, bevor die
        /// Seite navigiert. urlUtf8 ist UTF-8, gueltig NUR innerhalb des
        /// Callbacks. Der Handler kann mit deny_navigation ablehnen.
        /// </summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void NavigationCallback(IntPtr userData, IntPtr urlUtf8);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_navigation_callback(
            IntPtr handle, NavigationCallback? callback, IntPtr userData);

        /// <summary>Lehnt die offene Navigations-Anfrage ab; 0 = abgelehnt.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_deny_navigation(IntPtr handle);

        /// <summary>Wird aus dem Pump-Aufruf (UI-Thread) vor dem Entladen
        /// eines Dokuments aufgerufen; mit deny_unload verhindernbar.</summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void UnloadCallback(IntPtr userData);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_unload_callback(
            IntPtr handle, UnloadCallback? callback, IntPtr userData);

        /// <summary>Verhindert die offene Unload-Anfrage; 0 = verhindert.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_deny_unload(IntPtr handle);

        // --- Seiten-Info (URL/Titel/Ladestatus) und close/crash ---
        /// <summary>
        /// Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen. url/title sind
        /// UTF-8, gueltig NUR innerhalb des Callbacks; IntPtr.Zero = noch nicht
        /// bekannt bzw. kein Titel. loadStatus: 0 Started, 1 HeadParsed,
        /// 2 Complete, 3 Stopped.
        /// </summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void PageInfoCallback(
            IntPtr userData, IntPtr urlUtf8, IntPtr titleUtf8, uint loadStatus);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_page_info_callback(
            IntPtr handle, PageInfoCallback? callback, IntPtr userData);

        /// <summary>
        /// Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen, wenn die Seite
        /// sich per window.close() geschlossen hat (reasonUtf8 = IntPtr.Zero) oder
        /// der Inhalts-Prozess gecrasht ist (reason = UTF-8, nur waehrend des
        /// Callbacks gueltig). Der Host soll daraufhin die WebView abbauen.
        /// </summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void CloseCallback(IntPtr userData, IntPtr reasonUtf8);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_close_callback(
            IntPtr handle, CloseCallback? callback, IntPtr userData);

        /// <summary>
        /// Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen, wenn die Seite
        /// Vollbild verlangt (fullscreen = 1, z. B. requestFullscreen()) oder es
        /// verlaesst (0, z. B. Esc). Der Host soll sein Fenster entsprechend umblenden.
        /// </summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void FullscreenCallback(IntPtr userData, int fullscreen);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_fullscreen_callback(
            IntPtr handle, FullscreenCallback? callback, IntPtr userData);

        /// <summary>
        /// Wird aus dem Pump-Aufruf (UI-Thread) heraus synchron aufgerufen, wenn
        /// die Seite ein neues Fenster oeffnen will (window.open, target=_blank).
        /// Der Constellation blockiert waehrenddessen auf die Antwort; innerhalb
        /// des Callbacks kann <see cref="servo_webview_accept_new_window"/> das
        /// Kind-WebView erzeugen, sonst faellt die Anfrage ins Leere.
        /// </summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void NewWindowCallback(IntPtr userData);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_new_window_callback(
            IntPtr handle, NewWindowCallback? callback, IntPtr userData);

        /// <summary>
        /// Beantwortet die gerade anhaengige Fenster-Anfrage mit einem Kind-View
        /// in <paramref name="childHwnd"/>; nur synchron im New-Window-Callback
        /// gueltig. Rueckgabe: Kind-Handle oder <see cref="IntPtr.Zero"/>.
        /// </summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern IntPtr servo_webview_accept_new_window(
            IntPtr handle, IntPtr childHwnd, uint width, uint height, float scale);

        // --- Embedder-Controls: Dropdown / Tooltip / JS-Dialog ---
        /// <summary>Mirror von <c>ServoSelectOption</c> (rust/src/lib.rs, #[repr(C)]).</summary>
        [StructLayout(LayoutKind.Sequential)]
        public struct SelectOption
        {
            public uint OptionId;    // flacher Index; Antwort-Id (bei Gruppen irrelevant)
            public byte IsGroup;     // 1 = nicht waehlbare Optgroup-Ueberschrift
            public byte IsEnabled;   // 0 = ausgegraut (disabled)
            public byte IsSelected;  // 1 = aktuell ausgewaehlt
            public IntPtr Label;     // UTF-8, NUR waehrend des Callbacks gueltig
        }

        /// <summary>
        /// Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen. count == 0
        /// mit options == IntPtr.Zero bedeutet "Servo hat das Dropdown
        /// geschlossen"; x/y/w/h = Elementrechteck in Geraete-Pixeln, relativ
        /// zum WebView-Client.
        /// </summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void SelectCallback(
            IntPtr userData, uint controlId, IntPtr options, uint count,
            byte allowMultiple, int x, int y, int w, int h);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_select_callback(
            IntPtr handle, SelectCallback? callback, IntPtr userData);

        /// <summary>Antwort auf ein Dropdown: Liste flacher Options-Indizes;
        /// commit = 0 bedeutet "Auswahl unveraendert" (Liste wird ignoriert),
        /// commit = 1 uebergibt sie (leere Liste = nichts ausgewaehlt).
        /// 0 = ok, &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_select_response(
            IntPtr handle, uint controlId, uint[]? optionIds, uint count, int commit);

        /// <summary>Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen;
        /// textUtf8 = IntPtr.Zero meldet das Ende des Tooltips.</summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void TooltipCallback(IntPtr userData, uint controlId, IntPtr textUtf8);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_tooltip_callback(
            IntPtr handle, TooltipCallback? callback, IntPtr userData);

        /// <summary>Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen;
        /// kind: 0 = alert, 1 = confirm, 2 = prompt; message/default sind
        /// UTF-8 und NUR waehrend des Callbacks gueltig.</summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void DialogCallback(
            IntPtr userData, uint controlId, uint kind, IntPtr messageUtf8, IntPtr defaultUtf8);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_dialog_callback(
            IntPtr handle, DialogCallback? callback, IntPtr userData);

        /// <summary>Antwort auf einen Dialog: accepted != 0 = OK; text nur bei
        /// prompt (null = Vorbelegung behalten). 0 = ok, &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_dialog_response(
            IntPtr handle, uint controlId, int accepted,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? text);

        // --- JS-Auswertung vom Host (P11) ---

        /// <summary>Laesst das Script im aktiven Dokument auswerten (asynchron).
        /// Rueckgabe = Auswertungs-Id (&gt;= 1; 0 = abgelehnt). Das Ergebnis kommt
        /// genau einmal in einem spaeteren Pump-Aufruf (UI-Thread) beim
        /// registrierten Callback an.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong servo_webview_evaluate_js(
            IntPtr handle,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string script);

        /// <summary>Wird aus dem Pump-Aufruf (UI-Thread) heraus aufgerufen;
        /// jsonUtf8 = Payload als UTF-8 ({"ok":true,"undefined":bool,"value":...}
        /// bzw. {"ok":false,"kind":...}), gueltig NUR waehrend des Callbacks.</summary>
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
        public delegate void EvalCallback(
            IntPtr userData, ulong evalId, int ok, IntPtr jsonUtf8);

        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_eval_callback(
            IntPtr handle, EvalCallback? callback, IntPtr userData);

        // --- Message-Kanal / UserScripts (P12) ---

        /// <summary>Traegt ein UserScript ein (in jedes neu ladende Dokument).
        /// Rueckgabe: Id &gt;= 1 zum Entfernen, 0 = abgelehnt. Wirkt erst ab der
        /// naechsten Navigation (Konvention wie WebView2).</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern uint servo_webview_add_user_script(
            IntPtr handle,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string script);

        /// <summary>Entfernt ein UserScript (ab der naechsten Navigation).
        /// 0 = ok, -2 = unbekannte Id, sonst &lt;0 = Fehler.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_remove_user_script(IntPtr handle, uint scriptId);

        // --- Skripte abschalten (P32) ---

        /// <summary>Host-JS-Auswertungen je View: 1 = an (Default), 0 = aus —
        /// evaluate_js liefert dann 0 (abgelehnt, kein Callback). Rueckgabe 0.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_javascript_enabled(IntPtr handle, int enabled);

        /// <summary>Skript-Block je View: 1 = externe Skript-Netzlasten werden
        /// abgebrochen (Netzfehler), 0 = aus (Default). Rueckgabe 0.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_scripts_blocked(IntPtr handle, int blocked);

        // --- MIME-Typ-Eingriff (P21) ---

        /// <summary>Master-Schalter je View: 1 = an (Default), 0 = aus; wirkt ab
        /// der naechsten Navigation. Rueckgabe 0.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_mime_retype(IntPtr handle, int enabled);

        /// <summary>An/Aus der eingebauten Endungs-Defaults (.md/.csv/.yaml/...).
        /// Rueckgabe 0.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_set_mime_defaults(IntPtr handle, int enabled);

        /// <summary>Regel anlegen: URL-Endung -> Zieltyp (NULL/leer =
        /// text/plain). Rueckgabe Id &gt;= 1 zum Entfernen, 0 = abgelehnt.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern ulong servo_webview_add_mime_rule(
            IntPtr handle,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string suffix,
            [MarshalAs(UnmanagedType.LPUTF8Str)] string? target);

        /// <summary>Regel per Id entfernen. 0 = entfernt, 1 = unbekannt.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_remove_mime_rule(IntPtr handle, ulong id);

        /// <summary>Alle Host-Regeln loeschen (Defaults bleiben). Rueckgabe 0.</summary>
        [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
        public static extern int servo_webview_clear_mime_rules(IntPtr handle);
    }
}
