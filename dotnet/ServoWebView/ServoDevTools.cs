using System.Reflection;
using System.Text;
using System.Text.Json;

namespace ServoWebView
{
    /// <summary>
    /// Mini-DevTools für ein <see cref="ServoWebViewControl"/> (P13): ein
    /// zusätzliches Fenster, dessen Inhalt selbst eine Servo-Seite ist -
    /// Konsolenansicht und Auswertung von Ausdrücken, gefahren über den
    /// Message-Kanal (P12), die JS-Auswertung (P11) und die native Konsole
    /// (P31). Kein CDP oder Firefox-DevTools-Protokoll (das hat Servo nicht);
    /// das DOM erscheint nur als String-Snapshot, und die Konsole beginnt beim
    /// Anhängen (keine Historie vorher). Aufruf vom UI-Thread.
    /// </summary>
    public sealed class ServoDevTools
    {
        private static readonly Dictionary<ServoWebViewControl, ServoDevTools> Panels = new();
        private static readonly string PageHtml = LoadPageHtml();

        private readonly ServoWebViewControl _target;
        private readonly ServoWebViewControl _view;
        private readonly Form _window;
        private readonly Queue<string> _earlyEntries = new();
        private bool _pageReady;
        private bool _closed;

        private ServoDevTools(ServoWebViewControl target)
        {
            _target = target;

            _view = new ServoWebViewControl
            {
                Dock = DockStyle.Fill,
                Url = "data:text/html;base64,"
                    + Convert.ToBase64String(Encoding.UTF8.GetBytes(PageHtml)),
            };
            _window = new Form
            {
                Text = "Servo Mini-DevTools",
                ClientSize = new Size(780, 500),
                StartPosition = FormStartPosition.Manual,
                ShowIcon = false,
            };
            Form? hostForm = target.FindForm();
            _window.Location = new Point(
                (hostForm?.Location.X ?? 60) + 60, (hostForm?.Location.Y ?? 60) + 40);
            _window.Controls.Add(_view);

            _view.WebMessageReceived += OnPageMessage;
            _window.FormClosed += (_, _) => Close();

            // P31: Die Konsole kommt nativ aus dem Kern (show_console_message) —
            // der fruehere UserScript-Hook auf console.* war doppelte Arbeit.
            target.ConsoleMessage += OnTargetConsole;
            target.PageClosed += OnTargetClosed;
        }

        /// <summary>Das Control, dessen Konsole/Auswertung dieses Panel spiegelt.</summary>
        public ServoWebViewControl Target => _target;

        /// <summary>Die Inspect-Seite hat sich beim Host gemeldet (Protokoll bereit).</summary>
        public bool PageReady => _pageReady;

        /// <summary>
        /// Öffnet das Panel für <paramref name="target"/>, wenn es nicht schon
        /// offen ist, und aktiviert es. Wirft <see cref="InvalidOperationException"/>,
        /// wenn das Ziel schon entsorgt ist.
        /// </summary>
        public static ServoDevTools Open(ServoWebViewControl target)
        {
            ArgumentNullException.ThrowIfNull(target);
            lock (Panels)
            {
                if (target.IsDisposed)
                {
                    throw new InvalidOperationException("Ziel-Control ist entsorgt.");
                }
                if (Panels.TryGetValue(target, out ServoDevTools? panel))
                {
                    panel._window.Activate();
                    return panel;
                }
                var created = new ServoDevTools(target);
                Panels.Add(target, created);
                created._window.Show();
                return created;
            }
        }

        /// <summary>Panel für <paramref name="target"/> öffnen oder schließen (F12-Punkt).</summary>
        public static void Toggle(ServoWebViewControl target)
        {
            ArgumentNullException.ThrowIfNull(target);
            lock (Panels)
            {
                if (Panels.TryGetValue(target, out ServoDevTools? panel))
                {
                    panel.Close();
                    return;
                }
            }
            if (!target.IsDisposed)
            {
                Open(target);
            }
        }

        /// <summary>Schließt das Panel und meldet den Konsole-Zweig vom Ziel ab.</summary>
        public void Close()
        {
            if (_closed)
            {
                return;
            }
            _closed = true;
            lock (Panels)
            {
                Panels.Remove(_target);
            }
            _target.ConsoleMessage -= OnTargetConsole;
            _target.PageClosed -= OnTargetClosed;
            _view.Dispose();
            if (!_window.IsDisposed)
            {
                _window.Close();
            }
        }

        // -------------------------------------------------------------------
        // Konsole: nativer Kanal des Kerns (P31)
        // -------------------------------------------------------------------

        /// <summary>
        /// Jede console.*-Ausgabe und jeder Kern-Fehler (uncaught exception,
        /// unhandled rejection) kommt schon vorformatiert aus dem Shim —
        /// Level-Code in Servos ConsoleLogLevel-Reihenfolge, in Logs
        /// umzuloesen.
        /// </summary>
        private void OnTargetConsole(int level, string message)
        {
            if (_closed)
            {
                return;
            }
            DeliverToPanel(new
            {
                devtools = "log",
                level = LevelName(level),
                args = new[] { message },
                url = _target.Url ?? string.Empty,
            });
        }

        /// <summary>Level-Code (0 Log … 7 Table) in den Panel-Namen uebertragen.</summary>
        private static string LevelName(int code) => code switch
        {
            0 => "log",
            1 => "debug",
            2 => "info",
            3 => "warn",
            4 => "error",
            5 => "trace",
            6 => "dir",
            7 => "table",
            _ => "log",
        };

        // -------------------------------------------------------------------
        // Protokoll Seite <-> Host (Envelope {ev:...}/{cmd:...}, P12-Transport)
        // -------------------------------------------------------------------

        /// <summary>Ein Panel-Protokollumschlag an die Inspect-Seite weiterreichen;
        /// vor der ready-Meldung puffern (Panel-Anfang, wie bisher).</summary>
        private void DeliverToPanel(object message)
        {
            string json = JsonSerializer.Serialize(message);
            if (_pageReady)
            {
                PostRawToPage(json);
            }
            else if (_earlyEntries.Count < 200)
            {
                _earlyEntries.Enqueue(json);
            }
        }

        private void OnTargetClosed(string? reason)
        {
            DeliverToPanel(new { ev = "detached", reason });
        }

        private void OnPageMessage(ServoWebMessageEventArgs m)
        {
            if (_closed
                || m.Body.ValueKind != JsonValueKind.Object
                || !m.Body.TryGetProperty("cmd", out JsonElement cmd)
                || cmd.ValueKind != JsonValueKind.String)
            {
                return;
            }
            switch (cmd.GetString())
            {
                case "ready":
                    _pageReady = true;
                    PostToPage(new { ev = "hello", url = _target.Url, title = _target.PageTitle });
                    _window.Text = "Servo Mini-DevTools - " + (_target.Url ?? "ohne Ziel-URL");
                    while (_earlyEntries.Count > 0)
                    {
                        PostRawToPage(_earlyEntries.Dequeue());
                    }
                    break;

                case "eval":
                    if (m.Body.TryGetProperty("id", out JsonElement id)
                        && m.Body.TryGetProperty("expr", out JsonElement expr)
                        && expr.ValueKind == JsonValueKind.String)
                    {
                        _ = EvalAsync(id.GetRawText(), expr.GetString()!);
                    }
                    break;

                case "reload":
                    _ = FeedToPage("location.reload()");
                    break;
            }
        }

        /// <summary>Ausdruck im Ziel auswerten; das P11-Ergebnis unverändert
        /// als result beilegen (Platzhalter für DOM-Knoten inklusive).</summary>
        private async Task EvalAsync(string idJson, string expr)
        {
            string resultJson;
            try
            {
                ServoJsResult r = await _target.EvaluateJavaScriptAsync(expr);
                resultJson = r.RawJson;
            }
            catch (Exception e) when (e is InvalidOperationException or ObjectDisposedException)
            {
                resultJson = """{"ok":false,"kind":"detached","message":"Ziel-Control nicht mehr verfuegbar."}""";
            }
            if (_closed || !_pageReady)
            {
                return;
            }
            // RawJson in die Huelle einbetten (als Wert, nicht als String).
            using (JsonDocument doc = JsonDocument.Parse(
                $$"""{"ev":"eval","id":{{idJson}},"result":{{resultJson}}}"""))
            {
                PostRawToPage(doc.RootElement.GetRawText());
            }
        }

        /// <summary>Fire-and-forget-Eval im Ziel (reload-Knopf); Fehler laufen
        /// unsichtbar ins Leere - die Seite antwortet darauf nicht.</summary>
        private async Task FeedToPage(string script)
        {
            try
            {
                await _target.EvaluateJavaScriptAsync(script);
            }
            catch (Exception e) when (e is InvalidOperationException or ObjectDisposedException)
            {
            }
        }

        private void PostToPage(object message)
        {
            if (!_closed && _view is { IsDisposed: false })
            {
                _view.PostWebMessage(message);
            }
        }

        private void PostRawToPage(string jsonMessage)
        {
            if (!_closed && _view is { IsDisposed: false })
            {
                _view.PostWebMessageAsJson(jsonMessage);
            }
        }

        private static string LoadPageHtml()
        {
            Assembly asm = typeof(ServoDevTools).Assembly;
            using Stream? stream = asm.GetManifestResourceStream("ServoWebView.DevTools.html")
                ?? throw new InvalidOperationException(
                    "Eingebettete DevTools-Seite fehlt (logischer Name ServoWebView.DevTools.html).");
            using var reader = new StreamReader(stream, Encoding.UTF8);
            return reader.ReadToEnd();
        }
    }
}
