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
    /// (P31). Seit P38 zusätzlich ein Inspektor-Reiter, wenn Servos
    /// DevTools-Server lauscht (<see cref="ServoWebViewControl.DevToolsPort"/>
    /// &gt; 0): DOM-Baum, Style-Regeln und Auswahl-Hervorhebung laufen dann
    /// über das Remote Debugging Protocol (eigener Mini-Client,
    /// <see cref="ServoRdp"/>) — dieselben Actoren, die auch ein
    /// Firefox-Client benutzt. Ohne Server bleibt das Fenster ein reines
    /// Konsolen-Panel. Das DOM erscheint sonst nur als String-Snapshot, und
    /// die Konsole beginnt beim Anhängen (keine Historie vorher). Aufruf vom
    /// UI-Thread.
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

        // P38: RDP-Zweig (Inspektor) — die Actor-Namen gelten je Verbindung
        // und werden bei Navigation/Re-Attach neu geholt.
        private readonly string _rdpToken = Guid.NewGuid().ToString("N");
        private int _probing;
        private volatile ServoRdp? _rdp;
        private volatile string? _walkerActor;
        private volatile string? _pageStyleActor;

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

            // P38: Lauscht der DevTools-Server (DevToolsServerEnabled), vom
            // Ziel-Tab aus die Inspektor-Actoren suchen; sonst bleibt es ein
            // reines Konsolen-Panel und die Seite zeigt einen Hinweistext.
            if (ServoWebViewControl.DevToolsPort > 0)
            {
                _ = ProbeRdpAsync(reattach: false);
            }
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
            // P38: RDP-Verbindung zueren und die Sonde aus dem Ziel entfernen.
            ServoRdp? rdp = _rdp;
            _rdp = null;
            rdp?.Dispose();
            _ = FeedToPage(
                "window.__servoDtProbes && delete window.__servoDtProbes['" + _rdpToken + "']");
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
                    PostToPage(new
                    {
                        ev = "hello",
                        url = _target.Url,
                        title = _target.PageTitle,
                        server = ServoWebViewControl.DevToolsPort, // P38: >0 = Inspektor moeglich
                    });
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

                // --- P38: Inspektor-Kommandos (RDP an Servos DevTools-Server) ---
                case "tree.root":
                    _ = RdpAsync("tree.root", async () =>
                    {
                        JsonElement r = await NeedRdp().CallAsync(
                            NeedWalkerActor(), "documentElement");
                        DeliverToPanel(new
                        {
                            ev = "tree.root",
                            node = NodeLite(r.GetProperty("node")),
                        });
                    });
                    break;

                case "tree.children":
                    if (m.Body.TryGetProperty("actor", out JsonElement actorEl)
                        && actorEl.ValueKind == JsonValueKind.String)
                    {
                        string actor = actorEl.GetString()!;
                        _ = RdpAsync("tree.children", async () =>
                        {
                            JsonElement r = await NeedRdp().CallAsync(
                                NeedWalkerActor(), "children",
                                new() { ["node"] = actor });
                            DeliverToPanel(new
                            {
                                ev = "tree.children",
                                parent = actor,
                                nodes = NodeArrayLite(r.GetProperty("nodes")),
                            });
                        });
                    }
                    break;

                case "style.applied":
                    if (m.Body.TryGetProperty("actor", out JsonElement actor2)
                        && actor2.ValueKind == JsonValueKind.String)
                    {
                        string actor = actor2.GetString()!;
                        _ = RdpAsync("style.applied", async () =>
                        {
                            JsonElement r = await NeedRdp().CallAsync(
                                NeedPageStyle(), "getApplied",
                                new() { ["node"] = actor });
                            DeliverToPanel(new
                            {
                                ev = "style.applied",
                                actor,
                                rules = AppliedLite(r.GetProperty("entries")),
                            });
                        });
                    }
                    break;

                case "node.html":
                    if (m.Body.TryGetProperty("actor", out JsonElement actor3)
                        && actor3.ValueKind == JsonValueKind.String)
                    {
                        string actor = actor3.GetString()!;
                        bool outer = m.Body.TryGetProperty("outer", out JsonElement o)
                            && o.ValueKind == JsonValueKind.True;
                        _ = RdpAsync("node.html", async () =>
                        {
                            JsonElement r = await NeedRdp().CallAsync(
                                NeedWalkerActor(), outer ? "outerHTML" : "innerHTML",
                                new() { ["node"] = actor });
                            JsonElement v = r.GetProperty("value");
                            DeliverToPanel(new
                            {
                                ev = "node.html",
                                actor,
                                text = v.TryGetProperty("initial", out JsonElement init)
                                    ? init.GetString() : "",
                                length = v.TryGetProperty("length", out JsonElement len)
                                    ? len.GetInt32() : 0,
                            });
                        });
                    }
                    break;

                case "select":
                case "unselect":
                case "hover":
                    // Kein RDP-Verkehr: highlighter.show/.hide loest im Servo-Kern
                    // einen Panic aus, sobald der Script-Kanal einer Pipeline
                    // weggerissen ist (navigation/tab-wechsel) — die gesamte
                    // Server-Verbindung stirbt still (P38-Grenze, siehe
                    // docs/plans/p38-…md). Die Servo-aktuelle Version von
                    // HighlighterActor bewirkt oberflaechlich ohnehin nichts
                    // ("it only replies and changes nothing"); die Auswahl
                    // markiert nur das Panel selbst.
                    break;

                case "rdp.retry":
                    _ = ProbeRdpAsync(reattach: true);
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

        // -------------------------------------------------------------------
        // P38: RDP-Zweig — Inspektor über Servos eigenen DevTools-Server
        // -------------------------------------------------------------------

        /// <summary>
        /// Verbindung zum hiesigen DevTools-Server und Ziel-Tab suchen: erst
        /// root/listTabs, dann Erkennung — Token-Sonde (im Ziel wird
        /// <c>window.__servoDtProbes[token]=1</c> gesetzt und pro Tab über
        /// <c>consoleActor.evaluateJS</c> zurückgelesen), danach URL-Vergleich,
        /// danach das selected-Flag, zuletzt der erste Tab. Merkt die Actor-
        /// Namen walker/pageStyle und meldet das Ergebnis als
        /// <c>ev:rdp</c> an die Panel-Seite.
        /// </summary>
        private async Task ProbeRdpAsync(bool reattach)
        {
            int port = ServoWebViewControl.DevToolsPort;
            if (_closed || port <= 0)
            {
                return;
            }
            ServoRdp? rdp = null;
            try
            {
                if (reattach)
                {
                    ServoRdp? old = _rdp;
                    _rdp = null;
                    old?.Dispose();
                }
                rdp = await ServoRdp.ConnectAsync(port);
                await rdp.CallAsync("root", "connect",
                    new() { ["forwardedTypes"] = Array.Empty<string>() });
                // Sonde ins Ziel (P11-Kanal); bei blockierten Skripten (P32)
                // scheitert sie still und die URL-Regel greift.
                try
                {
                    await _target.EvaluateJavaScriptAsync(
                        "(window.__servoDtProbes=window.__servoDtProbes||{})['"
                        + _rdpToken + "']=1");
                }
                catch (Exception) when (!_closed)
                {
                }
                JsonElement tabsReply = await rdp.CallAsync("root", "listTabs");
                if (!tabsReply.TryGetProperty("tabs", out JsonElement tabArr)
                    || tabArr.ValueKind != JsonValueKind.Array)
                {
                    throw new InvalidOperationException("listTabs brachte keine Tabs.");
                }
                var candidates = new List<(string tabActor, JsonElement frame)>();
                foreach (JsonElement tab in tabArr.EnumerateArray())
                {
                    string tabActor = tab.GetProperty("actor").GetString()!;
                    JsonElement targetReply = await rdp.CallAsync(tabActor, "getTarget");
                    candidates.Add((tabActor, targetReply.GetProperty("frame")));
                }
                (string tabActor, JsonElement frame)? chosen = null;
                foreach ((string tabActor, JsonElement frame) c in candidates)
                {
                    if (await ProbeTabAsync(rdp, c.frame))
                    {
                        chosen = c;
                        break;
                    }
                }
                chosen ??= candidates.FirstOrDefault(c =>
                    UrlOf(c.frame) == (_target.Url ?? string.Empty));
                if (chosen?.tabActor is null)
                {
                    chosen = candidates.FirstOrDefault(c =>
                        c.frame.TryGetProperty("selected", out JsonElement s)
                        && s.ValueKind == JsonValueKind.True);
                }
                if (chosen?.tabActor is null && candidates.Count > 0)
                {
                    chosen = candidates[0];
                }
                if (chosen?.tabActor is null)
                {
                    throw new InvalidOperationException("Kein inspizierbarer Tab gefunden.");
                }

                JsonElement frame = chosen.Value.frame;
                string inspector = frame.GetProperty("inspectorActor").GetString()!;
                JsonElement w = await rdp.CallAsync(inspector, "getWalker");
                JsonElement ps = await rdp.CallAsync(inspector, "getPageStyle");
                _walkerActor = w.GetProperty("walker").GetProperty("actor").GetString();
                _pageStyleActor = ps.GetProperty("pageStyle").GetProperty("actor").GetString();
                rdp.Notification += OnRdpNotification;
                rdp.Faulted += e => DeliverToPanel(new
                {
                    ev = "rdp",
                    ok = false,
                    why = "Server-Verbindung getrennt"
                        + (e is null ? "" : ": " + e.Message),
                });
                _rdp = rdp;
                DeliverToPanel(new
                {
                    ev = "rdp",
                    ok = true,
                    url = UrlOf(frame),
                    title = frame.TryGetProperty("title", out JsonElement ti)
                        ? ti.GetString() : string.Empty,
                });
            }
            catch (Exception e) when (!_closed)
            {
                rdp?.Dispose();
                DeliverToPanel(new { ev = "rdp", ok = false, why = e.Message });
            }
        }

        /// <summary>true, wenn im frame-Knoten dieses Tabs unsere Sonde hängt.</summary>
        private async Task<bool> ProbeTabAsync(ServoRdp rdp, JsonElement frame)
        {
            try
            {
                if (!frame.TryGetProperty("consoleActor", out JsonElement ca)
                    || ca.ValueKind != JsonValueKind.String)
                {
                    return false;
                }
                JsonElement r = await rdp.CallAsync(ca.GetString()!, "evaluateJS",
                    new()
                    {
                        ["text"] = "Object.keys(window.__servoDtProbes||{}).join(',')",
                    });
                return r.TryGetProperty("result", out JsonElement res)
                    && res.GetRawText().Contains(_rdpToken, StringComparison.Ordinal);
            }
            catch (Exception) when (!_closed)
            {
                return false;
            }
        }

        private static string UrlOf(JsonElement frame) =>
            frame.TryGetProperty("url", out JsonElement u) ? u.GetString() ?? "" : "";

        /// <summary>Push-Meldungen des Servers (kein Antwortpaket) in
        /// Panel-Halbzeuge uebersetzen.</summary>
        private void OnRdpNotification(JsonElement el)
        {
            if (_closed || !el.TryGetProperty("type", out JsonElement t)
                || t.ValueKind != JsonValueKind.String)
            {
                return;
            }
            switch (t.GetString())
            {
                case "newMutations":
                    // Bewusst kein getMutations-Pull: beim Verbindungsende leert
                    // der Upstream-Server seine Script-Zuordnungen
                    // (purge_client_session_actors, actor.rs:423), der Walker
                    // behaelt aber seine Mutations-Warteschlange mit Knoten des
                    // alten Skripts. Die erste Uebersetzung nach einer (Re-)
                    // Verbindung panic-t dann den Server-Thread („No actor for
                    // script id", actor.rs:370/382 — P38-Grenze). Die lebende
                    // Attribut-Anzeige faellt dafuer aus; der Baum zeigt den
                    // Zustand ohnehin aktuell.
                    break;
                case "root-available":
                    // Neues Dokument am Walker (Navigation).
                    DeliverToPanel(new { ev = "rdpevent", what = "root" });
                    break;
            }
        }

        /// <summary>RDP-Arbeit fuer ein Panel-Kommando; Fehler laufen als
        /// <c>ev:rdperror</c> zurueck (die Seite zeigt sie im Inspektor an).
        /// Haengt eine Anfrage in einer toten Server-Verbindung (upstream-
        /// Bedingter Thread-Tod hinter lassem Socket), fuehrt genau eine
        /// Neueverbindung mit Versuch des Kommandos nach.</summary>
        private async Task RdpAsync(string what, Func<Task> body)
        {
            try
            {
                await body();
            }
            catch (Exception e) when (!_closed)
            {
                DeliverToPanel(new { ev = "rdperror", what,
                    message = e.Message + " — versuche Neueverbindung." });
                if (Interlocked.CompareExchange(ref _probing, 1, 0) == 0)
                {
                    try { await ProbeRdpAsync(reattach: true); }
                    finally { Interlocked.Exchange(ref _probing, 0); }
                    if (_rdp is { IsClosed: false })
                    {
                        try
                        {
                            await body();
                        }
                        catch (Exception e2) when (!_closed)
                        {
                            DeliverToPanel(new { ev = "rdperror", what,
                                message = "Nach Neueverbindung erneut fehlgeschlagen: "
                                    + e2.Message });
                        }
                    }
                }
            }
        }

        private ServoRdp NeedRdp()
        {
            ServoRdp? rdp = _rdp;
            return rdp is { IsClosed: false }
                ? rdp
                : throw new InvalidOperationException(
                    "Keine DevTools-Server-Verbindung — DevToolsServerEnabled (bzw. "
                    + "SERVO_DEVTOOLS=1) vor der ersten View setzen, dann „Neu verbinden“.");
        }

        private string NeedWalkerActor() => _walkerActor
            ?? throw new InvalidOperationException("Walker-Actor nicht bereit (Neu verbinden?).");

        private string NeedPageStyle() => _pageStyleActor
            ?? throw new InvalidOperationException("PageStyle-Actor nicht bereit (Neu verbinden?).");

        /// <summary>Knotenform auf die Panel-Beduerfnisse reduzieren (die
        /// Firefox-UI-Felder bleiben draussen).</summary>
        private static Dictionary<string, object?> NodeLite(JsonElement node)
        {
            var lite = new Dictionary<string, object?>();
            foreach (string prop in new[]
            {
                "actor", "nodeName", "nodeType", "nodeValue", "displayType",
                "numChildren", "isDisplayed",
            })
            {
                if (node.TryGetProperty(prop, out JsonElement v))
                {
                    lite[prop] = v.Clone();
                }
            }
            if (node.TryGetProperty("attrs", out JsonElement attrs)
                && attrs.ValueKind == JsonValueKind.Array)
            {
                var list = new List<Dictionary<string, string>>(attrs.GetArrayLength());
                foreach (JsonElement a in attrs.EnumerateArray())
                {
                    list.Add(new()
                    {
                        ["name"] = StrOf(a, "name"),
                        ["value"] = StrOf(a, "value"),
                    });
                }
                lite["attrs"] = list;
            }
            if (node.TryGetProperty("inlineTextChild", out JsonElement itc)
                && itc.ValueKind == JsonValueKind.Object)
            {
                lite["inlineTextChild"] = NodeLite(itc);
            }
            return lite;
        }

        private static List<Dictionary<string, object?>> NodeArrayLite(JsonElement arr)
        {
            var nodes = new List<Dictionary<string, object?>>(arr.GetArrayLength());
            foreach (JsonElement n in arr.EnumerateArray())
            {
                nodes.Add(NodeLite(n));
            }
            return nodes;
        }

        /// <summary>getApplied-Eintraege zu {selector, declarations, inherited}
        /// verdichten; die Regel-Actoren selbst werden nicht weitergereicht
        /// (v1 zeigt an, editiert nicht — P31-Grenze).</summary>
        private static List<Dictionary<string, object?>> AppliedLite(JsonElement entries)
        {
            var rules = new List<Dictionary<string, object?>>();
            foreach (JsonElement e in entries.EnumerateArray())
            {
                var row = new Dictionary<string, object?>
                {
                    ["inherited"] = e.TryGetProperty("inherited", out JsonElement inh)
                        && inh.ValueKind == JsonValueKind.String,
                };
                if (e.TryGetProperty("rule", out JsonElement rule))
                {
                    string selector = string.Empty;
                    if (rule.TryGetProperty("selectors", out JsonElement sels)
                        && sels.ValueKind == JsonValueKind.Array
                        && sels.GetArrayLength() > 0)
                    {
                        selector = string.Join(", ", sels.EnumerateArray()
                            .Select(s => s.GetString() ?? ""));
                    }
                    row["selector"] = selector;
                    var decls = new List<Dictionary<string, object?>>();
                    if (rule.TryGetProperty("declarations", out JsonElement ds)
                        && ds.ValueKind == JsonValueKind.Array)
                    {
                        foreach (JsonElement d in ds.EnumerateArray())
                        {
                            decls.Add(new()
                            {
                                ["name"] = StrOf(d, "name"),
                                ["value"] = StrOf(d, "value"),
                                ["priority"] = StrOf(d, "priority"),
                                ["used"] = d.TryGetProperty("isUsed", out JsonElement used)
                                    && used.ValueKind == JsonValueKind.Object
                                    && used.TryGetProperty("used", out JsonElement uu)
                                    && uu.GetBoolean(),
                            });
                        }
                    }
                    row["declarations"] = decls;
                }
                rules.Add(row);
            }
            return rules;
        }

        private static string StrOf(JsonElement el, string prop) =>
            el.TryGetProperty(prop, out JsonElement v) && v.ValueKind == JsonValueKind.String
                ? v.GetString() ?? "" : string.Empty;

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
