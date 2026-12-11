namespace ServoWebViewExample
{
    internal static class Program
    {
        /// <summary>
        /// Bei einem Build mit media-gstreamer bindet die Shim-DLL GStreamer
        /// dynamisch; dessen bin-Verzeichnis muss VOR dem ersten Aufruf in den
        /// PATH, weil die DLL beim ersten P/Invoke-Aufruf geladen wird.
        /// Zweig "registry-dep": Kein Servo-Checkout als Lieferant, stattdessen
        /// separat installiertes GStreamer (GSTREAMER_ROOT oder Standardpfade).
        /// Ohne media-gstreamer-Feature ist alles harmlos, die DLL wird nicht benoetigt.
        /// </summary>
        [STAThread]
        static void Main(string[] args)
        {
            AddGStreamerToPath();

            string url = args.FirstOrDefault(a => a != TwoSwitch)
                ?? Environment.GetEnvironmentVariable("SERVO_EXAMPLE_URL")
                ?? "https://servo.org/";
            bool two = args.Contains(TwoSwitch);

            ApplicationConfiguration.Initialize();
            Application.Run(new MainForm(url, two));
        }

        /// <summary>Schalter fuer zwei unabhaengige Views in einem Fenster (P8-Test).</summary>
        const string TwoSwitch = "--two";

        static void AddGStreamerToPath()
        {
            foreach (string sdk in GStreamerSdkCandidates())
            {
                string bin = Path.Combine(sdk, "bin");
                if (!Directory.Exists(bin))
                {
                    continue;
                }

                string path = Environment.GetEnvironmentVariable("PATH") ?? "";
                Environment.SetEnvironmentVariable("PATH", path + ";" + bin);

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
                return;
            }
            // Kein SDK gefunden: ohne media-gstreamer-Feature ist das egal; sonst
            // faellt Servo auf eine Minimal-Init zurueck (Video eingeschraenkt).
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

        static IEnumerable<string> GStreamerSdkCandidates()
        {
            string? fromEnv = Environment.GetEnvironmentVariable("GSTREAMER_ROOT");
            if (!string.IsNullOrWhiteSpace(fromEnv))
            {
                yield return fromEnv;
            }

            // Standardziele des offiziellen GStreamer-Installers/Runtimes.
            foreach (string drive in new[] { @"C:\Program Files", @"C:\Program Files (x86)", @"C:\" })
            {
                yield return Path.Combine(drive, "gstreamer", "1.0", "msvc_x86_64");
            }
        }
    }
}
