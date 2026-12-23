using System.Runtime.InteropServices;
using System.Text.Json;

namespace ServoWebView
{
    /// <summary>
    /// WinForms-WebView auf Basis von servo_webview_shim.dll: rendert eine Seite
    /// direkt in das eigene Fenster-Handle (HWND) und laeuft daher in beliebigen
    /// Containern (Form-Client, Panel, SplitContainer, TabPage, ...).
    ///
    /// Enthalt den kompletten Betrieb: Servo-Erzeugung an das eigene Handle,
    /// Pump-Loop, Resize/DPI, Maus/Tastatur/Rad, Overlay-Scrollbars,
    /// Kontextmenue, Hover-Cursor, Zoom (Strg +/-/0 und Strg+Rad), Link-Hover,
    /// Seiten-Metadaten-Events sowie Select-Dropdowns, HTML-Tooltips und
    /// JS-Dialoge (alert/confirm/prompt).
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
        private static bool _webGpuEnabled;

        /// <summary>
        /// Prozessweiter Schalter fuer WebGPU (Servo-Pref `dom_webgpu_enabled`;
        /// `navigator.gpu` gibt es nur, wenn der Schalter an ist). Vor der ersten
        /// Control-Erzeugung gesetzt wirkt er beim Start, spaeter sofort — dann
        /// muessen geladene Seiten aber neu geladen werden (die Bindings lesen
        /// die Pref bei Dokumentanlage). Voraussetzung: die DLL ist mit Shim-
        /// Cargo-Feature "webgpu" gebaut (Standard).
        /// </summary>
        public static bool WebGpuEnabled
        {
            get => _webGpuEnabled;
            set
            {
                if (_webGpuEnabled == value)
                {
                    return;
                }
                _webGpuEnabled = value;
                NativeServo.servo_webview_set_webgpu(value ? 1 : 0);
            }
        }

        private static bool _indexedDbEnabled;

        /// <summary>
        /// Prozessweiter Schalter fuer IndexedDB (Servo-Pref
        /// `dom_indexeddb_enabled`; `window.indexedDB` gibt es nur, wenn der
        /// Schalter an ist). Vor der ersten Control-Erzeugung gesetzt wirkt er
        /// beim Start, spaeter sofort - dann muessen geladene Seiten aber neu
        /// geladen werden (die Bindings lesen die Pref bei Dokumentanlage).
        /// Die Daten landen ohne weiteres Profil im temporaeren
        /// Servo-Datenverzeichnis.
        /// </summary>
        public static bool IndexedDbEnabled
        {
            get => _indexedDbEnabled;
            set
            {
                if (_indexedDbEnabled == value)
                {
                    return;
                }
                _indexedDbEnabled = value;
                NativeServo.servo_webview_set_indexeddb(value ? 1 : 0);
            }
        }

        private static bool _intersectionObserverEnabled;

        /// <summary>
        /// Prozessweiter Schalter fuer IntersectionObserver (Servo-Pref
        /// `dom_intersection_observer_enabled`; die Schnittstelle gibt es nur,
        /// wenn der Schalter an ist). Vor der ersten Control-Erzeugung gesetzt
        /// wirkt er beim Start, spaeter fuer neue Dokumente - bestehende
        /// Seiten muessen dafuer neu geladen werden (die Exposition der
        /// Schnittstelle wird bei Dokumentanlage geprueft).
        /// </summary>
        public static bool IntersectionObserverEnabled
        {
            get => _intersectionObserverEnabled;
            set
            {
                if (_intersectionObserverEnabled == value)
                {
                    return;
                }
                _intersectionObserverEnabled = value;
                NativeServo.servo_webview_set_intersection_observer(value ? 1 : 0);
            }
        }

        private static bool _cssAspectRatioEnabled;

        /// <summary>
        /// Prozessweiter Schalter fuer CSS `aspect-ratio` an nicht-ersetzten
        /// Boxen (Servo-Pref `layout_css_aspect_ratio_enabled`). Aus kollabieren
        /// Container-Hoehen aus `height:auto` + Verhaeltnis auf 0 — das
        /// ZDF-artige Muster `picture{aspect-ratio} &gt; img{position:absolute}`
        /// bleibt dann unsichtbar (P24). Vor der ersten Control-Erzeugung
        /// gesetzt wirkt er beim Start, spaeter fuer neue Dokumente; bestehende
        /// Seiten muessen dafuer neu geladen werden (das Layout liest die Pref
        /// bei der Berechnung).
        /// </summary>
        public static bool CssAspectRatioEnabled
        {
            get => _cssAspectRatioEnabled;
            set
            {
                if (_cssAspectRatioEnabled == value)
                {
                    return;
                }
                _cssAspectRatioEnabled = value;
                NativeServo.servo_webview_set_aspect_ratio(value ? 1 : 0);
            }
        }

        private static bool _cssHasSelectorEnabled;

        /// <summary>
        /// Prozessweiter Schalter fuer den CSS-Selector `:has()` (Stylos
        /// statische Pref `layout.css.has-selector.enabled`, von Servo nicht
        /// gebridged). Wirkt ab dem naechsten Selektor-Parse - fuer
        /// `querySelector` sofort, geladene Seiten brauchen fuer das ganze
        /// Seitenbild ein Neuladen.
        /// </summary>
        public static bool CssHasSelectorEnabled
        {
            get => _cssHasSelectorEnabled;
            set
            {
                if (_cssHasSelectorEnabled == value)
                {
                    return;
                }
                _cssHasSelectorEnabled = value;
                NativeServo.servo_webview_set_has_selector(value ? 1 : 0);
            }
        }

        private static bool _cssSvgPropertiesEnabled;

        /// <summary>
        /// Prozessweiter Schalter fuer Stylos SVG-Eigenschaften (Stylos
        /// statische Pref `layout.css.svg-properties.enabled`, von Servo
        /// nicht gebridged; in Gecko standardmaessig an). Schaltet neben den
        /// SVG-CSS-Eigenschaften vor allem die SVG-Werte von
        /// `pointer-events` an (`all`, `visible*`, `fill`, `stroke`): ohne
        /// sie erbt ein `pointer-events: all`-Knopf in einem
        /// `pointer-events: none`-Container dessen `none` und ist damit
        /// nicht trafbar — so bauen der ARD- und der tagesschau-Player
        /// ihre Bedienleiste. Wirkt ab dem naechsten Stylesheet-Parse;
        /// geladene Seiten dafuer neu laden.
        /// </summary>
        public static bool CssSvgPropertiesEnabled
        {
            get => _cssSvgPropertiesEnabled;
            set
            {
                if (_cssSvgPropertiesEnabled == value)
                {
                    return;
                }
                _cssSvgPropertiesEnabled = value;
                NativeServo.servo_webview_set_svg_properties(value ? 1 : 0);
            }
        }

        private static bool _svgSpriteInliningEnabled;

        private static bool _hlsFixEnabled;
        private static bool _zdfHlsEnabled;

        /// <summary>
        /// Prozessweiter Schalter fuer den SVG-Sprite-Polyfill (P23). Servo
        /// loest `&lt;use href="datei.svg#id"&gt;` nur auf Gleichdokument-Fragmente
        /// `#id` auf; externe Sprite-Ziele bleiben leer — deshalb fehlen auf
        /// Seiten wie zdf.de viele Icon-Buttons (Suche, Menue, Play). Der
        /// Schalter tragt ein UserScript ein, das solche (gleichurspruenglichen,
        /// http/https-)Referenzen aufloest: Sprite per `fetch` holen, das
        /// referenzierte Element in ein `&lt;defs&gt;` desselben Dokuments
        /// kopieren, href auf `#id` umschreiben — genau der Pfad, den Servo
        /// rendert. Der Stand zur Control-Erzeugung zaehlt; bestehende Controls
        /// aendern sich nicht, neue Dokumente der Control treffen das Skript.
        /// Grenzen: Cross-Origin-Sprites, Shadow-DOM, CSP-blockierte `fetch`.
        /// </summary>
        public static bool SvgSpriteInliningEnabled
        {
            get => _svgSpriteInliningEnabled;
            set
            {
                if (_svgSpriteInliningEnabled == value)
                {
                    return;
                }
                _svgSpriteInliningEnabled = value;
                NativeServo.servo_webview_set_svg_sprite(value ? 1 : 0);
            }
        }

        /// <summary>
        /// HLS-Playlist-Workaround (P25-Nachlese): Servos nativer HLS-Pfad
        /// (&lt;video src="*.m3u8"&gt; ueber GStreamer `hlsdemux`) scheitert an
        /// relativen Segment-Angaben, weil die Basis-URI der Playlist ueber die
        /// `servosrc://`-Bridge verlorengeht ("Invalid playlist"); absolute
        /// Playlists und progressive Dateien spielen dagegen (MSE/EME bleibt
        /// Grenze, siehe Doku). Der Schalter traegt ein UserScript ein, das
        /// `HTMLMediaElement.src` auf `.m3u8` faengt, die Playlist per `fetch`
        /// holt, alle URIs absolut macht und das Ergebnis als Blob unters
        /// Element legt. Der Stand zur Control-Erzeugung zaehlt; bestehende
        /// Controls aendern sich nicht, neue Dokumente der Control treffen das
        /// Skript. Grenzen: Live-Playlists werden nicht nachgeladen,
        /// MediaSource-basierte Player (hls.js-artig) bleiben unberuehrt.
        /// Default: aus.
        /// </summary>
        public static bool HlsPlaylistFixEnabled
        {
            get => _hlsFixEnabled;
            set
            {
                if (_hlsFixEnabled == value)
                {
                    return;
                }
                _hlsFixEnabled = value;
                NativeServo.servo_webview_set_hls_fix(value ? 1 : 0);
            }
        }

        /// <summary>
        /// ZDF-HLS-Fallback (P26): Die ZDFmediathek startet ihren NGPlayer
        /// nicht, weil der MediaSource (MSE) braucht (Grenze, siehe P25), und
        /// legt dabei in Servo gar kein video-Element an — der Play-Button
        /// bleibt wirkungslos. Dieselben Beiträge bietet die Seite aber nativ
        /// an: im serverseitig gerenderten ld+json steht ein oeffentlich
        /// zugaengliches master.m3u8 (MPEG-TS, H.264/AAC, ohne DRM; URIs
        /// durchgehend absolut, der HLS-Fix ist also nicht noetig). Das
        /// UserScript auf *.zdf.de/*.zdfmedia.de uebernimmt ein sichtbares,
        /// leeres &lt;video&gt;; legt die Seite keins an, erscheint nach vier
        /// Sekunden ein eigenes video-Element mit controls als festes Overlay
        /// oben am Fensterrand (per x-Knopf ausblendbar; play-Versuch,
        /// gemutete Zweit-Runde bei Autoplay-Block). Grenzen: nur ZDF-Hosts,
        /// hoechstens ein Video pro Dokument, Live und Auth-/EME-pflichtige
        /// Inhalte bleiben zu. Default: aus.
        /// </summary>
        public static bool ZdfHlsFallbackEnabled
        {
            get => _zdfHlsEnabled;
            set
            {
                if (_zdfHlsEnabled == value)
                {
                    return;
                }
                _zdfHlsEnabled = value;
                NativeServo.servo_webview_set_zdf_hls(value ? 1 : 0);
            }
        }

        private static bool _devToolsServerEnabled;

        /// <summary>
        /// Komfortschalter fuer den eingebauten DevTools-Server (P31-Nachtrag):
        /// <c>true</c> setzt die Servo-Pref <c>devtools_server_enabled</c> und
        /// erlaubt prozessweit externe Verbindungen — ein Firefox kann sich
        /// danach ueber <c>about:debugging</c> (Netzwerk-Adresse) auf
        /// <c>localhost:DevToolsPort</c> verbinden (Port-Default 7000, ueber die
        /// Servo-Pref <c>devtools_server_listen_address</c> aenderbar). Wie alle
        /// Pref-Schalter vor der ersten Control-Erzeugung zu setzen: Servo
        /// startet den Server beim Kernel-Start, spaeter wirkt der Schalter auf
        /// den Start nicht mehr (ob er wirklich lauscht, zeigt
        /// <see cref="DevToolsPort"/> &gt; 0). Wer den Server abweisend starten
        /// will, setzt danach <see cref="DevToolsConnectionsAllowed"/> wieder auf
        /// <c>false</c> — zuletzt gesetzt gewinnt. Entspricht im Beispiel dem
        /// Umgebungs­schalter <c>SERVO_DEVTOOLS=1</c>.
        /// </summary>
        public static bool DevToolsServerEnabled
        {
            get => _devToolsServerEnabled;
            set
            {
                if (_devToolsServerEnabled == value)
                {
                    return;
                }
                _devToolsServerEnabled = value;
                SetPreference("devtools_server_enabled", value);
                DevToolsConnectionsAllowed = value;
            }
        }

        private static bool _devToolsConnectionsAllowed;

        /// <summary>
        /// Erlaubt prozessweit externe Verbindungen zum eingebauten DevTools-
        /// Server (P31). Default aus = abweisen: Der Server fuehrt auf Verlangen
        /// beliebigen JS-Code in allen Seiten aus — an lassen deshalb nur mit
        /// vertrauenswürdigen Lokalprozessen. Der Server selbst lauscht nur, wenn
        /// die Servo-Pref <c>devtools_server_enabled</c> vor der ersten
        /// Control-Erzeugung gesetzt wurde (<see cref="SetPreference(string, bool)"/>
        /// oder SERVO_PREF); bei erlaubten Verbindungen erreicht Firefox-DevTools
        /// ihn dann auf <c>localhost:DevToolsPort</c>.
        /// </summary>
        public static bool DevToolsConnectionsAllowed
        {
            get => _devToolsConnectionsAllowed;
            set
            {
                if (_devToolsConnectionsAllowed == value)
                {
                    return;
                }
                _devToolsConnectionsAllowed = value;
                NativeServo.servo_webview_set_devtools_connections_allowed(value ? 1 : 0);
            }
        }

        /// <summary>
        /// Port des laufenden DevTools-Servers (P31; 0 = nicht gestartet oder
        /// noch nicht lauschend — der Kern meldet ihn asynchron, also erst kurz
        /// nach dem Start zuverlaessig != 0). Voraussetzung ist der Cargo-Feature
        /// "devtools" der DLL (im Release-Bau an) plus die Pref
        /// <c>devtools_server_enabled</c>; siehe <see cref="DevToolsConnectionsAllowed"/>.
        /// </summary>
        public static int DevToolsPort => (int)NativeServo.servo_webview_devtools_port();

        /// <summary>
        /// Generisches prozessweites Pref-Schalten (P17): Servos Preferences-
        /// Feld namentlich setzen, z. B. "dom_web_animations_enabled" (NICHT
        /// der Punktstil der servoshell-CLI; stylo-statische Pref-Keys wie
        /// "layout.css.has-selector.enabled" sind keine Felder und hier nicht
        /// erreichbar — dafuer existiert <see cref="CssHasSelectorEnabled"/>).
        /// Timing wie bei <see cref="IndexedDbEnabled"/>: vor der ersten
        /// Control-Erzeugung gesetzt wirkt der Wert ueber die
        /// Builder-Preferences beim Start, danach sofort fuer neue Dokumente.
        /// Ob eine so aktivierte API funktioniert, ist Servos
        /// "experimentell"-Urteil — das ist ein Hebel zum Experimentieren,
        /// keine Kompatibilitaetszusage. Rueckgabe true = OK; false bei
        /// unbekanntem Namen oder wenn der Wert nicht zum Feldtyp passt.
        /// </summary>
        public static bool SetPreference(string name, string value)
        {
            ArgumentNullException.ThrowIfNull(name);
            ArgumentNullException.ThrowIfNull(value);
            return NativeServo.servo_webview_set_pref(name, value) == 0;
        }

        /// Komfort-Überladung: kodiert als "true"/"false" (Bool-Prefs
        /// akzeptieren auch "1"/"0").
        public static bool SetPreference(string name, bool value) =>
            SetPreference(name, value ? "true" : "false");

        /// Komfort-Überladung für ganzzahlige Prefs; der Shim legt den Wert
        /// je nach Feldtyp als i64 oder u64 ab.
        public static bool SetPreference(string name, long value) =>
            SetPreference(name, value.ToString(System.Globalization.CultureInfo.InvariantCulture));

        /// Komfort-Überladung für reelle Prefs (f64-Felder; ganzzahlige Werte
        /// schreibt der Shim ebenfalls als Float).
        public static bool SetPreference(string name, double value) =>
            SetPreference(name, value.ToString("R", System.Globalization.CultureInfo.InvariantCulture));

        /// <summary>
        /// Liest den aktuellen Wert einer Servo-Pref als String (Feldname wie
        /// bei <see cref="SetPreference(string, string)"/>); null bei
        /// unbekanntem Namen oder nicht darstellbarem Werttyp (Array-Pref).
        /// </summary>
        public static string? GetPreference(string name)
        {
            ArgumentNullException.ThrowIfNull(name);
            return PrefRead((buffer, length) => NativeServo.servo_webview_get_pref(name, buffer, length));
        }

        /// <summary>
        /// Ist der Name ein Feld von Servos Preferences (also per
        /// <see cref="SetPreference(string, string)"/> schaltbar)?
        /// </summary>
        public static bool PreferenceExists(string name)
        {
            ArgumentNullException.ThrowIfNull(name);
            return NativeServo.servo_webview_pref_exists(name) != 0;
        }

        /// <summary>
        /// Anzahl der aufzählbaren Servo-Prefs (P28) — genau die Menge, die
        /// servoshells Config-Seite zeigt; aufgezählt wird ohne Servo, der
        /// Zähler wandert mit jedem Checkout von selbst (die Liste generiert
        /// Servos `#[derive(ServoPreferences)]` aus dem Struct). Stylos
        /// statische Prefs (P16/P20) sind keine Felder und fehlen hier wie
        /// dort. Zu jedem Index liefern <see cref="GetPreferenceName"/> und
        /// die drei Lese-APIs darunter Name, Typ, aktuellen Wert
        /// (<see cref="GetPreference"/> wie bisher) und Default.
        /// </summary>
        public static int PreferenceCount() => NativeServo.servo_webview_pref_count();

        /// <summary>
        /// Alle aufzählbaren Pref-Feldnamen in Struct-Reihenfolge (P28) —
        /// lazily, d. h. <c>Take(n)</c> liest nur die ersten n Namen.
        /// </summary>
        public static IEnumerable<string> PreferenceNames()
        {
            var count = PreferenceCount();
            for (int i = 0; i < count; i++)
            {
                var name = GetPreferenceName(i);
                if (name is null)
                {
                    yield break; // Die Static darf nicht mitten driften; Safety-net.
                }
                yield return name;
            }
        }

        /// <summary>
        /// Name des index-ten Pref-Felds (0-basiert, Reihenfolge wie im
        /// Struct — stabil innerhalb eines Checkouts, über Checkouts hinweg
        /// möglicherweise verschoben); null bei ungültigem Index.
        /// </summary>
        public static string? GetPreferenceName(int index) =>
            PrefRead((buffer, length) => NativeServo.servo_webview_pref_name(index, buffer, length));

        /// <summary>
        /// Feldtyp einer Pref als String, z. B. <c>bool</c>, <c>i64</c>,
        /// <c>u64</c>, <c>f64</c>, <c>alloc::string::String</c> (die eine
        /// Array-Pref heißt <c>[f64; 4]</c>) — dieselbe Darstellung, die
        /// <see cref="SetPreference(string, string)"/> intern parst; null bei
        /// unbekanntem Namen.
        /// </summary>
        public static string? GetPreferenceType(string name)
        {
            ArgumentNullException.ThrowIfNull(name);
            return PrefRead((buffer, length) => NativeServo.servo_webview_pref_type(name, buffer, length));
        }

        /// <summary>
        /// Default-Wert einer Pref als String (gleiche Formatierung wie
        /// <see cref="GetPreference"/>), gelesen aus `Preferences::default()`
        /// — unabhängig davon, was Schalter oder <see cref="SetPreference(string, string)"/>
        /// inzwischen geändert haben; null bei unbekanntem Namen oder bei der
        /// einen Array-Pref (`shell_background_color_rgba`, nicht
        /// darstellbar).
        /// </summary>
        public static string? GetPreferenceDefault(string name)
        {
            ArgumentNullException.ThrowIfNull(name);
            return PrefRead((buffer, length) => NativeServo.servo_webview_pref_default(name, buffer, length));
        }

        /// Pufferkonvention der Pref-Exporte: 1 KiP, ein Nachschlag mit
        /// 64 KiP bei rc==2; null außer bei rc==0.
        private static string? PrefRead(Func<byte[], int, int> call)
        {
            var buffer = new byte[1024];
            var rc = call(buffer, buffer.Length);
            if (rc == 2)
            {
                buffer = new byte[65536];
                rc = call(buffer, buffer.Length);
            }
            if (rc != 0)
            {
                return null;
            }
            int end = Array.IndexOf(buffer, (byte)0);
            return end < 0
                ? System.Text.Encoding.UTF8.GetString(buffer)
                : System.Text.Encoding.UTF8.GetString(buffer, 0, end);
        }

        private static string? _storageDirectory;
        // P36: die drei Opts-Nachbarn, dasselbe Prozess-einmal-Muster.
        private static string? _cacheDirectory;
        private static string? _certificatePath;
        private static string? _hostFile;

        /// <summary>
        /// Das persistente Speicherziel (Profil) des Prozesses — Servos
        /// `Opts.storage_directory`: IndexedDB, Web Storage, Caches und
        /// Cookies landen in diesem Verzeichnis und ueberleben dort den
        /// Prozessneustart (ohne Angabe ist es ein temporaeres
        /// Verzeichnis). Nur vor der ersten Control-Erzeugung wirksam —
        /// Servos Opts sind einmalig initialisiert; spaetere Aenderungen
        /// wirken erst im naechsten Prozess. Das Verzeichnis wird beim
        /// Setzen angelegt; absolute Pfade empfohlen.
        /// </summary>
        public static string? StorageDirectory
        {
            get => _storageDirectory;
            set
            {
                ArgumentNullException.ThrowIfNull(value);
                if (_storageDirectory == value)
                {
                    return;
                }
                TrySetStorageDirectory(value);
            }
        }

        /// <summary>
        /// Wie <see cref="StorageDirectory"/>, meldet aber zurueck, ob die
        /// Setzung wirksam wurde (false = ungueltiger Pfad oder Servo schon
        /// gebaut). Ein Leeren ist nicht vorgesehen — Servo-Opts sind
        /// prozesseinmalig.
        /// </summary>
        public static bool TrySetStorageDirectory(string path)
        {
            ArgumentNullException.ThrowIfNull(path);
            if (NativeServo.servo_webview_set_storage_dir(path) != 0)
            {
                return false;
            }
            _storageDirectory = path;
            return true;
        }

        /// <summary>
        /// Das Cache-Ziel des Prozesses — Servos `Opts.cache_directory` (P36):
        /// der HTTP-Disk-Cache landet hier statt in einem beim Beenden
        /// geloeschten temporaeren Verzeichnis (Cookies/IndexedDB bleiben
        /// bei <see cref="StorageDirectory"/>). Nur vor der ersten
        /// Control-Erzeugung wirksam; das Verzeichnis wird beim Setzen
        /// angelegt.
        /// </summary>
        public static string? CacheDirectory
        {
            get => _cacheDirectory;
            set
            {
                ArgumentNullException.ThrowIfNull(value);
                if (_cacheDirectory == value)
                {
                    return;
                }
                TrySetCacheDirectory(value);
            }
        }

        /// <summary>Wie <see cref="CacheDirectory"/>, meldet aber zurueck,
        /// ob die Setzung wirksam wurde.</summary>
        public static bool TrySetCacheDirectory(string path)
        {
            ArgumentNullException.ThrowIfNull(path);
            if (NativeServo.servo_webview_set_cache_dir(path) != 0)
            {
                return false;
            }
            _cacheDirectory = path;
            return true;
        }

        /// <summary>
        /// Eigener Root-Zertifikatsspeicher (PEM-Datei) — Servos
        /// `Opts.certificate_path` (P36), Erganzung zu den
        /// P19-Umgebungshebeln. Eine ungueltige Datei wuerde Servo
        /// stillschweigend ignorieren — beim Setzen prueft die Native-Seite
        /// immerhin auf Existenz. Nur vor der ersten Control-Erzeugung
        /// wirksam. `ignore_certificate_errors` ist bewusst nicht exponiert.
        /// </summary>
        public static string? CertificatePath
        {
            get => _certificatePath;
            set
            {
                ArgumentNullException.ThrowIfNull(value);
                if (_certificatePath == value)
                {
                    return;
                }
                TrySetCertificatePath(value);
            }
        }

        /// <summary>Wie <see cref="CertificatePath"/>, meldet aber zurueck,
        /// ob die Setzung wirksam wurde.</summary>
        public static bool TrySetCertificatePath(string path)
        {
            ArgumentNullException.ThrowIfNull(path);
            if (NativeServo.servo_webview_set_certificate_path(path) != 0)
            {
                return false;
            }
            _certificatePath = path;
            return true;
        }

        /// <summary>
        /// Eigene Namensauflösung (hosts-Datei) — Servos `Opts.host_file`
        /// (P36); wirkt wie eine hosts-Datei (`IP Name` pro Zeile) fuer neue
        /// Fahrten, z. B. fuer Werbeblock/Offline-Tests. Ignoriert wird das
        /// Feld, wenn die Umgebungsvariable `HOST_FILE` gesetzt ist (das
        /// prueft Servo, nicht der Shim). Nur vor der ersten
        /// Control-Erzeugung wirksam.
        /// </summary>
        public static string? HostFile
        {
            get => _hostFile;
            set
            {
                ArgumentNullException.ThrowIfNull(value);
                if (_hostFile == value)
                {
                    return;
                }
                TrySetHostFile(value);
            }
        }

        /// <summary>Wie <see cref="HostFile"/>, meldet aber zurueck, ob die
        /// Setzung wirksam wurde.</summary>
        public static bool TrySetHostFile(string path)
        {
            ArgumentNullException.ThrowIfNull(path);
            if (NativeServo.servo_webview_set_host_file(path) != 0)
            {
                return false;
            }
            _hostFile = path;
            return true;
        }

        private IntPtr _webView;
        private readonly System.Windows.Forms.Timer _pumpTimer;
        // Adaptiver Pump-Takt (P4): 16 ms, solange die Seite animiert oder kurz
        // nach Eingaben. Im Idle ist der Idle-Takt nur noch Sicherheitsnetz:
        // Servos EventLoopWaker meldet frische Arbeit per WM_APP (P29), der
        // Tick folgt dann sofort — das Netz darf dick sein.
        private const int FastPumpMs = 16;
        private const int SlowPumpMs = 250;
        private const int InputGraceMs = 1000;
        private long _lastInputTicks;
        private NativeScrollBar? _vScroll;
        private NativeScrollBar? _hScroll;
        // Kontextmenue/Status: Die Delegate muessen Lebenszeit haben (Funktionspointer im Shim).
        private NativeServo.ContextMenuCallback? _contextMenuCallback;
        private ContextMenuStrip? _contextMenu;
        private bool _contextMenuAnswered;
        private NativeServo.StatusCallback? _statusCallback;
        private NativeServo.ConsoleCallback? _consoleCallback;
        private NativeServo.FaviconCallback? _faviconCallback;
        private NativeServo.PageInfoCallback? _pageInfoCallback;
        private NativeServo.CloseCallback? _closeCallback;
        private NativeServo.FullscreenCallback? _fullscreenCallback;
        private NativeServo.NewWindowCallback? _newWindowCallback;
        // Navigation/Verlauf (P30): Delegate mit Lebenszeit + Button-Zustand.
        private NativeServo.HistoryCallback? _historyCallback;
        private NativeServo.TraversalCallback? _traversalCallback;
        private NativeServo.NavigationCallback? _navigationCallback;
        private NativeServo.UnloadCallback? _unloadCallback;
        // Embedder-Controls (P3): Dropdown/Tooltip/Dialog-Delegate + Zustand.
        private NativeServo.SelectCallback? _selectCallback;
        private NativeServo.TooltipCallback? _tooltipCallback;
        private NativeServo.DialogCallback? _dialogCallback;
        // JS-Auswertung (P11): Delegate mit Lebenszeit + offene Tasks pro Id.
        private NativeServo.EvalCallback? _evalCallback;
        private readonly Dictionary<ulong, TaskCompletionSource<ServoJsResult>> _pendingEvals = new();
        // Message-Kanal (P12): pollt die Seiten-Queue ueber die Auswertungs-
        // infrastruktur; nur einer gleichzeitig, nur waehrend das Event abonniert ist.
        private bool _messagePollPending;
        private const string WebMessageDrainScript =
            "window.chrome && window.chrome.webview ? window.chrome.webview.__drain() : null";
        private ToolStripDropDown? _selectPopup;
        private uint _selectId;
        private bool _selectAnswered;
        private readonly ToolTip _pageToolTip = new();
        // >0, waehrend eine modale ShowDialog-Schleife laeuft: der Timer feuert
        // darin weiter, pump darf dann nicht reentrant aufgerufen werden.
        private int _modalDepth;
        // Kind-Control aus einer Fenster-Anfrage (P14): baut beim Handle-Aufbau
        // keine eigene Top-Level-View, das Handle kommt per AcceptNewWindow.
        private readonly bool _deferInitialCreate;
        // Letzter Servo gemeldeter Fokus-Zustand (nur Uebergaben melden).
        private bool _focusNotified;
        // IME: laeuft gerade eine Komposition (dann keine KeyPress-Zeichen an
        // Servo — die Ergebnisse kommen als Update/Commit aus dem IME-Pfad).
        private bool _imeComposing;
        // Ein WM_CHAR direkt nach einem Kommit-Ergebnis unterdruecken (der IME
        // wiederholt das Ergebnis sonst als einzelne Tasten).
        private bool _imeSwallowChar;
        // Repeat-Bit des gerade abgearbeiteten WM_KEYDOWN (lParam Bit 30):
        // WinForms' KeyEventArgs kennt IsRepeat nicht, also hier abgreifen.
        private bool _keyDownRepeat;
        // Vollbild (P6): Zustand des Fensters vor dem Wechsel, damit Verlassen
        // (Esc/CSS-Seite) exakt wiederhergestellt wird; Control-steuernd.
        private bool _isFullScreen;
        private FormBorderStyle _savedBorderStyle = FormBorderStyle.Sizable;
        private FormWindowState _savedWindowState = FormWindowState.Normal;
        private Rectangle _savedBounds = Rectangle.Empty;
        private string? _url;
        private string? _pageTitle;
        // Seiten-Icon (P34): zuletzt gemeldetes RGBA-Bild; Besitz beim Control.
        private Bitmap? _favicon;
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

        /// <summary>
        /// Die Seite hat Vollbild verlangt (true) oder verlassen (false). Das
        /// Control blendet das Gastfenster selbst um (randlos, alter Zustand
        /// wird gemerkt); das Event informiert den Host nach dem Wechsel.
        /// Laeuft auf dem UI-Thread.
        /// </summary>
        public event Action<bool>? FullScreenToggled;

        /// <summary>
        /// Die Seite will ein neues Fenster oeffnen (`window.open`,
        /// `target=_blank`; P14). Laeuft **synchron mitten im Pump** — der
        /// Constellation blockiert bis zur Antwort, der Handler darf also nur
        /// Arbeiten ausfuehren, die nicht auf Servo-Ereignisse warten.
        /// Standardmaessig oeffnet das Control ein Popup-Fenster mit eigenem
        /// <see cref="ServoWebViewControl"/>; <see cref="ServoNewWindowEventArgs.Cancel"/>
        /// unterdrueckt es (`window.open()` ergibt dann `null`), mit
        /// <see cref="ServoNewWindowEventArgs.Handled"/> +
        /// <see cref="AcceptNewWindow"/> bindet der Host das Kind selbst ein.
        /// Eine Ziel-URL liefert Servo bei der Anfrage nicht — sie erscheint
        /// spaeter ueber <see cref="PageInfoChanged"/> des Kind-Controls.
        /// </summary>
        public event EventHandler<ServoNewWindowEventArgs>? NewWindowRequested;

        /// <summary>
        /// Die Seite hat <c>window.chrome.webview.postMessage</c> aufgerufen
        /// (WebView2-artig, P12). Der Body traegt die Nachricht als JSON -
        /// Seiteninhalt, also niemals vertrauenswuerdig behandeln. Laeuft auf
        /// dem UI-Thread. Solange niemand abonniert ist, pollt das Control die
        /// Seiten-Queue nicht.
        /// </summary>
        public event Action<ServoWebMessageEventArgs>? WebMessageReceived;

        /// <summary>
        /// Der Host wurde per F12 oder Strg+Umschalt+I nach einem
        /// Entwickler-Werkzeug gefragt (P13). Laeuft auf dem UI-Thread. Mit
        /// Abonnent bekommen die Tasten die Seite nicht (kein KeyDown/KeyUp);
        /// ohne Abonnent laufen sie normal durch, falls die Seite F12 selbst
        /// belegt. Das Control oeffnet selbst kein Fenster - das entscheidet
        /// der Host, z. B. mit <see cref="ServoDevTools.Toggle"/>.
        /// </summary>
        public event Action? DevToolsRequested;

        /// <summary>
        /// Die Seite hat in die Konsole geschrieben (P31): feuert fuer jede
        /// <c>console.*</c>-Ausgabe und fuer Kern-Fehlermeldungen (uncaught
        /// exception, unhandled rejection — der Kern meldet sie als Level
        /// Error). Laeuft auf dem UI-Thread (im Pump); <c>level</c> folgt
        /// Servos ConsoleLogLevel-Reihenfolge: 0 Log, 1 Debug, 2 Info, 3 Warn,
        /// 4 Error, 5 Trace, 6 Dir, 7 Table; <c>message</c> ist vorformatiert.
        /// Seit P31 der native Weg — P13 brauchte dafuer ein UserScript.
        /// </summary>
        public event Action<int, string>? ConsoleMessage;

        /// <summary>
        /// Kernel-Fehler (P31, <b>prozessweit</b> — an kein Control gebunden,
        /// deshalb statisch): <c>code</c> 0 = Verbindung zum Backend verloren
        /// (endgueltig), 1 = DevTools-Server konnte nicht starten, 2 = Antwort
        /// an Servo nicht zustellbar; <c>message</c> = Beschreibung. Der Kern
        /// meldet ueber <c>ServoDelegate::notify_error</c> moeglichst aus
        /// einem beliebigen Servo-Thread — die Bibliothek huepft, wenn moeglich,
        /// in den UI-Thread des zuletzt erzeugten Controls; ist keines live,
        /// feuert das Event auf dem Melde-Thread (Handler muss threadfest sein).
        /// </summary>
        public static event Action<int, string>? KernelError;

        // Kernel-Fehler-Haken (P31): ein prozessweiter Delegate (Lebenszeit!)
        // plus das jeweils letzte lebende Control als Hop-Ziel.
        private static NativeServo.ErrorCallback? _kernelErrorCallback;
        private static readonly object KernelErrorGate = new();
        private static WeakReference<ServoWebViewControl>? _kernelErrorTarget;

        /// <summary>
        /// Das Seiten-Icon (Favicon) hat sich geändert (P34). Laeuft auf dem
        /// UI-Thread; <see cref="Favicon"/> enthaelt dann das neue Bild (RGBA32,
        /// kann null sein, wenn die Seite kein Icon liefert). Der Host kann
        /// daraus z. B. das Fenster-Icon bauen.
        /// </summary>
        public event Action? FaviconChanged;

        /// <summary>Seiten-Icon der aktuell geladenen Seite (null = keins; P34).</summary>
        public Bitmap? Favicon => _favicon;

        /// <summary>
        /// Die Verlauf-Verfügbarkeit hat sich geändert (P30): <see cref="CanGoBack"/>
        /// und <see cref="CanGoForward"/> neu abfragen (Button-Zustände). Läuft
        /// auf dem UI-Thread.
        /// </summary>
        public event Action? HistoryChanged;

        /// <summary>
        /// Eine abgeschlossene Geschichts-Fahrt (zurück/vor, P30). Zieleinlage
        /// meldet <see cref="PageInfoChanged"/> separat. Läuft auf dem UI-Thread.
        /// </summary>
        public event Action? TraversalCompleted;

        /// <summary>
        /// Die Seite will navigieren (P30, WebView2-Vorbild): im Handler
        /// <see cref="ServoNavigationEventArgs.Cancel"/> = true setzen, um die
        /// Fahrt zu verhindern. Läuft synchron auf dem UI-Thread (Servo wartet
        /// währenddessen); keine schweren Arbeiten im Handler.
        /// </summary>
        public event EventHandler<ServoNavigationEventArgs>? NavigationStarting;

        /// <summary>
        /// Ein Dokument soll entladen werden (Neuladen, Fortbewegung,
        /// Schließen; P30): <see cref="ServoUnloadEventArgs.Cancel"/> = true
        /// verhindert die Entladung. Läuft synchron auf dem UI-Thread.
        /// </summary>
        public event EventHandler<ServoUnloadEventArgs>? Unload;

        /// <summary>Args für <see cref="NavigationStarting"/> (P30).</summary>
        public sealed class ServoNavigationEventArgs : EventArgs
        {
            /// <summary>Ziel-URL der geplanten Fahrt.</summary>
            public required string Url { get; init; }

            /// <summary>true = die Navigation unterdrücken.</summary>
            public bool Cancel { get; set; }
        }

        /// <summary>Args für <see cref="Unload"/> (P30).</summary>
        public sealed class ServoUnloadEventArgs : EventArgs
        {
            /// <summary>true = das Entladen verhindern.</summary>
            public bool Cancel { get; set; }
        }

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

        /// <summary>Handler-Signatur fuer <see cref="PageInfoChanged"/> (Gesamtstand der Seiten-Metadaten).</summary>
        public delegate void PageInfoChangedEventHandler(
            object? sender, PageInfoChangedEventArgs e);

        /// <summary>Args fuer <see cref="NewWindowRequested"/> (P14).</summary>
        public sealed class ServoNewWindowEventArgs : EventArgs
        {
            /// <summary>
            /// true = Fenster unterdruecken (die Seite erhaelt von
            /// <c>window.open()</c> <c>null</c>, ein Target-Leer-Link oeffnet
            /// nichts); auf die Anfrage folgt nichts mehr.
            /// </summary>
            public bool Cancel { get; set; }

            /// <summary>
            /// true = der Host uebernimmt die Anfrage selbst (per
            /// <see cref="AcceptNewWindow"/> im Handler); ohne das Oeffnen
            /// uebernimmt das Control das Standard-Popup.
            /// </summary>
            public bool Handled { get; set; }
        }

        /// <summary>Erzeugt die View; Servo laeuft erst, sobald ein Handle existiert (ab dem ersten Sichtbarwerden).</summary>
        public ServoWebViewControl()
        {
            // Tastatur/Fokus landen direkt beim Control (nicht beim Parent-Form).
            TabStop = true;
            _pumpTimer = new System.Windows.Forms.Timer { Interval = FastPumpMs };
            _pumpTimer.Tick += PumpTick;
        }

        private ServoWebViewControl(bool deferInitialCreate) : this()
        {
            _deferInitialCreate = deferInitialCreate;
        }

        /// <summary>
        /// Erzeugt ein Control, das beim Handle-Aufbau keine eigene View
        /// bindet, sondern eine Fenster-Anfrage (P14) mit
        /// <see cref="AcceptNewWindow"/> annehmen kann — nur sinnvoll inner-
        /// halb von <see cref="NewWindowRequested"/>. Ein so erzeugtes Control
        /// uebersteht kein Handle-Neubauen (WinForms-Handle-Neuerzeugung
        /// trifft nur Top-Level-Views).
        /// </summary>
        public static ServoWebViewControl CreateForNewWindow() => new(deferInitialCreate: true);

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
        // Navigation und Verlauf (P30)
        // -------------------------------------------------------------------

        /// <summary>
        /// True, wenn die Seite einen Schritt zurueck kann (Button-Zustand).
        /// Aenderungen meldet <see cref="HistoryChanged"/>.
        /// </summary>
        public bool CanGoBack => IsReady ? NativeServo.servo_webview_can_go_back(_webView) == 1 : false;

        /// <summary>True, wenn die Seite einen Schritt vor kann (siehe <see cref="CanGoBack"/>).</summary>
        public bool CanGoForward => IsReady ? NativeServo.servo_webview_can_go_forward(_webView) == 1 : false;

        /// <summary>Einen Schritt zurueck; false = nichts moeglich. Abschluss meldet <see cref="TraversalCompleted"/>.</summary>
        public bool GoBack() => IsReady && NativeServo.servo_webview_go_back(_webView) == 0;

        /// <summary>Einen Schritt vor (wie <see cref="GoBack"/>).</summary>
        public bool GoForward() => IsReady && NativeServo.servo_webview_go_forward(_webView) == 0;

        /// <summary>
        /// Die aktuelle Seite neu laden (wie F5).
        /// </summary>
        public bool Reload() => IsReady && NativeServo.servo_webview_reload(_webView) == 0;

        /// <summary>
        /// Bricht eine laufende Fahrt ab (Gegenstueck zum seiteanen
        /// <c>window.stop()</c>; P40). Der Abschluss meldet sich ueber
        /// <see cref="PageInfoChanged"/> mit Ladestatus 3 (Stopped).
        /// Rueckgabe false = WebView nicht bereit oder Fehler.
        /// </summary>
        public bool Stop() => IsReady && NativeServo.servo_webview_stop(_webView) == 0;

        // -------------------------------------------------------------------
        // Lifecycle (handle-fest: uebersteht Handle-Neuerzeugung durch WinForms)
        // -------------------------------------------------------------------

        /// <summary>Startet die WebView auf dem neuen HWND und den Pump-Timer.</summary>
        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            if (!_deferInitialCreate)
            {
                CreateWebView();
            }
            _pumpTimer.Start();
        }

        /// <summary>Baut die WebView ab, bevor WinForms das Handle zerstoert (Kindfenster sterben mit).</summary>
        protected override void OnHandleDestroyed(EventArgs e)
        {
            // Vor dem base-Aufruf: mit dem Handle sterben auch die Kindfenster
            // (Scrollbars) und Servo verliert sein Surface.
            _pumpTimer.Stop();
            DestroyWebView();
            base.OnHandleDestroyed(e);
        }

        /// <summary>Stoppt den Pump und gibt WebView samt Kindfenstern frei (idempotent ueber den base-Aufruf).</summary>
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

        /// <summary>
        /// Zahl der im Prozess lebenden WebView-Handles (Top-Level und Kind-
        /// Views). Bei 0 gibt der Shim nach dem letzten Destroy seinen Anker
        /// auf die geteilte Servo-Instanz frei, damit Servos Threads vor dem
        /// Prozess-Exit sauber beendet werden (sonst haengt ExitProcess in der
        /// DLL-Abmeldung fest — Haengsleichen im Taskmanager).
        /// Nur vom UI-Thread manipuliert.
        /// </summary>
        private static int _liveHandles;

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

            _liveHandles++;
            WireWebView();
        }

        /// <summary>
        /// Gemeinsame Verdrahtung auf einem frischen Handle — Top-Level-View
        /// (nach <c>create</c>) und Kind-View einer Fenster-Anfrage (nach
        /// <c>accept_new_window</c>, P14) nutzen denselben Pfad.
        /// </summary>
        private void WireWebView()
        {
            // Vor der Erzeugung gesetzte MIME-Schalter (P21) auf das frische
            // Handle anwenden (Default ist an/an, dann sind die Aufrufe folgenlos).
            NativeServo.servo_webview_set_mime_retype(_webView, _mimeRetypeEnabled ? 1 : 0);
            NativeServo.servo_webview_set_mime_defaults(_webView, _mimeDefaultsEnabled ? 1 : 0);
            // Dasselbe Muster für die P32-Schalter (Defaults an/aus, dann folgenlos).
            NativeServo.servo_webview_set_javascript_enabled(_webView, _isJavaScriptEnabled ? 1 : 0);
            NativeServo.servo_webview_set_scripts_blocked(_webView, _scriptsBlocked ? 1 : 0);

            // Servo malt selbst keine Scrollbars -> native Win32-Scrollbars als
            // Overlay rechts/unten im Control; Metrik per JS aus dem Dokument.
            CreateScrollbars();

            // Hatte das Control schon vor dem Anlegen des WebViews Fokus, ist die
            // Botschaft damals ins Leere gegangen — Zustand jetzt nachtragen.
            _focusNotified = Focused;
            if (Focused)
            {
                NativeServo.servo_webview_set_focused(_webView, 1);
            }

            // Kontextmenue (Rechtsklick): Servo liefert die Eintraege, wir zeigen
            // sie als moduslose ContextMenuStrip und antworten mit der Auswahl.
            _contextMenuCallback = OnContextMenuRequested;
            NativeServo.servo_webview_set_context_menu_callback(_webView, _contextMenuCallback, IntPtr.Zero);

            // Link-Hover: Servo meldet das Link-Ziel als Status-Text (und null beim
            // Verlassen); ueber das Event LinkHovered an den Host.
            _statusCallback = OnStatusText;
            NativeServo.servo_webview_set_status_callback(_webView, _statusCallback, IntPtr.Zero);

            // Seiten-Icon (P34): dekodiertes RGBA-Bild, wenn Servo eines fand.
            _faviconCallback = OnFaviconChanged;
            NativeServo.servo_webview_set_favicon_callback(_webView, _faviconCallback, IntPtr.Zero);

            // Konsole nativ (P31): Seiten-Ausgaben und Kern-Fehlermeldungen als Event.
            _consoleCallback = OnConsoleMessage;
            NativeServo.servo_webview_set_console_callback(_webView, _consoleCallback, IntPtr.Zero);

            // Kernel-Fehler (P31): prozessweiter Haken, genau einmal; dieses
            // Control ist fortan das Hop-Ziel fuer den UI-Thread.
            EnsureKernelErrorHook();
            _kernelErrorTarget = new WeakReference<ServoWebViewControl>(this);

            // Seiten-Metadaten (URL/Titel/Ladestatus) + close/crash als Events.
            _pageInfoCallback = OnPageInfo;
            NativeServo.servo_webview_set_page_info_callback(_webView, _pageInfoCallback, IntPtr.Zero);
            _closeCallback = OnPageClosed;
            NativeServo.servo_webview_set_close_callback(_webView, _closeCallback, IntPtr.Zero);

            // Vollbild-Wechsel der Seite: Control blendet das Fenster um.
            _fullscreenCallback = OnFullscreenChanged;
            NativeServo.servo_webview_set_fullscreen_callback(_webView, _fullscreenCallback, IntPtr.Zero);

            // Neues Fenster (window.open/_blank): synchrones Event, das im
            // Callback-Fenster eine Anfrage annehmen oder verfallen lassen kann (P14).
            _newWindowCallback = OnNewWindowRequested;
            NativeServo.servo_webview_set_new_window_callback(_webView, _newWindowCallback, IntPtr.Zero);

            // Navigation und Verlauf (P30): Button-Zustaende, Fahrten-Ende,
            // abbrechbare Navigations- und Unload-Anfragen.
            _historyCallback = OnHistoryChanged;
            NativeServo.servo_webview_set_history_callback(_webView, _historyCallback, IntPtr.Zero);
            _traversalCallback = OnTraversalComplete;
            NativeServo.servo_webview_set_traversal_callback(_webView, _traversalCallback, IntPtr.Zero);
            _navigationCallback = OnNavigationRequested;
            NativeServo.servo_webview_set_navigation_callback(_webView, _navigationCallback, IntPtr.Zero);
            _unloadCallback = OnUnloadRequested;
            NativeServo.servo_webview_set_unload_callback(_webView, _unloadCallback, IntPtr.Zero);

            // Embedder-Controls: <select>-Dropdowns, HTML-Tooltips, JS-Dialoge.
            _selectCallback = OnSelectRequested;
            NativeServo.servo_webview_set_select_callback(_webView, _selectCallback, IntPtr.Zero);
            _tooltipCallback = OnTooltip;
            NativeServo.servo_webview_set_tooltip_callback(_webView, _tooltipCallback, IntPtr.Zero);
            _dialogCallback = OnDialogRequested;
            NativeServo.servo_webview_set_dialog_callback(_webView, _dialogCallback, IntPtr.Zero);

            // JS-Auswertung vom Host: Ergebnis-Callback laeuft im pump (P11).
            _evalCallback = OnEvalResult;
            NativeServo.servo_webview_set_eval_callback(_webView, _evalCallback, IntPtr.Zero);
        }

        private void DestroyWebView()
        {
            if (!HasWebView)
            {
                return;
            }
            // Scrollbars zuerst: nach Destroy antwortet der Shim nicht mehr sauber.
            CloseContextMenu();
            CloseSelectPopup(answerServo: false);
            _pageToolTip.Hide(this);
            DisposeScrollbars();
            NativeServo.servo_webview_set_status_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_favicon_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_page_info_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_close_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_fullscreen_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_new_window_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_history_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_traversal_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_navigation_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_unload_callback(_webView, null, IntPtr.Zero);
            // Noch im Vollbild zerstört? Fenster vorher zuruecksetzen.
            if (_isFullScreen)
            {
                SetFullScreen(false);
            }
            NativeServo.servo_webview_set_select_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_tooltip_callback(_webView, null, IntPtr.Zero);
            NativeServo.servo_webview_set_dialog_callback(_webView, null, IntPtr.Zero);
            // JS-Auswertung: abmelden (nachlaufende Ergebnisse verwirft der Shim)
            // und offene Tasks abbrechen, bevor das Handle unter ihnen weggeht.
            NativeServo.servo_webview_set_eval_callback(_webView, null, IntPtr.Zero);
            foreach (var pending in _pendingEvals.Values)
            {
                pending.TrySetCanceled();
            }
            _pendingEvals.Clear();
            NativeServo.servo_webview_destroy(_webView);
            _webView = IntPtr.Zero;
            if (_liveHandles > 0)
            {
                _liveHandles--;
            }
            if (_liveHandles == 0)
            {
                // Letztes Handle weg: Shim-Anker freigeben, Servo laeuft damit
                // seinen Exit-Handshake aus, bevor der Prozess ExitProcess
                // erreicht (verhindert die Haengsleichen im Taskmanager).
                NativeServo.servo_webview_shutdown();
            }
            _lastCursorCode = int.MinValue;
            _zoomStep = 0;
            _pageTitle = null;
            _loadingState = 0;
            _favicon?.Dispose();
            _favicon = null;
        }

        private void PumpTick(object? sender, EventArgs e)
        {
            // In einer modalen ShowDialog-Schleife feuert der Timer weiter; ein
            // reentrantes pump wuerde Servos Eventloop-Wiederbetreten riskieren.
            if (_modalDepth > 0)
            {
                return;
            }
            if (HasWebView)
            {
                NativeServo.servo_webview_pump(_webView);
                UpdateScrollbars();
                UpdateCursor();
                PollWebMessages();
                // Takt neu bewerten: animiert die Seite, oder war kurz vorher
                // Eingabe? Sonst auf Idle-Drossel gehen.
                bool fast = NativeServo.servo_webview_animating(_webView) != 0 ||
                    Environment.TickCount64 - _lastInputTicks < InputGraceMs;
                int want = fast ? FastPumpMs : SlowPumpMs;
                if (_pumpTimer.Interval != want)
                {
                    _pumpTimer.Interval = want;
                }
            }
        }

        /// <summary>Eingabe ist gekommen: zurueck auf schnellen Takt (der naechste
        /// Idle-Tick in PumpTick drosselt wieder, wenn nichts mehr animiert).</summary>
        private void MarkInput()
        {
            _lastInputTicks = Environment.TickCount64;
            if (_pumpTimer.Interval != FastPumpMs)
            {
                _pumpTimer.Interval = FastPumpMs;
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
                MarkInput();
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
        // Embedder-Controls: <select>-Dropdown, HTML-Tooltip, JS-Dialog
        // -------------------------------------------------------------------

        /// <summary>Eine Zeile des offenen Dropdowns (aus dem Callback kopiert).</summary>
        private sealed record SelectRow(uint Id, bool Group, bool Enabled, string Label);

        private List<SelectRow> _selectRows = new();
        private HashSet<uint> _selectPicked = new();
        private bool _selectMultiple;

        /// <summary>
        /// Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf: count == 0 mit
        /// options == null ist die Schliess-Meldung Servos, sonst wird ein
        /// randloser OwnerDraw-ListBox in einem moduslosen Popup gezeigt. Das
        /// Show wird per BeginInvoke hinter den laufenden Eingabe-Event
        /// geschoben (Muster wie beim Kontextmenue).
        /// </summary>
        private void OnSelectRequested(
            IntPtr userData, uint controlId, IntPtr options, uint count,
            byte allowMultiple, int x, int y, int w, int h)
        {
            try
            {
                CloseSelectPopup(answerServo: false);
                if (count == 0 || options == IntPtr.Zero || !HasWebView)
                {
                    return; // Servo hat das Dropdown selbst geschlossen.
                }
                _selectId = controlId;
                _selectMultiple = allowMultiple != 0;
                _selectRows = new List<SelectRow>((int)count);
                _selectPicked = new HashSet<uint>();
                int stride = Marshal.SizeOf<NativeServo.SelectOption>();
                for (uint i = 0; i < count; i++)
                {
                    var row = Marshal.PtrToStructure<NativeServo.SelectOption>(options + (int)i * stride);
                    string label = row.Label != IntPtr.Zero
                        ? Marshal.PtrToStringUTF8(row.Label) ?? string.Empty
                        : string.Empty;
                    _selectRows.Add(new SelectRow(row.OptionId, row.IsGroup != 0, row.IsEnabled != 0, label));
                    if (row.IsSelected != 0)
                    {
                        _selectPicked.Add(row.OptionId);
                    }
                }

                int itemHeight = Math.Max(14, 18 * DeviceDpi / 96);
                var list = new ListBox
                {
                    DrawMode = DrawMode.OwnerDrawFixed,
                    BorderStyle = BorderStyle.None,
                    ItemHeight = itemHeight,
                    IntegralHeight = false,
                };
                int widest = 0;
                foreach (var row in _selectRows)
                {
                    list.Items.Add(row.Label);
                    widest = Math.Max(widest, TextRenderer.MeasureText(row.Label, list.Font).Width);
                }
                list.Width = Math.Max(w, widest) + 8 + SystemInformation.VerticalScrollBarWidth;
                list.Height = Math.Min(_selectRows.Count, 20) * itemHeight + 4;
                // Cursoranker: erste wählbare Zeile, sonst erste Zeile.
                list.SelectedIndex = _selectRows.FindIndex(
                    r => r.Enabled && !r.Group && (_selectMultiple || _selectPicked.Contains(r.Id)));
                if (list.SelectedIndex < 0)
                {
                    list.SelectedIndex = 0;
                }
                list.DrawItem += SelectPopup_DrawItem;
                list.MouseUp += SelectPopup_MouseUp;
                list.MouseDoubleClick += SelectPopup_Commit_Click;
                list.KeyDown += SelectPopup_KeyDown;

                var host = new ToolStripControlHost(list)
                {
                    AutoSize = false,
                    Margin = new Padding(0),
                    Padding = new Padding(0),
                    Size = new Size(list.Width, list.Height),
                };
                var popup = new ToolStripDropDown { Padding = new Padding(1), Margin = new Padding(0) };
                popup.Items.Add(host);
                popup.Closed += SelectPopup_Closed;
                _selectAnswered = false;
                _selectPopup = popup;
                // x/y/w/h sind Geraete-Pixel relativ zum Control-Client.
                Point screen = PointToScreen(new Point(x, y));
                BeginInvoke(new Action(() =>
                {
                    if (_selectPopup != popup || popup.IsDisposed)
                    {
                        return;
                    }
                    popup.Show(screen);
                    // Innerhalb des Controls halten (Liste kann ueber den Rand
                    // des Elements hinausreichen).
                    var cs = RectangleToScreen(ClientRectangle);
                    var b = popup.Bounds;
                    int sx = b.X, sy = b.Y;
                    if (b.Right > cs.Right)
                    {
                        sx = Math.Max(cs.Left, cs.Right - b.Width);
                    }
                    if (b.Bottom > cs.Bottom)
                    {
                        sy = Math.Max(cs.Top, screen.Y - b.Height);
                    }
                    if (sx != b.X || sy != b.Y)
                    {
                        popup.Location = new Point(sx, sy);
                    }
                    list.Focus();
                }));
            }
            catch (Exception)
            {
                _selectPopup = null;
            }
        }

        private void SelectPopup_DrawItem(object? sender, DrawItemEventArgs e)
        {
            if (sender is not ListBox list || e.Index < 0 || e.Index >= _selectRows.Count)
            {
                return;
            }
            var row = _selectRows[e.Index];
            bool focused = list.Focused && e.Index == list.SelectedIndex;
            bool picked = row.Enabled && !row.Group && _selectPicked.Contains(row.Id);
            Color back = row.Group ? SystemColors.Control
                : focused || picked ? SystemColors.Highlight
                : SystemColors.Window;
            Color fore = row.Group || !row.Enabled ? SystemColors.GrayText
                : focused || picked ? SystemColors.HighlightText
                : SystemColors.WindowText;
            using (var brush = new SolidBrush(back))
            {
                e.Graphics.FillRectangle(brush, e.Bounds);
            }
            var font = row.Group ? new Font(list.Font, FontStyle.Bold) : list.Font;
            var bounds = new Rectangle(e.Bounds.X + 4, e.Bounds.Y, Math.Max(0, e.Bounds.Width - 8), e.Bounds.Height);
            TextRenderer.DrawText(e.Graphics, row.Label, font, bounds, fore, back,
                TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis);
            if (row.Group)
            {
                font.Dispose();
            }
            if (focused)
            {
                ControlPaint.DrawFocusRectangle(e.Graphics, e.Bounds);
            }
        }

        private void SelectPopup_MouseUp(object? sender, MouseEventArgs e)
        {
            if (sender is not ListBox list)
            {
                return;
            }
            int index = list.IndexFromPoint(e.Location);
            if (index < 0 || index >= _selectRows.Count)
            {
                return;
            }
            var row = _selectRows[index];
            if (row.Group || !row.Enabled)
            {
                return;
            }
            if (_selectMultiple)
            {
                // Klick schaltet um; beantwortet wird erst bei Commit
                // (Doppelklick/Enter) — Klick aussen = Auswahl unveraendert.
                if (!_selectPicked.Remove(row.Id))
                {
                    _selectPicked.Add(row.Id);
                }
                list.SelectedIndex = index;
                list.Invalidate();
            }
            else
            {
                AnswerSelect(new[] { row.Id });
                CloseSelectPopup(answerServo: false);
            }
        }

        private void SelectPopup_Commit_Click(object? sender, EventArgs e)
        {
            if (_selectMultiple)
            {
                CommitSelect();
            }
        }

        private void SelectPopup_KeyDown(object? sender, KeyEventArgs e)
        {
            if (e.KeyCode != Keys.Enter || sender is not ListBox list)
            {
                return;
            }
            e.Handled = e.SuppressKeyPress = true;
            if (_selectMultiple)
            {
                CommitSelect();
            }
            else if (list.SelectedIndex >= 0 && list.SelectedIndex < _selectRows.Count
                && _selectRows[list.SelectedIndex] is { Group: false, Enabled: true } hit)
            {
                AnswerSelect(new[] { hit.Id });
                CloseSelectPopup(answerServo: false);
            }
        }

        private void CommitSelect()
        {
            var ids = _selectRows
                .Where(r => r.Enabled && !r.Group && _selectPicked.Contains(r.Id))
                .Select(r => r.Id)
                .ToArray();
            AnswerSelect(ids);
            CloseSelectPopup(answerServo: false);
        }

        private void SelectPopup_Closed(object? sender, ToolStripDropDownClosedEventArgs e)
        {
            // Klick aussen/Escape: Servo bekommt "Auswahl unveraendert".
            if (!_selectAnswered && HasWebView)
            {
                _selectAnswered = true;
                NativeServo.servo_webview_select_response(_webView, _selectId, null, 0, 0);
            }
        }

        private void AnswerSelect(uint[] optionIds)
        {
            if (_selectAnswered)
            {
                return;
            }
            _selectAnswered = true;
            if (HasWebView)
            {
                var rc = NativeServo.servo_webview_select_response(
                    _webView, _selectId, optionIds, (uint)optionIds.Length, 1);
            }
        }

        /// <summary>Schliesst das Dropdown-Popup; <paramref name="answerServo"/>
        /// = false, wenn Servo schon selbst geschlossen/geantwortet hat.</summary>
        private void CloseSelectPopup(bool answerServo)
        {
            var popup = _selectPopup;
            if (popup == null)
            {
                return;
            }
            _selectPopup = null;
            popup.Closed -= SelectPopup_Closed;
            if (answerServo && !_selectAnswered && HasWebView)
            {
                _selectAnswered = true;
                NativeServo.servo_webview_select_response(_webView, _selectId, null, 0, 0);
            }
            popup.Close();
            popup.Dispose();
        }

        /// <summary>
        /// Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf: Tooltip-Text am
        /// Cursor zeigen (text = null: schliessen). Servo liefert kein Anker-
        /// rechteck, also nutzen wir die aktuelle Cursorposition.
        /// </summary>
        private void OnTooltip(IntPtr userData, uint controlId, IntPtr textUtf8)
        {
            string? text = textUtf8 == IntPtr.Zero ? null : Marshal.PtrToStringUTF8(textUtf8);
            if (IsDisposed || !IsHandleCreated)
            {
                return;
            }
            Point client = PointToClient(Cursor.Position);
            try
            {
                BeginInvoke(() =>
                {
                    if (IsDisposed || !IsHandleCreated)
                    {
                        return;
                    }
                    if (text is null)
                    {
                        _pageToolTip.Hide(this);
                    }
                    else
                    {
                        // Servo meldet das Ende selbst; lange Obergrenze nur als Netz.
                        _pageToolTip.AutoPopDelay = 30_000;
                        _pageToolTip.InitialDelay = 0;
                        _pageToolTip.ReshowDelay = 0;
                        _pageToolTip.Show(text, this, client);
                    }
                });
            }
            catch (InvalidOperationException)
            {
                // Handle wurde gerade zerstoert.
            }
        }

        /// <summary>
        /// Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf. Der Dialog wird
        /// per BeginInvoke hinter den Pump gelegt und zeigt dann modal (waehrend
        /// ShowDialog pausiert der Pump — siehe <see cref="_modalDepth"/>).
        /// </summary>
        private void OnDialogRequested(
            IntPtr userData, uint controlId, uint kind, IntPtr messageUtf8, IntPtr defaultUtf8)
        {
            string message = messageUtf8 == IntPtr.Zero
                ? string.Empty
                : Marshal.PtrToStringUTF8(messageUtf8) ?? string.Empty;
            string defaultValue = defaultUtf8 == IntPtr.Zero
                ? string.Empty
                : Marshal.PtrToStringUTF8(defaultUtf8) ?? string.Empty;
            if (IsDisposed || !IsHandleCreated)
            {
                return;
            }
            try
            {
                BeginInvoke(() => ShowSimpleDialog(controlId, kind, message, defaultValue));
            }
            catch (InvalidOperationException)
            {
            }
        }

        private void ShowSimpleDialog(uint controlId, uint kind, string message, string defaultValue)
        {
            if (!HasWebView)
            {
                return;
            }
            bool answered = false;
            void Answer(int accepted, string? text)
            {
                if (answered)
                {
                    return;
                }
                answered = true;
                if (HasWebView)
                {
                    NativeServo.servo_webview_dialog_response(_webView, controlId, accepted, text);
                }
            }

            // Spec: Dialoginhalte stammen von der Seite und duerfen nicht als
            // Host-UI verwechselbar sein — Ursprung in Titel und Botschaft.
            string? origin = null;
            if (Uri.TryCreate(_url, UriKind.Absolute, out var uri) && uri.Scheme != "data")
            {
                origin = uri.GetLeftPart(UriPartial.Authority);
            }
            string prefix = kind switch { 1 => "Nachfrage", 2 => "Eingabe", _ => "Meldung" };
            string title = string.IsNullOrEmpty(origin)
                ? $"{prefix} der Seite"
                : $"{prefix} — {origin}";

            using var form = new Form
            {
                Text = title,
                FormBorderStyle = FormBorderStyle.FixedDialog,
                MaximizeBox = false,
                MinimizeBox = false,
                ShowInTaskbar = false,
                ShowIcon = false,
                StartPosition = FormStartPosition.CenterParent,
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
            };

            var stack = new FlowLayoutPanel
            {
                FlowDirection = FlowDirection.TopDown,
                WrapContents = false,
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
                Padding = new Padding(12, 12, 12, 8),
            };
            stack.Controls.Add(new Label
            {
                Text = message,
                AutoSize = true,
                MaximumSize = new Size(360 * DeviceDpi / 96, 0),
                Margin = new Padding(0, 0, 0, 8),
            });
            TextBox? input = null;
            if (kind == 2)
            {
                input = new TextBox
                {
                    Width = 300 * DeviceDpi / 96,
                    Margin = new Padding(0, 0, 0, 8),
                    Text = defaultValue,
                };
                stack.Controls.Add(input);
            }
            var buttons = new FlowLayoutPanel
            {
                FlowDirection = FlowDirection.LeftToRight,
                WrapContents = false,
                AutoSize = true,
                Margin = new Padding(0),
            };
            var ok = new Button
            {
                Text = "OK",
                AutoSize = true,
                DialogResult = DialogResult.None,
                Margin = new Padding(0, 0, 8, 0),
            };
            ok.Click += (_, _) =>
            {
                Answer(1, input?.Text);
                form.Close();
            };
            buttons.Controls.Add(ok);
            Button? cancel = null;
            if (kind != 0)
            {
                cancel = new Button
                {
                    Text = "Abbrechen",
                    AutoSize = true,
                    DialogResult = DialogResult.None,
                };
                cancel.Click += (_, _) =>
                {
                    Answer(0, null);
                    form.Close();
                };
                buttons.Controls.Add(cancel);
            }
            stack.Controls.Add(buttons);
            form.Controls.Add(stack);
            form.AcceptButton = ok;
            if (cancel != null)
            {
                form.CancelButton = cancel;
            }
            form.FormClosing += (_, _) => Answer(0, null);
            form.Shown += (_, _) => (input ?? (Control)ok).Focus();

            _modalDepth++;
            try
            {
                form.ShowDialog(FindForm());
            }
            finally
            {
                _modalDepth--;
            }
            // Falls das Fenster ohne Klick wegging (Owner geschlossen u. a.).
            Answer(0, null);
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
        // Konsole nativ (P31)
        // -------------------------------------------------------------------

        /// <summary>Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf.</summary>
        private void OnConsoleMessage(IntPtr userData, int level, IntPtr messageUtf8)
        {
            // Text ist nur innerhalb dieses Aufrufs gueltig -> sofort kopieren.
            string message = messageUtf8 == IntPtr.Zero
                ? string.Empty
                : Marshal.PtrToStringUTF8(messageUtf8) ?? string.Empty;
            if (IsDisposed || !IsHandleCreated)
            {
                return;
            }
            // Aus dem Shim-Callback heraus nichts synchron zurueck aufrufen:
            // asynchron (wie Status/PageInfo; die Reihenfolge bleibt im
            // UI-Queue-FIFO erhalten).
            try
            {
                BeginInvoke(() => ConsoleMessage?.Invoke(level, message));
            }
            catch (InvalidOperationException)
            {
                // Handle wurde gerade zerstoert.
            }
        }

        /// <summary>Meldet den prozessweiten Kernel-Fehler-Haken genau einmal
        /// (bei der ersten View-Erzeugung; abmelden lohnt sich nicht — der
        /// Kernel haelt nur einen Slot und der Delegate ist statisch rooted).</summary>
        private static void EnsureKernelErrorHook()
        {
            lock (KernelErrorGate)
            {
                if (_kernelErrorCallback is null)
                {
                    _kernelErrorCallback = OnKernelError;
                    NativeServo.servo_webview_set_error_callback(_kernelErrorCallback, IntPtr.Zero);
                }
            }
        }

        /// <summary>Kann aus einem beliebigen Servo-Thread feuern (P31).</summary>
        private static void OnKernelError(IntPtr userData, int code, IntPtr messageUtf8)
        {
            // Text ist nur innerhalb dieses Aufrufs gueltig -> sofort kopieren.
            string message = messageUtf8 == IntPtr.Zero
                ? string.Empty
                : Marshal.PtrToStringUTF8(messageUtf8) ?? string.Empty;
            if (_kernelErrorTarget is { } weak && weak.TryGetTarget(out ServoWebViewControl? target)
                && !target.IsDisposed && target.IsHandleCreated)
            {
                try
                {
                    target.BeginInvoke(() => KernelError?.Invoke(code, message));
                    return;
                }
                catch (Exception e) when (e is InvalidOperationException or ObjectDisposedException)
                {
                    // Control gerade zerstoert — auf dem Melde-Thread feuern.
                }
            }
            KernelError?.Invoke(code, message);
        }

        /// <summary>Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf (P34).</summary>
        private void OnFaviconChanged(IntPtr userData, IntPtr rgba, uint width, uint height)
        {
            // Pixel sind NUR waehrend des Callbacks gueltig -> sofort kopieren.
            if (IsDisposed || width == 0 || height == 0 || width > 512 || height > 512)
            {
                return;
            }
            Bitmap? bmp = null;
            try
            {
                bmp = new Bitmap((int)width, (int)height,
                    System.Drawing.Imaging.PixelFormat.Format32bppArgb);
                var rect = new Rectangle(0, 0, (int)width, (int)height);
                var data = bmp.LockBits(rect,
                    System.Drawing.Imaging.ImageLockMode.WriteOnly,
                    System.Drawing.Imaging.PixelFormat.Format32bppArgb);
                try
                {
                    int rowBytes = (int)width * 4;
                    byte[] buf = new byte[rowBytes];
                    for (int y = 0; y < (int)height; y++)
                    {
                        Marshal.Copy(rgba + y * rowBytes, buf, 0, rowBytes);
                        Marshal.Copy(buf, 0, data.Scan0 + y * data.Stride, rowBytes);
                    }
                }
                finally
                {
                    bmp.UnlockBits(data);
                }
            }
            catch (Exception)
            {
                bmp?.Dispose();
                return;
            }
            var old = _favicon;
            _favicon = bmp;
            old?.Dispose();
            try
            {
                BeginInvoke(() => FaviconChanged?.Invoke());
            }
            catch (InvalidOperationException)
            {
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
                    if (loadStatus == 0)
                    {
                        // Neue Ladung (P34): altes Seiten-Icon ablegen; ein neues
                        // meldet der Shim, sobald Servo eines dekodiert hat.
                        if (_favicon is not null)
                        {
                            _favicon.Dispose();
                            _favicon = null;
                            FaviconChanged?.Invoke();
                        }
                    }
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

        /// <summary>Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf.</summary>
        private void OnFullscreenChanged(IntPtr userData, int fullscreen)
        {
            if (IsDisposed || !IsHandleCreated)
            {
                return;
            }
            try
            {
                bool on = fullscreen != 0;
                // Umschalten aus dem Pump-Stack heraus haette Reentrancy-Risiken
                // (WM_SIZE -> Layout -> pump); ueber die Queue ist das sauber.
                BeginInvoke(() => SetFullScreen(on));
            }
            catch (InvalidOperationException)
            {
            }
        }

        /// <summary>
        /// Fenster-Anfrage (P14): hebt das Event synchron — der Constellation
        /// blockiert bis zur Antwort, ein Aufschieben (BeginInvoke) waere zu
        /// spaet. Ohne Cancel/Handled des Hosts oeffnet das Control selbst das
        /// Standard-Popup; wurde nichts angenommen, laesst der Shim die
        /// Anfrage beim Verlassen des Callbacks verfallen.
        /// </summary>
        private void OnNewWindowRequested(IntPtr userData)
        {
            if (IsDisposed || !IsHandleCreated)
            {
                return;
            }
            var args = new ServoNewWindowEventArgs();
            try
            {
                NewWindowRequested?.Invoke(this, args);
            }
            catch
            {
                // Host-Handler darf den Pump nicht zum Absturz bringen; ohne
                // Entscheidung gilt das Standard-Popup wie ohne Abonnent.
                args.Cancel = false;
                args.Handled = false;
            }
            if (args.Cancel || args.Handled)
            {
                return;
            }
            OpenDefaultNewWindow();
        }

        /// <summary>Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf (P30).</summary>
        private void OnHistoryChanged(IntPtr userData, int canGoBack, int canGoForward)
        {
            if (IsDisposed || !IsHandleCreated)
            {
                return;
            }
            try
            {
                // Kein Rueckruf in den Shim: der Zustand steht im Webview, das
                // Event dient nur als Anstoss zum Neu-Malen der Buttons.
                HistoryChanged?.Invoke();
            }
            catch
            {
                // Host-Handler darf den Pump nicht zum Absturz bringen.
            }
        }

        /// <summary>Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf (P30).</summary>
        private void OnTraversalComplete(IntPtr userData)
        {
            if (IsDisposed || !IsHandleCreated)
            {
                return;
            }
            try
            {
                TraversalCompleted?.Invoke();
            }
            catch
            {
            }
        }

        /// <summary>
        /// Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf, waehrend Servo auf
        /// die Antwort wartet (P30): Entscheidung muss hier synchron fallen.
        /// </summary>
        private void OnNavigationRequested(IntPtr userData, IntPtr urlUtf8)
        {
            if (IsDisposed || !IsHandleCreated || NavigationStarting is null)
            {
                return; // ohne Abonnent laesst Servos Drop-Antwort die Fahrt durch
            }
            var args = new ServoNavigationEventArgs
            {
                Url = urlUtf8 == IntPtr.Zero ? string.Empty
                    : Marshal.PtrToStringUTF8(urlUtf8) ?? string.Empty,
            };
            try
            {
                NavigationStarting.Invoke(this, args);
            }
            catch
            {
                args.Cancel = false; // im Zweifel durchlassen, Pump schuetzen
            }
            if (args.Cancel)
            {
                NativeServo.servo_webview_deny_navigation(_webView);
            }
        }

        /// <summary>Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf, waehrend
        /// Servo auf die Antwort wartet (P30).</summary>
        private void OnUnloadRequested(IntPtr userData)
        {
            if (IsDisposed || !IsHandleCreated || Unload is null)
            {
                return;
            }
            var args = new ServoUnloadEventArgs();
            try
            {
                Unload.Invoke(this, args);
            }
            catch
            {
                args.Cancel = false;
            }
            if (args.Cancel)
            {
                NativeServo.servo_webview_deny_unload(_webView);
            }
        }

        /// <summary>
        /// Beantwortet die gerade anhaengige Fenster-Anfrage mit <paramref
        /// name="child"/> (nur synchron innerhalb von
        /// <see cref="NewWindowRequested"/>; ein <see cref="CreateForNewWindow"/>-
        /// Control mit vorhandenem HWND). Das Kind navigiert danach selbst zur
        /// Ziel-URL — eine eigene Start-URL braucht es nicht. Rueckgabe false,
        /// wenn keine Anfrage anhaengig ist oder der Aufbau scheiterte (das
        /// Kind-Control bleibt dann unbenutzt).
        /// </summary>
        public bool AcceptNewWindow(ServoWebViewControl child)
        {
            ArgumentNullException.ThrowIfNull(child);
            if (!HasWebView || child.IsDisposed
                || !child._deferInitialCreate || child.HasWebView
                || !child.IsHandleCreated)
            {
                return false;
            }
            var childHandle = NativeServo.servo_webview_accept_new_window(
                _webView,
                child.Handle,
                (uint)Math.Max(1, child.ClientSize.Width),
                (uint)Math.Max(1, child.ClientSize.Height),
                child.DeviceDpi / 96f);
            if (childHandle == IntPtr.Zero)
            {
                return false;
            }
            child._webView = childHandle;
            // Der Shim erbt Schalter und Regeln aus der Eltern-View (P22); die
            // Felder hier nachziehen, damit WireWebView sie nicht ueberwrite.
            child._mimeRetypeEnabled = _mimeRetypeEnabled;
            child._mimeDefaultsEnabled = _mimeDefaultsEnabled;
            child._isJavaScriptEnabled = _isJavaScriptEnabled;
            child._scriptsBlocked = _scriptsBlocked;
            _liveHandles++;
            child.WireWebView();
            return true;
        }

        /// <summary>
        /// Bibliotheks-Default fuer eine nicht behandelte Anfrage: Popup-
        /// Fenster mit eigenem Kind-Control; scheitert die Bindung, bleibt
        /// das Fenster ungeoeffnet und die Anfrage faellt ins Leere.
        /// </summary>
        private void OpenDefaultNewWindow()
        {
            var popup = new ServoNewWindowForm(this);
            if (!popup.Attach())
            {
                popup.Dispose();
            }
        }

        /// <summary>
        /// Blendet das Gastfenster randlos auf den ganzen Bildschirm (Zustand
        /// vorher gemerkt) oder stellt es wieder her. Idempotent.
        /// </summary>
        private void SetFullScreen(bool on)
        {
            if (on == _isFullScreen || IsDisposed)
            {
                return;
            }
            Form? form = FindForm();
            if (form is null)
            {
                return;
            }
            if (on)
            {
                _savedBorderStyle = form.FormBorderStyle;
                _savedWindowState = form.WindowState;
                _savedBounds = form.WindowState == FormWindowState.Normal
                    ? form.Bounds : form.RestoreBounds;
                _isFullScreen = true;
                form.FormBorderStyle = FormBorderStyle.None;
                if (form.WindowState != FormWindowState.Normal)
                {
                    form.WindowState = FormWindowState.Normal;
                }
                form.Bounds = Screen.FromControl(form).Bounds;
            }
            else
            {
                _isFullScreen = false;
                form.FormBorderStyle = _savedBorderStyle;
                // Maximierte Fenster brauchen Normal als Zwischenschritt fuer Bounds.
                form.WindowState = FormWindowState.Normal;
                form.Bounds = _savedBounds;
                form.WindowState = _savedWindowState;
            }
            FullScreenToggled?.Invoke(on);
        }

        // -------------------------------------------------------------------
        // Fenster-/Nachrichtenbehandlung
        // -------------------------------------------------------------------

        private const int WM_SETCURSOR = 0x0020;
        private const int WM_APP_WAKE = 0x0400 + 29; // EventLoopWaker-Signal (P29)
        private const int WM_PAINT = 0x000F;
        private const int WM_SETFOCUS = 0x0007;
        private const int WM_KILLFOCUS = 0x0008;
        private const int WM_DPICHANGED = 0x02E0;
        private const int WM_IME_COMPOSITION = 0x010F;
        private const int WM_IME_ENDCOMPOSITION = 0x010E;
        private const int WM_KEYDOWN = 0x0100;
        private const int WM_SYSKEYDOWN = 0x0104;
        private const int HTCLIENT = 1;
        private const uint GCS_COMPSTR = 0x0008;
        private const uint GCS_RESULTSTR = 0x0800;
        private const uint GCS_CURSORPOS = 0x0080;

        [DllImport("user32.dll")]
        private static extern IntPtr SetCursor(IntPtr hCursor);

        [DllImport("imm32.dll")]
        private static extern IntPtr ImmGetContext(IntPtr hwnd);

        [DllImport("imm32.dll")]
        private static extern bool ImmReleaseContext(IntPtr hwnd, IntPtr hIMC);

        [DllImport("imm32.dll")]
        private static extern int ImmGetCompositionStringW(IntPtr hIMC, uint index, IntPtr buf, uint bufLen);

        /// <summary>Windows-Botschaften: Seiten-Zeiger, Overlay-Scrollbars, DPI-Wechsel und IME.</summary>
        protected override void WndProc(ref Message m)
        {
            // Wake-up-Signal (P29): Servo meldet frische Arbeit; den Tick
            // sofort nachholen — PumpTick prüft Handle und modale Schleifen.
            if (m.Msg == WM_APP_WAKE)
            {
                PumpTick(this, EventArgs.Empty);
                return; // Meldung ist verbraucht
            }
            // Invalidation (P29-Nachtrag): der Hintergrund wird gemalt und
            // danach der aktuelle Frame erneut presentiert — ohne neuen Servo-
            // Frame (ruhige Seite, pausierendes Video) bliebe sonst ein weisses
            // Feld stehen, bis die Seite zufaellig neu rendert.
            if (m.Msg == WM_PAINT)
            {
                base.WndProc(ref m);
                if (HasWebView)
                {
                    NativeServo.servo_webview_repaint(_webView);
                }
                return;
            }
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
            // Wichtig fuer Servo: nur echte Uebergaben melden. Der native Teil des
            // WebViews (Dropdown-Liste, Host-Dialog) entzieht dem Control zwar das
            // OS-Fokus, "seine" Seite ist aber weiter fokussiert — ein KILLFOCUS
            // waehrenddessen wuerde in Servo blur/focusout ausloesen und z. B. das
            // gerade gezeigte <select>-Menue wieder schliessen.
            if (m.Msg is WM_SETFOCUS or WM_KILLFOCUS && HasWebView)
            {
                bool focused = m.Msg == WM_SETFOCUS;
                bool hostOwnsPart = _selectPopup != null || _modalDepth > 0;
                if (!focused && hostOwnsPart)
                {
                    // Fokus nur innerhalb des WebView-Hostings verschoben — Servo behaelt true.
                }
                else if (focused != _focusNotified)
                {
                    _focusNotified = focused;
                    NativeServo.servo_webview_set_focused(_webView, focused ? 1 : 0);
                }
            }
            // IME-Komposition (Fernost-Editoren, Totentasten mit Umlaut-Auswahl):
            // Update/Commit an Servo melden; base.WndProc laeuft danach weiter,
            // damit der IME sein Kandidatenfenster normal platziert.
            if (m.Msg == WM_IME_COMPOSITION && HasWebView)
            {
                HandleImeComposition(m.LParam);
            }
            else if (m.Msg == WM_IME_ENDCOMPOSITION)
            {
                _imeComposing = false;
            }
            // Repeat-Bit (lParam Bit 30 = "Taste war schon vorher unten") fuer
            // OnKeyDown abgreifen — KeyEventArgs hat dafuer keine Property.
            if (m.Msg is WM_KEYDOWN or WM_SYSKEYDOWN)
            {
                _keyDownRepeat = (m.LParam.ToInt64() & 0x4000_0000L) != 0;
                base.WndProc(ref m);
                _keyDownRepeat = false;
                return;
            }
            base.WndProc(ref m);
        }

        /// <summary>Holt einen IME-Zeichenstring (UTF-16, NUL-terminiert) aus dem Kontext.</summary>
        private static string? ImmCompString(IntPtr hIMC, uint index)
        {
            int bytes = ImmGetCompositionStringW(hIMC, index, IntPtr.Zero, 0);
            if (bytes <= 0)
            {
                return null;
            }
            IntPtr buf = Marshal.AllocHGlobal(bytes);
            try
            {
                int got = ImmGetCompositionStringW(hIMC, index, buf, (uint)bytes);
                if (got <= 0)
                {
                    return null;
                }
                string s = Marshal.PtrToStringUni(buf, got / 2) ?? string.Empty;
                int nul = s.IndexOf('\0');
                return nul >= 0 ? s[..nul] : s;
            }
            finally
            {
                Marshal.FreeHGlobal(buf);
            }
        }

        /// <summary>Character-Index (UTF-16) -> Byte-Offset in derselben Zeichenkette als UTF-8.</summary>
        private static int Utf8ByteOffset(string s, int charIndex)
        {
            int clamped = Math.Clamp(charIndex, 0, s.Length);
            return System.Text.Encoding.UTF8.GetByteCount(s.AsSpan(0, clamped));
        }

        /// <summary>Setzt einen String als NUL-terminiertes UTF-8 fuer den Shim-Export um.</summary>
        private static byte[] Utf8Z(string s) => [.. System.Text.Encoding.UTF8.GetBytes(s), 0];

        private void HandleImeComposition(IntPtr flags)
        {
            long f = flags.ToInt64();
            IntPtr hIMC = ImmGetContext(Handle);
            if (hIMC == IntPtr.Zero)
            {
                return;
            }
            try
            {
                if ((f & GCS_RESULTSTR) != 0)
                {
                    string? result = ImmCompString(hIMC, GCS_RESULTSTR);
                    if (!string.IsNullOrEmpty(result))
                    {
                        NativeServo.servo_webview_notify_ime(_webView, 1, Utf8Z(result), -1, -1);
                        _imeComposing = false;
                        _imeSwallowChar = true;
                    }
                }
                else if ((f & GCS_COMPSTR) != 0)
                {
                    string comp = ImmCompString(hIMC, GCS_COMPSTR) ?? string.Empty;
                    int raw = ImmGetCompositionStringW(hIMC, GCS_CURSORPOS, IntPtr.Zero, 0);
                    int caret = (short)(raw & 0xFFFF); // LOWORD, -1 = "unbekannt"
                    int offset = caret < 0 ? comp.Length : Utf8ByteOffset(comp, caret);
                    NativeServo.servo_webview_notify_ime(
                        _webView, 0, Utf8Z(comp), offset, offset);
                    _imeComposing = comp.Length > 0;
                }
                else if (f == 0)
                {
                    // Abbruch ohne Text (z. B. Escape-Handling des IME).
                    NativeServo.servo_webview_notify_ime(_webView, 2, null, -1, -1);
                    _imeComposing = false;
                }
            }
            finally
            {
                ImmReleaseContext(Handle, hIMC);
            }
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

        /// <summary>Nach Groessenwechsel: Overlay-Scrollbars und WebView-Flaeche nachziehen.</summary>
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
        /// <summary>Leitet die Mausposition (Client-Koordinaten) an die WebView weiter.</summary>
        protected override void OnMouseMove(MouseEventArgs e)
        {
            base.OnMouseMove(e);
            if (HasWebView)
            {
                MarkInput();
                NativeServo.servo_webview_notify_mouse_move(_webView, e.X, e.Y);
            }
        }

        /// <summary>Leitet Mausklicks (Taste + Position) an die WebView weiter.</summary>
        protected override void OnMouseDown(MouseEventArgs e)
        {
            base.OnMouseDown(e);
            if (HasWebView)
            {
                MarkInput();
                NativeServo.servo_webview_notify_mouse_button(_webView, ButtonId(e.Button), e.X, e.Y, 1);
            }
        }

        /// <summary>Leitet losgelassene Maustasten an die WebView weiter.</summary>
        protected override void OnMouseUp(MouseEventArgs e)
        {
            base.OnMouseUp(e);
            if (HasWebView)
            {
                MarkInput();
                NativeServo.servo_webview_notify_mouse_button(_webView, ButtonId(e.Button), e.X, e.Y, 0);
            }
        }

        /// <summary>Meldet das Verlassen der Flaeche; die Seite verliert Hover-Zeiger und -Status.</summary>
        protected override void OnMouseLeave(EventArgs e)
        {
            base.OnMouseLeave(e);
            if (HasWebView)
                NativeServo.servo_webview_notify_mouse_leave(_webView);
        }

        /// <summary>Uebersetzt Rad-Drehungen in Scroll-Bewegungen der Seite.</summary>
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
            MarkInput();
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

        /// <summary>Aktueller Pinch-Zoom-Faktor (1.0 = keine Geste; P40), 0 = nicht bereit.</summary>
        public float PinchZoom => IsReady ? Math.Max(0f, NativeServo.servo_webview_pinch_zoom(_webView)) : 0f;

        /// <summary>
        /// Wendet eine Pinch-Zoom-Stufe an (z. B. 1.1f rein, 1.0f/1.1f raus);
        /// Kern klemmt auf 1.0..10.0. Mittelpunkt = Client-Koordinate (Konvention
        /// wie bei der Maus); ohne Angabe die Viewport-Mitte. Die Geste selbst
        /// (Touch/Trackpad) erkennt der Host — hier liegt nur der Hebel (P40).
        /// </summary>
        public bool AdjustPinchZoom(float factor) => AdjustPinchZoom(factor, new Point(ClientSize.Width / 2, ClientSize.Height / 2));

        /// <summary>Siehe <see cref="AdjustPinchZoom(float)"/> mit frei waehlbarem Mittelpunkt.</summary>
        public bool AdjustPinchZoom(float factor, Point center) =>
            IsReady && NativeServo.servo_webview_adjust_pinch_zoom(_webView, factor, center.X, center.Y) == 0;

        /// <summary>Reicht Tasten an die Seite; Strg +/-/0 sind als Zoom belegt und werden nicht durchgereicht.</summary>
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
            // DevTools-Tasten (P13): nur bei Abonnent belegt - sonst sieht
            // die Seite ein ganz normales F12/Strg+Umschalt+I.
            if (DevToolsRequested is not null && IsDevToolsKey(e))
            {
                e.Handled = e.SuppressKeyPress = true;
                DevToolsRequested.Invoke();
                return;
            }
            // Browser-Tasten (P30): Alt+links/rechts = zurueck/vor, F5 = neu
            // laden; die Seite sieht diese Tasten nicht (wie im Browser).
            if (e.Alt && !e.Control && (e.KeyCode == Keys.Left || e.KeyCode == Keys.Right))
            {
                if (e.KeyCode == Keys.Left)
                {
                    GoBack();
                }
                else
                {
                    GoForward();
                }
                e.Handled = e.SuppressKeyPress = true;
                return;
            }
            if (e.KeyCode == Keys.F5 && !e.Alt)
            {
                Reload();
                e.Handled = e.SuppressKeyPress = true;
                return;
            }
            if (HasWebView)
            {
                MarkInput();
                // _keyDownRepeat: KF-Wiederholungsbit aus WM_KEYDOWN - halten
                // einer Taste (Autorepeat von Entf/Rücktasten) wirkt erst damit.
                NativeServo.servo_webview_notify_key(
                    _webView, (uint)e.KeyCode, 1, _keyDownRepeat ? 1 : 0, ModifierBits(e));
                // Esc im Vollbild: Servo belegt die Taste nicht selbst, der Host
                // tritt als Embedded-App ans Fenster zurueck (Seite sah keydown).
                if (_isFullScreen && e.KeyCode == Keys.Escape)
                {
                    NativeServo.servo_webview_exit_fullscreen(_webView);
                }
            }
        }

        /// <summary>Reicht losgelassene Tasten an die Seite (die unterdrueckten Zoom-Tasten ausgenommen).</summary>
        protected override void OnKeyUp(KeyEventArgs e)
        {
            base.OnKeyUp(e);
            // Zu den unterdrueckten Zoom-Tasten gehoert kein KeyUp an die Seite.
            if (ZoomKeyStep(e.KeyCode) is not null)
            {
                return;
            }
            // DevTools-Tasten: KeyUp nur unterdruecken, wenn schon der Down
            // belegt war (Abonnenten-Lage wie oben).
            if (DevToolsRequested is not null && IsDevToolsKey(e))
            {
                return;
            }
            if (HasWebView)
            {
                MarkInput();
                NativeServo.servo_webview_notify_key(_webView, (uint)e.KeyCode, 0, 0, ModifierBits(e));
            }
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

        /// <summary>Ist die Taste fuer die DevTools-Anfrage (P13) belegt?</summary>
        private static bool IsDevToolsKey(KeyEventArgs e)
            => e.KeyCode == Keys.F12 || (e.Control && e.Shift && e.KeyCode == Keys.I);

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

        /// <summary>Uebergibt druckbare Zeichen an die Seite, solange keine IME-Komposition laeuft.</summary>
        protected override void OnKeyPress(KeyPressEventArgs e)
        {
            base.OnKeyPress(e);
            if (_imeComposing || _imeSwallowChar)
            {
                // Wahrend einer IME-Komposition (oder direkt nach ihrem ueber
                // den IME-Pfad kommitierten Ergebnis) darf das Zeichen Servo
                // nicht zweimal erreichen.
                _imeSwallowChar = false;
                e.Handled = true;
                return;
            }
            if (HasWebView && !char.IsControl(e.KeyChar))
            {
                // Druckbare Zeichen inkl. Umlaute -> als Text-Commit an Servo.
                MarkInput();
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

        // -------------------------------------------------------------------
        // JS-Auswertung vom Host (P11)
        // -------------------------------------------------------------------

        /// <summary>
        /// Wertet ein Script im aktiven Dokument asynchron aus und liefert das
        /// Ergebnis (Servo serialisiert Werte WebDriver-artig: Primitive, Arrays
        /// und Objekte als JSON; DOM-Knoten und Funktionen nur als Platzhalter).
        /// Der Aufruf ist thread-safe: er holt sich intern den UI-Thread; das
        /// Ergebnis erreicht den Shim im regulaeren Pump. Laeuft gerade eine
        /// Navigation, meldet das Ergebnis den Fehlerzweck "webview-not-ready" -
        /// die Task endet in jedem Fall, blockiert aber nie.
        /// </summary>
        public Task<ServoJsResult> EvaluateJavaScriptAsync(string script)
        {
            ArgumentNullException.ThrowIfNull(script);
            if (!HasWebView)
            {
                return Task.FromResult(ServoJsResult.ControlNotReady);
            }
            if (!InvokeRequired)
            {
                return EvaluateOnUiThread(script);
            }
            var outer = new TaskCompletionSource<ServoJsResult>(
                TaskCreationOptions.RunContinuationsAsynchronously);
            try
            {
                BeginInvoke(new Action(() =>
                {
                    if (!HasWebView)
                    {
                        outer.TrySetResult(ServoJsResult.ControlNotReady);
                        return;
                    }
                    EvaluateOnUiThread(script).ContinueWith(
                        static (task, state) =>
                        {
                            var target = (TaskCompletionSource<ServoJsResult>)state!;
                            if (task.IsFaulted)
                            {
                                target.TrySetException(task.Exception!.InnerExceptions);
                            }
                            else if (task.IsCanceled)
                            {
                                target.TrySetCanceled();
                            }
                            else
                            {
                                target.TrySetResult(task.Result);
                            }
                        },
                        outer,
                        CancellationToken.None,
                        TaskContinuationOptions.None,
                        TaskScheduler.Default);
                }));
            }
            catch (InvalidOperationException)
            {
                // Handle genau jetzt entsorgt worden - View gilt dann als nicht bereit.
                outer.TrySetResult(ServoJsResult.ControlNotReady);
            }
            return outer.Task;
        }

        /// <summary>Startet die Auswertung auf dem UI-Thread (Pump-Takt erledigt den Rest).</summary>
        private Task<ServoJsResult> EvaluateOnUiThread(string script)
        {
            ulong id = NativeServo.servo_webview_evaluate_js(_webView, script);
            if (id == 0)
            {
                return Task.FromResult(ServoJsResult.Rejected);
            }
            var tcs = new TaskCompletionSource<ServoJsResult>(
                TaskCreationOptions.RunContinuationsAsynchronously);
            _pendingEvals[id] = tcs;
            return tcs.Task;
        }

        /// <summary>Ruft der Shim aus dem Pump-Aufruf (UI-Thread) auf: schliesst
        /// die Task zu dieser Auswertungs-Id ab. Doppelte oder abgebrochene Ids
        /// (Control schon entsorgt) werden ignoriert.</summary>
        private void OnEvalResult(IntPtr userData, ulong evalId, int ok, IntPtr jsonUtf8)
        {
            if (!_pendingEvals.Remove(evalId, out var tcs))
            {
                return;
            }
            string json = jsonUtf8 != IntPtr.Zero
                ? Marshal.PtrToStringUTF8(jsonUtf8) ?? string.Empty
                : string.Empty;
            tcs.TrySetResult(ServoJsResult.FromPayload(json));
        }

        // -------------------------------------------------------------------
        // Message-Kanal zur Seite (P12)
        // -------------------------------------------------------------------

        /// <summary>
        /// Sendet ein Objekt als Nachricht an die Seite (dort <c>message</c>-Event
        /// an <c>window.chrome.webview</c>, WebView2-artig). Serialisierung mit
        /// System.Text.Json: es gilt JSON-Semantik statt strukturiertes Klonen
        /// (Funktionen/undefined fallen weg, Datum wird String). Thread-safe wie
        /// <see cref="EvaluateJavaScriptAsync"/>; ein fehlender Seiten-Bridge
        /// (z. B. reine Fehlerseite) Fuehrt zu keinem Fehler beim Aufrufer.
        /// </summary>
        public void PostWebMessage(object? message)
            => PostWebMessageAsJson(JsonSerializer.Serialize(message));

        /// <summary>Wie <see cref="PostWebMessage"/>, aber die Nachricht liegt
        /// schon als JSON-Text vor und wird geprueft und unveraendert eingehuetet.
        /// Wirft <see cref="JsonException"/> bei ungueltigem JSON.</summary>
        public void PostWebMessageAsJson(string jsonMessage)
        {
            ArgumentNullException.ThrowIfNull(jsonMessage);
            using (JsonDocument.Parse(jsonMessage))
            {
            }
            // Als {"v":...} huellen und der Bruecke als String-Literal uebergeben
            // (Escaping uebernimmt JsonSerializer).
            string script =
                "window.chrome && window.chrome.webview && window.chrome.webview.__hostMessage("
                + JsonSerializer.Serialize("{\"v\":" + jsonMessage + "}") + ")";
            _ = EvaluateJavaScriptAsync(script);
        }

        /// <summary>
        /// Traegt ein Script ein, das in jedes neu ladende Dokument injiziert
        /// wird (wie WebView2 <c>AddScriptToExecuteOnDocumentCreated</c>): auf
        /// die offene Seite wirkt es erst ab der naechsten Navigation. Aufruf
        /// vom UI-Thread. Rueckgabe: Id (&gt;= 1) zum Entfernen, 0 = abgelehnt.
        /// </summary>
        public uint AddUserScript(string script)
        {
            ArgumentNullException.ThrowIfNull(script);
            return HasWebView
                ? NativeServo.servo_webview_add_user_script(_webView, script)
                : 0;
        }

        /// <summary>Entfernt ein UserScript wieder (ab der naechsten Navigation).
        /// false bei unbekannter Id oder ohne View.</summary>
        public bool RemoveUserScript(uint scriptId)
            => HasWebView
                && NativeServo.servo_webview_remove_user_script(_webView, scriptId) == 0;

        private bool _mimeRetypeEnabled = true;
        private bool _mimeDefaultsEnabled = true;

        private bool _isJavaScriptEnabled = true;
        private bool _scriptsBlocked;

        /// <summary>
        /// P32/P33-Schalter: An (Default) darf der Host JS-Auswertungen anfordern
        /// (<see cref="EvaluateJavaScriptAsync"/>) und die Shim-Brücken
        /// (Message-Kanal, Sprite-/HLS-Polyfills) sind eingetragen; aus liefert
        /// jede Anfrage <see cref="ServoJsResult.Rejected"/> und die Brücken
        /// werden ab der <b>nächsten Ladung</b> entfernt — im offenen Dokument
        /// installierte Hooks bleiben stehen. Skripte der Seite selbst laufen
        /// weiter (dazu P32 <see cref="ScriptsBlocked"/>). Darf auch schon vor
        /// der Erzeugung gesetzt werden.
        /// </summary>
        [System.ComponentModel.Browsable(false)] // kein Designer-Eintrag; Laufzeit-API
        [System.ComponentModel.DesignerSerializationVisibility(
            System.ComponentModel.DesignerSerializationVisibility.Hidden)]
        public bool IsJavaScriptEnabled
        {
            get => _isJavaScriptEnabled;
            set
            {
                if (_isJavaScriptEnabled == value)
                {
                    return;
                }
                _isJavaScriptEnabled = value;
                if (HasWebView)
                {
                    NativeServo.servo_webview_set_javascript_enabled(_webView, value ? 1 : 0);
                }
            }
        }

        /// <summary>
        /// P32-Schalter: Aus (Default) lädt der View alle Skript-Netzlasten; An
        /// beantwortet er jede Netzlast mit Ziel "script" mit Abbruch
        /// (Netzfehler, wie ein blockierter Request). Grenzen: Inline-&lt;script&gt;-
        /// Blöcke und On-Attribute laufen ohne Netzlast, `javascript:`-Fahrte
        /// löst der Kern im ScriptThread aus, ohne den Host zu fragen, und
        /// Worker-Lasten tragen eine andere Destination — nichts davon ist
        /// erfasst (Nachlese in docs/plans/p32-skripte-abschalten.md). Wirkt ab
        /// der nächsten Last. Darf auch schon vor der Erzeugung gesetzt werden.
        /// </summary>
        [System.ComponentModel.Browsable(false)] // kein Designer-Eintrag; Laufzeit-API
        [System.ComponentModel.DesignerSerializationVisibility(
            System.ComponentModel.DesignerSerializationVisibility.Hidden)]
        public bool ScriptsBlocked
        {
            get => _scriptsBlocked;
            set
            {
                if (_scriptsBlocked == value)
                {
                    return;
                }
                _scriptsBlocked = value;
                if (HasWebView)
                {
                    NativeServo.servo_webview_set_scripts_blocked(_webView, value ? 1 : 0);
                }
            }
        }

        /// <summary>
        /// Master-Schalter des MIME-Typ-Eingriffs (P21): Servo kennt als Text
        /// nur text/plain und text/vtt; alles andere (z. B. text/markdown von
        /// der GitHub-Doku) landet auf der Fallback-Seite "Unknown content
        /// type". An (Default) benennt der Shim Dokument-Lasten um, deren
        /// URL-Endung auf eine Regel passt und deren gelieferter Content-Type
        /// Servo unverlassen ließe — per Vorabruf auf einem eigenen Thread,
        /// ausgeliefert als text/plain (oder Zieltyp der Regel). Wirkt ab der
        /// naechsten Navigation; darf auch schon vor der Erzeugung gesetzt
        /// werden.
        /// </summary>
        [System.ComponentModel.Browsable(false)] // kein Designer-Eintrag; Laufzeit-API
        [System.ComponentModel.DesignerSerializationVisibility(
            System.ComponentModel.DesignerSerializationVisibility.Hidden)]
        public bool MimeRetypeEnabled
        {
            get => _mimeRetypeEnabled;
            set
            {
                if (_mimeRetypeEnabled == value)
                {
                    return;
                }
                _mimeRetypeEnabled = value;
                if (HasWebView)
                {
                    NativeServo.servo_webview_set_mime_retype(_webView, value ? 1 : 0);
                }
            }
        }

        /// <summary>
        /// An/Aus der eingebauten Defaults (P21, in P22 verbreitert): 51 Endungen
        /// mit text/*-Typen, die Servo nicht versteht (aus der MimeTypeExtension-
        /// Registry, u. a. .md, .markdown, .csv, .tsv, .yaml, .yml, .log, .ini,
        /// .toml, .rtx, .ics), die Query-Muster ?displayMode=plain und ?plain=1
        /// sowie das Pfad-Muster /api/article/body (GitHub-Doku-Endpunkt)
        /// -&gt; text/plain. Aus laesst nur
        /// die eigenen Regeln (<see cref="AddMimeRule"/>). Darf auch schon vor
        /// der Erzeugung gesetzt werden.
        /// </summary>
        [System.ComponentModel.Browsable(false)] // kein Designer-Eintrag; Laufzeit-API
        [System.ComponentModel.DesignerSerializationVisibility(
            System.ComponentModel.DesignerSerializationVisibility.Hidden)]
        public bool MimeDefaultsEnabled
        {
            get => _mimeDefaultsEnabled;
            set
            {
                if (_mimeDefaultsEnabled == value)
                {
                    return;
                }
                _mimeDefaultsEnabled = value;
                if (HasWebView)
                {
                    NativeServo.servo_webview_set_mime_defaults(_webView, value ? 1 : 0);
                }
            }
        }

        /// <summary>
        /// Eigene Regel fuer den MIME-Eingriff (P21): URL-Endung (muss mit '.'
        /// beginnen, case-insensitive) zieht die Last in die Umbenennung;
        /// <paramref name="targetType"/> ist der Zieltyp, leer/null bedeutet
        /// text/plain. Erlaubt sind nur Typen, die Servo selbst rendert:
        /// text/plain, text/html, text/xml, application/xml,
        /// application/json, text/css. Rueckgabe: Id (&gt;= 1) zum Entfernen,
        /// 0 = abgelehnt oder ohne View.
        /// </summary>
        public ulong AddMimeRule(string suffix, string? targetType = null)
        {
            ArgumentNullException.ThrowIfNull(suffix);
            return HasWebView
                ? NativeServo.servo_webview_add_mime_rule(_webView, suffix, targetType)
                : 0;
        }

        /// <summary>Regel per Id entfernen. false bei unbekannter Id/ohne View.</summary>
        public bool RemoveMimeRule(ulong id)
            => HasWebView && NativeServo.servo_webview_remove_mime_rule(_webView, id) == 0;

        /// <summary>Alle eigenen Regeln loeschen; die Defaults bleiben, sofern
        /// <see cref="MimeDefaultsEnabled"/>. false ohne View.</summary>
        public bool ClearMimeRules()
            => HasWebView && NativeServo.servo_webview_clear_mime_rules(_webView) == 0;

        /// <summary>Holt die Seiten-Queue ab (nur bei abonniertem Event und wenn
        /// gerade kein Poller laeuft); Ergebnis kommt im spaeteren Pump an.</summary>
        private void PollWebMessages()
        {
            if (WebMessageReceived is null || Volatile.Read(ref _messagePollPending))
            {
                return;
            }
            _messagePollPending = true;
            EvaluateOnUiThread(WebMessageDrainScript).ContinueWith(
                static (task, state) => ((ServoWebViewControl)state!).OnDrainResult(task),
                this,
                CancellationToken.None,
                TaskContinuationOptions.None,
                TaskScheduler.Default);
        }

        /// <summary>Verarbeitet ein Drain-Ergebnis (JSON-Text eines Arrays mit
        /// <c>{"v":...}</c>-Huellen) und stellt die Nachrichten auf dem UI-Thread
        /// zu. Fehler (noch kein Dokument/Bridge) sind normal: naechster Tick.</summary>
        private void OnDrainResult(Task<ServoJsResult> task)
        {
            Volatile.Write(ref _messagePollPending, false);
            if (task.IsCanceled || task.IsFaulted)
            {
                return;
            }
            ServoJsResult result = task.Result;
            if (!result.IsSuccess || result.Value.ValueKind != JsonValueKind.String)
            {
                return;
            }
            List<ServoWebMessageEventArgs> batch = [];
            try
            {
                using JsonDocument envelopes = JsonDocument.Parse(result.Value.GetString()!);
                foreach (JsonElement envelope in envelopes.RootElement.EnumerateArray())
                {
                    if (envelope.ValueKind == JsonValueKind.Object
                        && envelope.TryGetProperty("v", out JsonElement body))
                    {
                        batch.Add(new ServoWebMessageEventArgs(body.Clone()));
                    }
                }
            }
            catch (JsonException)
            {
                return;
            }
            if (batch.Count == 0)
            {
                return;
            }
            try
            {
                BeginInvoke(new Action(() =>
                {
                    foreach (ServoWebMessageEventArgs args in batch)
                    {
                        WebMessageReceived?.Invoke(args);
                    }
                }));
            }
            catch (InvalidOperationException)
            {
                // Control genau jetzt entsorgt - die Nachrichten verfallen.
            }
        }
    }
}
