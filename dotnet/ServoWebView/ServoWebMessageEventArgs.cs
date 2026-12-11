using System.Text.Json;

namespace ServoWebView
{
    /// <summary>
    /// Argumente des <see cref="ServoWebViewControl.WebMessageReceived"/>-Ereignisses:
    /// eine Nachricht, die die Seite per <c>window.chrome.webview.postMessage</c>
    /// an den Host gesandt hat (WebView2-artig, P12).
    /// </summary>
    public sealed class ServoWebMessageEventArgs : EventArgs
    {
        internal ServoWebMessageEventArgs(JsonElement body) => Body = body;

        /// <summary>
        /// Der Nachrichtenkörper als JSON-Wert (String, Zahl, Array, Objekt,
        /// true/false oder null). Inhalt aus der Seite — vor Vertrauensschritten
        /// Typ und Werte pruefen; <see cref="TryGetString"/> und
        /// <see cref="TryGetNumber"/> fuehren die gaengigen Faelle.
        /// </summary>
        public JsonElement Body { get; }

        /// <summary>Eine String-Nachricht?</summary>
        public bool TryGetString(out string? text)
        {
            if (Body.ValueKind == JsonValueKind.String)
            {
                text = Body.GetString();
                return true;
            }
            text = null;
            return false;
        }

        /// <summary>Eine Zahlen-Nachricht?</summary>
        public bool TryGetNumber(out double number)
        {
            number = 0;
            return Body.ValueKind == JsonValueKind.Number && Body.TryGetDouble(out number);
        }

        /// <inheritdoc/>
        public override string ToString() => Body.GetRawText();
    }
}
