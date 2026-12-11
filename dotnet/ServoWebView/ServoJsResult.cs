using System.Text.Json;

namespace ServoWebView
{
    /// <summary>
    /// Ergebnis einer JS-Auswertung über <see cref="ServoWebViewControl.EvaluateJavaScriptAsync(string)"/>.
    /// Bei Erfolg trägt <see cref="Value"/> den Rückgabewert des Scripts als JSON
    /// (Servo serialisiert WebDriver-artig: Primitive, Arrays, Objekte; DOM-Knoten
    /// und Funktionen nur als Platzhalter-Objekte <c>{"node":...,"reference":...}</c>).
    /// Bei Misserfolg ist <see cref="IsSuccess"/> false und <see cref="ErrorKind"/>
    /// beschreibt die Art: "evaluation", "compilation", "document-not-found",
    /// "webview-not-ready", "serialization", "internal", "control-not-ready" oder
    /// "rejected" (Auswertung wurde gar nicht erst gestartet).
    /// </summary>
    public sealed class ServoJsResult
    {
        // Der Payload bleibt als Dokument erhalten, damit Value darauf zeigt.
        private readonly JsonDocument? _document;

        private ServoJsResult(
            JsonDocument? document,
            string rawJson,
            bool isSuccess,
            bool isUndefined,
            string? errorKind,
            string? message,
            string? filename,
            long? line,
            long? column,
            string? stack)
        {
            _document = document;
            RawJson = rawJson;
            IsSuccess = isSuccess;
            IsUndefined = isUndefined;
            ErrorKind = errorKind;
            Message = message;
            Filename = filename;
            Line = line;
            Column = column;
            Stack = stack;
        }

        /// <summary>True, wenn das Script lief und sein Wert serialisiert werden konnte.</summary>
        public bool IsSuccess { get; }

        /// <summary>True, wenn der Rückgabewert <c>undefined</c> war (nur bei Erfolg relevant).</summary>
        public bool IsUndefined { get; }

        /// <summary>
        /// Rückgabewert des Scripts als JSON-Element; nur bei <see cref="IsSuccess"/>
        /// gültig (sonst <see cref="JsonValueKind.Undefined"/>).
        /// </summary>
        public JsonElement Value
        {
            get
            {
                if (_document is not null
                    && _document.RootElement.TryGetProperty("value", out JsonElement value))
                {
                    return value;
                }
                return default;
            }
        }

        /// <summary>Fehlerart (Englisch, stabil wie der Shim-Payload); null bei Erfolg.</summary>
        public string? ErrorKind { get; }

        /// <summary>Fehlermeldung der Seite (nur bei "evaluation" gesetzt, sonst ggf. null).</summary>
        public string? Message { get; }

        /// <summary>Dateiname des fehlerhaften Scripts (nur bei "evaluation" möglich).</summary>
        public string? Filename { get; }

        /// <summary>Zeile des Fehlers (nur bei "evaluation" möglich).</summary>
        public long? Line { get; }

        /// <summary>Spalte des Fehlers (nur bei "evaluation" möglich).</summary>
        public long? Column { get; }

        /// <summary>JavaScript-Stack des Fehlers (nur bei "evaluation", kann fehlen).</summary>
        public string? Stack { get; }

        /// <summary>Unveränderter JSON-Payload des Shims (Diagnostic/Protokoll).</summary>
        public string RawJson { get; }

        /// <summary>Der Ansicht nach ein einfacher Zahlenwert?</summary>
        public bool TryGetNumber(out double number)
        {
            number = 0;
            return IsSuccess
                && Value.ValueKind == JsonValueKind.Number
                && Value.TryGetDouble(out number);
        }

        /// <summary>Der Ansicht nach ein String?</summary>
        public bool TryGetString(out string? text)
        {
            if (IsSuccess && Value.ValueKind == JsonValueKind.String)
            {
                text = Value.GetString();
                return true;
            }
            text = null;
            return false;
        }

        /// <summary>Der Ansicht nach ein Boolean?</summary>
        public bool TryGetBoolean(out bool flag)
        {
            if (IsSuccess && Value.ValueKind is JsonValueKind.True or JsonValueKind.False)
            {
                flag = Value.GetBoolean();
                return true;
            }
            flag = false;
            return false;
        }

        /// <inheritdoc/>
        public override string ToString() => RawJson;

        // ------------------------------------------------------------------
        // Erzeugung (aus dem Shim-Payload bzw. als Vorab-Ablehnung)
        // ------------------------------------------------------------------

        /// <summary>Erzeugt das Ergebnis aus dem JSON-Payload des Shims.</summary>
        internal static ServoJsResult FromPayload(string json)
        {
            JsonDocument? document = null;
            try
            {
                document = JsonDocument.Parse(json);
                JsonElement root = document.RootElement;
                if (root.ValueKind == JsonValueKind.Object
                    && root.TryGetProperty("ok", out JsonElement ok)
                    && ok.ValueKind == JsonValueKind.True)
                {
                    bool undefined = root.TryGetProperty("undefined", out JsonElement flag)
                        && flag.ValueKind == JsonValueKind.True;
                    return new ServoJsResult(
                        document, json, isSuccess: true, undefined,
                        null, null, null, null, null, null);
                }
                return new ServoJsResult(
                    document, json,
                    isSuccess: false,
                    isUndefined: false,
                    errorKind: GetOptionalString(root, "kind") ?? "malformed-payload",
                    message: GetOptionalString(root, "message"),
                    filename: GetOptionalString(root, "filename"),
                    line: GetOptionalNumber(root, "line"),
                    column: GetOptionalNumber(root, "column"),
                    stack: GetOptionalString(root, "stack"));
            }
            catch (JsonException)
            {
                document?.Dispose();
                return new ServoJsResult(
                    null, json, isSuccess: false, isUndefined: false,
                    "malformed-payload", json, null, null, null, null);
            }
        }

        /// <summary>Die View lief noch nicht (Control ohne Handle/entsorgt).</summary>
        internal static ServoJsResult ControlNotReady { get; } =
            FromPayload("{\"ok\":false,\"kind\":\"control-not-ready\"}");

        /// <summary>Der Shim lehnte den Start ab (z. B. Script-Text ungültig).</summary>
        internal static ServoJsResult Rejected { get; } =
            FromPayload("{\"ok\":false,\"kind\":\"rejected\"}");

        private static string? GetOptionalString(JsonElement root, string name)
        {
            if (!root.TryGetProperty(name, out JsonElement el))
            {
                return null;
            }
            return el.ValueKind switch
            {
                JsonValueKind.String => el.GetString(),
                JsonValueKind.Null => null,
                _ => el.GetRawText(),
            };
        }

        private static long? GetOptionalNumber(JsonElement root, string name)
        {
            return root.TryGetProperty(name, out JsonElement el) && el.TryGetInt64(out long n)
                ? n
                : null;
        }
    }
}
