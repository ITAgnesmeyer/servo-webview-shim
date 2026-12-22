using ServoWebView;

namespace ServoWebViewExample
{
    /// <summary>
    /// Prefs-Dialog des Beispiels (P28-Nachtrag): listet alle aufzaehlbaren
    /// Servo-Prefs (Name | Typ | aktuell | default) und setzt auf Doppelklick
    /// den Wert generisch ueber <see cref="ServoWebViewControl.SetPreference(string, string)"/>.
    /// Aufzurufen mit F2 im Beispiel-Fenster. Grenzen wie im P28-Plan: die
    /// Stylo-Schalter (P16/P20) sind keine Felder und fehlen; wann ein
    /// gesetzter Wert sichtbar wirkt, haengt pro Pref ab — fuer die meisten
    /// gilt „neues Dokument", also nachtraeglich Neuladen (F5).
    /// </summary>
    public sealed class PrefsForm : Form
    {
        private sealed record Entry(string Name, string? Type, string? Current, string? Default);

        private readonly ListView _list = new();
        private readonly TextBox _filter = new();
        private readonly ToolStripStatusLabel _status = new();
        private List<Entry> _all = new();

        public PrefsForm()
        {
            Text = "Servo-Prefs (P28)";
            ClientSize = new Size(760, 520);
            StartPosition = FormStartPosition.CenterParent;
            ShowIcon = false;
            MinimizeBox = false;
            KeyPreview = true;

            var hint = new Label
            {
                Dock = DockStyle.Top,
                Height = 34,
                Padding = new Padding(6, 6, 6, 0),
                Text = "Doppelklick auf eine Zeile setzt den Wert (Typ: bool true/false, sonst Zahl, String roh). " +
                       "Wirkt bei den meisten Prefs erst im neuen Dokument — F5 laedt neu. " +
                       "Stylo-Schalter (P16/P20) sind keine Felder und fehlen hier wie auf servoshells Config-Seite.",
                AutoEllipsis = false,
            };

            _filter.Dock = DockStyle.Top;
            _filter.Height = 24;
            _filter.PlaceholderText = "Filter (Name oder Typ, Entf leert)";
            _filter.TextChanged += (_, _) => FillList(_filter.Text);
            _filter.KeyDown += (_, e) =>
            {
                if (e.KeyCode == Keys.Delete)
                {
                    _filter.Clear();
                }
            };

            _list.Dock = DockStyle.Fill;
            _list.View = View.Details;
            _list.FullRowSelect = true;
            _list.GridLines = true;
            _list.MultiSelect = false;
            _list.HideSelection = false;
            _list.Columns.Add("Name", 340);
            _list.Columns.Add("Typ", 160);
            _list.Columns.Add("aktuell", 120);
            _list.Columns.Add("default", 120);
            _list.DoubleClick += (_, _) => EditSelected();
            // Enter auf einer Zeile = Wert setzen (ShortcutKeys an Menuepunkten
            // verlaengert Modifikatoren, deshalb hier am Control).
            _list.KeyDown += (_, e) =>
            {
                if (e.KeyCode == Keys.Return)
                {
                    EditSelected();
                    e.Handled = true;
                }
            };

            var strip = new StatusStrip();
            strip.Items.Add(_status);

            // Menue: Neuen lesen + Setzen + Speichern-zurueck (Default) pro Zeile
            var menu = new MenuStrip();
            var miReload = new ToolStripMenuItem("Werte neu &lesen");
            miReload.Click += (_, _) => { ReloadAll(); _status.Text = "Werte neu gelesen."; };
            var miEdit = new ToolStripMenuItem("&Wert setzen…");
            miEdit.Click += (_, _) => EditSelected();
            var miDefault = new ToolStripMenuItem("auf &Default zurueck");
            miDefault.Click += (_, _) => ResetSelected();
            menu.Items.AddRange(new ToolStripItem[] { miReload, miEdit, miDefault });

            // Reihenfolge: Fill-Element zuletzt adden (WinForms-Reihenfolge),
            // Top-Elemente von oben nach unten.
            Controls.Add(_list);
            Controls.Add(_filter);
            Controls.Add(hint);
            Controls.Add(strip);
            Controls.Add(menu);
            MainMenuStrip = menu;

            AcceptButton = null;
            ReloadAll();
            _status.Text = $"{_all.Count} Felder.";
        }

        /// <summary>Liest die komplette Menge neu (zaehlt nur die Static);
        /// die Auswahl derselben Zeile bleibt erhalten.</summary>
        private void ReloadAll()
        {
            string? selected = _list.SelectedItems.Count > 0
                ? ((Entry)_list.SelectedItems[0].Tag!).Name
                : null;
            _all = ServoWebViewControl.PreferenceNames()
                .Select(n => new Entry(n,
                    ServoWebViewControl.GetPreferenceType(n),
                    ServoWebViewControl.GetPreference(n),
                    ServoWebViewControl.GetPreferenceDefault(n)))
                .ToList();
            FillList(_filter.Text);
            if (selected is not null)
            {
                foreach (ListViewItem item in _list.Items)
                {
                    if (((Entry)item.Tag!).Name == selected)
                    {
                        item.Selected = true;
                        break;
                    }
                }
            }
        }

        private void FillList(string filter)
        {
            _list.BeginUpdate();
            _list.Items.Clear();
            foreach (Entry e in _all)
            {
                if (filter.Length > 0 &&
                    !e.Name.Contains(filter, StringComparison.OrdinalIgnoreCase) &&
                    !(e.Type?.Contains(filter, StringComparison.OrdinalIgnoreCase) ?? false))
                {
                    continue;
                }
                var item = new ListViewItem(e.Name);
                item.SubItems.Add(e.Type ?? "—");
                item.SubItems.Add(e.Current ?? "—");
                item.SubItems.Add(e.Default ?? "—");
                item.Tag = e;
                _list.Items.Add(item);
            }
            _list.EndUpdate();
            _status.Text = $"{_list.Items.Count} von {_all.Count} Feldern.";
        }

        private void EditSelected()
        {
            if (_list.SelectedItems.Count == 0)
            {
                _status.Text = "Erst eine Zeile waehlen.";
                return;
            }
            Entry e = (Entry)_list.SelectedItems[0].Tag!;
            string? value = AskValue(e);
            if (value is null)
            {
                return; // abgebrochen
            }
            Apply(e, value);
        }

        private void ResetSelected()
        {
            if (_list.SelectedItems.Count == 0)
            {
                _status.Text = "Erst eine Zeile waehlen.";
                return;
            }
            Entry e = (Entry)_list.SelectedItems[0].Tag!;
            if (e.Default is null)
            {
                _status.Text = $"{e.Name}: Default nicht darstellbar.";
                return;
            }
            Apply(e, e.Default);
        }

        private void Apply(Entry e, string value)
        {
            if (ServoWebViewControl.SetPreference(e.Name, value))
            {
                ReloadAll(); // zuerst neu lesen, sonst ueberschreibt FillList die Meldung
                _status.Text = $"{e.Name} = {value} gesetzt — fuer neue Dokumente (F5).";
            }
            else
            {
                _status.Text = $"{e.Name}: abgelehnt — Wert passt nicht zum Typ ({e.Type}).";
            }
        }

        /// <summary>Kleiner Eingabedialog mit Name/Typ/Default als Kontext;
        /// null = Abbruch.</summary>
        private string? AskValue(Entry e)
        {
            using var dlg = new Form
            {
                Text = "Pref setzen",
                ClientSize = new Size(420, 150),
                FormBorderStyle = FormBorderStyle.FixedDialog,
                StartPosition = FormStartPosition.CenterParent,
                MinimizeBox = false,
                MaximizeBox = false,
                ShowIcon = false,
            };
            var info = new Label
            {
                Dock = DockStyle.Top,
                Height = 66,
                Padding = new Padding(6, 6, 6, 0),
                Text = $"Name:  {e.Name}\nTyp:  {e.Type ?? "—"}\nDefault:  {e.Default ?? "— (nicht darstellbar)"}",
            };
            var input = new TextBox
            {
                Dock = DockStyle.Top,
                Height = 24,
                Text = e.Current ?? e.Default ?? string.Empty,
                Margin = new Padding(6),
            };
            var ok = new Button
            {
                Text = "Setzen",
                DialogResult = DialogResult.OK,
                Dock = DockStyle.Bottom,
                Height = 30,
            };
            dlg.Controls.Add(input);
            dlg.Controls.Add(info);
            dlg.Controls.Add(ok);
            dlg.AcceptButton = ok;
            input.Select(input.Text.Length, 0);
            return dlg.ShowDialog(this) == DialogResult.OK ? input.Text : null;
        }
    }
}
