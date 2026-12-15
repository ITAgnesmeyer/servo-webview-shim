//! C-ABI shim, der Servo (libservo aus dem Servo-Checkout, siehe README) in eine
//! .NET/WinForms-App einbettet.
//!
//! Aufbau folgt dem offiziellen Servo-Embedding-Beispiel
//! (`servo/components/servo/examples/winit_minimal.rs`), aber ohne winit:
//! Das Host-Fenster (HWND) wird direkt über `raw-window-handle` angesprochen
//! und Servos Eventloop wird über den `pump`-Aufruf des Hosts getrieben.
//!
//! Thread-Konvention: Alle Exporte müssen vom UI-Thread des Host-Fensters
//! aufgerufen werden (Servo-Zustand ist `Rc`-basiert, nicht `Send`).
//! Größen und Positionen sind in PHYSIKALISCHEN Pixeln.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::num::NonZeroIsize;
use std::os::raw::{c_char, c_void};
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;

use dpi::PhysicalSize;
use euclid::Scale;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle, WindowHandle,
};
use servo::{
    Code, ContextMenu, ContextMenuAction, ContextMenuItem, CreateNewWebViewRequest, Cursor,
    DevicePoint, EmbedderControl, EmbedderControlId, ImeEvent, InputEvent, JSValue,
    JavaScriptErrorInfo, JavaScriptEvaluationError, Key, KeyState,
    KeyboardEvent, LoadStatus, Location, MouseButton as ServoMouseButton, MouseButtonAction,
    MouseButtonEvent, MouseLeftViewportEvent, MouseMoveEvent, Modifiers, NamedKey, Opts,
    PrefValue, Preferences, RenderingContext,
    SelectElementOptionOrOptgroup, Servo, ServoBuilder, SimpleDialog, UserContentManager, UserScript,
    WebView, WebViewBuilder,
    WebViewDelegate, WheelDelta, WheelEvent, WheelMode, WebViewPoint, WindowRenderingContext,
};
use url::Url;

/// Wrapper über ein rohes HWND, der Servos Forderung nach
/// `HasDisplayHandle` / `HasWindowHandle` erfüllt.
struct HostWindow {
    hwnd: NonZeroIsize,
}

impl HostWindow {
    fn new(hwnd: *mut c_void) -> Option<Self> {
        NonZeroIsize::new(hwnd as isize).map(|hwnd| Self { hwnd })
    }
}

impl HasDisplayHandle for HostWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // Unter Windows ist das Display-Handle eine leere Markierung.
        // SAFETY: das HWND stammt von einem gueltigen WinForms-Control.
        Ok(unsafe {
            DisplayHandle::borrow_raw(RawDisplayHandle::Windows(
                WindowsDisplayHandle::new(),
            ))
        })
    }
}

impl HasWindowHandle for HostWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = RawWindowHandle::Win32(Win32WindowHandle::new(self.hwnd));
        // SAFETY: das HWND stammt von einem gueltigen WinForms-Control.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

/// `WebViewDelegate`: merkt dem Host, dass ein neuer Frame gemalt werden kann
/// (wird in `servo_webview_pump` abgearbeitet), leitet Kontextmenue- und
/// Schliess-Anfragen an die Host-Bruecke (`HostMenu`) weiter, fuehrt den
/// Cursor-Wunsch der Seite nach, meldet Status-Text-Aenderungen (Link-Hover)
/// an `HostStatus`, Vollbild-Wechsel an `HostFullscreen` und informiert
/// `HostNewWindow` bei `window.open`-Anfragen.
struct FrameDelegate {
    frame_ready: Rc<Cell<bool>>,
    menu: Rc<HostMenu>,
    cursor: Rc<Cell<u32>>,
    status: Rc<HostStatus>,
    meta: Rc<HostMeta>,
    controls: Rc<HostControls>,
    animating: Rc<Cell<bool>>,
    fullscreen: Rc<HostFullscreen>,
    new_window: Rc<HostNewWindow>,
}

impl WebViewDelegate for FrameDelegate {
    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.frame_ready.set(true);
    }

    fn notify_cursor_changed(&self, _webview: WebView, cursor: Cursor) {
        // Laeuft auf dem Host-Thread (waehrend `pump`); billige Zellen-Aktualisierung.
        self.cursor.set(cursor as u32);
    }

    fn notify_animating_changed(&self, _webview: WebView, animating: bool) {
        // Seite will (keine) kontinuierliche Frames mehr; der Host steuert daraus
        // sein Pump-Intervall (siehe `servo_webview_animating`).
        self.animating.set(animating);
    }

    fn notify_fullscreen_state_changed(&self, _webview: WebView, is_fullscreen: bool) {
        // requestFullscreen()/Esc der Seite: der Host blendet das Fenster um.
        self.fullscreen.changed(is_fullscreen);
    }

    fn request_create_new(&self, _parent_webview: WebView, request: CreateNewWebViewRequest) {
        // window.open()/target=_blank: Anfrage waehrend des Callbacks bereithalten
        // (der Constellation blockiert bis zur Antwort — die Entscheidung muss
        // jetzt fallen, Muster wie servoshell). Holt der Host sie nicht per
        // `servo_webview_accept_new_window`, faellt sie ins Leere.
        self.new_window.fired(request);
    }

    fn notify_status_text_changed(&self, _webview: WebView, status: Option<String>) {
        // Link-Hover: Servo meldet das Ziel als Status-Text (None = kein Link mehr).
        self.status.changed(status.as_deref());
    }

    fn notify_url_changed(&self, _webview: WebView, url: Url) {
        self.meta.url_changed(url.as_str());
    }

    fn notify_page_title_changed(&self, _webview: WebView, title: Option<String>) {
        self.meta.title_changed(title.as_deref());
    }

    fn notify_load_status_changed(&self, _webview: WebView, status: LoadStatus) {
        let code = match status {
            LoadStatus::Started => 0,
            LoadStatus::HeadParsed => 1,
            LoadStatus::Complete => 2,
            LoadStatus::Stopped => 3,
        };
        self.meta.load_changed(code);
    }

    fn notify_closed(&self, _webview: WebView) {
        // window.close(): der Host muss die WebView abbauen; reason = null.
        self.meta.closed(None);
    }

    fn notify_crashed(&self, _webview: WebView, reason: String, _backtrace: Option<String>) {
        self.meta.closed(Some(&reason));
    }

    fn show_embedder_control(&self, _webview: WebView, control: EmbedderControl) {
        // Rechtsklick auf Inhalt ohne eigene `contextmenu`-Behandlung fuehrt hier
        // zu einem ContextMenu; Dropdowns/Tooltips/Dialoge laufen ueber die
        // HostControls-Bruecke, Rest (ColorPicker, FilePicker, IME) wird
        // bewusst ignoriert — der Drop antwortet mit "Abbruch".
        if let EmbedderControl::ContextMenu(menu) = control {
            self.menu.show(menu);
        } else {
            self.controls.show(control);
        }
    }

    fn hide_embedder_control(&self, _webview: WebView, control_id: EmbedderControlId) {
        self.menu.hide(control_id);
        self.controls.hide(control_id);
    }
}

/// Ein Eintrag des an den Host uebergebenen Menues; `action = None` = Trennlinie.
struct MenuEntry {
    label: String,
    action: Option<ContextMenuAction>,
    enabled: bool,
}

/// Das geoeffnete Menue inklusive Servo-Antwortkanal. Solange es hier liegt,
/// "weiss" Servo, dass das Menue offen ist; der Drop antwortet mit dismiss.
struct PendingMenu {
    id: EmbedderControlId,
    menu: ContextMenu,
    entries: Vec<MenuEntry>,
}

/// Bruecke zwischen Servos ContextMenu-Requests und einem Popup des Hosts:
/// callback registrieren (export), Eintraege liefern (`show`), Antwort
/// entgegennehmen (`select`), von Servo beendetes Menue schliessen (`hide`).
struct HostMenu {
    open: RefCell<Option<PendingMenu>>,
    callback: Cell<Option<ServoContextMenuCallback>>,
    user_data: Cell<*mut c_void>,
}

impl HostMenu {
    fn new() -> Self {
        Self {
            open: RefCell::new(None),
            callback: Cell::new(None),
            user_data: Cell::new(std::ptr::null_mut()),
        }
    }

    /// Uebergibt dem Host das Menue (Position in PHYSIKALISCHEN Pixeln, relativ
    /// zum WebView). Ohne registrierten Callback faellt das Menue durch den Drop
    /// sofort zu ("dismiss"), Servo haengt also nicht an einer Antwort.
    fn show(&self, menu: ContextMenu) {
        if self.callback.get().is_none() {
            return;
        }
        // Alle Eintraege weiterreichen: "In neuem WebView oeffnen" loest bei
        // Auswahl Servos Fenster-Anfrage aus (P14), der Host entscheidet.
        let entries: Vec<MenuEntry> = menu
            .items()
            .iter()
            .map(|item| match item {
                ContextMenuItem::Separator => MenuEntry {
                    label: String::new(),
                    action: None,
                    enabled: true,
                },
                ContextMenuItem::Item {
                    label,
                    action,
                    enabled,
                } => MenuEntry {
                    label: label.clone(),
                    action: Some(*action),
                    enabled: *enabled,
                },
            })
            .collect();
        let point = menu.position().min;
        let pending = PendingMenu {
            id: menu.id(),
            menu,
            entries,
        };
        // Titel nur fuer die Dauer des Callbacks gueltig; der Host kopiert sie.
        let titles: Vec<CString> = pending
            .entries
            .iter()
            .map(|e| CString::new(e.label.as_str()).unwrap_or_default())
            .collect();
        let items: Vec<ServoContextMenuItem> = pending
            .entries
            .iter()
            .zip(titles.iter())
            .enumerate()
            .map(|(index, (entry, title))| ServoContextMenuItem {
                action_id: index as u32,
                is_separator: entry.action.is_none() as u8,
                is_enabled: entry.enabled as u8,
                title: if entry.action.is_none() {
                    std::ptr::null()
                } else {
                    title.as_ptr()
                },
            })
            .collect();
        // Erst ablegen, dann zurueckrufen: der Host konnte sofort antworten.
        *self.open.borrow_mut() = Some(pending);
        let callback = self.callback.get().expect("pruefung oben");
        callback(
            self.user_data.get(),
            items.as_ptr(),
            items.len() as u32,
            point.x,
            point.y,
        );
    }

    /// Servo hat das Menue selbst beendet (z. B. Navigation): Antwort verwerfen
    /// und dem Host das Schliessen signalisieren (Callback mit count = 0).
    fn hide(&self, id: EmbedderControlId) {
        let closing = {
            let mut open = self.open.borrow_mut();
            if open.as_ref().is_some_and(|p| p.id == id) {
                open.take()
            } else {
                None
            }
        };
        if let Some(pending) = closing {
            drop(pending); // Drop meldet "dismiss", falls noch keine Antwort raus war.
            if let Some(callback) = self.callback.get() {
                callback(self.user_data.get(), std::ptr::null(), 0, -1, -1);
            }
        }
    }

    /// Antwort des Hosts: Index der gewaehlten Position, oder <0 = abgebrochen.
    fn select(&self, action_id: i32) -> i32 {
        let Some(pending) = self.open.borrow_mut().take() else {
            return 1; // kein Menue offen
        };
        match action_id
            .try_into()
            .ok()
            .and_then(|index: usize| pending.entries.get(index))
            .and_then(|entry| entry.action)
        {
            // select()/Drop senden die Antwort; PendingMenu selbst wird danach gedroppt.
            Some(action) => {
                pending.menu.select(action);
                0
            }
            None => {
                drop(pending); // Fuer den Host Trennlinie/Abbruch -> dismiss.
                0
            }
        }
    }
}

/// Select-Zeile fuer den Host; Layout-Mirror in der C#-Beispiel-App.
/// Optgroup-Koepfe sind nicht waehlbare Ueberschriften (`is_group = 1`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ServoSelectOption {
    /// Flacher Options-Index (identisch zu Servos `SelectElementOption::id`);
    /// Antwort-Identifikator fuer `servo_webview_select_response`.
    pub option_id: u32,
    /// 1 = Optgroup-Ueberschrift (dann ist `option_id` bedeutungslos).
    pub is_group: u8,
    /// 0 = ausgegraut (`disabled`).
    pub is_enabled: u8,
    /// 1 = aktuell ausgewaehlt.
    pub is_selected: u8,
    /// UTF-8-Text, **nur waehrend des Callbacks gueltig**.
    pub label: *const c_char,
}

/// Offene Embedder-Controls (Dropdown/Tooltip/Dialog), indiziert durch eine
/// Shim-interne Seriennummer. Die Servo-Control-Objekte bleiben hier liegen,
/// bis der Host antwortet oder Servo sie zurueckzieht; ihr Drop antwortet
/// automatisch mit „Abbruch bzw. Auswahl unveraendert“ — Servo haengt also nie
/// an einer ausstehenden Antwort.
struct HostControls {
    next_id: Cell<u32>,
    open: RefCell<Vec<(EmbedderControlId, u32, EmbedderControl)>>,
    select_cb: Cell<Option<ServoSelectCallback>>,
    select_data: Cell<*mut c_void>,
    tooltip_cb: Cell<Option<ServoTooltipCallback>>,
    tooltip_data: Cell<*mut c_void>,
    dialog_cb: Cell<Option<ServoDialogCallback>>,
    dialog_data: Cell<*mut c_void>,
}

impl HostControls {
    fn new() -> Self {
        Self {
            next_id: Cell::new(1),
            open: RefCell::new(Vec::new()),
            select_cb: Cell::new(None),
            select_data: Cell::new(std::ptr::null_mut()),
            tooltip_cb: Cell::new(None),
            tooltip_data: Cell::new(std::ptr::null_mut()),
            dialog_cb: Cell::new(None),
            dialog_data: Cell::new(std::ptr::null_mut()),
        }
    }

    fn take_id(&self) -> u32 {
        let id = self.next_id.get();
        self.next_id.set(id.wrapping_add(1).max(1));
        id
    }

    /// Servo moechte ein Control zeigen (ContextMenus laufen ueber HostMenu).
    /// Muster wie HostMenu::show: erst ablegen, dann zurueckrufen.
    fn show(&self, control: EmbedderControl) {
        let serial = self.take_id();
        let control_id = control.id();
        match control {
            EmbedderControl::SelectElement(sel) => {
                if self.select_cb.get().is_none() {
                    return; // Drop antwortet mit "unveraendert"
                }
                let selected = sel.selected_options().to_vec();
                let multiple = sel.allow_select_multiple();
                let rect = sel.position();
                let mut rows: Vec<(ServoSelectOption, CString)> = Vec::new();
                for entry in sel.options() {
                    match entry {
                        SelectElementOptionOrOptgroup::Option(option) => {
                            rows.push((
                                ServoSelectOption {
                                    option_id: option.id as u32,
                                    is_group: 0,
                                    is_enabled: (!option.is_disabled) as u8,
                                    is_selected: selected.contains(&option.id) as u8,
                                    label: std::ptr::null(),
                                },
                                CString::new(option.label.as_str()).unwrap_or_default(),
                            ));
                        }
                        SelectElementOptionOrOptgroup::Optgroup { label, options } => {
                            rows.push((
                                ServoSelectOption {
                                    option_id: u32::MAX,
                                    is_group: 1,
                                    is_enabled: 0,
                                    is_selected: 0,
                                    label: std::ptr::null(),
                                },
                                CString::new(label.as_str()).unwrap_or_default(),
                            ));
                            for option in options {
                                rows.push((
                                    ServoSelectOption {
                                        option_id: option.id as u32,
                                        is_group: 0,
                                        is_enabled: (!option.is_disabled) as u8,
                                        is_selected: selected.contains(&option.id) as u8,
                                        label: std::ptr::null(),
                                    },
                                    CString::new(option.label.as_str()).unwrap_or_default(),
                                ));
                            }
                        }
                    }
                }
                let callback = self.select_cb.get().expect("Pruefung oben");
                self.open
                    .borrow_mut()
                    .push((control_id, serial, EmbedderControl::SelectElement(sel)));
                // Nur Rueckblick auf die Liste: alle CStrings bleiben hier bis
                // zum Callback-Ende gueltig liegen.
                let view: Vec<ServoSelectOption> = rows
                    .iter()
                    .map(|(row, title)| {
                        let mut row = *row;
                        row.label = title.as_ptr();
                        row
                    })
                    .collect();
                callback(
                    self.select_data.get(),
                    serial,
                    view.as_ptr(),
                    view.len() as u32,
                    multiple as u8,
                    rect.min.x,
                    rect.min.y,
                    rect.max.x - rect.min.x,
                    rect.max.y - rect.min.y,
                );
            }
            EmbedderControl::Tooltip(tooltip) => {
                if self.tooltip_cb.get().is_none() {
                    return;
                }
                let text = CString::new(tooltip.text.as_str()).unwrap_or_default();
                let callback = self.tooltip_cb.get().expect("Pruefung oben");
                self.open
                    .borrow_mut()
                    .push((control_id, serial, EmbedderControl::Tooltip(tooltip)));
                callback(self.tooltip_data.get(), serial, text.as_ptr());
            }
            EmbedderControl::SimpleDialog(dialog) => {
                if self.dialog_cb.get().is_none() {
                    return; // Drop antwortet mit "Abbruch"
                }
                let (kind, default) = match &dialog {
                    SimpleDialog::Alert(_) => (0u32, String::new()),
                    SimpleDialog::Confirm(_) => (1, String::new()),
                    SimpleDialog::Prompt(prompt) => (2, prompt.current_value().to_string()),
                };
                let message = CString::new(dialog.message()).unwrap_or_default();
                let default = CString::new(default).unwrap_or_default();
                let callback = self.dialog_cb.get().expect("Pruefung oben");
                
                self.open
                    .borrow_mut()
                    .push((control_id, serial, EmbedderControl::SimpleDialog(dialog)));
                callback(
                    self.dialog_data.get(),
                    serial,
                    kind,
                    message.as_ptr(),
                    default.as_ptr(),
                );
            }
            other => {
                // ColorPicker/FilePicker/InputMethod: nicht gebridgt; das
                // Object faellt hier zurueck und Drop antwortet (Abbruch).
                drop(other);
            }
        }
    }

    /// Servo hat das Control selbst beendet (z. B. Navigation): Eintrag
    /// entfernen — der Drop antwortet, falls noch keine Antwort raus war — und
    /// dem Host das Schliessen melden (Select: count = 0, Tooltip: text = NULL).
    fn hide(&self, control_id: EmbedderControlId) {
        let closing = {
            let mut open = self.open.borrow_mut();
            match open.iter().position(|(id, _, _)| *id == control_id) {
                Some(index) => Some(open.remove(index)),
                None => None,
            }
        };
        if let Some((_, serial, control)) = closing {
            match control {
                EmbedderControl::SelectElement(_) => {
                    if let Some(callback) = self.select_cb.get() {
                        callback(
                            self.select_data.get(),
                            serial,
                            std::ptr::null(),
                            0,
                            0,
                            -1,
                            -1,
                            0,
                            0,
                        );
                    }
                }
                EmbedderControl::Tooltip(_) => {
                    if let Some(callback) = self.tooltip_cb.get() {
                        callback(self.tooltip_data.get(), serial, std::ptr::null());
                    }
                }
                other => drop(other), // Dialoge: Host-UI hat keine Fernschliess-Pflicht
            }
        }
    }

    /// Antwort auf ein Dropdown: flache Options-Indizes; `None` bedeutet
    /// "Auswahl unveraendert" (nur entfernen, Drop schliesst Servo-seitig ab),
    /// Some(auch leer) ist eine gueltige Auswahl (mehrere: 0..n Treffer).
    fn select_response(&self, serial: u32, option_ids: Option<&[u32]>) -> i32 {
        let entry = {
            let mut open = self.open.borrow_mut();
            match open.iter().position(|(_, s, _)| *s == serial) {
                Some(index) => Some(open.remove(index).2),
                None => None,
            }
        };
        match entry {
            Some(EmbedderControl::SelectElement(mut sel)) => {
                if let Some(ids) = option_ids {
                    sel.select(ids.iter().map(|&i| i as usize).collect());
                    sel.submit();
                }
                0
            }
            Some(other) => {
                drop(other);
                1
            }
            None => 1,
        }
    }

    /// Antwort auf einen Dialog: accepted + (bei prompt) Text.
    fn dialog_response(&self, serial: u32, accepted: bool, text: Option<&str>) -> i32 {
        let entry = {
            let mut open = self.open.borrow_mut();
            match open.iter().position(|(_, s, _)| *s == serial) {
                Some(index) => Some(open.remove(index).2),
                None => None,
            }
        };
        match entry {
            Some(EmbedderControl::SimpleDialog(dialog)) => {
                match dialog {
                    SimpleDialog::Alert(alert) => alert.confirm(),
                    SimpleDialog::Confirm(confirm) => {
                        if accepted {
                            confirm.confirm();
                        } else {
                            confirm.dismiss();
                        }
                    }
                    SimpleDialog::Prompt(mut prompt) => {
                        if let Some(text) = text {
                            prompt.set_current_value(text);
                        }
                        if accepted {
                            prompt.confirm();
                        } else {
                            prompt.dismiss();
                        }
                    }
                }
                0
            }
            Some(other) => {
                drop(other);
                1
            }
            None => 1,
        }
    }
}

/// Bruecke fuer Servos Status-Text (Link-Hover): haelt den Host-Callback und
/// liefert Aenderungen direkt auf dem Host-Thread (im `pump`) nach.
struct HostStatus {
    callback: Cell<Option<ServoStatusCallback>>,
    user_data: Cell<*mut c_void>,
}

impl HostStatus {
    fn new() -> Self {
        Self {
            callback: Cell::new(None),
            user_data: Cell::new(std::ptr::null_mut()),
        }
    }

    fn changed(&self, status: Option<&str>) {
        let Some(callback) = self.callback.get() else {
            return;
        };
        // Null-terminierter UTF-8-Text, nur fuer die Dauer des Aufrufs gueltig.
        let text = status.map(|s| CString::new(s).unwrap_or_default());
        let ptr = match &text {
            Some(c) => c.as_ptr(),
            None => std::ptr::null(),
        };
        callback(self.user_data.get(), ptr);
    }
}

/// Bruecke fuer Vollbild-Aenderungen (`requestFullscreen`, Esc): haelt
/// Host-Callback und aktuellen Zustand; Aenderungen laufen auf dem
/// Host-Thread (im `pump`).
struct HostFullscreen {
    callback: Cell<Option<ServoFullscreenCallback>>,
    user_data: Cell<*mut c_void>,
    active: Cell<bool>,
}

impl HostFullscreen {
    fn new() -> Self {
        Self {
            callback: Cell::new(None),
            user_data: Cell::new(std::ptr::null_mut()),
            active: Cell::new(false),
        }
    }

    fn changed(&self, fullscreen: bool) {
        self.active.set(fullscreen);
        if let Some(callback) = self.callback.get() {
            callback(self.user_data.get(), i32::from(fullscreen));
        }
    }
}

/// Bruecke fuer `window.open`/`target=_blank`-Anfragen: haelt die Anfrage
/// waehrend des Callbacks bereit, damit der Host sie mit
/// `servo_webview_accept_new_window` in ein echtes Kind-WebView umbauen
/// kann. Was nach dem Callback uebrig bleibt, faellt ins Leere (der Drop
/// des Responders antwortet `None`, Servo oeffnet kein zweites WebView).
/// Eine Ziel-URL enthaelt Servos Nachricht nicht.
struct HostNewWindow {
    callback: Cell<Option<ServoNewWindowCallback>>,
    user_data: Cell<*mut c_void>,
    /// Laufende Anfrage (nur waehrend des Callbacks gefuellt; der
    /// Constellation-Thread blockiert derweil auf die Antwort).
    pending: RefCell<Option<CreateNewWebViewRequest>>,
}

impl HostNewWindow {
    fn new() -> Self {
        Self {
            callback: Cell::new(None),
            user_data: Cell::new(std::ptr::null_mut()),
            pending: RefCell::new(None),
        }
    }

    fn fired(&self, request: CreateNewWebViewRequest) {
        *self.pending.borrow_mut() = Some(request);
        if let Some(callback) = self.callback.get() {
            callback(self.user_data.get());
        }
        // Nicht abgeholte Anfrage verwerfen: Drop antwortet dem Constellation.
        let _ = self.pending.borrow_mut().take();
    }
}

/// Bruecke fuer JS-Auswertungen vom Host: haelt den Host-Callback; jedes
/// `servo_webview_evaluate_js` liefert sein Ergebnis genau einmal in einem
/// spaeteren `pump` nach. Ist der Callback abgemeldet (Host-Dispose), werden
/// spaeter einlaufende Ergebnisse bewusst verworfen.
struct HostEval {
    callback: Cell<Option<ServoEvalCallback>>,
    user_data: Cell<*mut c_void>,
}

impl HostEval {
    fn new() -> Self {
        Self {
            callback: Cell::new(None),
            user_data: Cell::new(std::ptr::null_mut()),
        }
    }

    /// Wandelt Servos Ergebnis in JSON um und meldet es, solange der Host noch
    /// registriert ist.
    fn finish(&self, eval_id: u64, result: Result<JSValue, JavaScriptEvaluationError>) {
        let Some(callback) = self.callback.get() else {
            return;
        };
        let (ok, payload) = match result {
            Ok(value) => (1, eval_success_json(&value)),
            Err(error) => (0, eval_error_json(&error)),
        };
        let fallback = "{\"ok\":false,\"kind\":\"internal\"}";
        let cstr = CString::new(payload).unwrap_or_else(|_| {
            CString::new(fallback).expect("statischer String ohne NUL")
        });
        callback(self.user_data.get(), eval_id, ok, cstr.as_ptr());
    }
}

/// Schreibt `s` als JSON-Zeichenkette (mit Anführungszeichen und Escapes) an `out` an.
fn json_push_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Schreibt eine DOM-/Frame-Referenz (Servo liefert nur Platzhalter-Strings) als
/// `{"node": "...", "reference": "..."}`.
fn json_push_node(out: &mut String, kind: &str, reference: &str) {
    out.push_str("{\"node\":");
    json_push_string(out, kind);
    out.push_str(",\"reference\":");
    json_push_string(out, reference);
    out.push('}');
}

/// Schreibt einen `JSValue` (Servos WebDriver-artige Serialisierung) als JSON an
/// `out` an. Nicht endliche Zahlen werden zu `null`, da JSON sie nicht kennt.
fn jsvalue_to_json(out: &mut String, value: &JSValue) {
    match value {
        JSValue::Undefined | JSValue::Null => out.push_str("null"),
        JSValue::Boolean(b) => out.push_str(if *b { "true" } else { "false" }),
        JSValue::Number(n) => {
            if n.is_finite() {
                out.push_str(&n.to_string());
            } else {
                out.push_str("null");
            }
        }
        JSValue::String(s) => json_push_string(out, s),
        JSValue::Element(r) => json_push_node(out, "element", r),
        JSValue::ShadowRoot(r) => json_push_node(out, "shadow-root", r),
        JSValue::Frame(r) => json_push_node(out, "frame", r),
        JSValue::Window(r) => json_push_node(out, "window", r),
        JSValue::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                jsvalue_to_json(out, item);
            }
            out.push(']');
        }
        JSValue::Object(entries) => {
            out.push('{');
            for (i, (key, item)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json_push_string(out, key);
                out.push(':');
                jsvalue_to_json(out, item);
            }
            out.push('}');
        }
    }
}

/// Erfolgsumschlag: `{"ok":true,"undefined":bool,"value":...}`.
fn eval_success_json(value: &JSValue) -> String {
    let mut out = String::from("{\"ok\":true,");
    out.push_str(if matches!(value, JSValue::Undefined) {
        "\"undefined\":true,"
    } else {
        "\"undefined\":false,"
    });
    out.push_str("\"value\":");
    jsvalue_to_json(&mut out, value);
    out.push('}');
    out
}

/// zusaetzliche Fehlerfelder aus Servos JS-Fehlerinfo (Zeile/Spalt/Stack).
fn json_push_error_info(out: &mut String, info: &JavaScriptErrorInfo) {
    out.push_str(",\"message\":");
    json_push_string(out, &info.message);
    out.push_str(",\"filename\":");
    json_push_string(out, &info.filename);
    out.push_str(&format!(",\"line\":{}", info.line_number));
    out.push_str(&format!(",\"column\":{}", info.column));
    out.push_str(",\"stack\":");
    match &info.stack {
        Some(stack) => json_push_string(out, stack),
        None => out.push_str("null"),
    }
}

/// Fehlerumschlag: `{"ok":false,"kind":"...","message":...}` (Felder je nach Art).
fn eval_error_json(error: &JavaScriptEvaluationError) -> String {
    let mut out = String::from("{\"ok\":false,\"kind\":");
    match error {
        JavaScriptEvaluationError::DocumentNotFound => json_push_string(&mut out, "document-not-found"),
        JavaScriptEvaluationError::CompilationFailure => json_push_string(&mut out, "compilation"),
        JavaScriptEvaluationError::InternalError => json_push_string(&mut out, "internal"),
        JavaScriptEvaluationError::WebViewNotReady => json_push_string(&mut out, "webview-not-ready"),
        JavaScriptEvaluationError::EvaluationFailure(info) => {
            json_push_string(&mut out, "evaluation");
            match info {
                Some(info) => json_push_error_info(&mut out, info),
                None => out.push_str(",\"message\":null"),
            }
        }
        JavaScriptEvaluationError::SerializationError(reason) => {
            json_push_string(&mut out, "serialization");
            out.push_str(",\"message\":");
            json_push_string(&mut out, &format!("{reason:?}"));
        }
    }
    out.push('}');
    out
}

/// Seiten-Metadaten-Bridge (URL/Titel/Ladestatus) plus Geschlossen/Crash.
/// Puffert die letzten Werte, damit jede Aenderung den kombinierten Callback
/// mit vollstaehigem Stand feuern kann (Muster wie `HostStatus`: Strings nur
/// waehrend des Callbacks gueltig).
struct HostMeta {
    page_info_cb: Cell<Option<ServoPageInfoCallback>>,
    page_info_data: Cell<*mut c_void>,
    close_cb: Cell<Option<ServoCloseCallback>>,
    close_data: Cell<*mut c_void>,
    url: RefCell<Option<String>>,
    title: RefCell<Option<Option<String>>>,
    load_status: Cell<u32>,
}

impl HostMeta {
    fn new() -> Self {
        Self {
            page_info_cb: Cell::new(None),
            page_info_data: Cell::new(std::ptr::null_mut()),
            close_cb: Cell::new(None),
            close_data: Cell::new(std::ptr::null_mut()),
            url: RefCell::new(None),
            // Aeusseres Option: None = Titel wurde je gemeldet (Start = kein Titel).
            title: RefCell::new(None),
            load_status: Cell::new(0),
        }
    }

    fn url_changed(&self, url: &str) {
        *self.url.borrow_mut() = Some(url.to_owned());
        self.fire_page_info();
    }

    fn title_changed(&self, title: Option<&str>) {
        *self.title.borrow_mut() = Some(title.map(str::to_owned));
        self.fire_page_info();
    }

    fn load_changed(&self, status: u32) {
        self.load_status.set(status);
        self.fire_page_info();
    }

    fn fire_page_info(&self) {
        let Some(callback) = self.page_info_cb.get() else {
            return;
        };
        let url = self.url.borrow().as_ref().map(|s| CString::new(s.as_str()).unwrap_or_default());
        let title = self
            .title
            .borrow()
            .as_ref()
            .and_then(|t| t.as_ref())
            .map(|s| CString::new(s.as_str()).unwrap_or_default());
        let url_ptr = url.as_ref().map_or_else(std::ptr::null, |c| c.as_ptr());
        let title_ptr = title.as_ref().map_or_else(std::ptr::null, |c| c.as_ptr());
        callback(self.page_info_data.get(), url_ptr, title_ptr, self.load_status.get());
    }

    fn closed(&self, reason: Option<&str>) {
        let Some(callback) = self.close_cb.get() else {
            return;
        };
        let text = reason.map(|s| CString::new(s).unwrap_or_default());
        let ptr = text.as_ref().map_or_else(std::ptr::null, |c| c.as_ptr());
        callback(self.close_data.get(), ptr);
    }
}

/// Positionseintrag fuer den Host; Layout-Mirror in der C#-Beispiel-App.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ServoContextMenuItem {
    /// Index in der uebergebenen Liste; Identifikator fuer
    /// `servo_webview_context_menu_select`.
    pub action_id: u32,
    /// 1 = Trennlinie (dann ist `title` null).
    pub is_separator: u8,
    /// 0 = ausgegraut anzeigen.
    pub is_enabled: u8,
    /// UTF-8-Text, **nur waehrend des Callbacks gueltig**.
    pub title: *const c_char,
}

/// Host-Callback fuer Kontextmenues. `count == 0` bedeutet "Menue von Servo
/// geschlossen"; sonst liegen `count` Eintraege ab `items`. `x`/`y` = Ankerpunkt
/// in physikalischen Pixels (WebView-relativ).
pub type ServoContextMenuCallback = extern "C" fn(
    user_data: *mut c_void,
    items: *const ServoContextMenuItem,
    count: u32,
    x: i32,
    y: i32,
);

/// Host-Callback fuer Status-Text-Aenderungen (z. B. Link-Ziel bei Hover).
/// `status` ist UTF-8, **nur waehrend des Callbacks gueltig**; null bedeutet
/// "Status zurueckgesetzt" (die Maus liegt nicht mehr auf einem Link).
pub type ServoStatusCallback = extern "C" fn(user_data: *mut c_void, status: *const c_char);

/// Host-Callback fuer Seiten-Info-Aenderungen. `url`/`title` sind UTF-8 und
/// **nur waehrend des Callbacks gueltig** (null = noch nicht bekannt bzw. kein
/// Titel); `load_status`: 0 Started, 1 HeadParsed, 2 Complete, 3 Stopped.
pub type ServoPageInfoCallback = extern "C" fn(
    user_data: *mut c_void,
    url: *const c_char,
    title: *const c_char,
    load_status: u32,
);

/// Host-Callback fuer Vollbild-Wechsel: 1 = Seite hat Vollbild verlangt,
/// 0 = verlassen (Esc/Ausstoßen der Seite). Laeuft auf dem Host-Thread.
pub type ServoFullscreenCallback = extern "C" fn(user_data: *mut c_void, fullscreen: i32);

/// Host-Callback, wenn die Seite ein neues Fenster oeffnen will (`window.open`,
/// `target=_blank`). Servo liefert dazu keine URL; die Anfrage wird bewusst
/// verworfen. Laeuft auf dem Host-Thread.
pub type ServoNewWindowCallback = extern "C" fn(user_data: *mut c_void);

/// Host-Callback, wenn die Seite sich per `window.close()` geschlossen hat
/// (`reason` = null) oder der Inhalts-Prozess gecrasht ist (`reason` = Grund,
/// UTF-8, nur waehrend des Callbacks gueltig). Der Host soll daraufhin
/// `servo_webview_destroy` aufrufen.
pub type ServoCloseCallback = extern "C" fn(user_data: *mut c_void, reason: *const c_char);

/// Host-Callback fuer ein `<select>`-Dropdown. `options` zeigt auf ein Array
/// aus `count` `ServoSelectOption`-Eintraegen (**nur waehrend des Callbacks
/// gueltig**); `allow_multiple` = 1 bei `multiple`; `x`/`y`/`w`/`h` ist das
/// Elementrechteck in WebView-Pixeln (CSS). Ein nochmaliger Aufruf mit
/// `options = null` und `count = 0` meldet, dass Servo das Dropdown selbst
/// geschlossen hat.
pub type ServoSelectCallback = extern "C" fn(
    user_data: *mut c_void,
    control_id: u32,
    options: *const ServoSelectOption,
    count: u32,
    allow_multiple: u8,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
);

/// Host-Callback fuer HTML-Tooltips (`title`-Attribute u. a.). `text` ist
/// UTF-8 und **nur waehrend des Callbacks gueltig**; null meldet das Ende des
/// Tooltips. Position: am Cursor (Servo liefert kein Ankerrechteck).
pub type ServoTooltipCallback = extern "C" fn(user_data: *mut c_void, control_id: u32, text: *const c_char);

/// Host-Callback fuer einfache JS-Dialoge. `kind`: 0 = alert, 1 = confirm,
/// 2 = prompt; `message` und `default_text` (Vorbelegung bei prompt, sonst
/// leer) sind UTF-8 und **nur waehrend des Callbacks gueltig**.
pub type ServoDialogCallback = extern "C" fn(
    user_data: *mut c_void,
    control_id: u32,
    kind: u32,
    message: *const c_char,
    default_text: *const c_char,
);

/// Host-Callback fuer das Ergebnis einer JS-Auswertung: `eval_id` = Rueckgabe
/// von `servo_webview_evaluate_js`; `ok` = 1 (Ergebniswert) oder 0 (Fehler);
/// `json` ist der Payload als UTF-8 und **nur waehrend des Callbacks gueltig**
/// (Konvention wie Status/PageInfo). Laeuft waehrend `pump` auf dem Host-Thread.
pub type ServoEvalCallback = extern "C" fn(
    user_data: *mut c_void,
    eval_id: u64,
    ok: i32,
    json: *const c_char,
);

/// Scroll-Zustands des Dokuments in CSS-Pixeln, abgefragt über JS (Servo malt
/// selbst keine Scrollbar und liefert diese Werte nicht über die API).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ServoScrollMetrics {
    /// Aktuelle Scroll-Position (oben/linker Rand des Viewports).
    pub scroll_x: f32,
    pub scroll_y: f32,
    /// Vollständige Ausdehnung des Dokuments.
    pub content_width: f32,
    pub content_height: f32,
    /// Viewport (= Fenstergröße in CSS-Pixeln).
    pub viewport_width: f32,
    pub viewport_height: f32,
    /// 0 = noch keine Daten (Seite lädt), 1 = gültig.
    pub valid: i32,
}

/// Script, das die Scroll-Werte als Zahlenarray liefert:
/// `[scrollX, scrollY, contentWidth, contentHeight, viewportWidth, viewportHeight]`.
const SCROLL_METRICS_SCRIPT: &str = "(() => { \
    const d = document.documentElement, b = document.body; \
    const w = Math.max(d ? d.scrollWidth : 0, b ? b.scrollWidth : 0); \
    const h = Math.max(d ? d.scrollHeight : 0, b ? b.scrollHeight : 0); \
    return [window.scrollX || 0, window.scrollY || 0, w, h, \
            window.innerWidth || 0, window.innerHeight || 0]; \
})()";

/// Injiziertes Bruecken-Skript (P12): Firefox-artige `window.chrome.webview`-
/// Fassade im Stil von WebView2. Laeuft als UserScript in jedem Dokument (haengt
/// der Shim vor `build()` an den UserContentManager, gilt also schon fuer die
/// Start-URL); idempotent, doppelte Injection schaadet nicht.
/// Seite→Host: `postMessage` haengt `{"v":nachricht}` in eine Queue, der Host
/// holt sie mit `__drain()` (JSON-Text eines Arrays) ab. Host→Seite:
/// `__hostMessage` stellt einen JSON-Umschlag als `message`-Event zu.
/// Hinweis: statt strukturiertem Klonen gilt JSON-Semantik (`undefined`-Werte
/// und Funktionen fallen weg, Datum/Undefiniertes ohne Typ-Markierung).
const WEBVIEW_BRIDGE_SCRIPT: &str = r#"
(function () {
    "use strict";
    if (window.chrome && window.chrome.webview && window.chrome.webview.__servoBridge) {
        return;
    }
    window.chrome = window.chrome || {};
    var queue = [];
    var listeners = [];
    var wv = {
        __servoBridge: true,
        postMessage: function (message) {
            queue.push({ v: message });
        },
        postMessageAsJson: function (jsonText) {
            queue.push({ v: JSON.parse(jsonText) });
        },
        addEventListener: function (type, handler) {
            if (type === "message") {
                listeners.push(handler);
            }
        },
        removeEventListener: function (type, handler) {
            if (type !== "message") {
                return;
            }
            var i = listeners.indexOf(handler);
            if (i >= 0) {
                listeners.splice(i, 1);
            }
        },
        __drain: function () {
            return JSON.stringify(queue.splice(0, queue.length));
        },
        __hostMessage: function (envJson) {
            var env = JSON.parse(envJson);
            var ev = null;
            try {
                ev = new MessageEvent("message", { data: env.v });
            } catch (e) {
                ev = { type: "message", data: env.v };
            }
            var copy = listeners.slice(0);
            for (var i = 0; i < copy.length; i++) {
                try {
                    copy[i](ev);
                } catch (e) {
                }
            }
        }
    };
    window.chrome.webview = wv;
})();
"#;

/// Eigentliches Objekt hinter dem opaken C-Handle. public, damit die Exporte
/// keine private Typen in ihrer Signatur tragen; alle Felder bleiben privat.
pub struct ServoWebView {
    /// Wird nur im Konstruktor ausgelesen, aber am Leben gehalten: Servo kann
    /// Window-Handles später erneut über die raw-window-handle-Traits abfragen.
    #[expect(dead_code, reason = "hält das Handle-Source-Objekt am Leben")]
    host: Rc<HostWindow>,
    /// Vor `servo` deklariert: beim Drop (Feldreihenfolge!) erst das WebView
    /// abmelden, dann die (geteilte) Servo-Instanz loslassen.
    webview: WebView,
    /// Prozess-geteilte Servo-Instanz (Klon eines Rc): Servos globale `Opts`
    /// und Preferences vertragen nur genau ein `ServoBuilder::build()` pro
    /// Prozess, mehrere Views teilen sich daher den einen Instanz-Kern.
    servo: Servo,
    rendering_context: Rc<WindowRenderingContext>,
    frame_ready: Rc<Cell<bool>>,
    /// Letzte Mausposition relativ zum WebView (in device pixels), wie sie
    /// servoshell für Button-/Wheel-Events nachführt.
    last_mouse_point: Cell<DevicePoint>,
    /// Scale physical px / device-independent px, für künftige Anpassungen.
    scale: Cell<f32>,
    /// Letzte bekannte Scroll-Metriken (asynchron per JS-Abfrage aktualisiert).
    scroll_metrics: Rc<RefCell<ServoScrollMetrics>>,
    /// true, solange eine JS-Abfrage läuft; verhindert eine Warteschlange.
    metrics_pending: Rc<Cell<bool>>,
    /// Zähler für die Abfrage-Throttle in `pump`.
    metrics_tick: Cell<u32>,
    /// Kontextmenue-Bridge (der Delegate hält dieselbe Instanz).
    menu: Rc<HostMenu>,
    /// Cursor-Wunsch der Seite als Diskriminante von `Cursor` (Delegate schreibt mit).
    cursor: Rc<Cell<u32>>,
    /// Status-Text-Bridge (Link-Hover), Delegate und Export teilen die Instanz.
    status: Rc<HostStatus>,
    /// Seiten-Metadaten-Bridge (URL/Titel/Ladestatus/close/crash).
    meta: Rc<HostMeta>,
    /// Embedder-Controls-Bridge (Dropdown/Tooltip/Dialog), Delegate und
    /// Exporte teilen die Instanz.
    controls: Rc<HostControls>,
    /// true, solange die Seite animiert (`notify_animating_changed`); der Host
    /// hält daraus sein Pump-Intervall klein.
    animating: Rc<Cell<bool>>,
    /// Vollbild-Bridge (`notify_fullscreen_state_changed`), Delegate und
    /// Exporte teilen die Instanz.
    fullscreen: Rc<HostFullscreen>,
    /// Bridge fuer `window.open`-Anfragen (`request_create_new`).
    new_window: Rc<HostNewWindow>,
    /// JS-Evaluations-Bridge (Ergebnis-Callback), Exporte teilen die Instanz.
    eval: Rc<HostEval>,
    /// Laufende Nummer der JS-Auswertungen (Id im Ergebnis-Callback).
    eval_next_id: Cell<u64>,
    /// Inhalts-Manager fuer injizierte Skripte (P12); haelt intern eine eigene
    /// Servo-Referenz, die beim Drop nach `webview`/`servo` losgelassen wird.
    ucm: Rc<UserContentManager>,
    /// Eingetragene Wirtsskripte: Host-Id -> Rc<UserScript> (Id zum Entfernen).
    user_scripts: RefCell<HashMap<u32, Rc<UserScript>>>,
    /// Zaehler fuer die Host-Ids der Wirtsskripte (Id bei Registrierung).
    next_script_id: Cell<u32>,
}

/// Gemeinsame Montage fuer Top-Level- und Kind-Views (P14): Fenster-Huelle,
/// Rendering-Kontext, geteilte Servo-Instanz, alle Bridge-Objekte und den
/// Inhalts-Manager mit Brueckenskript. Den fertigen Builder tragen die
/// Erzeuger selbst (`ServoWebView::new`/`from_request`); `finish` macht aus
/// dem montierten Zustand plus `WebView` das eigentliche Handle-Objekt.
struct Assembly {
    host: Rc<HostWindow>,
    servo: Servo,
    rendering_context: Rc<WindowRenderingContext>,
    scale: f32,
    frame_ready: Rc<Cell<bool>>,
    delegate: Rc<FrameDelegate>,
    menu: Rc<HostMenu>,
    cursor: Rc<Cell<u32>>,
    status: Rc<HostStatus>,
    meta: Rc<HostMeta>,
    controls: Rc<HostControls>,
    animating: Rc<Cell<bool>>,
    fullscreen: Rc<HostFullscreen>,
    new_window: Rc<HostNewWindow>,
    eval: Rc<HostEval>,
    ucm: Rc<UserContentManager>,
}

impl Assembly {
    /// Schritt 1: Kontext und Bruecke bereitstellen; scheitert an ungueltigem
    /// `hwnd` oder am Rendering-Kontext.
    fn start(hwnd: *mut c_void, width: u32, height: u32, scale: f32) -> Option<Self> {
        // Panics im Shim lesbar auf stderr ausgeben (Host leitet um, wenn gewuenscht).
        static HOOK: std::sync::Once = std::sync::Once::new();
        HOOK.call_once(|| {
            std::panic::set_hook(Box::new(|info| {
                eprintln!("[servo_webview_shim] panic: {info}");
            }));
        });

        // rustls benoetigt einen installierten Crypto-Provider fuer TLS (wie Servoshell).
        static PROVIDER: std::sync::Once = std::sync::Once::new();
        PROVIDER.call_once(|| {
            let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        });

        let host = Rc::new(HostWindow::new(hwnd)?);
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        let width = width.max(1);
        let height = height.max(1);

        let rendering_context = Rc::new(
            match WindowRenderingContext::new(
                host.display_handle().ok()?,
                host.window_handle().ok()?,
                PhysicalSize::new(width, height),
            ) {
                Ok(rc) => rc,
                Err(e) => {
                    eprintln!("[servo_webview_shim] WindowRenderingContext::new fehlgeschlagen: {e:?}");
                    return None;
                }
            },
        );
        if let Err(e) = rendering_context.make_current() {
            eprintln!("[servo_webview_shim] make_current fehlgeschlagen: {e:?}");
            return None;
        }

        // Kein eigener EventLoopWaker nötig: Der Host ruft `pump` periodisch auf,
        // `spin_event_loop` holt Servo dann spätestens nach einem Tick zurück.
        // Servo ist pro Prozess genau einmal baubar (globale `Opts`/Preferences
        // als OnceLock); weitere Views teilen sich die Instanz (siehe `shared_servo`).
        let servo = shared_servo();

        // Servos eigene Logs auf stderr (RUST_LOG steuert die Stufe); nur einmal.
        static LOGGING: std::sync::Once = std::sync::Once::new();
        LOGGING.call_once(|| {
            let _ = panic::catch_unwind(AssertUnwindSafe(|| servo.setup_logging()));
        });

        let frame_ready = Rc::new(Cell::new(false));
        let menu = Rc::new(HostMenu::new());
        let cursor = Rc::new(Cell::new(Cursor::Default as u32));
        let status = Rc::new(HostStatus::new());
        let meta = Rc::new(HostMeta::new());
        let controls = Rc::new(HostControls::new());
        let animating = Rc::new(Cell::new(false));
        let fullscreen = Rc::new(HostFullscreen::new());
        let new_window = Rc::new(HostNewWindow::new());
        let eval = Rc::new(HostEval::new());
        let delegate = Rc::new(FrameDelegate {
            frame_ready: frame_ready.clone(),
            menu: menu.clone(),
            cursor: cursor.clone(),
            status: status.clone(),
            meta: meta.clone(),
            controls: controls.clone(),
            animating: animating.clone(),
            fullscreen: fullscreen.clone(),
            new_window: new_window.clone(),
        });

        // Inhalts-Manager mit der Bruecke fuer den Message-Kanal (P12): vor
        // `build()` eingetragen, damit die Skripte schon die Start-URL treffen
        // (der Constellation-Snapshot entsteht bei der Pipeline-Anlage).
        let ucm = Rc::new(UserContentManager::new(&servo));
        ucm.add_script(Rc::new(UserScript::new(
            WEBVIEW_BRIDGE_SCRIPT.to_string(),
            None,
        )));

        Some(Self {
            host,
            servo,
            rendering_context,
            scale,
            frame_ready,
            delegate,
            menu,
            cursor,
            status,
            meta,
            controls,
            animating,
            fullscreen,
            new_window,
            eval,
            ucm,
        })
    }

    /// Schritt 2: fertigtes Handle-Objekt aus Montage plus gebautem `WebView`.
    fn finish(self, webview: WebView) -> ServoWebView {
        ServoWebView {
            host: self.host,
            webview,
            servo: self.servo,
            rendering_context: self.rendering_context,
            frame_ready: self.frame_ready,
            last_mouse_point: Cell::new(DevicePoint::zero()),
            scale: Cell::new(self.scale),
            scroll_metrics: Rc::new(RefCell::new(ServoScrollMetrics::default())),
            metrics_pending: Rc::new(Cell::new(false)),
            metrics_tick: Cell::new(0),
            menu: self.menu,
            cursor: self.cursor,
            status: self.status,
            meta: self.meta,
            controls: self.controls,
            animating: self.animating,
            fullscreen: self.fullscreen,
            new_window: self.new_window,
            eval: self.eval,
            eval_next_id: Cell::new(0),
            ucm: self.ucm,
            user_scripts: RefCell::new(HashMap::new()),
            next_script_id: Cell::new(0),
        }
    }
}

impl ServoWebView {
    fn new(
        hwnd: *mut c_void,
        width: u32,
        height: u32,
        scale: f32,
        initial_url: Option<Url>,
    ) -> Option<Self> {
        let asm = Assembly::start(hwnd, width, height, scale)?;
        let mut builder = WebViewBuilder::new(
            &asm.servo,
            asm.rendering_context.clone() as Rc<dyn RenderingContext>,
        )
        .delegate(asm.delegate.clone())
        .user_content_manager(asm.ucm.clone())
        .hidpi_scale_factor(Scale::new(asm.scale));
        // URL direkt mit dem Builder uebergeben: ein nachtraglicher `load()` kurz
        // nach `create` wuerde im Constellation vor der asynchronen Registrierung
        // des Browsing-Contexts landen ("LoadUrl for unknown browsing context").
        if let Some(url) = initial_url {
            builder = builder.url(url);
        }
        Some(asm.finish(builder.build()))
    }

    /// Kind-View aus einer anhaengigen `window.open`/`target=_blank`-Anfrage
    /// (P14): montiert wie `new`, aber der Builder kommt aus der Anfrage —
    /// Servo antwortet damit beim `build()` auf die Constellation-Frage und
    /// navigiert das Kind selbst zur Ziel-URL (eine Start-URL darf der Builder
    /// in diesem Pfad nicht tragen, siehe webview.rs).
    fn from_request(
        hwnd: *mut c_void,
        width: u32,
        height: u32,
        scale: f32,
        request: CreateNewWebViewRequest,
    ) -> Option<Self> {
        let asm = Assembly::start(hwnd, width, height, scale)?;
        let builder = request
            .builder(asm.rendering_context.clone() as Rc<dyn RenderingContext>)
            .delegate(asm.delegate.clone())
            .user_content_manager(asm.ucm.clone())
            .hidpi_scale_factor(Scale::new(asm.scale));
        Some(asm.finish(builder.build()))
    }

    fn in_viewport(&self, point: DevicePoint) -> bool {
        let size = self.webview.size();
        point.x >= 0.0 && point.y >= 0.0 && point.x < size.width && point.y < size.height
    }

    /// Fragt die Scroll-Metriken per JavaScript ab (härtefall-throttled; Ergebnis
    /// kommt im Callback während eines späteren `pump`-Aufrufs an).
    fn request_scroll_metrics(&self) {
        if self.metrics_pending.get() {
            return;
        }
        self.metrics_pending.set(true);
        let target = self.scroll_metrics.clone();
        let pending = self.metrics_pending.clone();
        self.webview.evaluate_javascript(SCROLL_METRICS_SCRIPT, move |result| {
            pending.set(false);
            match result {
                Ok(JSValue::Array(values)) if values.len() == 6 => {
                    let number = |value: &JSValue| match value {
                        JSValue::Number(n) => *n as f32,
                        _ => 0.0,
                    };
                    let mut metrics = target.borrow_mut();
                    metrics.scroll_x = number(&values[0]);
                    metrics.scroll_y = number(&values[1]);
                    metrics.content_width = number(&values[2]);
                    metrics.content_height = number(&values[3]);
                    metrics.viewport_width = number(&values[4]);
                    metrics.viewport_height = number(&values[5]);
                    metrics.valid = 1;
                },
                // Andere/fehlerhafte Ergebnisse: letzte Werte bleiben stehen.
                Ok(_) | Err(_) => {},
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Lifecycle
// ---------------------------------------------------------------------------

thread_local! {
    /// Die eine Servo-Instanz dieses Threads (UI-Thread-Konvention wie bei
    /// allen Exporten); alle `ServoWebView`-Handles teilen sie als Rc-Klon.
    /// Der Slot haelt zusaetzlich zu den Handle-Klonen einen starken Anker —
    /// `servo_webview_shutdown` gibt ihn frei, damit der Kern nicht alle
    /// Views ueberlebt (sonst drehen Servos Threads beim Prozess-Exit weiter
    /// und ExitProcess haengt in der DLL-Abmeldung fest).
    static SHARED_SERVO: std::cell::RefCell<Option<Servo>> =
        const { std::cell::RefCell::new(None) };
}

/// Merkt, dass in diesem Prozess schon einmal ein Servo gebaut wurde. Servos
/// globale `Opts` vertragen genau ein `build()` pro Prozess; nach einem
/// `servo_webview_shutdown` kann daher kein neuer View mehr entstehen.
static SERVO_BUILT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Prozessweiter WebGPU-Schalter (Servos Pref `dom_webgpu_enabled` ist
/// global). Er wirkt auf zwei Wegen: vor dem ersten `servo_webview_create` ueber die
/// Builder-Preferences, danach sofort ueber `Servo::set_preference` (der
/// Constellation-Pfad; bestehende Seiten brauchen ein Neuladen, weil die
/// Bindings die Pref nur bei Dokumentanlage lesen).
static WEBGPU_ENABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Prozessweiter IndexedDB-Schalter (Servos Pref `dom_indexeddb_enabled` ist
/// global, Bindings und Storage-Key pruefen sie bei Dokumentanlage). Wirkt
/// wie der WebGPU-Schalter: vor dem ersten `servo_webview_create` ueber die
/// Builder-Preferences, danach sofort ueber `Servo::set_preference`;
/// bestehende Seiten brauchen ein Neuladen.
static INDEXEDDB_ENABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Prozessweiter IntersectionObserver-Schalter (Servos Pref
/// `dom_intersection_observer_enabled`; die Schnittstelle wird nur exponiert,
/// wenn er an ist). Wirkt wie der IndexedDB-Schalter: vor dem ersten
/// `servo_webview_create` ueber die Builder-Preferences, danach ueber
/// `Servo::set_preference`; bestehende Seiten brauchen ein Neuladen.
static IO_ENABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Vor dem ersten `servo_webview_create` per `servo_webview_set_pref`
/// (P17) gesetzte Prefs: `build()` setzt die globalen Preferences auf
/// seinen Builder-Stand zurück, also müssen diese Einträge in
/// `shared_servo()` noch in die Builder-Preferences wandern. Paare aus
/// (Feldname, typisiertem Wert); pro Name gewinnt der letzte Satz.
static PREF_OVERRIDES: std::sync::Mutex<Vec<(String, PrefValue)>> =
    std::sync::Mutex::new(Vec::new());

/// Das vor dem ersten `servo_webview_create` per
/// `servo_webview_set_storage_dir` (P18) gesetzte Speicherziel: Servos
/// `Opts.storage_directory`. `Servo::new` initialisiert die globalen Opts
/// genau einmal aus dem Builder (`opts::initialize_options`, OnceLock),
/// darum wirkt ein Eintrag nur, wenn er vor dem ersten Bau gesetzt wurde.
static STORAGE_DIR: std::sync::Mutex<Option<std::path::PathBuf>> =
    std::sync::Mutex::new(None);

/// Passt einen Rohtext zum Feldtyp (wie von `Preferences::type_of`
/// geliefert) und baut die passende PrefValue-Variante: bool akzeptiert
/// `true|false|1|0`, i64 und u64 Ganzzahlen, f64 Zahlen allgemein
/// (auch `2`, weil Servos `TryFrom` variantentreu ist), String-Felder
/// (`type_name` endet auf "String") den Rohtext. Sonst `None` — z. B.
/// für die eine Array-Pref (`[f64; 4]`).
fn pref_value_for_type(ty: &str, raw: &str) -> Option<PrefValue> {
    match ty {
        "bool" => match raw {
            "true" | "1" => Some(PrefValue::Bool(true)),
            "false" | "0" => Some(PrefValue::Bool(false)),
            _ => None,
        },
        "i64" => raw.parse::<i64>().ok().map(PrefValue::Int),
        "u64" => raw.parse::<u64>().ok().map(PrefValue::UInt),
        "f64" => raw.parse::<f64>().ok().map(PrefValue::Float),
        _ if ty.ends_with("String") => Some(PrefValue::Str(raw.to_string())),
        _ => None,
    }
}

/// Serialisiert einen PrefValue-Wert für `servo_webview_get_pref`;
/// Arrays sind nicht darstellbar (`None`).
fn pref_value_to_string(value: &PrefValue) -> Option<String> {
    match value {
        PrefValue::Bool(b) => Some(if *b { "true".into() } else { "false".into() }),
        PrefValue::Int(i) => Some(i.to_string()),
        PrefValue::UInt(u) => Some(u.to_string()),
        PrefValue::Float(f) => Some(f.to_string()),
        PrefValue::Str(s) => Some(s.clone()),
        PrefValue::Array(_) => None,
    }
}

/// Hält die drei P16-Schalterstatiken konsistent, wenn dieselben Präfs
/// generisch über `servo_webview_set_pref` gesetzt werden (deren
/// Startpfad läuft über die Statiken, nicht über `PREF_OVERRIDES`).
fn sync_flag_statics(name: &str, value: &PrefValue) {
    if let PrefValue::Bool(on) = value {
        match name {
            "dom_webgpu_enabled" => {
                WEBGPU_ENABLED.store(*on, std::sync::atomic::Ordering::Relaxed);
            }
            "dom_indexeddb_enabled" => {
                INDEXEDDB_ENABLED.store(*on, std::sync::atomic::Ordering::Relaxed);
            }
            "dom_intersection_observer_enabled" => {
                IO_ENABLED.store(*on, std::sync::atomic::Ordering::Relaxed);
            }
            _ => {}
        }
    }
}

/// Liefert die prozess-weit einzige Servo-Instanz und baut sie beim ersten
/// Aufruf. Ein zweites `ServoBuilder::build()` panics in Servos globalem
/// `Opts`-OnceLock (`Already initialized`), daher teilen sich alle Views
/// diese Instanz; `Drop` des Kerns laeuft erst beim letzten Handle — und
/// nur, wenn der Anker-Slot leer ist (`servo_webview_shutdown`).
fn shared_servo() -> Servo {
    SHARED_SERVO.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            assert!(
                !SERVO_BUILT.load(std::sync::atomic::Ordering::SeqCst),
                "Servo wurde per shutdown abgeschlossen: in diesem Prozess ist kein neuer View moeglich"
            );
            // Der Builder setzt beim build() die globalen Preferences (und
            // wuerde sie sonst zurueck auf Standard drehen), also muessen die
            // Schalter hier mitgegeben werden.
            let mut prefs = Preferences::default();
            prefs.dom_webgpu_enabled = WEBGPU_ENABLED.load(std::sync::atomic::Ordering::Relaxed);
            prefs.dom_indexeddb_enabled =
                INDEXEDDB_ENABLED.load(std::sync::atomic::Ordering::Relaxed);
            prefs.dom_intersection_observer_enabled =
                IO_ENABLED.load(std::sync::atomic::Ordering::Relaxed);
            // Generische Pref-Einträge (P17) vor dem build(): nach den
            // Feldstatiken anwenden, damit auch hier der letzte Satz gewinnt.
            // Namen und Typen sind beim Setzen prüfend validiert, das
            // panicfreie set_value kann hier also nicht mehr scheitern.
            let overrides = PREF_OVERRIDES
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for (name, value) in overrides.iter() {
                prefs.set_value(name, value.clone());
            }
            drop(overrides);
            let mut builder = ServoBuilder::default().preferences(prefs);
            // P18: persistentes Speicherziel (Profil) — nur dieses Opts-Feld
            // wird gefüllt; ohne Aufruf gilt exakt das Opts-Default, das
            // Servo::new auch ohne Builder-Opts verwenden wuerde.
            let storage_dir = STORAGE_DIR
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            if let Some(storage_dir) = storage_dir {
                builder = builder.opts(Opts {
                    storage_directory: Some(storage_dir),
                    ..Default::default()
                });
            }
            let built = builder.build();
            SERVO_BUILT.store(true, std::sync::atomic::Ordering::SeqCst);
            *slot = Some(built);
        }
        slot.as_ref().unwrap().clone()
    })
}

/// Erzeugt eine Servo-WebView in einem bestehenden Fenster.
///
/// # Safety
/// `hwnd` muss ein gültiges Fensterhandle des aufrufenden Threads sein.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_create(
    hwnd: *mut c_void,
    width: u32,
    height: u32,
    scale: f32,
    url: *const c_char,
) -> *mut ServoWebView {
    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        let initial_url = if url.is_null() {
            None
        } else {
            match unsafe { CStr::from_ptr(url) }.to_str() {
                Ok(text) => match Url::parse(text) {
                    Ok(parsed) => Some(parsed),
                    Err(e) => {
                        eprintln!("[servo_webview_shim] URL-Parserfehler: {e}");
                        None
                    }
                },
                Err(e) => {
                    eprintln!("[servo_webview_shim] URL ist kein gueltiges UTF-8: {e}");
                    None
                }
            }
        };
        ServoWebView::new(hwnd, width, height, scale, initial_url)
            .map(|obj| Box::into_raw(Box::new(obj)))
            .unwrap_or(std::ptr::null_mut())
    }));
    result.unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_destroy(handle: *mut ServoWebView) {
    if handle.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        // Box rekonstruieren -> Drop von WebView/Servo/RenderingContext läuft.
        drop(Box::from_raw(handle));
    }));
}

/// Laesst die prozessweite Anker-Referenz auf Servo los (den Inhalt des
/// `SHARED_SERVO`-Cells), damit Servos Lebenszeit ausschliesslich von den
/// WebView-Handles abhaengt: der Kern faellt dann beim Drop des letzten
/// Views und `ServoInner::Drop` laeuft seinen Exit-Handshake mit samtlichen
/// Threads (Constellation, Storage, Media, tokio) auf diesem Thread aus —
/// der Prozess kann danach sauber ExitProcess erreichen, ohne Haengsleichen
/// zu hinterlassen. Idempotent; waehrend noch Views leben, ist der Aufruf
/// folgenlos (deren Rc-Klone halten den Kern). Nach einem Shutdown mit
/// leerem Stand ist kein neues `servo_webview_create` moeglich (Servos
/// globales `Opts` vertraegt genau ein `build()` pro Prozess); der Versuch
/// panikt mit klarer Meldung und haelt als Fehlercode fest.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_shutdown() -> i32 {
    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        // Erst innerhalb des TLS den Wert holen, dann ausserhalb droppen:
        // ServoInner::Drop spinnt die Eventloop; dabei aufgerufene Exporte
        // sollen den Cell nicht belegt vorfinden.
        let anchor = SHARED_SERVO.with(|cell| cell.borrow_mut().take());
        drop(anchor);
    }));
    if result.is_ok() {
        0
    } else {
        1
    }
}

/// Prozessweiter Schalter fuer WebGPU (Servos Pref `dom_webgpu_enabled`;
/// programmatischer Key = Feldname, in der servoshell-CLI als
/// `--pref dom.webgpu.enabled` zugaenglich — Punkte stehen fuer Unterstriche);
/// `1` = an, `0` = aus, immer Rueckgabe `0`. Vor dem ersten
/// `servo_webview_create` gesetzt wirkt er beim Start (Builder-Preferences),
/// danach sofort ueber `Servo::set_preference` — bestehende Seiten muessen
/// dafuer neu geladen werden, die Bindings lesen die Pref nur bei
/// Dokumentanlage. Voraussetzung ist ein Shim-Build mit Cargo-Feature
/// "webgpu" (Standard); ohne dieses Feature bleibt der Schalter folgenlos.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_webgpu(enabled: i32) -> i32 {
    let on = enabled != 0;
    WEBGPU_ENABLED.store(on, std::sync::atomic::Ordering::Relaxed);
    // Laeuft Servo schon, hilft nur der Laufzeit-Pfad: build() wuerde die
    // globalen Preferences sonst auf seinen Builder-Stand zuruecksetzen.
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        SHARED_SERVO.with(|cell| {
            if let Some(servo) = cell.borrow().clone() {
                // Pref-Namen sind bei Servo die Feldnamen der Preferences-
                // Struktur (kein Punktstil wie in der servoshell-CLI).
                servo.set_preference("dom_webgpu_enabled", PrefValue::Bool(on));
            }
        });
    }));
    0
}

/// Prozessweiter Schalter fuer IndexedDB (Servos Pref `dom_indexeddb_enabled`;
/// programmatischer Key = Feldname, in der servoshell-CLI als
/// `--pref dom.indexeddb.enabled` zugaenglich - Punkte stehen fuer
/// Unterstriche); `1` = an, `0` = aus, immer Rueckgabe `0`. Vor dem ersten
/// `servo_webview_create` gesetzt wirkt er beim Start (Builder-Preferences),
/// danach sofort ueber `Servo::set_preference` - bestehende Seiten muessen
/// dafuer neu geladen werden, die `window.indexedDB`-Bindings und der
/// Storage-Key lesen die Pref bei Dokumentanlage. Anders als WebGPU braucht
/// es dafuer kein Cargo-Feature: die Implementierung (DOM-Seite und
/// SQLite-Backend) ist immer einkompiliert. Ohne `storage_directory`-Opt
/// landen die Daten im temporaeren Datenverzeichnis.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_indexeddb(enabled: i32) -> i32 {
    let on = enabled != 0;
    INDEXEDDB_ENABLED.store(on, std::sync::atomic::Ordering::Relaxed);
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        SHARED_SERVO.with(|cell| {
            if let Some(servo) = cell.borrow().clone() {
                servo.set_preference("dom_indexeddb_enabled", PrefValue::Bool(on));
            }
        });
    }));
    0
}

/// Prozessweiter Schalter fuer IntersectionObserver (Servos Pref
/// `dom_intersection_observer_enabled`; programmatischer Key = Feldname, in
/// der servoshell-CLI als `--pref dom.intersection.observer.enabled`
/// zugaenglich); `1` = an, `0` = aus, immer Rueckgabe `0`. Vor dem ersten
/// `servo_webview_create` gesetzt wirkt er beim Start (Builder-Preferences),
/// danach ueber `Servo::set_preference` - bestehende Seiten muessen dafuer
/// neu geladen werden, die Exponierung der Schnittstelle wird bei
/// Dokumentanlage geprueft. Die Implementierung ist immer einkompiliert.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_intersection_observer(enabled: i32) -> i32 {
    let on = enabled != 0;
    IO_ENABLED.store(on, std::sync::atomic::Ordering::Relaxed);
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        SHARED_SERVO.with(|cell| {
            if let Some(servo) = cell.borrow().clone() {
                servo.set_preference(
                    "dom_intersection_observer_enabled",
                    PrefValue::Bool(on),
                );
            }
        });
    }));
    0
}

/// Prozessweiter Schalter fuer den CSS-Selector `:has()` (stylo_static_prefs
/// `layout.css.has-selector.enabled`); `1` = an, `0` = aus, immer Rueckgabe
/// `0`. Servos Preferences-Struktur kennt diesen Key nicht (er ist nicht
/// gebridged), deshalb schreibt der Export direkt in Stylos prozessweite
/// statische Pref (identische git-Rev der Dependency, siehe Cargo.toml).
/// Wirkt ab dem naechsten Selektor-Parse - fuer `querySelector` sofort,
/// geladene Seiten brauchen fuer das ganze Seitenbild ein Neuladen.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_has_selector(enabled: i32) -> i32 {
    stylo_static_prefs::set_pref!("layout.css.has-selector.enabled", enabled != 0);
    0
}

/// Prozessweiter Schalter fuer Stylos SVG-Eigenschaften (stylo_static_prefs
/// `layout.css.svg-properties.enabled`, von Servo ebenfalls nicht gebridged;
/// in Gecko standardmaessig an). Zusammen mit den SVG-CSS-Eigenschaften
/// schaltet er vor allem die SVG-Werte des CSS-Attributs `pointer-events` an
/// (`all`, `visible*`, `fill`, `stroke`, ...): ohne ihn werden diese Werte
/// nicht geparst, die Declaration faellt weg und der berechnete Wert erbt — ein
/// `pointer-events: all`-Element in einem `none`-Container ist dann
/// nicht trafbar (so bauen ARD-/tagesschau-Player ihre Bedienknopfe).
/// Wirkt ab dem naechsten Stylesheet-Parse; geladene Seiten dafuer neu
/// laden. Rueckgabe wie bei den anderen Schaltern: `0`.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_svg_properties(enabled: i32) -> i32 {
    stylo_static_prefs::set_pref!("layout.css.svg-properties.enabled", enabled != 0);
    0
}

/// Generischer prozessweiter Pref-Schalter (P17): Servo-Pref **per
/// Feldname** (nicht der Punktstil der servoshell-CLI;
/// `layout.css.has-selector.enabled` z. B. ist kein Feld und hier
/// unerreichbar — dafür existiert `servo_webview_set_has_selector`).
/// Der Rohtext wird nach dem Feldtyp geparst (siehe
/// `pref_value_for_type`). Wie die P15/P16-Schalter: vor dem ersten
/// `servo_webview_create` über die Startliste in die Builder-Preferences,
/// danach sofort über den Constellation-Pfad — bestehende Seiten brauchen
/// ein Neuladen, wo die Pref bei Dokumentanlage gelesen wird. Die
/// generierten `set_value`/`get_value`/`type_of` von Servos Preferences
/// panicen bei unbekannten Namen und falschen Varianten; ein Panik über
/// FFI würde den Host-Prozess abbrächen, darum prüfen `exists`/`type_of`
/// vor jedem Zugriff vorab und `catch_unwind` fängt Restfälle ab.
/// Rückgabe: `0` OK, `1` unbekannter Name (auch NULL/ungültiges UTF-8),
/// `2` Wert passt nicht zum Feldtyp (oder Typ nicht unterstützt),
/// `3` interner Fehler (gefangene Panik).
///
/// # Safety
/// `name` und `value` müssen gültige Zeiger auf NUL-terminiertes UTF-8
/// sein oder NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_pref(
    name: *const c_char,
    value: *const c_char,
) -> i32 {
    if name.is_null() || value.is_null() {
        return 1;
    }
    let (Ok(name_str), Ok(value_str)) = (
        unsafe { CStr::from_ptr(name) }.to_str(),
        unsafe { CStr::from_ptr(value) }.to_str(),
    ) else {
        return 1;
    };
    if !Preferences::exists(name_str) {
        return 1;
    }
    let Some(parsed) = pref_value_for_type(Preferences::type_of(name_str), value_str) else {
        return 2;
    };
    sync_flag_statics(name_str, &parsed);
    let mut overrides = PREF_OVERRIDES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match overrides.iter_mut().find(|(n, _)| n == name_str) {
        Some(entry) => entry.1 = parsed.clone(),
        None => overrides.push((name_str.to_string(), parsed.clone())),
    }
    drop(overrides);
    let applied = panic::catch_unwind(AssertUnwindSafe(|| {
        SHARED_SERVO.with(|cell| match cell.borrow().clone() {
            Some(servo) => servo.set_preference(name_str, parsed.clone()),
            None => {
                // Vor dem build(): direkt in die globalen Preferences
                // (wirkt sofort auf prefs::get-Leser); build() setzt sie
                // sonst zurueck, deshalb zusaetzlich die Startliste.
                let mut prefs = servo::prefs::get().clone();
                prefs.set_value(name_str, parsed.clone());
                servo::prefs::set(prefs);
            }
        });
    }));
    if applied.is_err() {
        return 3;
    }
    0
}

/// Liest den aktuellen Wert eines Servo-Prefs (Feldname wie bei
/// `servo_webview_set_pref`) als NUL-terminiertes UTF-8 in `buf`
/// (höchstens `buf_len` Bytes): bool als `true|false`, Zahlen in
/// kürzester Rund-Darstellung, Strings roh.
/// Rückgabe: `0` OK, `1` unbekannter Name (auch NULL/ungültiges UTF-8
/// oder `buf` NULL), `2` Puffer zu klein, `3` Werttyp nicht darstellbar
/// (das eine Array-Pref).
///
/// # Safety
/// `name` muss ein gültiger Zeiger auf NUL-terminiertes UTF-8 oder NULL
/// sein; `buf` auf ein Feld von mindestens `buf_len` Bytes oder NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_get_pref(
    name: *const c_char,
    buf: *mut c_char,
    buf_len: usize,
) -> i32 {
    if name.is_null() || buf.is_null() {
        return 1;
    }
    let Ok(name_str) = unsafe { CStr::from_ptr(name) }.to_str() else {
        return 1;
    };
    if !Preferences::exists(name_str) {
        return 1;
    }
    let read = panic::catch_unwind(AssertUnwindSafe(|| {
        servo::prefs::get().get_value(name_str)
    }));
    let Ok(value) = read else {
        return 3;
    };
    let Some(text) = pref_value_to_string(&value) else {
        return 3;
    };
    let bytes = text.as_bytes();
    if bytes.len() + 1 > buf_len {
        return 2;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, buf, bytes.len());
        *buf.add(bytes.len()) = 0;
    }
    0
}

/// Prüft, ob ein Name ein Servo-Pref-Feld ist (siehe
/// `servo_webview_set_pref`); `1` = ja, `0` = nein (auch bei
/// NULL/ungültigem UTF-8). Panikt niemals.
///
/// # Safety
/// `name` muss ein gültiger Zeiger auf NUL-terminiertes UTF-8 oder NULL
/// sein.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_pref_exists(name: *const c_char) -> i32 {
    if name.is_null() {
        return 0;
    }
    match unsafe { CStr::from_ptr(name) }.to_str() {
        Ok(s) => i32::from(Preferences::exists(s)),
        Err(_) => 0,
    }
}

/// Setzt das persistente Speicherziel (Profil) Servos —
/// `Opts.storage_directory` (P18). Servo legt dort IndexedDB, Web Storage,
/// Caches und Cookies ab; ohne Aufruf landet alles in einem temporaeren
/// Verzeichnis, das beim Beenden geloescht wird. Das Verzeichnis wird beim
/// Aufruf sofort angelegt (fruehe Rueckmeldung statt spaeterem Panic).
/// `path` ist NUL-terminiertes UTF-8; relative Pfade werden gegen das
/// Arbeitsaufloesungsverzeichnis des Prozesses geloest, empfohlen ist ein
/// absoluter Pfad. Wirksam nur vor dem ersten `servo_webview_create`
/// (die globalen Opts sind einmalig initialisiert); spaetere Aufrufe
/// ersetzen den Eintrag, wirken aber erst im naechsten Prozess. Der
/// private Modus Servos bleibt davon unberuehrt (immer temporaer).
/// Rueckgabe: `0` OK, `1` ungeltiges Argument (NULL, ungeltiges UTF-8,
/// leer), `2` Verzeichnis nicht anlegbar, `3` Servo bereits gebaut
/// (zu spaet, Eintrag wirkungslos).
///
/// # Safety
/// `path` muss ein gueltiger Zeiger auf NUL-terminiertes UTF-8 oder NULL
/// sein.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_storage_dir(path: *const c_char) -> i32 {
    if path.is_null() {
        return 1;
    }
    let Ok(path_str) = unsafe { CStr::from_ptr(path) }.to_str() else {
        return 1;
    };
    if path_str.is_empty() {
        return 1;
    }
    let dir = std::path::PathBuf::from(path_str);
    if std::fs::create_dir_all(&dir).is_err() {
        return 2;
    }
    STORAGE_DIR
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .replace(dir);
    if SHARED_SERVO.with(|cell| cell.borrow().is_some()) {
        return 3;
    }
    0
}

// ---------------------------------------------------------------------------
// Eventloop / Rendering / Geometrie
// ---------------------------------------------------------------------------

/// Ein Servo-Eventloop-Tick; malt bei Bedarf den aktuellen Frame und
/// präsentiert ihn im Fenster. Vom Host periodisch aufrufen (~60 Hz).
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_pump(handle: *mut ServoWebView) {
    if handle.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        obj.servo.spin_event_loop();
        if obj.frame_ready.replace(false) {
            obj.webview.paint();
            obj.rendering_context.present();
        }
        // Scroll-Metriken für die Host-Scrollbar mitnehmen (~alle 100 ms).
        let tick = obj.metrics_tick.get().wrapping_add(1);
        obj.metrics_tick.set(tick);
        if tick % 6 == 0 {
            obj.request_scroll_metrics();
        }
    }));
}

/// Resize auf neue client size in PHYSIKALISCHEN Pixeln.
/// `WebView::resize` skaliert den zugehörigen RenderingContext mit.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_resize(handle: *mut ServoWebView, width: u32, height: u32) {
    if handle.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        obj.webview.resize(PhysicalSize::new(width.max(1), height.max(1)));
    }));
}

/// Setzt den HiDPI-Scale-Faktor (physical px / device-independent px),
/// z. B. nach einem DPI-Wechsel des Fensters.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_scale(handle: *mut ServoWebView, scale: f32) {
    if handle.is_null() || !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        obj.scale.set(scale);
        obj.webview
            .set_hidpi_scale_factor(Scale::new(scale));
    }));
}

// ---------------------------------------------------------------------------
// Navigation
// ---------------------------------------------------------------------------

/// Lädt eine URL (UTF-8, null-terminiert). Rückgabe: 0 = ok, !=0 = Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_load_url(
    handle: *mut ServoWebView,
    url: *const c_char,
) -> i32 {
    if handle.is_null() || url.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let text = CStr::from_ptr(url).to_str().ok()?.to_owned();
        let parsed = Url::parse(&text).ok()?;
        let obj = &mut *handle;
        obj.webview.load(parsed);
        // Neue Seite: alte Scroll-Ausdehnung ist ungültig, bis sie neu abgefragt ist.
        obj.scroll_metrics.borrow_mut().valid = 0;
        obj.cursor.set(Cursor::Default as u32);
        Some(())
    }));
    match result {
        Ok(Some(())) => 0,
        Ok(None) => -2,
        Err(_) => -3,
    }
}

// ---------------------------------------------------------------------------
// Scrollbar-Metrik (Servo malt selbst keine Scrollbar, siehe docs/embedding.md)
// ---------------------------------------------------------------------------

/// Liest die zuletzt ermittelten Scroll-Metriken aus. Rückgabe: 0 = Daten
/// gültig, 1 = noch keine (Seite lädt), <0 = Fehler. `metrics` bleibt bei
/// !=0 unverändert.
///
/// # Safety
/// `metrics` muss entweder null oder ein gültiger Zeiger auf eine
/// [`ServoScrollMetrics`]-Instanz sein.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_scroll_metrics(
    handle: *mut ServoWebView,
    metrics: *mut ServoScrollMetrics,
) -> i32 {
    if handle.is_null() || metrics.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        let current = *obj.scroll_metrics.borrow();
        if current.valid == 0 {
            return 1;
        }
        *metrics = current;
        0
    }));
    result.unwrap_or(-3)
}

/// Scrollt das Dokument auf eine absolute Position in CSS-Pixeln (z. B. aus dem
/// Thumb einer Host-Scrollbar). Rückgabe: 0 = ok, !=0 = Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_scroll_to(
    handle: *mut ServoWebView,
    x: f32,
    y: f32,
) -> i32 {
    if handle.is_null() || !x.is_finite() || !y.is_finite() {
        return -1;
    }
    let script = format!("window.scrollTo({x}, {y});");
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        obj.webview.evaluate_javascript(script, |_| {});
        // Metrik-Abfrage direkt danach: der Callback sieht die neue Position,
        // damit der Thumb ohne Verzögerung mitzieht.
        obj.request_scroll_metrics();
        Some(())
    }));
    match result {
        Ok(Some(())) => 0,
        Ok(None) => -2,
        Err(_) => -3,
    }
}

// ---------------------------------------------------------------------------
// JavaScript-Auswertung vom Host (asynchron; Ergebnis per Callback)
// ---------------------------------------------------------------------------

/// Laesst `script` im Kontext des aktiven Dokuments auswerten. Asynchron:
/// Rueckgabe = Auswertungs-Id (>= 1; 0 = abgelehnt, z. B. ohne gueltigen UTF-8-Text),
/// das Ergebnis kommt genau einmal in einem spaeteren `pump` beim Callback aus
/// `servo_webview_set_eval_callback` an. Bei Navigationen mitten im Lauf meldet
/// der Callback den Fehler "webview-not-ready" (Konvention wie Servo selbst).
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_evaluate_js(
    handle: *mut ServoWebView,
    script: *const c_char,
) -> u64 {
    if handle.is_null() || script.is_null() {
        return 0;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        let script = CStr::from_ptr(script).to_str().ok()?;
        let id = obj.eval_next_id.get() + 1;
        obj.eval_next_id.set(id);
        let eval = obj.eval.clone();
        obj.webview.evaluate_javascript(script.to_string(), move |result| {
            eval.finish(id, result);
        });
        Some(id)
    }));
    result.ok().flatten().unwrap_or(0)
}

/// Registriert den Callback fuer JS-Ergebnisse (`NULL` = abmelden; nachlaufende
/// Ergebnisse werden dann verworfen). Rueckgabe: 0 = ok.
///
/// # Safety
/// `callback` muss ein gueltiger Funktionszeiger (oder null) sein; `user_data`
/// wird unveraendert an den Callback weitergegeben und muss dort gueltig sein,
/// solange es registriert ist.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_eval_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoEvalCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.eval.callback.set(callback);
        obj.eval.user_data.set(if callback.is_some() {
            user_data
        } else {
            std::ptr::null_mut()
        });
    }));
    if result.is_err() {
        return -3;
    }
    0
}

/// Traegt ein UserScript ein, das in jedes (neu ladende) Dokument injiziert
/// wird (P12). Rueckgabe: Id >= 1 zum Entfernen, 0 = abgelehnt (z. B. kein
/// gueltiger UTF-8-Text). Wie bei WebView2 gilt: auf die gerade offene Seite
/// wirkt das Skript erst nach der naechsten Navigation.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_add_user_script(
    handle: *mut ServoWebView,
    script: *const c_char,
) -> u32 {
    if handle.is_null() || script.is_null() {
        return 0;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        let text = CStr::from_ptr(script).to_str().ok()?;
        let id = obj.next_script_id.get() + 1;
        obj.next_script_id.set(id);
        let user_script = Rc::new(UserScript::new(text.to_string(), None));
        obj.ucm.add_script(user_script.clone());
        obj.user_scripts.borrow_mut().insert(id, user_script);
        Some(id)
    }));
    result.ok().flatten().unwrap_or(0)
}

/// Entfernt ein eingetragenes UserScript wieder (gilt ab der naechsten
/// Navigation). Rueckgabe: 0 = ok, -2 = unbekannte Id, sonst <0 = Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_remove_user_script(handle: *mut ServoWebView, script_id: u32) -> i32 {
    if handle.is_null() || script_id == 0 {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        let removed = obj.user_scripts.borrow_mut().remove(&script_id);
        match removed {
            Some(user_script) => {
                obj.ucm.remove_script(user_script);
                0
            }
            None => -2,
        }
    }));
    result.unwrap_or(-3)
}

// ---------------------------------------------------------------------------
// Mauszeiger (Cursor)
// ---------------------------------------------------------------------------

/// Laedt den von der Seite gewuenschten Mauszeiger (Diskriminante des
/// `Cursor`-Enum aus embedder_traits: 1 = Default, 2 = Pointer/Link,
/// 9 = Text/I-Beam, ...). Der Wert aendert sich, wenn der Zeiger ueber
/// Links/Text/Felder wandert; Aktualisierung erfolgt im `pump`-Aufruf.
/// Rueckgabe: >=0 Codewert, <0 = Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_cursor(handle: *mut ServoWebView) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.cursor.get() as i32
    }));
    result.unwrap_or(-3)
}

/// Meldet, ob die Seite gerade animiert (`notify_animating_changed`): 1 =
/// animiert (moeglichst schnell pumpen), 0 = stabil (weniger often pumpen
/// reicht). Aenderung wirkt mit dem naechsten `pump`-Aufruf. Rueckgabe <0 =
/// Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_animating(handle: *mut ServoWebView) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.animating.get() as i32
    }));
    result.unwrap_or(-3)
}

/// Meldet, ob die Seite gerade Vollbild will (`notify_fullscreen_state_changed`):
/// 1 = Vollbild, 0 = normales Fenster. Rueckgabe <0 = Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_fullscreen(handle: *mut ServoWebView) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.fullscreen.active.get() as i32
    }));
    result.unwrap_or(-3)
}

/// Laesst die Seite das Vollbild beenden (Einrastpunkt fuer die Esc-Taste,
/// die Servo nicht selbst belegt); danach meldet der Delegate
/// `notify_fullscreen_state_changed(false)` und der Callback feuert.
/// Rueckgabe: 0 = ok.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_exit_fullscreen(handle: *mut ServoWebView) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.webview.exit_fullscreen();
    }));
    if result.is_err() {
        return -3;
    }
    0
}

// ---------------------------------------------------------------------------
// Zoom (Seitenzoom)
// ---------------------------------------------------------------------------

/// Liest den aktuellen Seitenzoom (1.0 = 100 %). Rueckgabe: >0 Faktor,
/// <0 = Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_zoom(handle: *mut ServoWebView) -> f32 {
    if handle.is_null() {
        return -1.0;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.webview.page_zoom()
    }));
    result.unwrap_or(-3.0)
}

/// Setzt den Seitenzoom absolut (1.0 = 100 %); Servo klemmt den Wert auf den
/// gueltigen Bereich (0.1..10.0) und layoutet die Seite neu. Rueckgabe:
/// tatsaechlich gesetzter Faktor (nach Clamping), <0 = Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_zoom(handle: *mut ServoWebView, scale: f32) -> f32 {
    if handle.is_null() || !scale.is_finite() {
        return -1.0;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.webview.set_page_zoom(scale);
        obj.webview.page_zoom()
    }));
    result.unwrap_or(-3.0)
}

// ---------------------------------------------------------------------------
// Status-Text (Link-Hover)
// ---------------------------------------------------------------------------

/// Registriert den Callback fuer Status-Text-Aenderungen; die aendert Servo
/// u. a. beim Hover ueber einen Link (`status` = Ziel-URL, null = kein Link).
/// Ohne Registrierung bleibt der Hinweis durch. Rueckgabe: 0 = ok.
///
/// # Safety
/// `callback` muss ein gueltiger Funktionszeiger (oder null) sein; `user_data`
/// wird unveraendert an den Callback weitergegeben und muss dort gueltig sein,
/// solange es registriert ist.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_status_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoStatusCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.status.callback.set(callback);
        obj.status.user_data.set(if callback.is_some() {
            user_data
        } else {
            std::ptr::null_mut()
        });
    }));
    if result.is_err() {
        return -3;
    }
    0
}

// ---------------------------------------------------------------------------
// Seiten-Metadaten: URL/Titel/Ladestatus an den Host, close/crash als Signal
// ---------------------------------------------------------------------------

/// Registriert den Callback fuer Seiten-Info-Aenderungen (`NULL` = abmelden).
/// Feuern synchron im `pump` bei URL-, Titel- oder Ladestatus-Aenderung.
/// Rueckgabe: 0 = ok.
///
/// # Safety
/// `callback` muss ein gueltiger Funktionszeiger (oder null) sein; `user_data`
/// wird unveraendert an den Callback weitergegeben und muss dort gueltig sein,
/// solange es registriert ist.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_page_info_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoPageInfoCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.meta.page_info_cb.set(callback);
        obj.meta.page_info_data.set(if callback.is_some() {
            user_data
        } else {
            std::ptr::null_mut()
        });
    }));
    if result.is_err() {
        return -3;
    }
    0
}

/// Registriert den Callback fuer `window.close()`/Absturz des Seitenprozesses
/// (`NULL` = abmelden). Rueckgabe: 0 = ok.
///
/// # Safety
/// wie bei `servo_webview_set_page_info_callback`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_close_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoCloseCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.meta.close_cb.set(callback);
        obj.meta.close_data.set(if callback.is_some() {
            user_data
        } else {
            std::ptr::null_mut()
        });
    }));
    if result.is_err() {
        return -3;
    }
    0
}

/// Registriert den Callback fuer Vollbild-Wechsel der Seite (`NULL` =
/// abmelden). Rueckgabe: 0 = ok.
///
/// # Safety
/// wie bei `servo_webview_set_close_callback`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_fullscreen_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoFullscreenCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.fullscreen.callback.set(callback);
        obj.fullscreen.user_data.set(if callback.is_some() {
            user_data
        } else {
            std::ptr::null_mut()
        });
    }));
    if result.is_err() {
        return -3;
    }
    0
}

/// Registriert den Callback, wenn die Seite ein neues Fenster oeffnen will
/// (`window.open`, `target=_blank`; `NULL` = abmelden). Rueckgabe: 0 = ok.
///
/// Hinweis: Servo uebertraegt bei der Anfrage keine Ziel-URL (die steht erst
/// fest, wenn das Kind-WebView navigiert), und der Constellation-Thread
/// blockiert bis zur Antwort — der Callback laeuft synchron im Pump. Holt der
/// Host die Anfrage nicht per `servo_webview_accept_new_window` aus dem
/// Callback heraus ab, verfaellt sie (Antwort `None`, `window.open()` ergibt
/// `null`).
///
/// # Safety
/// wie bei `servo_webview_set_close_callback`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_new_window_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoNewWindowCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.new_window.callback.set(callback);
        obj.new_window.user_data.set(if callback.is_some() {
            user_data
        } else {
            std::ptr::null_mut()
        });
    }));
    if result.is_err() {
        return -3;
    }
    0
}

/// Beantwortet eine gerade anhaengige neue Fenster-Anfrage mit einem echten
/// Kind-WebView in `child_hwnd` (Groesse/Skala wie bei `servo_webview_create`).
/// Rueckgabe: Kind-Handle (Danach wie ein Top-Level-Handle zu behandeln:
/// eigene Callbacks, `pump`, `destroy`) oder `NULL`, wenn keine Anfrage
/// anhaengig ist oder der Aufbau scheiterte.
///
/// Der Aufruf gilt nur **innerhalb des New-Window-Callbacks** (P14): Der
/// Constellation blockiert dort auf die Antwort, ausserhalb gibt es keine
/// Anfrage abzuholen. Das Kind uebernimmt die Opener-Beziehung; die Ziel-URL
/// navigiert Servo selbst (im Kind spaeter an `notify_url_changed` ablesbar).
///
/// # Safety
/// `handle` muss ein gueltiger Handle von `servo_webview_create` sein,
/// `child_hwnd` ein gueltiges Fensterhandle desselben Threads, und der Aufruf
/// muss synchron aus dem New-Window-Callback dieses Handles erfolgen.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_accept_new_window(
    handle: *mut ServoWebView,
    child_hwnd: *mut c_void,
    width: u32,
    height: u32,
    scale: f32,
) -> *mut ServoWebView {
    if handle.is_null() {
        return std::ptr::null_mut();
    }
    // Anfrage nur waehrend des Callbacks entleerbar; Rest faellt ins Leere.
    let request = match panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.new_window.pending.borrow_mut().take()
    })) {
        Ok(Some(request)) => request,
        _ => return std::ptr::null_mut(),
    };
    match panic::catch_unwind(AssertUnwindSafe(|| {
        ServoWebView::from_request(child_hwnd, width, height, scale, request)
    })) {
        Ok(Some(view)) => {
            // Wir stecken im Pump des Eltern-Views; `Assembly::start` hat den
            // GL-Kontext des Kindes gebunden — Eltern-Kontext wieder binden.
            let obj = unsafe { &*handle };
            let _ = obj.rendering_context.make_current();
            Box::into_raw(Box::new(view))
        }
        _ => std::ptr::null_mut(),
    }
}

// ---------------------------------------------------------------------------
// Embedder-Controls: Dropdowns/Tooltips/Dialoge an den Host, Antworten zurueck
// ---------------------------------------------------------------------------

/// Registriert den Callback fuer `<select>`-Dropdowns (`NULL` = abmelden).
/// Rueckgabe: 0 = ok.
///
/// # Safety
/// `callback` muss ein gueltiger Funktionszeiger (oder null) sein; `user_data`
/// wird unveraendert an den Callback weitergegeben und muss dort gueltig sein,
/// solange es registriert ist.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_select_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoSelectCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.controls.select_cb.set(callback);
        obj.controls.select_data.set(if callback.is_some() {
            user_data
        } else {
            std::ptr::null_mut()
        });
    }));
    if result.is_err() {
        return -3;
    }
    0
}

/// Registriert den Callback fuer HTML-Tooltips (`NULL` = abmelden). Ohne
/// Registrierung zeigt Servo sie nicht. Rueckgabe: 0 = ok.
///
/// # Safety
/// wie bei `servo_webview_set_select_callback`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_tooltip_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoTooltipCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.controls.tooltip_cb.set(callback);
        obj.controls.tooltip_data.set(if callback.is_some() {
            user_data
        } else {
            std::ptr::null_mut()
        });
    }));
    if result.is_err() {
        return -3;
    }
    0
}

/// Registriert den Callback fuer einfache JS-Dialoge (alert/confirm/prompt,
/// `NULL` = abmelden: dann antwortet der Shim sofort mit "Abbruch").
/// Rueckgabe: 0 = ok.
///
/// # Safety
/// wie bei `servo_webview_set_select_callback`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_dialog_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoDialogCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.controls.dialog_cb.set(callback);
        obj.controls.dialog_data.set(if callback.is_some() {
            user_data
        } else {
            std::ptr::null_mut()
        });
    }));
    if result.is_err() {
        return -3;
    }
    0
}

/// Antwort auf ein offenes Dropdown: `option_ids` zeigt auf `count` flache
/// Options-Indizes (`ServoSelectOption::option_id`); bei `multiple` auch mehr
/// als einer. `commit = 0` = "Auswahl unveraendert" (Abbruch, Zeiger/Anzahl
/// werden dann ignoriert); `commit = 1` uebergibt die Liste — auch eine leere
/// (bei multiple erlaubt: nichts ausgewaehlt). Darf nur vom Host-Thread
/// (im/pump-nah) aufgerufen werden.
///
/// Rueckgabe: 0 = ok, -1 = Handle null, -2 = Id unbekannt (schon beantwortet
/// oder geschlossen), -3 = Panic.
///
/// # Safety
/// `option_ids` muss bei `commit != 0` auf ein lesbares Array aus `count`
/// `u32` zeigen oder null sein (dann gilt `count = 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_select_response(
    handle: *mut ServoWebView,
    control_id: u32,
    option_ids: *const u32,
    count: u32,
    commit: u32,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        let ids: Option<Vec<u32>> = if commit == 0 {
            None
        } else if option_ids.is_null() || count == 0 {
            Some(Vec::new())
        } else {
            Some(std::slice::from_raw_parts(option_ids, count as usize).to_vec())
        };
        obj.controls.select_response(control_id, ids.as_deref())
    }));
    result.unwrap_or(-3)
}

/// Antwort auf einen Dialog: `accepted` != 0 = OK/Bestaetigen, sonst Abbruch;
/// `text` nur fuer prompt relevant (UTF-8 oder null = Vorbelegung behalten).
/// Darf vom Host-Thread auch aus einer modalen ShowDialog-Schleife heraus
/// aufgerufen werden (Servo verarbeitet die Antwort im naechsten `pump`).
///
/// Rueckgabe: 0 = ok, -1 = Handle null, -2 = Id unbekannt, -3 = Panic.
///
/// # Safety
/// `text` muss null oder ein gueltiger null-terminierter UTF-8-Zeiger sein.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_dialog_response(
    handle: *mut ServoWebView,
    control_id: u32,
    accepted: u32,
    text: *const c_char,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        let text = if text.is_null() {
            None
        } else {
            CStr::from_ptr(text).to_str().ok().map(str::to_owned)
        };
        obj.controls.dialog_response(control_id, accepted != 0, text.as_deref())
    }));
    result.unwrap_or(-3)
}

// ---------------------------------------------------------------------------
// Kontextmenue (Rechtsklick): Menue-Inhalte an den Host, Antwort zurueck
// ---------------------------------------------------------------------------

/// Registriert den Callback fuer Kontextmenue-Anfragen (Rechtsklick). Ohne
/// Registrierung schliesst Servos Anfrage lautlos. Rueckgabe: 0 = ok.
///
/// # Safety
/// `callback` muss ein gueltiger Funktionszeiger (oder null) sein; `user_data`
/// wird unveraendert an den Callback weitergegeben und muss dort gueltig sein,
/// solange es registriert ist.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_context_menu_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoContextMenuCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.menu.callback.set(callback);
        obj.menu.user_data.set(user_data);
    }));
    if result.is_err() {
        return -3;
    }
    0
}

/// Antwortet auf das offene Kontextmenue: `action_id` = Index des gewaehlten
/// Eintrags (Trennlinien fuehren zu Abbruch), <0 = Menue abgebrochen.
/// Rueckgabe: 0 = ok, 1 = kein Menue offen.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_context_menu_select(
    handle: *mut ServoWebView,
    action_id: i32,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.menu.select(action_id)
    }));
    result.unwrap_or(-3)
}

// ---------------------------------------------------------------------------
// Eingabe-Events (alle Koordinaten: physikalische Pixel, relativ zum Client)
// ---------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_focused(handle: *mut ServoWebView, focused: i32) {
    if handle.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        (*handle).webview.set_focused(focused != 0);
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_notify_mouse_move(
    handle: *mut ServoWebView,
    x: f32,
    y: f32,
) {
    if handle.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        let point = DevicePoint::new(x, y);
        let inside = obj.in_viewport(point);
        let was_inside = obj.in_viewport(obj.last_mouse_point.get());
        obj.last_mouse_point.set(point);
        if inside {
            obj.webview
                .notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(
                    point.into(),
                )));
        } else if was_inside {
            obj.webview.notify_input_event(InputEvent::MouseLeftViewport(
                MouseLeftViewportEvent::default(),
            ));
        }
    }));
}

/// `button`: 0 = Primär, 1 = Auxiliary (Mitte), 2 = Sekundär. `down`: 1/0.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_notify_mouse_button(
    handle: *mut ServoWebView,
    button: i32,
    x: f32,
    y: f32,
    down: i32,
) {
    if handle.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        let point = DevicePoint::new(x, y);
        obj.last_mouse_point.set(point);
        if !obj.in_viewport(point) {
            return;
        }
        let action = if down != 0 {
            MouseButtonAction::Down
        } else {
            MouseButtonAction::Up
        };
        let button = match button {
            1 => ServoMouseButton::Auxiliary,
            2 => ServoMouseButton::Secondary,
            _ => ServoMouseButton::Primary,
        };
        obj.webview
            .notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                action,
                button,
                WebViewPoint::from(point),
            )));
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_notify_mouse_leave(handle: *mut ServoWebView) {
    if handle.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        if obj.in_viewport(obj.last_mouse_point.get()) {
            obj.webview.notify_input_event(InputEvent::MouseLeftViewport(
                MouseLeftViewportEvent::default(),
            ));
        }
        obj.last_mouse_point.set(DevicePoint::zero());
    }));
}

/// Wheel in device pixels (C# rechnet WinForms-Deltas bereits um).
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_notify_wheel(
    handle: *mut ServoWebView,
    x: f32,
    y: f32,
    delta_x: f32,
    delta_y: f32,
) {
    if handle.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        let point = DevicePoint::new(x, y);
        obj.webview
            .notify_input_event(InputEvent::Wheel(WheelEvent::new(
                WheelDelta {
                    x: delta_x as f64,
                    y: delta_y as f64,
                    z: 0.0,
                    mode: WheelMode::DeltaPixel,
                },
                point.into(),
                Modifiers::empty(),
            )));
    }));
}

/// Tastendruck über Windows-Virtual-Key-Code.
///
/// `vk`: Win32 VK-Code, `down`: 1/0, `repeat`: 1/0,
/// `modifiers`: Bitmaske (1=Strg, 2=Shift, 3=Alt, 8=Win).
/// Druckbare Zeichen sollten zusätzlich über `servo_webview_notify_text_input`
/// gemeldet werden (IME-Commit-Pfad); reine Char-Keydowns senden wir als
/// `Unidentified`, um doppelte Texteingabe zu vermeiden.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_notify_key(
    handle: *mut ServoWebView,
    vk: u32,
    down: i32,
    repeat: i32,
    modifiers: i32,
) {
    if handle.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        obj.webview.notify_input_event(InputEvent::Keyboard(
            keyboard_event_from_vk(vk, down != 0, repeat != 0, modifiers),
        ));
    }));
}

/// Eingabe eines druckbaren Unicode-Zeichens (UTF-8) -> Text-Einfügen im
/// aktiven Feld, ohne separaten Keydown-Zweig.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_notify_text_input(
    handle: *mut ServoWebView,
    text: *const c_char,
) {
    if handle.is_null() || text.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let Ok(s) = CStr::from_ptr(text).to_str() else {
            return;
        };
        if s.is_empty() {
            return;
        }
        (*handle)
            .webview
            .notify_input_event(InputEvent::Ime(ImeEvent::Commit(s.to_owned())));
    }));
}

/// IME-Ereignis (Komposition) an die Seite melden. `text` ist UTF-8.
///
/// `kind`: 0 = Update (Kompositionstext; `sel_start`/`sel_end` = Byte-Offset
/// der Hervorhebung, -1 = nur Caret am Ende), 1 = Commit (Text uebernehmen,
/// Komposition beenden), 2 = Dismissed (Komposition verwerfen; `text` egal).
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_notify_ime(
    handle: *mut ServoWebView,
    kind: i32,
    text: *const c_char,
    sel_start: i32,
    sel_end: i32,
) {
    if handle.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        let event = match kind {
            0 => {
                let s = ime_text(text);
                let selection = if sel_start >= 0 && sel_end >= 0 {
                    Some((sel_start as usize, sel_end as usize))
                } else {
                    None
                };
                ImeEvent::Update(s, selection)
            }
            1 => ImeEvent::Commit(ime_text(text)),
            _ => ImeEvent::Dismissed,
        };
        obj.webview.notify_input_event(InputEvent::Ime(event));
    }));
}

fn ime_text(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(text) }
        .to_str()
        .map(str::to_owned)
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Tastatur-Mapping (Win32 VK -> DOM Key/Code)
// ---------------------------------------------------------------------------

fn modifiers_from_bits(bits: i32) -> Modifiers {
    let mut m = Modifiers::empty();
    m.set(Modifiers::CONTROL, bits & 0x1 != 0);
    m.set(Modifiers::SHIFT, bits & 0x2 != 0);
    m.set(Modifiers::ALT, bits & 0x4 != 0);
    m.set(Modifiers::META, bits & 0x8 != 0);
    m
}

fn location_for_vk(vk: u32) -> Location {
    match vk {
        0xA0 => Location::Left,  // VK_LSHIFT
        0xA1 => Location::Right, // VK_RSHIFT
        0xA2 => Location::Left,  // VK_LCONTROL
        0xA3 => Location::Right, // VK_RCONTROL
        0xA4 => Location::Left,  // VK_LMENU
        0xA5 => Location::Right, // VK_RMENU
        0x5B => Location::Left,  // VK_LWIN
        0x5C => Location::Right, // VK_RWIN
        _ => Location::Standard,
    }
}

/// DOM-`key`-Wert für einen VK. Für druckbare Buchstaben/Ziffern gilt:
/// ohne Strg/Alt -> Unidentified (Text kommt über den Commit-Pfad),
/// mit Strg/Alt -> Character, damit Seiten-Shortcuts funktionieren.
fn key_from_vk(vk: u32, modifiers: Modifiers, down: bool) -> Key {
    let char_keys = modifiers.intersects(Modifiers::CONTROL | Modifiers::ALT);
    match vk {
        0x08 => Key::Named(NamedKey::Backspace),
        0x09 => Key::Named(NamedKey::Tab),
        0x0D | 0x6C => Key::Named(NamedKey::Enter),
        0x10 | 0xA0 | 0xA1 => Key::Named(NamedKey::Shift),
        0x11 | 0xA2 | 0xA3 => Key::Named(NamedKey::Control),
        0x12 | 0xA4 | 0xA5 => Key::Named(NamedKey::Alt),
        0x13 => Key::Named(NamedKey::Pause),
        0x14 => Key::Named(NamedKey::CapsLock),
        0x1B => Key::Named(NamedKey::Escape),
        0x20 => Key::Character(" ".into()),
        0x21 => Key::Named(NamedKey::PageUp),
        0x22 => Key::Named(NamedKey::PageDown),
        0x23 => Key::Named(NamedKey::End),
        0x24 => Key::Named(NamedKey::Home),
        0x25 => Key::Named(NamedKey::ArrowLeft),
        0x26 => Key::Named(NamedKey::ArrowUp),
        0x27 => Key::Named(NamedKey::ArrowRight),
        0x28 => Key::Named(NamedKey::ArrowDown),
        0x29 => Key::Named(NamedKey::Select),
        0x2C => Key::Named(NamedKey::PrintScreen),
        0x2D => Key::Named(NamedKey::Insert),
        0x2E => Key::Named(NamedKey::Delete),
        0x2F => Key::Named(NamedKey::Help),
        0x30..=0x39 => {
            let c = (b'0' + (vk - 0x30) as u8) as char;
            if char_keys || !down {
                Key::Character(c.to_string().into())
            } else {
                Key::Named(NamedKey::Unidentified)
            }
        },
        0x41..=0x5A => {
            let c = (b'a' + (vk - 0x41) as u8) as char;
            let c = if modifiers.contains(Modifiers::SHIFT) {
                c.to_ascii_uppercase()
            } else {
                c
            };
            if char_keys || !down {
                Key::Character(c.to_string().into())
            } else {
                Key::Named(NamedKey::Unidentified)
            }
        },
        0x5B | 0x5C => Key::Named(NamedKey::Meta),
        0x5D => Key::Named(NamedKey::ContextMenu),
        0x60..=0x69 => {
            let c = (b'0' + (vk - 0x60) as u8) as char;
            Key::Character(c.to_string().into())
        },
        0x6A => Key::Character("*".into()),
        0x6B => Key::Character("+".into()),
        0x6D => Key::Character("-".into()),
        0x6E => Key::Character(".".into()),
        0x70..=0x87 => {
            // F1..F24
            Key::Named(match vk - 0x70 {
                0 => NamedKey::F1,
                1 => NamedKey::F2,
                2 => NamedKey::F3,
                3 => NamedKey::F4,
                4 => NamedKey::F5,
                5 => NamedKey::F6,
                6 => NamedKey::F7,
                7 => NamedKey::F8,
                8 => NamedKey::F9,
                9 => NamedKey::F10,
                10 => NamedKey::F11,
                11 => NamedKey::F12,
                12 => NamedKey::F13,
                13 => NamedKey::F14,
                14 => NamedKey::F15,
                15 => NamedKey::F16,
                16 => NamedKey::F17,
                17 => NamedKey::F18,
                18 => NamedKey::F19,
                19 => NamedKey::F20,
                20 => NamedKey::F21,
                21 => NamedKey::F22,
                22 => NamedKey::F23,
                _ => NamedKey::F24,
            })
        },
        0x90 => Key::Named(NamedKey::NumLock),
        0x91 => Key::Named(NamedKey::ScrollLock),
        0xBF => {
            if char_keys {
                Key::Character("/".into())
            } else {
                Key::Named(NamedKey::Unidentified)
            }
        },
        _ => Key::Named(NamedKey::Unidentified),
    }
}

/// DOM-`code`-Wert für einen VK (layout-agnostische Näherung auf US-Layout).
fn code_from_vk(vk: u32) -> Code {
    match vk {
        0x08 => Code::Backspace,
        0x09 => Code::Tab,
        0x0D | 0x6C => Code::Enter,
        0x10 | 0xA0 => Code::ShiftLeft,
        0xA1 => Code::ShiftRight,
        0x11 | 0xA2 => Code::ControlLeft,
        0xA3 => Code::ControlRight,
        0x12 | 0xA4 => Code::AltLeft,
        0xA5 => Code::AltRight,
        0x13 => Code::Pause,
        0x14 => Code::CapsLock,
        0x1B => Code::Escape,
        0x20 => Code::Space,
        0x21 => Code::PageUp,
        0x22 => Code::PageDown,
        0x23 => Code::End,
        0x24 => Code::Home,
        0x25 => Code::ArrowLeft,
        0x26 => Code::ArrowUp,
        0x27 => Code::ArrowRight,
        0x28 => Code::ArrowDown,
        0x2C => Code::PrintScreen,
        0x2D => Code::Insert,
        0x2E => Code::Delete,
        0x30..=0x39 => Code::Unidentified, // über scan unterscheidbar, hier generisch
        0x41..=0x5A => {
            // Code::KeyA .. Code::KeyZ
            match vk - 0x41 {
                0 => Code::KeyA,
                1 => Code::KeyB,
                2 => Code::KeyC,
                3 => Code::KeyD,
                4 => Code::KeyE,
                5 => Code::KeyF,
                6 => Code::KeyG,
                7 => Code::KeyH,
                8 => Code::KeyI,
                9 => Code::KeyJ,
                10 => Code::KeyK,
                11 => Code::KeyL,
                12 => Code::KeyM,
                13 => Code::KeyN,
                14 => Code::KeyO,
                15 => Code::KeyP,
                16 => Code::KeyQ,
                17 => Code::KeyR,
                18 => Code::KeyS,
                19 => Code::KeyT,
                20 => Code::KeyU,
                21 => Code::KeyV,
                22 => Code::KeyW,
                23 => Code::KeyX,
                24 => Code::KeyY,
                _ => Code::KeyZ,
            }
        },
        0x5B => Code::MetaLeft,
        0x5C => Code::MetaRight,
        0x5D => Code::ContextMenu,
        0x60..=0x69 => match vk - 0x60 {
            0 => Code::Numpad0,
            1 => Code::Numpad1,
            2 => Code::Numpad2,
            3 => Code::Numpad3,
            4 => Code::Numpad4,
            5 => Code::Numpad5,
            6 => Code::Numpad6,
            7 => Code::Numpad7,
            8 => Code::Numpad8,
            _ => Code::Numpad9,
        },
        0x6A => Code::NumpadMultiply,
        0x6B => Code::NumpadAdd,
        0x6D => Code::NumpadSubtract,
        0x6E => Code::NumpadDecimal,
        0x70..=0x7B => match vk - 0x70 {
            0 => Code::F1,
            1 => Code::F2,
            2 => Code::F3,
            3 => Code::F4,
            4 => Code::F5,
            5 => Code::F6,
            6 => Code::F7,
            7 => Code::F8,
            8 => Code::F9,
            9 => Code::F10,
            10 => Code::F11,
            _ => Code::F12,
        },
        0x90 => Code::NumLock,
        0x91 => Code::ScrollLock,
        0xBC => Code::Comma,
        0xBE => Code::Period,
        0xBF => Code::Slash,
        0xBB => Code::Equal,
        0xBD => Code::Minus,
        0xBA => Code::Semicolon,
        0xDB => Code::BracketLeft,
        0xDC => Code::Backslash,
        0xDD => Code::BracketRight,
        0xDE => Code::Quote,
        _ => Code::Unidentified,
    }
}

fn keyboard_event_from_vk(vk: u32, down: bool, repeat: bool, mod_bits: i32) -> KeyboardEvent {
    let modifiers = modifiers_from_bits(mod_bits);
    let state = if down { KeyState::Down } else { KeyState::Up };
    let key = key_from_vk(vk, modifiers, down);
    let code = code_from_vk(vk);
    let location = location_for_vk(vk);
    KeyboardEvent::new_without_event(state, key, code, location, modifiers, repeat, false)
}
