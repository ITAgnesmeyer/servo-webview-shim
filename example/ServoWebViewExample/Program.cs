namespace ServoWebViewExample
{
    internal static class Program
    {
        /// <summary>
        /// Die Shim-DLL bindet GStreamer dynamisch; dessen bin-Verzeichnis (aus dem
        /// Servo-Checkout) muss VOR dem ersten Aufruf in den PATH, weil die DLL beim
        /// ersten P/Invoke-Aufruf geladen wird.
        /// </summary>
        [STAThread]
        static void Main(string[] args)
        {
            AddGStreamerToPath();

            // WebGPU ist prozess-weit schaltbar (Pref standardmaessig aus);
            // SERVO_WEBGPU=1 aktiviert es vor der ersten Control-Erzeugung.
            ServoWebView.ServoWebViewControl.WebGpuEnabled =
                Environment.GetEnvironmentVariable("SERVO_WEBGPU") == "1";

            // IndexedDB, der :has()-Selector und IntersectionObserver sind
            // prozess-weit schaltbar und fuer die Web-Kompatibilitaet
            // standardmaessig AN (Servo-Prefs sonst aus); SERVO_INDEXEDDB=0 /
            // SERVO_CSS_HAS=0 / SERVO_IO=0 schaltet sie ab.
            ServoWebView.ServoWebViewControl.IndexedDbEnabled =
                Environment.GetEnvironmentVariable("SERVO_INDEXEDDB") != "0";
            ServoWebView.ServoWebViewControl.CssHasSelectorEnabled =
                Environment.GetEnvironmentVariable("SERVO_CSS_HAS") != "0";
            // Stylos SVG-Eigenschaften — sie schalten auch die SVG-Werte von
            // pointer-events an (`all`, `visible*`, ...); wie Gecko standard-
            // maessig AN (Stylo-Default aus), SERVO_CSS_SVG=0 schaltet ab.
            ServoWebView.ServoWebViewControl.CssSvgPropertiesEnabled =
                Environment.GetEnvironmentVariable("SERVO_CSS_SVG") != "0";
            ServoWebView.ServoWebViewControl.IntersectionObserverEnabled =
                Environment.GetEnvironmentVariable("SERVO_IO") != "0";
            // P23: SVG-Sprite-Polyfill - Servo zeichnet <use href="x.svg#id">
            // nicht (nur Gleichdokument-#id); das Script kopiert externe
            // gleichurspruengliche Ziele ins Dokument, damit zdf.de & Co. ihre
            // Icon-Buttons zeigen. wie Gecko/Chromium-Verhalten standard-
            // maessig AN (siehe README); SERVO_SVG_SPRITE=0 schaltet ab.
            ServoWebView.ServoWebViewControl.SvgSpriteInliningEnabled =
                Environment.GetEnvironmentVariable("SERVO_SVG_SPRITE") != "0";
            // P24: aspect-ratio an nicht-ersetzten Boxen — Servos Pref ist aus,
            // dann kollabieren picture{aspect-ratio}-Container und ganze
            // Teaser-Waende (zdf.de) verschwinden. wie Gecko/Chromium
            // standardmaessig AN; SERVO_ASPECT_RATIO=0 schaltet ab.
            ServoWebView.ServoWebViewControl.CssAspectRatioEnabled =
                Environment.GetEnvironmentVariable("SERVO_ASPECT_RATIO") != "0";
            // P25-Nachlese: HLS-Playlist-Rewrite — Servos hlsdemux verliert
            // ueber die servosrc://-Bridge die Basis-URI, relative Playlists
            // sterben mit "Invalid playlist". Das Script macht die URIs
            // absolut (Blob-Zwischenschritt). Anders als P23/P24 hier
            // standardmaessig AUS (echter Workaround, keine
            // Verhaltensangleichung); SERVO_HLS_FIX=1 schaltet an.
            ServoWebView.ServoWebViewControl.HlsPlaylistFixEnabled =
                Environment.GetEnvironmentVariable("SERVO_HLS_FIX") == "1";
            // P26: ZDF-HLS-Fallback — der NGPlayer der Mediathek braucht MSE
            // (Grenze, P25) und legt in Servo gar kein video-Element an; das
            // UserScript steckt das oeffentliche master.m3u8 aus dem ld+json
            // der Seite in ein sichtbares, leeres Seitenvideo oder zeigt nach
            // vier Sekunden ein eigenes controls-Video als festes Overlay
            // oben am Fensterrand (x-Knopf blendet es aus). Seit Nachtrag
            // 12.2026 findet es auch die Live-/play-Routen (canonical-Seite +
            // Netz-Mitleser; Live-Varianten mountet es selbst absolutiert —
            // der HLS-Fix ist dafuer nicht noetig); https-HLS braucht
            // zusaetzlich GIO_MODULE_DIR, siehe AddGStreamerToPath.
            ServoWebView.ServoWebViewControl.ZdfHlsFallbackEnabled =
                Environment.GetEnvironmentVariable("SERVO_ZDF_HLS") == "1";
            // P31: Anbindung des eingebauten DevTools-Servers — SERVO_DEVTOOLS=1
            // setzt die Servo-Pref (noch vor der ersten View) und erlaubt
            // externe Verbindungen; ein Firefox kann sich dann ueber
            // about:debugging (Netzwerk-Speicherort) auf localhost:7000
            // verbinden (Port-Default aus Servo, siehe docs/embedding/05).
            // Zu im Default: der Server ist unauthentifiziert im Loop erreichbar.
            if (Environment.GetEnvironmentVariable("SERVO_DEVTOOLS") == "1")
            {
                ServoWebView.ServoWebViewControl.SetPreference("devtools_server_enabled", true);
                ServoWebView.ServoWebViewControl.DevToolsConnectionsAllowed = true;
            }

            // P17: weitere Servo-Prefs generisch ueber die Umgebungsvariable
            // SERVO_PREF, komma- oder semikolongetrennte name=value-Paare
            // (Feldnamen von Servos Preferences). Experimentalhebel, leer per
            // Default; unbekannte Namen und Typfehler werden ignoriert.
            foreach (string pair in (Environment.GetEnvironmentVariable("SERVO_PREF") ?? "")
                .Split(new[] { ',', ';' },
                    StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
            {
                int eq = pair.IndexOf('=');
                if (eq > 0)
                {
                    ServoWebView.ServoWebViewControl.SetPreference(
                        pair[..eq], pair[(eq + 1)..]);
                }
            }

            // P28: Nachweis der Pref-Aufzaehlung — SERVO_PREF_DUMP=1 schreibt
            // vor dem ersten Fensterbau eine Zeile pro Pref-Feld
            // (name | typ | aktuell | default) in die Console (bei
            // Umleitung wie ueblich nach stderr; Zahl: 181 Felder am
            // aktuellen Pin, ohne die Stylo-Prefs P16/P20 — dieselbe Grenze
            // wie servoshells Config-Seite).
            if (Environment.GetEnvironmentVariable("SERVO_PREF_DUMP") == "1")
            {
                Console.Error.WriteLine(
                    $"# P28 Pref-Dump: {ServoWebView.ServoWebViewControl.PreferenceCount()} Felder");
                foreach (string name in ServoWebView.ServoWebViewControl.PreferenceNames())
                {
                    Console.Error.WriteLine(
                        $"{name} | {ServoWebView.ServoWebViewControl.GetPreferenceType(name)}" +
                        $" | {ServoWebView.ServoWebViewControl.GetPreference(name) ?? "—"}" +
                        $" | {ServoWebView.ServoWebViewControl.GetPreferenceDefault(name) ?? "—"}");
                }
            }

            // P18: persistentes Profil (Speicherziel fuer IndexedDB, Web
            // Storage, Caches, Cookies). Default ist ein Ordner unter
            // %LOCALAPPDATA%; SERVO_DATA_DIR uebersteuert den Pfad, mit
            // SERVO_DATA_DIR="" bleibt alles beim temporaeren Verzeichnis
            // (Daten ueberleben keinen Neustart).
            string? profileDir = Environment.GetEnvironmentVariable("SERVO_DATA_DIR");
            if (profileDir is null)
            {
                profileDir = Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                    "ServoWebViewExample", "profile");
            }
            if (profileDir.Length > 0)
            {
                ServoWebView.ServoWebViewControl.StorageDirectory = profileDir;
            }

            // P36: die Opts-Nachbarn — per Default ungesetzt (Servos eigene
            // temporäre Verzeichnisse bzw. Plattform-Roots), uebersteuerbar:
            // SERVO_CACHE_DIR (HTTP-Disk-Cache), SERVO_CERT_FILE (PEM mit
            // eigenen Root-Zertifikaten), SERVO_HOST_FILE (eigene
            // Namensaufloesung wie eine hosts-Datei).
            var p36Switches = new (string EnvName, Action<string> Apply)[]
            {
                ("SERVO_CACHE_DIR", p => ServoWebView.ServoWebViewControl.CacheDirectory = p),
                ("SERVO_CERT_FILE", p => ServoWebView.ServoWebViewControl.CertificatePath = p),
                ("SERVO_HOST_FILE", p => ServoWebView.ServoWebViewControl.HostFile = p),
            };
            foreach (var s in p36Switches)
            {
                string? optPath = Environment.GetEnvironmentVariable(s.EnvName);
                if (!string.IsNullOrEmpty(optPath))
                {
                    s.Apply(optPath);
                }
            }

            string url = args.FirstOrDefault(a => a != TwoSwitch)
                ?? Environment.GetEnvironmentVariable("SERVO_EXAMPLE_URL")
                ?? "https://servo.org/";
            bool two = args.Contains(TwoSwitch);

            ApplicationConfiguration.Initialize();
            // Allgemeiner Fehlerabfang: WinForms meldet Ausnahmen aus
            // Event-Handlern (auch aus ProcessCmdKey, z. B. dem Prefs-Dialog
            // P28) an ThreadException — ohne Abonnent gehen sie verloren. Sie
            // landen deshalb in der Console (bei Umleitung nach stderr) und
            // in einem Hinweis-Dialog; Domain-Ausnahmen immerhin ins Log.
            Application.SetUnhandledExceptionMode(UnhandledExceptionMode.CatchException);
            Application.ThreadException += (_, e) =>
            {
                Console.Error.WriteLine("UI-Ausnahme: " + e.Exception);
                MessageBox.Show("Unerwartete UI-Ausnahme:\n" + e.Exception.Message
                    + "\n\nDetails in der Console (stderr).",
                    "ServoWebViewExample", MessageBoxButtons.OK, MessageBoxIcon.Error);
            };
            AppDomain.CurrentDomain.UnhandledException += (_, e) =>
                Console.Error.WriteLine("Ausnahme (Domain): " + e.ExceptionObject);
            Application.Run(new MainForm(url, two));
        }

        /// <summary>Schalter fuer zwei unabhaengige Views in einem Fenster (P8-Test).</summary>
        const string TwoSwitch = "--two";

        static void AddGStreamerToPath()
        {
            foreach (string root in ServoRootCandidates())
            {
                string sdk = Path.Combine(root, "target", "dependencies", "gstreamer",
                    "1.0", "msvc_x86_64");
                string bin = Path.Combine(sdk, "bin");
                if (!Directory.Exists(bin))
                {
                    continue;
                }

                string path = Environment.GetEnvironmentVariable("PATH") ?? "";
                // SDK nach VORNE: nur so gewinnt es ggf. gegen aeltere
                // GStreamer-Runtime-DLLs aus anderen PATH-Verzeichnissen.
                Environment.SetEnvironmentVariable("PATH", bin + ";" + path);

                // Plugin-Verzeichnis explizit benennen, sonst meldet GStreamer
                // "ErrorLoadingPlugins" und Servo faellt auf eine Minimal-Init zurueck.
                string plugins = Path.Combine(sdk, "lib", "gstreamer-1.0");
                if (Directory.Exists(plugins))
                {
                    Environment.SetEnvironmentVariable("GST_PLUGIN_PATH", plugins);
                }
                Environment.SetEnvironmentVariable("GST_REGISTRY",
                    Path.Combine(Path.GetTempPath(),
                        $"servo_example_gstreamer_registry{StableHash(plugins)}.bin"));
                // TLS-Backend fuer GStreamers eigene Unteranfragen (z. B.
                // hlsdemux-Layer iber https): glib findet das OpenSSL-Modul
                // im SDK sonst nicht und meldet "TLS/SSL support not
                // available". Betrifft nur HLS-/DASH-Unteranfragen — der
                // Hauptmedienstrom laeuft durch Servos eigenen Netzstapel.
                string gioModules = Path.Combine(sdk, "lib", "gio", "modules");
                if (Directory.Exists(gioModules))
                {
                    Environment.SetEnvironmentVariable("GIO_MODULE_DIR", gioModules);
                }
                return;
            }
            // Kein SDK gefunden: Servo nutzt dann seinen eingebetteten Fallback;
            // Videowiedergabe kann eingeschraenkt sein.
        }

        /// <summary>
        /// Stabiler Suffix fuer die Registry-Datei: Laeuft die App einmal ohne
        /// SDK, wuerde eine gemeinsame Registry-Datei die Plugin-Liste "vergiften"
        /// und spaetere Starts mit SDK melden ErrorLoadingPlugins.
        /// </summary>
        static string StableHash(string path)
        {
            var bytes = System.Security.Cryptography.SHA256.HashData(
                System.Text.Encoding.UTF8.GetBytes(path.ToLowerInvariant()));
            return "-" + Convert.ToHexString(bytes, 0, 4);
        }

        static IEnumerable<string> ServoRootCandidates()
        {
            string? fromEnv = Environment.GetEnvironmentVariable("SERVO_ROOT");
            if (!string.IsNullOrWhiteSpace(fromEnv))
            {
                yield return fromEnv;
            }

            // Von der App nach oben laufen und jeweils "servo" als Bruder sowie
            // den Repo-eigenen Submodule "external/servo" versuchen.
            var dir = new DirectoryInfo(AppContext.BaseDirectory);
            for (int i = 0; i < 8 && dir is not null; i++)
            {
                yield return Path.Combine(dir.FullName, "servo");
                yield return Path.Combine(dir.FullName, "external", "servo");
                dir = dir.Parent;
            }
        }
    }
}
