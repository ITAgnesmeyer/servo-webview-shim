using System.Reflection;
using System.Text;
using System.Text.Json;

namespace ServoWebView
{
    /// <summary>
    /// Mini-DevTools für ein <see cref="ServoWebViewControl"/> (P13): ein
    /// zusätzliches Fenster, dessen Inhalt selbst eine Servo-Seite ist -
    /// Konsolenansicht und Auswertung von Ausdrücken, komplett über den
    /// Message-Kanal (P12) und die JS-Auswertung (P11) gefahren. Kein CDP oder
    /// Firefox-DevTools-Protokoll (das hat Servo nicht); das DOM erscheint nur
    /// als String-Snapshot, und die Konsole beginnt beim Anhängen (keine
    /// Historie vorher). Aufruf vom UI-Thread.
    /// </summary>
    public sealed class ServoDevTools
    {
        private static readonly Dictionary<ServoWebViewControl, ServoDevTools> Panels = new();
        private static readonly string PageHtml = LoadPageHtml();

        private readonly ServoWebViewControl _target;
        private readonly ServoWebViewControl _view;
        private readonly Form _window;
        private readonly Queue<string> _earlyEntries = new();
        private uint _hookScriptId;
        private bool _hookRegistered;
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

            target.WebMessageReceived += OnTargetMessage;
            target.PageClosed += OnTargetClosed;
            target.PageInfoChanged += OnTargetPageInfo;
            EnsureHook();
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

        /// <summary>Schließt das Panel und löst den Konsole-Hook vom Ziel ab.</summary>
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
            _target.WebMessageReceived -= OnTargetMessage;
            _target.PageClosed -= OnTargetClosed;
            _target.PageInfoChanged -= OnTargetPageInfo;
            try
            {
                if (_hookRegistered)
                {
                    _target.RemoveUserScript(_hookScriptId);
                }
            }
            catch (Exception e) when (e is InvalidOperationException or ObjectDisposedException)
            {
                // Ziel gerade weg - der Hook geht mit der View unter.
            }
            _view.Dispose();
            if (!_window.IsDisposed)
            {
                _window.Close();
            }
        }

        // -------------------------------------------------------------------
        // Hook: Konsole der Seite abfangen (UserScript + Sofort-Injection)
        // -------------------------------------------------------------------

        /// <summary>
        /// Der Hook läuft in jedem Window (UserScript-Injection pro Dokument);
        /// idempotent ueber das Flag, damit Doppel-Injection (UserScript +
        /// Eval ins offene Dokument) nicht stoert. Eintraege aus iframes werden
        /// nach Moeglichkeit an das Top-Window weitergereicht (prozessintern);
        /// sonst bleiben sie in der Frame-Queue liegen.
        /// </summary>
        private const string ConsoleHookScript = """
            (function () {
              if (window.__servoDevtools) { return; }
              window.__servoDevtools = true;
              function fmt(v) {
                try {
                  var t = typeof v;
                  if (t === 'string') { return v; }
                  if (v === null) { return 'null'; }
                  if (t === 'undefined') { return 'undefined'; }
                  if (t === 'number' || t === 'boolean') { return String(v); }
                  if (t === 'function') { return 'function ' + (v.name || 'anonymous') + '()'; }
                  if (v instanceof Node) { return '<' + String(v.nodeName || '?').toLowerCase() + '>'; }
                  var s = JSON.stringify(v, function (k, x) {
                    if (typeof x === 'function') { return '[Function]'; }
                    if (x instanceof Node) { return '<' + String(x.nodeName || '?').toLowerCase() + '>'; }
                    return x;
                  });
                  if (s === undefined) { return String(v); }
                  return s.length > 4000 ? s.slice(0, 4000) + ' ...[abgeschnitten]' : s;
                } catch (e) {
                  return '[wert nicht darstellbar]';
                }
              }
              function send(level, args) {
                try {
                  if (!(window.chrome && window.chrome.webview)) { return; }
                  var msg = {
                    devtools: 'log', level: level,
                    args: Array.prototype.map.call(args, fmt),
                    url: String(location.href || ''),
                  };
                  try {
                    if (window.top !== window && window.top.chrome
                        && window.top.chrome.webview && window.top.chrome.webview.__servoBridge) {
                      window.top.chrome.webview.postMessage(msg);
                      return;
                    }
                  } catch (e) { /* prozessfremdes Top-Window: lokal senden */ }
                  window.chrome.webview.postMessage(msg);
                } catch (e) { /* die Seite darf am Hook nie scheitern */ }
              }
              ['log', 'info', 'warn', 'error', 'debug'].forEach(function (level) {
                var orig = console[level];
                console[level] = function () {
                  send(level, arguments);
                  if (typeof orig === 'function') { orig.apply(console, arguments); }
                };
              });
              window.addEventListener('error', function (e) {
                var where = e.filename ? ' (' + e.filename + ':' + (e.lineno || 0) + ')' : '';
                send('error', ['Uncaught: ' + (e.message || '?') + where]);
              });
              window.addEventListener('unhandledrejection', function (e) {
                send('error', ['Unhandled promise rejection: ' + fmt(e.reason)]);
              });
            })();
            """;

        /// <summary>Hook mal registrieren (UserScript für folgende Navigationen)
        /// und ins offene Dokument injizieren; vor dem ersten Handle-Aufbau des
        /// Ziels wird beim nächsten Complete erneut versucht.</summary>
        private void EnsureHook()
        {
            if (_hookRegistered || !_target.IsReady)
            {
                return;
            }
            _hookScriptId = _target.AddUserScript(ConsoleHookScript);
            _hookRegistered = _hookScriptId != 0;
            if (_hookRegistered)
            {
                _ = _target.EvaluateJavaScriptAsync(ConsoleHookScript);
            }
        }

        private void OnTargetPageInfo(object? sender, ServoWebViewControl.PageInfoChangedEventArgs e)
        {
            // LoadStatus 2 = Complete; UserScript greift ab dieser Navigation,
            // solange der Registrierungsschritt vorher fehlgeschlagen war.
            if (e.LoadStatus == 2)
            {
                EnsureHook();
            }
        }

        private void OnTargetClosed(string? reason)
        {
            PostToPage(new { ev = "detached", reason });
        }

        // -------------------------------------------------------------------
        // Protokoll Seite <-> Host (Envelope {ev:...}/{cmd:...}, P12-Transport)
        // -------------------------------------------------------------------

        /// <summary>Konsoleinträge des Ziels (Umschläge mit devtools-Eigenschaft)
        /// an die Inspect-Seite weiterreichen; vor der ready-Meldung puffern.</summary>
        private void OnTargetMessage(ServoWebMessageEventArgs m)
        {
            if (_closed
                || m.Body.ValueKind != JsonValueKind.Object
                || !m.Body.TryGetProperty("devtools", out _))
            {
                return;
            }
            string json = m.Body.GetRawText();
            if (_pageReady)
            {
                PostRawToPage(json);
            }
            else if (_earlyEntries.Count < 200)
            {
                _earlyEntries.Enqueue(json);
            }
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
