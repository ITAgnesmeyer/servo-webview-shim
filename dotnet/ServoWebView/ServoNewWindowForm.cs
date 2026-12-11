namespace ServoWebView
{
    /// <summary>
    /// Standard-Popup fuer eine nicht behandelte Fenster-Anfrage (P14): ein
    /// eigenes Form, das ein <see cref="ServoWebViewControl.CreateForNewWindow"/>-
    /// Control als Kind-View aufnimmt. Der Titel folgt dem Kind; meldet das
    /// Kind <see cref="ServoWebViewControl.PageClosed"/> (window.close), schliesst
    /// das Fenster. Laeuft auf dem UI-Thread, aus dem Pump des Oeffners heraus.
    /// </summary>
    internal sealed class ServoNewWindowForm : Form
    {
        private readonly ServoWebViewControl _parent;
        private readonly ServoWebViewControl _child;

        internal ServoNewWindowForm(ServoWebViewControl parent)
        {
            _parent = parent;
            Form? owner = parent.FindForm();
            // Fenster-Features reicht Servo nicht durch — grobe Uebernahme der
            // ElternGroesse, damit Popups nicht winszig ausfallen.
            ClientSize = owner is not null
                ? new Size(
                    Math.Max(480, owner.ClientSize.Width * 4 / 5),
                    Math.Max(360, owner.ClientSize.Height * 4 / 5))
                : new Size(1024, 768);
            StartPosition = FormStartPosition.CenterParent;
            ShowIcon = false;
            Owner = owner;
            Text = "Servo";

            _child = ServoWebViewControl.CreateForNewWindow();
            _child.Dock = DockStyle.Fill;
            Controls.Add(_child);
            _child.PageInfoChanged += OnChildPageInfo;
            _child.PageClosed += OnChildClosed;
            FormClosed += (_, _) => _child.Dispose();
        }

        /// <summary>
        /// Zeigt das Fenster (Handle-Aufbau laeuft durch <c>Show</c> selbst) und
        /// bindet die beim Oeffner anhaengige Anfrage als Kind-View ein. Der
        /// Aufruf bleibt synchron im Callback-Fenster des Pump, es passiert kein
        /// Zwischen-Paint — eine fehlgeschlagene Bindung zeigt nichts ausser
        /// einem Moment ohne Inhalt.
        /// </summary>
        internal bool Attach()
        {
            Show(_parent.FindForm());
            if (!_parent.AcceptNewWindow(_child))
            {
                Visible = false;
                return false;
            }
            return true;
        }

        private void OnChildPageInfo(object? sender, ServoWebViewControl.PageInfoChangedEventArgs e)
        {
            Text = e.Title is { Length: > 0 } title
                ? $"Servo — {title}"
                : e.Url is { Length: > 0 } url ? url : "Servo";
        }

        private void OnChildClosed(string? url)
        {
            if (!IsDisposed)
            {
                Close();
            }
        }
    }
}
