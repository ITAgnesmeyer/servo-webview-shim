using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;

namespace ServoWebView
{
    /// <summary>
    /// Schlanker Client für das Remote Debugging Protocol, das Servos
    /// eingebauter DevTools-Server spricht (P38 — nur Transport, die
    /// Actor-Semantik kennt <see cref="ServoDevTools"/>). Der Kanal ist ein
    /// reiner TCP-Strom mit <c>ByteLaenge:JSON</c>-Paketen (ASCII-Dezimalzahl,
    /// Doppelpunkt, UTF-8-Bytes; kein HTTP). Requests werden global
    /// serialisiert — der Kern antwortet je Actor in Reihenfolge, und ein
    /// Panel ist der einzige Kunde dieser Verbindung. Der Server schickt beim
    /// Verbinden unaufgefordert das root-Form; das wird hier nur konsumiert.
    /// </summary>
    internal sealed class ServoRdp : IDisposable
    {
        private readonly TcpClient _client;
        private readonly NetworkStream _stream;
        private readonly SemaphoreSlim _gate = new(1, 1);
        private readonly CancellationTokenSource _shutdown = new();
        private TaskCompletionSource<JsonElement>? _pending;
        private int _closed; // 0 = an, 1 = zu (Interlocked)

        /// <summary>Meldung ohne korrelierte Antwort (Typ-Feld im Paket),
        /// z. B. <c>newMutations</c> vom Walker. Lief im Receive-Loop-Faden.</summary>
        public event Action<JsonElement>? Notification;

        /// <summary>Wird gesetzt, wenn der Strom endet (Server zu, Verbindung
        /// abgewiesen oder Netzwerkfehler) — der Lauf endet danach.</summary>
        public event Action<Exception?>? Faulted;

        private ServoRdp(TcpClient client)
        {
            _client = client;
            _stream = client.GetStream();
        }

        public bool IsClosed => Volatile.Read(ref _closed) != 0;

        /// <summary>Verbindet sich mit dem Loopback-Server auf
        /// <paramref name="port"/> und hat danach Sprechbereitschaft
        /// (root-Form konsumiert). Wirft bei Verbindungsablehnung.</summary>
        public static async Task<ServoRdp> ConnectAsync(int port)
        {
            var client = new TcpClient();
            client.NoDelay = true;
            try
            {
                await client.ConnectAsync(IPAddress.Loopback, port);
            }
            catch
            {
                client.Dispose();
                throw;
            }
            var rdp = new ServoRdp(client);
            // Das root-Form kommt unaufgefordert vor jeder eigenen Anfrage. Der
            // Server schickt es erst, nachdem der Host die Verbindung freigegeben
            // hat — bleibt es aus, hangt die Annahme, also Timeout als Sicherung.
            Task<JsonElement?> rootForm = rdp.ReadPacketAsync();
            if (await Task.WhenAny(rootForm, Task.Delay(6000)) != rootForm)
            {
                client.Dispose();
                throw new IOException("Kein root-Handshake vom DevTools-Server "
                    + "innerhalb von 6 s (Verbindungsanfrage womöglich nicht beantwortet?).");
            }
            if (await rootForm is null)
            {
                client.Dispose();
                throw new IOException("DevTools-Server hat den root-Handshake nicht gesendet "
                    + "(lauscht der Server wirklich, und sind Verbindungen erlaubt?).");
            }
            rdp.StartLoop();
            return rdp;
        }

        /// <summary>Ein Request an einen Actor (flache Parameter wie im RDP:
        /// <c>to</c>, <c>type</c> und die übrigen Felder nebeneinander).
        /// Antwort = erstes Paket ohne Typ-Feld; Fehlerpakete (with
        /// <c>error</c>) werden als Exception geworfen. Nach
        /// <paramref name="timeoutMs"/> ms ohne Antwort wirft die Methode
        /// <see cref="TimeoutException"/> — ein Haengen bleibt so sichtbar.</summary>
        public async Task<JsonElement> CallAsync(
            string to, string type, Dictionary<string, object?>? args = null,
            int timeoutMs = 20000)
        {
            ObjectDisposedException.ThrowIf(IsClosed, this);
            await _gate.WaitAsync();
            try
            {
                ObjectDisposedException.ThrowIf(IsClosed, this);
                var tcs = new TaskCompletionSource<JsonElement>(
                    TaskCreationOptions.RunContinuationsAsynchronously);
                _pending = tcs;
                var req = new Dictionary<string, object?> { ["to"] = to, ["type"] = type };
                if (args is not null)
                {
                    foreach ((string k, object? v) in args)
                    {
                        req[k] = v;
                    }
                }
                await WritePacketAsync(JsonSerializer.SerializeToUtf8Bytes(req));
                Task done = await Task.WhenAny(
                    tcs.Task, Task.Delay(timeoutMs, _shutdown.Token));
                if (done != tcs.Task)
                {
                    throw new TimeoutException(
                        $"RDP-Anfrage '{type}' an {to}: keine Antwort nach {timeoutMs / 1000} s.");
                }
                return await tcs.Task;
            }
            finally
            {
                _pending = null;
                _gate.Release();
            }
        }

        public void Dispose()
        {
            if (Interlocked.Exchange(ref _closed, 1) != 0)
            {
                return;
            }
            _shutdown.Cancel();
            try
            {
                _stream.Dispose();
            }
            catch (Exception)
            {
            }
            _client.Dispose();
            _pending?.TrySetException(new IOException("RDP-Verbindung geschlossen."));
        }

        // -------------------------------------------------------------------
        // Framing und Receive-Loop
        // -------------------------------------------------------------------

        private async Task WritePacketAsync(byte[] jsonBytes)
        {
            byte[] prefix = Encoding.ASCII.GetBytes(jsonBytes.Length + ":");
            await _stream.WriteAsync(prefix);
            await _stream.WriteAsync(jsonBytes);
        }

        /// <summary>Liest ein Paket oder null bei Stromende.</summary>
        private async Task<JsonElement?> ReadPacketAsync()
        {
            // Laengenzaehler zeichenweise bis Doppelpunkt (der Strom ist genau
            // so getaktet wie Servos eigene read_json_packet-Seite).
            int length = 0;
            bool sawDigit = false;
            byte[] one = new byte[1];
            while (true)
            {
                int n = await _stream.ReadAsync(one);
                if (n == 0)
                {
                    return null;
                }
                byte b = one[0];
                if (b == (byte)':')
                {
                    break;
                }
                if (b < (byte)'0' || b > (byte)'9')
                {
                    throw new IOException(
                        $"RDP-Framing: unerwartetes Byte {b} im Längenpräfix.");
                }
                length = length * 10 + (b - '0');
                sawDigit = true;
            }
            if (!sawDigit)
            {
                throw new IOException("RDP-Framing: leeres Längenpräfix.");
            }
            byte[] buf = new byte[length];
            int done = 0;
            while (done < length)
            {
                int n = await _stream.ReadAsync(buf.AsMemory(done));
                if (n == 0)
                {
                    throw new IOException("RDP-Strom mitten im Paket beendet.");
                }
                done += n;
            }
            using JsonDocument doc = JsonDocument.Parse(buf);
            return doc.RootElement.Clone();
        }

        private void StartLoop() => _ = Task.Run(async () =>
        {
            Exception? fault = null;
            try
            {
                while (!IsClosed)
                {
                    JsonElement? packet = await ReadPacketAsync();
                    if (packet is null)
                    {
                        break; // Server hat sauber geschlossen
                    }
                    JsonElement el = packet.Value;
                    bool isNotification = el.ValueKind == JsonValueKind.Object
                        && el.TryGetProperty("type", out JsonElement t)
                        && t.ValueKind == JsonValueKind.String;
                    TaskCompletionSource<JsonElement>? pending = _pending;
                    if (!isNotification && pending is not null)
                    {
                        if (el.TryGetProperty("error", out JsonElement err))
                        {
                            pending.TrySetException(new InvalidOperationException(
                                "RDP-Fehler: " + err.GetRawText()));
                        }
                        else
                        {
                            pending.TrySetResult(el);
                        }
                    }
                    else
                    {
                        Notification?.Invoke(el);
                    }
                }
            }
            catch (Exception e)
            {
                fault = e;
            }
            Interlocked.Exchange(ref _closed, 1);
            _pending?.TrySetException(fault is not null
                ? new IOException("RDP-Verbindung verloren: " + fault.Message, fault)
                : new IOException("RDP-Verbindung vom Server geschlossen."));
            Faulted?.Invoke(fault);
        });
    }
}
