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
    DevicePoint, EmbedderControl, EmbedderControlId, EventLoopWaker, ImeEvent, Image, InputEvent,
    JSValue,
    ConsoleLogLevel,
    JavaScriptErrorInfo, JavaScriptEvaluationError, Key, KeyState,
    KeyboardEvent, LoadStatus, Location, MouseButton as ServoMouseButton, MouseButtonAction,
    MouseButtonEvent, MouseLeftViewportEvent, MouseMoveEvent, Modifiers, NamedCursor, NamedKey,
    AllowOrDenyRequest, NavigationRequest, TraversalId,
    Opts, ServoDelegate, ServoError,
    PixelFormat, PrefValue, Preferences, RenderingContext,
    SelectElementOptionOrOptgroup, Servo, ServoBuilder, SimpleDialog, UserContentManager, UserScript,
    WebView, WebViewBuilder,
    WebViewDelegate, WheelDelta, WheelEvent, WheelMode, WebViewPoint, WindowRenderingContext,
};
use content_security_policy::Destination;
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
/// `HostNewWindow` bei `window.open`-Anfragen; ueber `load_web_resource`
/// laeuft ausserdem die MIME-Eingriff-Maschine (P21, `MimePool`), und
/// `notify_favicon_changed` reicht dekodierte Icons an `HostFavicon` (P34) weiter.
/// Dazu kommen die Verlaufs-Hooks fuer `HostHistory`/`HostTraversal` und die
/// Anfragen fuer `HostNavigation`/`HostUnload` (P30) sowie die nativen
/// Konsolenmeldungen der Seite an `HostConsole` (P31).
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
    mime: Rc<mime_retype::MimePool>,
    favicon: Rc<HostFavicon>,
    history: Rc<HostHistory>,
    traversal: Rc<HostTraversal>,
    navigation: Rc<HostNavigation>,
    unload: Rc<HostUnload>,
    /// P31: Konsolenmeldungen der Seite (`show_console_message`).
    console: Rc<HostConsole>,
    /// P32: true = Skript-Lasten werden abgebrochen (Delegate blockiert,
    /// Export schreibt; pro View).
    scripts_blocked: Rc<Cell<bool>>,
}

impl WebViewDelegate for FrameDelegate {
    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.frame_ready.set(true);
    }

    fn notify_cursor_changed(&self, _webview: WebView, cursor: Cursor) {
        // Laeuft auf dem Host-Thread (waehrend `pump`); billige Zellen-Aktualisierung.
        self.cursor.set(cursor_code(&cursor));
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

    fn load_web_resource(&self, _webview: WebView, load: servo::WebResourceLoad) {
        // P32: Skript-Block (per View) — externe Skript-Lasten werden mit
        // Netzfehler abgebrochen (intercept + cancel); Drop waere "durchlassen".
        // Inline-<script> und On-Attribute laufen ohne Last; javascript:-Fahrte
        // erreicht den Delegate nie (Kern loest sie im ScriptThread, siehe
        // request_navigation) — beides Grenze, dokumentiert in Plan P32.
        if self.scripts_blocked.get()
            && matches!(load.request().destination, Destination::Script)
        {
            let url = load.request().url.clone().into_url();
            load.intercept(servo::WebResourceResponse::new(url)).cancel();
            return;
        }
        // P21: Regel-Treffer => Last parken und Vorabruf starten; sonst einfach
        // droppen (Servos Drop-Antwort ist `DoNotIntercept` = durchlassen).
        // Laeuft auf dem Host-Thread mitten im pump; der Hook darf nicht
        // blockieren, `intercept_request` haelt sonst den Network-Fetch an.
        self.mime.consider(load);
    }

    fn notify_favicon_changed(&self, webview: WebView) {
        // P34: Servo hat das Icon der Seite dekodiert; Pixel sofort mitnehmen
        // und dem Host zeigen (Ref gilt nur hier).
        if let Some(image) = webview.favicon() {
            self.favicon.changed(&image);
        }
    }

    fn notify_history_changed(&self, webview: WebView, _entries: Vec<Url>, _current: usize) {
        // P30: Die Liste selbst interessiert den Host nicht — nur, ob
        // zurueck/vor moeglich ist (Button-Zustaende).
        self.history.changed(&webview);
    }

    fn notify_traversal_complete(&self, _webview: WebView, _traversal_id: TraversalId) {
        // P30: Geschichte-Fahrt beendet (Zieleinlage meldet `HostMeta` separat).
        self.traversal.fired();
    }

    fn request_navigation(&self, _webview: WebView, request: NavigationRequest) {
        // P32-Voruntersuchung: Kein Skript-Veto hier! `javascript:`-Fahrte
        // erreichen den Delegate nie - der Kern loest sie im ScriptThread
        // (components/script/navigation.rs, Spec-Schritt 20: evaluate, erst
        // bei Dokument-Treffer LoadUrl); der Host wird nicht gefragt. Eine
        // Blockade dort waere tote Hoffnung; Grenze in README/Plan P32.
        // P30: Laeuft im `pump` (Host-Thread); der Constellation-Thread
        // blockiert derweil auf die Antwort — Entscheidungen muessen
        // innerhalb des Callbacks fallen.
        self.navigation.fired(request);
    }

    fn request_unload(&self, _webview: WebView, request: AllowOrDenyRequest) {
        self.unload.fired(request);
    }

    fn show_console_message(&self, _webview: WebView, level: ConsoleLogLevel, message: String) {
        // P31: jede Konsole-Ausgabe der Seite (und Kern-Fehlermeldungen wie
        // "Uncaught ...") kommt hier schon vorformatiert an; der Host hoert
        // per `servo_webview_set_console_callback` mit.
        self.console.message(console_level_code(level), &message);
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

/// Bruecke fuer Konsolenmeldungen der Seite (P31): Servo liefert jede
/// `console.*`-Ausgabe (und Kern-eigene Fehlermeldungen) vorformatiert im
/// Delegate-Strang; das Host-Callback bekommt Level-Code + Text.
/// Laeuft auf dem Host-Thread (waehrend `pump`).
struct HostConsole {
    callback: Cell<Option<ServoConsoleCallback>>,
    user_data: Cell<*mut c_void>,
}

impl HostConsole {
    fn new() -> Self {
        Self {
            callback: Cell::new(None),
            user_data: Cell::new(std::ptr::null_mut()),
        }
    }

    fn message(&self, level: i32, message: &str) {
        let Some(callback) = self.callback.get() else {
            return;
        };
        // Text kann selbst NUL bytes enthalten (Binarkaesten); dann hilft der
        // Byte-Vektorweg — der Callback bekommt den Text ohne die NUL bytes.
        let text = CString::new(message).unwrap_or_else(|_| {
            CString::new(message.as_bytes().iter().copied().filter(|b| *b != 0).collect::<Vec<u8>>())
                .unwrap_or_default()
        });
        callback(self.user_data.get(), level, text.as_ptr());
    }
}

/// Level-Code fuer das Host-Callback: Reihenfolge des Enums
/// `ConsoleLogLevel` (components/shared/embedder/lib.rs:455) — stabile
/// Zahlensprache fuer den Host, auch wenn Upstream die Reihenfolge aendert.
fn console_level_code(level: ConsoleLogLevel) -> i32 {
    match level {
        ConsoleLogLevel::Log => 0,
        ConsoleLogLevel::Debug => 1,
        ConsoleLogLevel::Info => 2,
        ConsoleLogLevel::Warn => 3,
        ConsoleLogLevel::Error => 4,
        ConsoleLogLevel::Trace => 5,
        ConsoleLogLevel::Dir => 6,
        ConsoleLogLevel::Table => 7,
    }
}

/// Bruecke fuer Favicon-Aenderungen (P34): gibt die von Servo bereits
/// dekodierten RGBA-Pixel ans Host-Callback weiter; gueltig nur dort.
/// Laeuft auf dem Host-Thread (waehrend `pump`).
struct HostFavicon {
    callback: Cell<Option<ServoFaviconCallback>>,
    user_data: Cell<*mut c_void>,
}

impl HostFavicon {
    fn new() -> Self {
        Self {
            callback: Cell::new(None),
            user_data: Cell::new(std::ptr::null_mut()),
        }
    }

    fn changed(&self, image: &Image) {
        let Some(callback) = self.callback.get() else {
            return;
        };
        // Nur RGBA8 durchreichen; die Sonderformen (K8/KA8/RGB8) still-
        // schweigend ueberspringen — Servos Icon-Decoder liefern RGBA.
        if image.format != PixelFormat::RGBA8 {
            return;
        }
        let data = image.data();
        if data.len() < (image.width as usize) * (image.height as usize) * 4 {
            return;
        }
        callback(self.user_data.get(), data.as_ptr(), image.width, image.height);
    }
}

/// Bruecke fuer Verlaufs-Aenderungen (P30, `notify_history_changed`): meldet
/// dem Host die Button-Zustaende (zurueck/vor); feuert synchron im `pump`.
struct HostHistory {
    callback: Cell<Option<ServoHistoryCallback>>,
    user_data: Cell<*mut c_void>,
}

impl HostHistory {
    fn new() -> Self {
        Self {
            callback: Cell::new(None),
            user_data: Cell::new(std::ptr::null_mut()),
        }
    }

    fn changed(&self, webview: &WebView) {
        if let Some(callback) = self.callback.get() {
            callback(
                self.user_data.get(),
                i32::from(webview.can_go_back()),
                i32::from(webview.can_go_forward()),
            );
        }
    }
}

/// Bruecke fuer abgeschlossene Geschichts-Fahrten (P30,
/// `notify_traversal_complete`): die Zieleinlage steht im Titel-Callback
/// (`HostMeta`), hier zaehlt nur das "Fahrten-Ende"-Signal.
struct HostTraversal {
    callback: Cell<Option<ServoTraversalCallback>>,
    user_data: Cell<*mut c_void>,
}

impl HostTraversal {
    fn new() -> Self {
        Self {
            callback: Cell::new(None),
            user_data: Cell::new(std::ptr::null_mut()),
        }
    }

    fn fired(&self) {
        if let Some(callback) = self.callback.get() {
            callback(self.user_data.get());
        }
    }
}

/// Bruecke fuer Navigations-Anfragen (P30, `request_navigation`): uebergibt
/// die Ziel-URL synchron im Callback; der Host kann bis zu dessen Ende mit
/// `servo_webview_deny_navigation` ablehnen. Ohne Registrierung und ohne
/// Ablehnung laesst Servos eigene Drop-Antwort die Navigation durch
/// (upstream-Default: erlauben).
struct HostNavigation {
    callback: Cell<Option<ServoNavigationCallback>>,
    user_data: Cell<*mut c_void>,
    /// Laufende Anfrage (nur waehrend des Callbacks gefuellt).
    pending: RefCell<Option<NavigationRequest>>,
}

impl HostNavigation {
    fn new() -> Self {
        Self {
            callback: Cell::new(None),
            user_data: Cell::new(std::ptr::null_mut()),
            pending: RefCell::new(None),
        }
    }

    fn fired(&self, request: NavigationRequest) {
        let Some(callback) = self.callback.get() else {
            return; // Drop des Requests antwortet "erlauben".
        };
        let cstr = CString::new(request.url.as_str())
            .unwrap_or_else(|_| CString::new("").expect("leerer String ohne NUL"));
        *self.pending.borrow_mut() = Some(request);
        callback(self.user_data.get(), cstr.as_ptr());
        // Nicht abgelehnt: zurueckgeben, Drop antwortet "erlauben".
        let _ = self.pending.borrow_mut().take();
    }

    fn deny(&self) -> bool {
        match self.pending.borrow_mut().take() {
            Some(request) => {
                request.deny();
                true
            }
            None => false,
        }
    }
}

/// Bruecke fuer Unload-Anfragen (P30, `request_unload`): Servo will ein
/// Dokument entladen (Neuladen, Fortbewegung, Schliessen); der Host kann die
/// Entladung bis zum Ende des Callbacks mit `servo_webview_deny_unload`
/// verhindern. Nicht beantwortete Anfragen laesst derResponder durch
/// (upstream-Default: erlauben).
struct HostUnload {
    callback: Cell<Option<ServoUnloadCallback>>,
    user_data: Cell<*mut c_void>,
    pending: RefCell<Option<AllowOrDenyRequest>>,
}

impl HostUnload {
    fn new() -> Self {
        Self {
            callback: Cell::new(None),
            user_data: Cell::new(std::ptr::null_mut()),
            pending: RefCell::new(None),
        }
    }

    fn fired(&self, request: AllowOrDenyRequest) {
        let Some(callback) = self.callback.get() else {
            return; // Drop antwortet mit dem Default "erlauben".
        };
        *self.pending.borrow_mut() = Some(request);
        callback(self.user_data.get());
        let _ = self.pending.borrow_mut().take();
    }

    fn deny(&self) -> bool {
        match self.pending.borrow_mut().take() {
            Some(request) => {
                request.deny();
                true
            }
            None => false,
        }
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

/// Host-Callback fuer Konsolenmeldungen der Seite (P31). `level` folgt der
/// Reihenfolge von Servos `ConsoleLogLevel` (0 Log, 1 Debug, 2 Info, 3 Warn,
/// 4 Error, 5 Trace, 6 Dir, 7 Table); `message` ist UTF-8 und **nur
/// waehrend des Callbacks gueltig**. Laeuft auf dem Host-Thread (im `pump`).
pub type ServoConsoleCallback =
    extern "C" fn(user_data: *mut c_void, level: i32, message: *const c_char);

/// Host-Callback fuer Kernel-Fehler (P31, ServoDelegate `notify_error`).
/// `code`: 0 = Verbindung zum Backend verloren (endgueltig), 1 = DevTools-
/// Server konnte nicht starten, 2 = Antwort an Servo nicht zustellbar.
/// `message` = UTF-8-Beschreibung, nur waehrend des Callbacks gueltig.
/// Kann aus einem beliebigen Servo-Thread feuern — der Host muss in seinen
/// UI-Thread hoepfen. Laeuft ohne View-Bezug (prozessweit, ein Slot).
pub type ServoErrorCallback =
    extern "C" fn(user_data: *mut c_void, code: i32, message: *const c_char);

/// Host-Callback fuer Favicon-Aenderungen (P34). `rgba` zeigt auf ein
/// dicht gepacktes RGBA8-Bild (`width * height * 4` Bytes) und ist **nur
/// waehrend des Callbacks** gueltig.
pub type ServoFaviconCallback =
    extern "C" fn(user_data: *mut c_void, rgba: *const u8, width: u32, height: u32);

/// Host-Callback fuer Verlaufs-Aenderungen (P30): `can_go_back`/`can_go_forward`
/// als 0/1 fuer die Button-Zustaende des Hosts.
pub type ServoHistoryCallback =
    extern "C" fn(user_data: *mut c_void, can_go_back: i32, can_go_forward: i32);

/// Host-Callback fuer abgeschlossene Geschichts-Fahrten (P30, `go_back`/
/// `go_forward`-Zieleinlage).
pub type ServoTraversalCallback = extern "C" fn(user_data: *mut c_void);

/// Host-Callback fuer Navigations-Anfragen (P30): `url` (UTF-8, **nur
/// waehrend des Callbacks gueltig**) ist das Fahrten-Ziel; der Host kann bis
/// zum Ende des Callbacks mit `servo_webview_deny_navigation` ablehnen.
pub type ServoNavigationCallback = extern "C" fn(user_data: *mut c_void, url: *const c_char);

/// Host-Callback fuer Unload-Anfragen (P30): der Host kann bis zum Ende des
/// Callbacks mit `servo_webview_deny_unload` die Entladung verhindern.
pub type ServoUnloadCallback = extern "C" fn(user_data: *mut c_void);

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

/// SVG-Sprite-Polyfill (P23): externe `<use href="datei.svg#id">` in
/// Gleichdokument-Referenzen umschreiben. Servo loest beim Serialisieren
/// seiner Inline-SVGs nur hrefs der Form `#id` auf
/// (`components/script/dom/svg/svgsvgelement.rs`,
/// `process_single_use_element`; das Ziel muss einen `<svg>`-Vorfahren haben
/// und — beim Klonen in die Serialisierung — aus einem anderen `<svg>`
/// stammen; ein eigenes `<defs>` im selben `<svg>` loest usvg intern auf —
/// genau der Pfad, den dieses Skript erzwungen nutzt). Laeuft als
/// UserScript in jedem Dokument (an den UserContentManager, nur wenn der
/// Schalter `servo_webview_set_svg_sprite` beim Anlegen der View an stand);
/// idempotent, doppelte Injection schadet nicht.
///
/// Ablauf: jedes nicht-markierte `<use>` mit externem, gleichurspruenglichem
/// http(s)-href wird markiert; die Sprite-Datei wird pro URL genau einmal per
/// `fetch` geholt und mit `DOMParser` geparst; das referenzierte Element wird
/// (deep) in ein `<defs>` des Eltern-`<svg>` kopiert (Attribut
/// `data-servo-shim-defs`) und der href auf `#id` umgeschrieben — mit
/// Kollisionsumbenennung, falls die Seite die id schon vergibt. Ein
/// MutationObserver (childList+subtree, attributes href/xlink:href) faengt
/// spaeter eingefuegte oder umgehaengte Nodes ab; ein Attributs-Bump am
/// Eltern-`<svg>` (`data-servo-shim-bump`) stellt die Neu-Rasterisierung
/// sicher, falls das `<defs>` bereits existierte (children_changed an einem
/// tieferen Node invalidiert Servos SVG-Cache nicht). Auf Seiten mit
/// React-Wasserzeichen (`__NEXT_DATA__`, `self.__next_f`, `data-reactroot`)
/// beginnen Erstdurchsuchung und Observer erst ~5 s nach load: die
/// Hydration solcher Apps vergleicht Server-HTML mit Client-Render und
/// meldet unsere zusaetzlichen `<defs>`-Kinder andernfalls als #418
/// (Nutzerbericht zdf.de); reine Attribut-Diffs toleriert der Prod-Build.
///
/// Grenzen (bewusst): nur Gleichursprung (Cross-Origin-Sprites bleiben leer —
/// Sicherheitsvorlage), nur Light-DOM (keine Shadow-DOM-Traversierung), keine
/// CSP-Aushebelung (ein CSP-blockiertes `fetch` faehrt durch), verschachtelte
/// externe Referenzen in kopierten Symbolen bleiben ungeoeffnet.
const SVG_SPRITE_SCRIPT: &str = r##"
(function () {
    "use strict";
    if (window.__servoSvgSprite) {
        return;
    }
    window.__servoSvgSprite = true;
    var SVG_NS = "http://www.w3.org/2000/svg";
    var XLINK_NS = "http://www.w3.org/1999/xlink";
    var MARK = "data-servo-shim-sprite";
    var DEFS_MARK = "data-servo-shim-defs";
    var sprites = {};
    var seq = 0;

    function inOurDefs(node) {
        for (var n = node; n && n.nodeType === 1; n = n.parentElement) {
            if (n.hasAttribute(DEFS_MARK)) {
                return true;
            }
        }
        return false;
    }

    function svgAncestor(node) {
        for (var n = node.parentElement; n; n = n.parentElement) {
            if (n.namespaceURI === SVG_NS && n.localName === "svg") {
                return n;
            }
        }
        return null;
    }

    function spriteDoc(key) {
        var p = sprites[key];
        if (!p) {
            p = sprites[key] = fetch(key).then(function (r) {
                return r.ok ? r.text() : null;
            }).then(function (t) {
                if (t === null || t === undefined) {
                    return null;
                }
                var d = new DOMParser().parseFromString(t, "image/svg+xml");
                return d && !d.getElementsByTagName("parsererror").length ? d : null;
            }).then(function (d) {
                if (!d) {
                    delete sprites[key]; // Fehlerpfad: naechster Versuch darf erneut holen
                }
                return d;
            }, function () {
                delete sprites[key];
                return null;
            });
        }
        return p;
    }

    function findById(doc, frag) {
        var all = doc.getElementsByTagName("*");
        for (var i = 0; i < all.length; i++) {
            if (all[i].getAttribute("id") === frag) {
                return all[i];
            }
        }
        return null;
    }

    function handleUse(u) {
        if (!u || u.nodeType !== 1 || u.hasAttribute(MARK) || inOurDefs(u)) {
            return;
        }
        var href = u.getAttribute("href");
        if (!href) {
            href = u.getAttributeNS(XLINK_NS, "href") || "";
        }
        if (!href || href.charAt(0) === "#") {
            return;
        }
        var abs = null;
        try {
            abs = new URL(href, document.baseURI);
        } catch (e) {
            return;
        }
        if ((abs.protocol !== "http:" && abs.protocol !== "https:") ||
            abs.origin !== location.origin) {
            return;
        }
        var frag = abs.hash.replace(/^#/, "");
        if (!frag) {
            return;
        }
        try {
            frag = decodeURIComponent(frag);
        } catch (e) {
        }
        var key = abs.origin + abs.pathname + abs.search;
        u.setAttribute(MARK, String(++seq)); // vor dem Async: keine Schleifen ueber den Observer
        spriteDoc(key).then(function (doc) {
            if (!doc || !document.contains(u)) {
                return;
            }
            var t = findById(doc, frag);
            var svg = t ? svgAncestor(u) : null;
            if (!t || !svg) {
                return;
            }
            var copy = document.importNode(t, true);
            var id = frag;
            var first = document.getElementById(frag);
            if (first && !inOurDefs(first)) {
                id = "servo-shim-" + (++seq) + "-" + frag; // Seite belegt die id schon
                copy.setAttribute("id", id);
            }
            var defs = null;
            var kids = svg.children;
            for (var i = 0; i < kids.length; i++) {
                if (kids[i].hasAttribute && kids[i].hasAttribute(DEFS_MARK)) {
                    defs = kids[i];
                    break;
                }
            }
            if (!defs) {
                defs = document.createElementNS(SVG_NS, "defs");
                defs.setAttribute(DEFS_MARK, "1");
                svg.appendChild(defs); // children_changed am <svg> invalidiert den Raster-Cache
            }
            defs.appendChild(copy);
            u.setAttribute("href", "#" + id);
            if (u.getAttributeNS(XLINK_NS, "href")) {
                u.setAttributeNS(XLINK_NS, "xlink:href", "#" + id);
            }
            // Bump-Attribut am <svg>: sichert die Neu-Rasterisierung auch, wenn
            // das <defs> schon existierte (Kinder eines <defs> aendern nur das
            // defs-Element, nicht das <svg>; attribute_mutated am <svg>
            // invalidiert bei Servo zuverlaessig).
            svg.setAttribute("data-servo-shim-bump", String(++seq));
        }).catch(function () {
        });
    }

    function scan(root) {
        if (!root || !root.getElementsByTagName) {
            return;
        }
        var uses = root.getElementsByTagName("use");
        for (var i = 0; i < uses.length; i++) {
            handleUse(uses[i]);
        }
    }

    function observe() {
        if (!window.MutationObserver) {
            return;
        }
        var mo = new MutationObserver(function (muts) {
            for (var i = 0; i < muts.length; i++) {
                var m = muts[i];
                if (m.type === "attributes") {
                    handleUse(m.target);
                } else if (m.type === "childList") {
                    for (var j = 0; j < m.addedNodes.length; j++) {
                        var n = m.addedNodes[j];
                        if (!n || n.nodeType !== 1) {
                            continue;
                        }
                        if (n.localName === "use") {
                            handleUse(n);
                        }
                        scan(n);
                    }
                }
            }
        });
        try {
            mo.observe(document, {
                childList: true,
                subtree: true,
                attributes: true,
                attributeFilter: ["href", "xlink:href"]
            });
        } catch (e) {
        }
    }

    var begun = false;
    function start() {
        if (begun) {
            return;
        }
        begun = true;
        scan(document);
        observe();
    }

    // Reaktive SSR-Seiten (Next.js, React-Wasserzeichen) bekommen die
    // Erstdurchsuchung erst ~5 s nach load: legt man <defs> in die von React
    // gerenderten <svg>-Baeume, BEVOR die Hydration verglichen hat, meldet
    // React im Prod-Build #418 ("server rendered HTML didn't match the
    // client") und verwirft den Server-Baum (Nutzerbericht zdf.de, Dez 2026;
    // reine Attribut-Unterschiede toleriert React, zusaetzliche Kinder
    // nicht — war mit Variante "defs zentral ausserhalb" belegt, die dafuer
    // aber Servos Id-Aufloesung ueber svg-Roots hinweg ins Leere laeuft).
    function hydrated() {
        if (window.__NEXT_DATA__ || window.next) {
            return true;
        }
        if (document.getElementById("__NEXT_DATA__") ||
            document.querySelector("[data-reactroot]")) {
            return true;
        }
        var s = document.getElementsByTagName("script");
        for (var i = 0; i < s.length; i++) {
            if ((s[i].textContent || "").indexOf("self.__next_f") !== -1) {
                return true; // Next.js App-Router: Flight-Daten im HTML
            }
        }
        return false;
    }

    function boot() {
        if (!hydrated()) {
            start();
            return;
        }
        if (document.readyState === "complete") {
            setTimeout(start, 5000);
        } else {
            window.addEventListener("load", function () {
                setTimeout(start, 5000);
            });
            setTimeout(start, 15000); // load platzt nie: spaetestens nachholen
        }
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", boot);
    } else {
        boot();
    }
})();
"##;

/// HLS-Workaround (P25-Nachlese): relative Segment-URLs in Playlists absolut machen.
///
/// Servos GStreamer-Backend reicht Medien-URLs ueber die `servosrc://`-Bridge
/// (`components/media/backends/gstreamer/source.rs`, `player.rs`) an
/// `playbin` weiter; dabei geht die Basis-URI der Playlist verloren, und
/// `hlsdemux` schlaegt jede Playlist mit relativen Segment-Angaben mit
/// "Invalid playlist" (`Could not parse playlist`) fehl — absolute Playlists
/// und progressive Dateien spielen dagegen. Der Kern bietet dafuer keine
/// Pref; also host-seitiger Hebel (AGENTS-Regel, Stufe 2): ein UserScript am
/// UserContentManager faengt das Setzen von `HTMLMediaElement.src` auf eine
/// `.m3u8`-URL ab, holt die Playlist per `fetch`, ersetzt die URI-Zeilen
/// durch absolute URLs und setzt das Ergebnis als Blob-URL — genau der
/// eine Root-Cause, sonst keine Nachahmung von MSE/hls.js. Kette:
/// Blob -> Servo-Blob-URL -> `servosrc` -> `souphttpsrc` (absolute HTTP-
/// URIs in der Playlist). Der Player merkt die Ueberschreibung nicht;
/// Live-Playlists (ohne `#EXT-X-ENDLIST`) werden nicht nachgeladen und
/// laufen nach Ablauf des ersten Segments ins Leere.
///
/// Grenzen (bewusst): MediaSource/EME bleibt unberuehrt (P25-Grenze), nur
/// `http`/`https`-Playlists (keine `data:`-Playlists), Master-Manifests werden
/// nur in den URI-Angaben absolut gemacht (die Variantenwahl trifft wie bisher
/// `hlsdemux`), CORS wie bei einem Seiten-Fetch, und ein Seiten-Script, das
/// `src` selbst auf eine Blob-/Data-URL setzt, wird nicht noch einmal
/// umgeschrieben.
const HLS_FIX_SCRIPT: &str = r##"
(function () {
    "use strict";
    if (window.__servoHlsFix) {
        return;
    }
    window.__servoHlsFix = true;
    var M3U8_RE = /\.m3u8([?#]|$)/i;
    var seen = new WeakSet();

    function absolutize(base, txt) {
        var out = [];
        var lines = txt.split(/\r\n|\r|\n/);
        for (var i = 0; i < lines.length; i++) {
            var line = lines[i];
            var t = line.trim();
            if (!t) {
                out.push(line);
                continue;
            }
            if (t.charAt(0) !== "#") {
                // URI-Zeile (optional mit Haenger nach Leerzeichen, z. B.
                // "<uri> #EXT..."-Varianten): nur den URI-Teil absolut machen
                var space = t.indexOf(" ");
                var head = space === -1 ? t : t.slice(0, space);
                var tail = space === -1 ? "" : t.slice(space);
                out.push(resolve(head, base) + tail);
                continue;
            }
            out.push(line);
            var up = t.toUpperCase();
            if (up.indexOf("#EXT-X-MEDIA:") === 0 ||
                up.indexOf("#EXT-X-STREAM-INF:") === 0 ||
                up.indexOf("#EXT-X-I-FRAME-STREAM-INF:") === 0 ||
                up.indexOf("#EXT-X-MAP:") === 0) {
                var m = /URI\s*=\s*(?:"([^"]*)"|([^",\s]*))/i.exec(t);
                if (m) {
                    var raw = m[1] !== undefined ? m[1] : m[2];
                    out[out.length - 1] = t.replace(m[0], m[0].replace(raw, resolve(raw, base)));
                }
            }
        }
        return out.join("\n");
    }

    function resolve(u, base) {
        try {
            if (/^[a-z][a-z0-9+.-]*:/i.test(u)) {
                return u; // schon absolut (inkl. data:/blob: — unangetastet)
            }
            return new URL(u, base).href;
        } catch (e) {
            return u;
        }
    }

    function rewrite(el, url) {
        fetch(url, { credentials: "same-origin" })
            .then(function (r) { return r.text(); })
            .then(function (txt) {
                var blob = new Blob([absolutize(url, txt)], {
                    type: "application/vnd.apple.mpegurl",
                });
                var u = URL.createObjectURL(blob);
                try {
                    // direkt aufs Prototyp-Setter, trifft nicht rekursiv den Hook
                    desc.set.call(el, u);
                    var pr = el.play();
                    if (pr && pr.catch) { pr.catch(function () {}); }
                    // Servos Load-Start kann den play()-Aufruf direkt nach dem
                    // src-Wechsel verpuffen lassen (Element bleibt paused bei
                    // HAVE_CURRENT_DATA); ein zweiter Anlauf eine Task-Runde
                    // spaeter spielt zuende-verlaesslich an.
                    setTimeout(function () {
                        try {
                            if (el.paused) {
                                var p2 = el.play();
                                if (p2 && p2.catch) { p2.catch(function () {}); }
                            }
                        } catch (e) { /* Element/View schon weg */ }
                    }, 300);
                } catch (e) { /* Element/View schon weg */ }
            })
            .catch(function () { /* fetch-Fehler: Original-src belassen */ });
    }

    var desc = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, "src");
    if (!desc || !desc.set) {
        return;
    }
    Object.defineProperty(HTMLMediaElement.prototype, "src", {
        configurable: true,
        enumerable: desc.enumerable,
        get: desc.get,
        set: function (val) {
            try {
                var s = String(val);
                var abs = M3U8_RE.test(s)
                    ? resolve(s, document.baseURI) : "";
                if (abs && /^https?:/i.test(abs) && !seen.has(this)) {
                    seen.add(this);
                    rewrite(this, abs);
                    return;
                }
            } catch (e) { /* Hook darf src-Setzen nicht blockieren */ }
            return desc.set.call(this, val);
        },
    });
})();
"##;

/// ZDF-HLS-Fallback (P26): Seitenspieler um den nativen HLS-Strang bringen.
///
/// Die ZDFmediathek spielt ueber den NGPlayer, der MediaSource (MSE) braucht
/// — in Servo Grenze (P25, servo/servo#22416): der Seitenspieler bleibt
/// stehen und legt in Servo nie ein `<video>` an (P25-Sonde: videos:0; auch
/// ein Chromium-Vergleich zeigt das Video nicht im Light-DOM). Dieselben
/// Beiträge bietet die Seite aber nativ an: die serverseitig gerenderten
/// ld+json-Blocke enthalten unter `contentUrl` einen oeffentlich
/// zugaenglichen `master.m3u8` (MPEG-TS, H.264/AAC, ohne DRM; Direkttest
/// gegen `zdfvod.akamaized.net`: readyState 4, currentTime laeuft). Der
/// Schalter traegt ein UserScript ein (AGENTS-Stufe 2, Host-Seite,
/// polyfillartig und deshalb abschaltbar), das auf `*.zdf.de`/
/// `*.zdfmedia.de` pro Dokument hoechstens ein Video anlegt: taucht ein
/// sichtbares, leeres `<video>` auf (kein `src`/`srcObject`), wird es
/// uebernommen; sonst wird nach vier Sekunden Hydration ein eigenes
/// `<video controls>` als festes Overlay oben am Fensterrand eingesetzt
/// (Kasten-Anker wurden verworfen: im Beispiel-Fenster landete das Video
/// unterhalb der Falz, Screenshot-Befund Dez 2026) — per x-Knopf
/// ausblendbar. Dann `play()`-Versuch, eine Runde spaeter gemuteter
/// Zweitanlauf (Autoplay-Block). Das Script laeuft in der Hauptwelt vor den
/// Page-Scripts. VOD-Manifests sind durchgehend absolut und laufen direkt —
/// ohne HLS-Fix (P25), mit ihm wandert die URL nur zusaetzlich durch den
/// Blob-Rewrite (doppelt schadlos). Live-Varianten dagegen fuehren nackte,
/// relative Segment-Zeilen — die absolutisiert das Script selbst (siehe
/// Nachtrag). SPA-Navigationen (Umzug per `history.pushState`) setzen die
/// Uebernahme pro Dokument zurueck.
///
/// Nachtrag (22.12., Live-/play-Routen): die neue ZDF-App unter `/play/...`
/// (z. B. Livestreams) fuehrt im eigenen DOM keinen VideoObject — dort steht
/// nur eine Geo-Platzhalter-Meldung; ihr Wiedergabe-JSON holt die App spaeter
/// und laeuft dann wie die Mediathek in die MSE-Grenze (Schirm bleibt schwarz,
/// das Seitenvideo steht bei readyState 0). Zwei Fundquellen ersetzen das
/// fehlende ld+json: (1) der canonical-Link auf die alte serverseitig
/// gerenderte Artikelseite, deren ld+json das oeffentliche Live-`master.m3u8`
/// faehrt (async-Pfad `canonicalProbe`, hoechstens einmal pro Dokument), und
/// (2) ein passiver Netz-Mitleser (fetch-/XHR-Wraper), der die graphql-Antworten
/// von `api.zdf.de` mitliest, die die Seite selbst erfolgreich bekommt — so
/// ueberlebt der Fund auch SPA-Navigationen. Am Live-Master haengt sich
/// dreierlei (Befunde Dez 2026, Logs tit18-tit23): den Master darf man nie
/// direkt auf das Element setzen (hlsdemux scheitert an zwei `STREAM-INF` mit
/// gleichem BANDWIDTH, und nach dem Fehler baut Servos Pipeline das Profil
/// nicht mehr um — `load()` wirkungslos), die Variant-Ausloesung muss nackte
/// URI-Zeilen unter `#EXT-X-STREAM-INF` lesen koennen (nicht nur `URI=`), und
/// Servos Media-Stack fuettert hlsdemux ueber appsrc OHNE Basis-URI
/// ("uri_join: Can't build a valid uri_copy", gst 1.26) — relative
/// Segment-Zeilen laufen dort nie an. Darum loest das Script die Variante und
/// mountet eine selbst geholte, allseitig absolutierte Playlist als blob
/// (wegunabhaengig vom HLS-Fix). Damit die Blob-Playlist trotzdem live bleibt:
/// hlsdemux kann ein Blob nie nachladen, also haengt `liveForecast` die
/// fortlaufend nummerierten Folge-Segmente als Prognose an und schliesst
/// `#EXT-X-ENDLIST` an — ein langsame-Pseudo-VOD-Fenster, das 1:1 mit der
/// echten Zeit laeuft (`seekLive` setzt an das reale Fensterende); die
/// tick-Wache steckt vor dem Fensterende und nach Segment-Aussetzern neu nach.
///
/// Grenzen (bewusst): nur ZDF-Hosts, hoechstens ein Video pro Dokument,
/// Auth-pflichtige Beitrags-JSONs (FSK-/Geo-Sperren) werden nicht
/// nachgebaut — eine gesperrte Sendung scheitert dann wie auf der Seite am
/// CDN; EME-verschluesselte Filme (Kinofenster) bleiben zu. Live laeuft als
/// Prognose-Fenster: Die Zeitanzeige zeigt Fensterzeit statt Sendezeit, und
/// ohne Wache (tick aus) gefriert das Bild am Fensterende. Live-Stroeme sind
/// geo-pflichtig (das CDN antwortet nur aus DE), genau wie auf der Seite.
const ZDF_HLS_SCRIPT: &str = r##"
(function () {
    "use strict";
    if (window.__servoZdfHls) {
        return;
    }
    window.__servoZdfHls = true;
    window.zdfrun = "on"; // Fingerabdruck: laeuft dieses Skript hier?
    if (!/(^|\.)(zdf\.de|zdfmedia\.de)$/i.test(location.hostname)) {
        return; // nur auf ZDF-Seiten, sonst No-Op
    }
    var GRAZE_MS = 4000; // Zeit fuer den Seitenspieler, bevor wir selbst legen
    var done = false;    // dieses Dokument ist behandelt
    var lastHref = location.href;
    var since = Date.now();
    var injected = null; // eigenes Overlay (bei SPA-Navigation zurueckbauen)
    var mounted = null;  // {el, url, up} nach adopt — Ziel des Leuchtturms
    var probing = false;   // canonical-abruf laeuft
    var probeDone = false; // fuer dieses Dokument erledigt
    var pending = "";      // Wiedergabe-URL aus dem Abruf, bis tick sie nutzt
    var M3U8_RE = /https:[^"]+\.m3u8[^"]*/;
    var snipped = "";      // Live-Master-URL, abgelauscht aus Seiten-Antworten
    var variantHint = "";  // gleich gemerkte Variante (absolut), falls gesehen
    var masterTxt = "";    // gemerkter Master-Text (STREAM-INF-Zeilen)
    var masterUrl = "";    // Antwort-URL zu masterTxt (Basis fuer relative URIs)

    // Netz-Mitleser (Nachtrag Dez 2026, play-Routen): Die /play/-Seite traegt
    // keine m3u8 im HTML — ihr eigener Player holt sie zur Laufzeit von
    // api.zdf.de (graphql, persistierte Queries). Eigene fetche hangen dort
    // leicht an der CSP, also fragen wir NICHT selbst, sondern wickeln
    // fetch/XHR ein und notieren, was die Seite erfolgreich bekommt.
    // Nur JSON-/m3u8-artige Antworten werden gelesen (nie Segment-Loeibe).
    function worth(u, ct) {
        var s = (u || "") + " " + (ct || "");
        return /json|m3u8|graphql|api\.zdf\.de|ptmd|ngp\.zdf\.de/i.test(s) &&
            !/video\/|track\s|\.(ts|m4s|aac|webvtt|vtt)([?;]|$)/i.test(s);
    }
    function noteText(txt, ru) {
        try {
            if (!txt || txt.length > 4000000) {
                return;
            }
            if (/#EXT-X-STREAM-INF/i.test(txt)) {
                masterTxt = txt; // Master-Text: Varianten ohne eigenen fetch lesen
                if (ru) {
                    masterUrl = ru;
                }
            }
            var flat = txt.replace(/\\\//g, "/");
            var re = /https:\/\/[^"'\s\\<>]+\.m3u8/g;
            var m;
            while ((m = re.exec(flat))) {
                var u = m[0];
                if (/master\.m3u8/i.test(u)) {
                    snipped = u;
                } else if (!/[Aa]udio|sub|deu|multi/.test(u.split("/").pop())) {
                    variantHint = u;
                }
            }
            if (!snipped) {
                // Befund Dez 2026: graphql liefert Live-Ziele evtl. nur als
                // Basis-URL ohne Dateinamen — dann master.m3u8 selbst anhaengen.
                var base = /https:\/\/[^"'\s\\,<>]+\/hls\/live\/[^"'\s\\,<>]+\//i.exec(flat);
                if (base) {
                    snipped = base[0] + "master.m3u8";
                }
            }
            if (!mounted && (snipped || masterTxt || variantHint)) {
                // Aufgeweckter Abbruch: Befund Dez 2026 - die Seite feuert
                // ihr graphql teils ERST nach ~60 s; die 45-s-Aufgabe darf
                // einen spaeten Fund nicht dauerhaft ignorieren.
                done = false;
                since = 0;
            }
        } catch (e) { /* Mitleser darf die Seite nie stoeren */ }
    }
    if (window.fetch) {
        var fetchOrig = window.fetch;
        window.fetch = function () {
            var p;
            try {
                p = fetchOrig.apply(this, arguments);
                p.then(function (res) {
                    try {
                        if (res && res.clone &&
                                worth(res.url, res.headers && res.headers.get("content-type"))) {
                            res.clone().text().then(noteText, function () {});
                        }
                    } catch (e) { /* ignorieren */ }
                }, function () {});
            } catch (e) {
                return fetchOrig.apply(this, arguments);
            }
            return p;
        };
    }
    try {
        var xopen = XMLHttpRequest.prototype.open;
        XMLHttpRequest.prototype.open = function () {
            var self = this;
            try {
                this.addEventListener("load", function () {
                    try {
                        var rt = self.responseType;
                        if ((rt === "" || rt === "text" || rt === "json") &&
                                worth(self.responseURL, self.getResponseHeader("content-type"))) {
                            noteText(self.responseText);
                        }
                    } catch (e) { /* nicht lesbar: ignorieren */ }
                });
            } catch (e) { /* ignorieren */ }
            return xopen.apply(this, arguments);
        };
    } catch (e) { /* kein XHR: nur fetch-Leser */ }

    // master.m3u8 aus den ld+json-Blocken (regex statt JSON.parse: der Text
    // liegt roh vor, ein kaputter Block stoert nicht; contentUrl-Filter:
    // Start-/Section-Seiten haben keine VideoObject-Wiedergabe drin).
    function findPlaylist() {
        var nodes = document.querySelectorAll('script[type="application/ld+json"]');
        for (var i = 0; i < nodes.length; i++) {
            var txt = nodes[i].textContent || "";
            if (txt.indexOf("contentUrl") === -1) {
                continue;
            }
            var m = M3U8_RE.exec(txt);
            if (m) {
                return m[0].replace(/\\\//g, "/"); // JSON-Slash-Escapes
            }
        }
        return "";
    }

    // ld+json-Bloecke im Rohtext einer geholten Seite (wie findPlaylist am DOM).
    function scanLdJson(txt) {
        var re = /application\/ld\+json[^>]*>([\s\S]*?)<\/script>/gi;
        var m;
        while ((m = re.exec(txt))) {
            if (m[1].indexOf("contentUrl") === -1) {
                continue;
            }
            var g = M3U8_RE.exec(m[1]);
            if (g) {
                return g[0].replace(/\\\//g, "/");
            }
        }
        return "";
    }

    // Nachtrag play-Routen: DOM ohne VideoObject -> die canonical-Seite
    // (alte Artikelseite mit ld+json) hochstens einmal pro Dokument holen.
    function canonicalProbe() {
        if (probing || probeDone) {
            return;
        }
        probing = true;
        var href = location.href;
        try {
            var c = document.querySelector('link[rel="canonical"]');
            if (c && c.href) {
                href = c.href;
            }
        } catch (e) { /* eigene URL behalten */ }
        try {
            fetch(href, { credentials: "same-origin" })
                .then(function (r) {
                    return r.text();
                })
                .then(function (txt) {
                    probing = false;
                    probeDone = true;
                    pending = scanLdJson(txt);
                    if (!pending) {
                        // ld+jsonAuschnitt leer: ganzer Rohtext, bevorzugt
                        // Live-Master (Teaser-m3u8s auf Artikel-Seiten ignorieren)
                        var flat = txt.replace(/\\\//g, "/");
                        var live = /https:\/\/[^"'<>\s]+live\/[^"'<>\s]*master\.m3u8/i.exec(flat);
                        if (live) {
                            pending = live[0];
                        } else {
                            var any = M3U8_RE.exec(flat);
                            pending = any ? any[0] : "";
                        }
                    }
                })
                .catch(function () {
                    probing = false;
                    probeDone = true;
                });
        } catch (e) { // kein fetch (CSP o. a.): wie ergebnislos erledigt
            probing = false;
            probeDone = true;
        }
    }

    // Das sichtbare, noch quellenlose Seitenvideo (Uebernahmekandidat) oder null.
    function emptyVideo() {
        var vids = document.getElementsByTagName("video");
        for (var i = 0; i < vids.length; i++) {
            var v = vids[i];
            if (v.__servoZdfHls || v.src || v.getAttribute("src") || v.srcObject) {
                continue; // Seite setzt selbst etwas -> nicht anfassen
            }
            var r = v.getBoundingClientRect();
            if (r.width < 200 || r.height < 80) {
                continue; // Teaser-/Platzhalter-Elemente nicht uebernehmen
            }
            return v;
        }
        return null;
    }

    // Wie Chromium/Gecko das autoplay-blockt: erst ohne Tonversuch, dann
    // gemutet; der Nutzer kann ueber die controls auf Ton schalten.
    function tryPlay(el) {
        // Ton-Zuerst (Dez 2026): lehnt Servos Autoplay-Policy die ungemute
        // play() ohne Gestik ab, schaltet der catch-Fallback auf stumm um,
        // damit das Bild laeuft und der Tonknopf sofort Ton bringt.
        try {
            var p = el.play();
            if (p && p.catch) {
                p.catch(function () {
                    try {
                        if (!el.muted) {
                            el.muted = true;
                            var p2 = el.play();
                            if (p2 && p2.catch) {
                                p2.catch(function () {});
                            }
                        }
                    } catch (e) { /* Element/View schon weg */ }
                });
            }
        } catch (e) { /* Element/View schon weg */ }
    }

    // Bestes Video-Variante-Ziel aus einem Master-Text (URI relativ zu base).
    function pickVariant(txt, base) {
        var best = "";
        var bw = -1;
        var lines = txt.replace(/\\n/g, "\n").split(/\r\n|\r|\n/);
        for (var i = 0; i < lines.length; i++) {
            var t = lines[i].trim();
            if (t.indexOf("#EXT-X-STREAM-INF:") !== 0) {
                continue;
            }
            if (!/RESOLUTION=/i.test(t)) {
                continue; // Ton-Renditionen und i-Frames auslassen
            }
            var m = /BANDWIDTH=(\d+)/i.exec(t);
            var u = /URI\s*=\s*(?:"([^"]*)"|([^",\s]*))/i.exec(t);
            if (!m) {
                continue;
            }
            var raw = "";
            if (u) {
                raw = u[1] !== undefined ? u[1] : u[2];
            } else {
                // Befund Dez 2026: ZDF-Master schreiben die Variant-URI als
                // nackten Text in die Zeile UNTER dem STREAM-INF (kein
                // URI=-Attribut). Das hier war der Grund, warum
                // upgradeVariant nie eine Variante fand ("KEIN STREAM-INF").
                for (var j = i + 1; j < lines.length; j++) {
                    var n = lines[j].trim();
                    if (!n) {
                        continue;
                    }
                    if (n.charAt(0) !== "#") {
                        raw = n;
                        i = j;
                        break;
                    }
                    break;
                }
            }
            if (!raw) {
                continue;
            }
            var abs = raw;
            try {
                // Basis ist IMMER die Master-URL selbst: nach dem
                // HLS-Fix-Hook stünde in currentSrc nur ein blob:.
                abs = new URL(raw, base).href;
            } catch (e) { /* roh bleibt roh */ }
            if (+m[1] > bw) {
                bw = +m[1];
                best = abs;
            }
        }
        return best;
    }

    // Live-Playlist als "VOD-Fenster" (Dez 2026): hlsdemux kann die
    // Playlist-ERNERUung nicht leisten (ihr URI ist unser blob:), mit
    // laufendem Update-Loop bringt es "Internal data stream error" und das
    // Bild gefriert am Fensterende. Die ZDF-Segmente sind aber strikt
    // fortlaufend nummeriert (<n>.ts, alle ~4 s eins) — darum haengen wir
    // eine Prognose kuenftiger Segmente an und schliessen mit ENDLIST:
    // daraus wird ein langes, updateloses Playlist-Fenster, das der Player
    // Wand-zu-Wand-gleichmaessig abspielt, plus Nachstecken kurz vor dem
    // Fensterende (siehe tick).
    var FORECAST_N = 3600; // 4 h auf 4-s-Segmenten
    function liveForecast(txt) {
        var lines = txt.split(/\r\n|\r|\n/);
        var edge = 0;        // Sekunden bis zum echten Fensterende
        var lastUrl = "";    // letzte echte Segment-URL
        var gap = 0;         // EXTINF-Laeufe aufsummieren
        var segRe = /\.(?:ts|m4s|aac)(?:[?;]|$)/i;
        for (var i = 0; i < lines.length; i++) {
            var t = lines[i].trim();
            var d = /#EXTINF:\s*([\d.]+)/i.exec(t);
            if (d) {
                gap += parseFloat(d[1]) || 0;
                continue;
            }
            if (t.charAt(0) !== "#" && t && segRe.test(t)) {
                edge += gap;
                gap = 0;
                lastUrl = t;
            }
        }
        var m = lastUrl && /(\/)(\d+)((?:\.\w+)(?:[?;].*)?)$/i.exec(lastUrl);
        if (!m) {
            return { txt: txt + "\n#EXT-X-ENDLIST\n", edge: edge };
        }
        // Suffix/Zahlen-Rand aus der ANKER-Anwendung bestimmen — ein bloesses
        // replace(m[2]) traf ggf. eine gleiche Zahl frueher im Pfad.
        var cut = lastUrl.length - m[3].length - m[2].length;
        var stem = lastUrl.slice(0, cut);
        var tail = lastUrl.slice(cut + m[2].length);
        var add = [];
        for (var k = 3; k <= FORECAST_N; k++) { // +3: Veroeffentlichungs-Puffer
            add.push("#EXTINF:4.000,\n" + stem + (Number(m[2]) + k) + tail + "\n");
        }
        return { txt: txt + "\n" + add.join("") + "#EXT-X-ENDLIST\n",
                 edge: edge };
    }

    function seekLive(el, edge) {
        var go = function () {
            try {
                if (edge > 0 && el.duration > edge - 12) {
                    el.currentTime = Math.max(0, edge - 12); // 3 Segmente vors echte Ende
                }
            } catch (e) { /* noch ohne Metalldaten */ }
        };
        try {
            if (el.readyState >= 1) {
                go();
            } else {
                el.addEventListener("loadedmetadata", go, { once: true });
            }
        } catch (e) { /* Element/View schon weg */ }
    }

    function mountVariant(el, best) {
        el.__zdfMounted = best;
        // Befund Dez 2026 (zdfinfo-live): Servos Media-Pipeline fuettert
        // hlsdemux ueber appsrc OHNE Basis-URI ("uri_join: Can't build a
        // valid uri_copy" in gst 1.26) — Live-Varianten mit nackten
        // relativen TS-Zeilen laufen so nie an. Darum: Playlist selbst
        // holen, alle URIs absolut schreiben, als blob: montieren. Das
        // macht der HLS-Fix (P25) auch — dieser Weg hier arbeitet ohne ihn
        // (Blob-URL erkennt der Hook nicht als .m3u8 und reicht sie
        // unveraendert durch, doppelte Rewrites gibt es nicht).
        fetch(best, { credentials: "omit" })
            .then(function (r) { return r.text(); })
            .then(function (txt) {
                var abs = absolutizePlaylist(txt, best);
                var edge = 0;
                if (/\/hls\/live\//i.test(best)) {
                    var fc = liveForecast(abs);
                    abs = fc.txt;
                    edge = fc.edge;
                    el.__zdfEdge = edge;
                }
                var blob = new Blob([abs], {
                    type: "application/vnd.apple.mpegurl" });
                var u;
                try {
                    u = URL.createObjectURL(blob);
                } catch (e) {
                    u = "";
                }
                if (u) {
                    el.src = u;
                } else {
                    el.src = best; // blob tot: nur mit HLS-Fix nutzbar
                }
                if (edge) {
                    seekLive(el, edge);
                }
                try { el.load(); } catch (e) {}
                tryPlay(el);
                setTimeout(function () {
                    try {
                        if (el.paused) {
                            el.muted = true;
                            tryPlay(el); // P25-Befund: play() direkt nach
                        }                    // src-Wechsel verpufft manchmal
                    } catch (e) { /* Element/View schon weg */ }
                }, 600);
            })
            .catch(function () { /* fetch tot: letzter Ausweg die rohe URL */
                el.src = best;
                tryPlay(el); });
    }

    function absolutizePlaylist(txt, base) {
        var lines = txt.replace(/\\n/g, "\n").split(/\r\n|\r|\n/);
        var out = [];
        for (var i = 0; i < lines.length; i++) {
            var t = lines[i].trim();
            if (!t) {
                out.push(lines[i]);
                continue;
            }
            if (t.charAt(0) !== "#") {
                var space = t.indexOf(" ");
                var head = space === -1 ? t : t.slice(0, space);
                var tail = space === -1 ? "" : t.slice(space);
                out.push(absUri(head, base) + tail);
                continue;
            }
            out.push(lines[i]);
            if (/^#EXT-X-(MEDIA|STREAM-INF|I-FRAME-STREAM-INF|MAP):/i.test(t)) {
                var m = /URI\s*=\s*(?:"([^"]*)"|([^",\s]*))/i.exec(t);
                if (m) {
                    var raw = m[1] !== undefined ? m[1] : m[2];
                    out[out.length - 1] =
                        t.replace(m[0], m[0].replace(raw, absUri(raw, base)));
                }
            }
        }
        return out.join("\n");
    }

    function absUri(u, base) {
        try {
            if (/^[a-z][a-z0-9+.-]*:/i.test(u)) {
                return u;
            }
            return new URL(u, base).href;
        } catch (e) {
            return u;
        }
    }

    // Live-Fallback (Dez 2026, Befund zdfinfo-live): Servos HLS-Pfad haengt
    // sich an Live-Mastern mit EXT-X-MEDIA-Renditionen + TS-Segmenten fest
    // (lehnt nach ~12 s ab, kein Fehlerbild); dieselben Streams funktionieren
    // als direkte Variante. Darum: wenn 7 s nach dem Mount eines master.m3u8
    // kein Bild da ist (readyState < 2), die Variante bestimmen und direkt
    // mounten — zuerst aus dem mitgelesenen Master-Text (kein eigener
    // Request, keine CSP-Frage), zuletzt durch eigenen Master-Abruf. Kein
    // Page-Script kann das leisten — der Hebel bleibt das UserScript (P26).
    function upgradeVariant(el, url) {
        var v = masterTxt ? pickVariant(masterTxt, masterUrl || url) : "";
        if (!v && variantHint && variantHint !== url && !/master\.m3u8/i.test(variantHint)) {
            v = variantHint;
        }
        if (v) {
            mountVariant(el, v);
            return;
        }
        fetch(url, { credentials: "omit" })
            .then(function (r) { return r.text(); })
            .then(function (txt) {
                var best = pickVariant(txt, url);
                if (best) {
                    mountVariant(el, best);
                }
            })
            .catch(function () { /* CDN fetch tot: alles wie vorher */ });
    }

    function adopt(el, url) {
        done = true;
        if (/\/hls\/live\//i.test(url)) {
            // Befund Dez 2026: einen Live-MASTER darf man nie direkt auf das
            // Element setzen - hlsdemux scheitert an diesem Format ("Invalid
            // playlist" durch zwei STREAM-INF mit gleichem BANDWIDTH) und nach
            // dem Fehler baut Servos Media-Element das Pipeline ueberhaupt
            // nicht mehr auf (load() bleibt wirkungslos, networkState=3).
            // Darum: Variante erst loesen (masterTxt/Fetch), DANN mounten.
            mounted = { el: el, url: url, up: true };
            el.__servoZdfHls = true;
            upgradeVariant(el, url);
            return;
        }
        mounted = { el: el, url: url, up: false };
        el.__servoZdfHls = true;
        el.__zdfMounted = url;
        try {
            el.src = url; // laeuft, falls installiert, durch den HLS-Fix-Hook
        } catch (e) {
            return;
        }
        tryPlay(el);
        setTimeout(function () {
            try {
                if (el.paused) {
                    el.muted = true;
                    tryPlay(el); // P25-Befund: play() direkt nach src-Wechsel
                }                          // verpufft manchmal -> Zweitanlauf
            } catch (e) { /* Element/View schon weg */ }
        }, 600);
        setTimeout(function () {
            try {
                if (el.readyState < 2 && el.__zdfMounted === url &&
                        /master\.m3u8/.test(url)) {
                    upgradeVariant(el, url); // Master hung: auf Variante heben
                }
            } catch (e) { /* Element/View schon weg */ }
        }, 7000);
    }

    // Eigenes Video: festes Overlay oben am Fensterrand. Urspruenglich war
    // der groesste player-artige Kasten als Anker geplant; Screenshot-Befund
    // (Dez 2026): der echte Player-Kasten der Mediathek hat eine
    // 16:9-nahe Hohe erst nach Hydration und die Kastenheuristik landete auf
    // einem Inhalts-SECTION unterhalb der Falz - im Beispiel-Fenster
    // (1000x640) damit unsichtbar. Ein fixed-Overlay ist deterministisch
    // sichtbar; ein Knopf (x) entfernt es fuer dieses Dokument.
    function makeOverlay() {
        var box = document.createElement("div");
        box.style.cssText = "position:fixed;top:8px;left:0;right:0;" +
            "width:90%;max-width:920px;margin:0 auto;z-index:2147483000;" +
            "background:#000;box-shadow:0 2px 14px rgba(0,0,0,0.55);";
        var x = document.createElement("button");
        x.textContent = "\u00d7";
        x.setAttribute("aria-label", "Video ausblenden");
        x.style.cssText = "position:absolute;top:2px;right:2px;width:26px;" +
            "height:26px;border:0;background:rgba(0,0,0,0.55);color:#fff;" +
            "font-size:16px;line-height:1;cursor:pointer;";
        x.onclick = function () {
            window.__servoZdfHlsOff = true;
            if (box.parentNode) {
                box.parentNode.removeChild(box);
            }
        };
        var el = document.createElement("video");
        el.setAttribute("controls", "");
        el.setAttribute("playsinline", "");
        el.style.cssText = "display:block;width:100%;height:auto;" +
            "aspect-ratio:16/9;background:#000;";
        box.appendChild(x);
        box.appendChild(el);
        document.body.insertBefore(box, document.body.firstChild || null);
        return box;
    }

    var beats = 0; // Tick-Zaehler (Wachen rechnen modulo daraus)
    function tick() {
        ++beats;
        if (location.href !== lastHref) {
            lastHref = location.href;
            since = Date.now();
            done = false;
            probing = false;
            probeDone = false;
            pending = "";
            mounted = null;
            // Befund Dez 2026: Mitleser-Funde NICHT loeschen — die Seite
            // macht SPA-Routing (pushState alle ~30 s, EPG-Ticker), und ein
            // Reset von snipped/masterTxt haette jeden Fund sofort wieder
            // getilgt, weil ihr graphql-Ergebnis ueberlebt.
            if (injected && injected.parentNode) {
                injected.parentNode.removeChild(injected); // eigenes Video raus
            }
            injected = null;
        }
        if (done) {
            // Wache nach adopt/Overlay: ein SPAET eintreffender Mitleser-Fund
            // (graphql feuert ~45 s) hebt das festhaengende Master-Overlay noch
            // auf die Variante; haengende oder fehlerhafte Live-Mounts werden
            // neu geloest, ablaufende Live-Fenster nachgesteckt.
            if (mounted) {
                try {
                    if (mounted.el.readyState < 2 && !mounted.up &&
                            (snipped || masterTxt || variantHint)) {
                        mounted.up = true;
                        upgradeVariant(mounted.el, snipped || mounted.url);
                    }
                    // Live-Anker: ein Mount ohne Fehler-Event, das nie Bild zeigt
                    // (rs bleibt <2), alle ~20 s neu loesen und mounten.
                    if (mounted.up && mounted.el.readyState < 2 && beats % 25 === 0) {
                        upgradeVariant(mounted.el, mounted.el.__zdfMounted ||
                            snipped || mounted.url);
                    }
                    // Live-Fenster laeuft ab: kurz vors Prognoseende neu nachstecken
                    if (mounted.el.__zdfEdge > 0 && mounted.el.duration &&
                        isFinite(mounted.el.duration) &&
                        mounted.el.duration - mounted.el.currentTime < 240) {
                        mounted.el.__zdfEdge = 0;
                        mountVariant(mounted.el, mounted.el.__zdfMounted);
                    }
                    // Segment-Aussetzer (CDN-Stoerfall): Fehler ohne Bild
                    // -> alle ~12 s frische Playlist holen, Live wieder anbinden.
                    if (mounted.up && mounted.el.error &&
                            mounted.el.readyState < 2 && beats % 15 === 0) {
                        mounted.el.__zdfEdge = 0;
                        mountVariant(mounted.el, mounted.el.__zdfMounted ||
                            snipped || mounted.url);
                    }
                } catch (e) { /* Element/View schon weg */ }
            }
            return;
        }
        var url = findPlaylist();
        if (!url) {
            url = snipped || variantHint; // was der Seitenspieler selbst holte (Mitleser)
        }
        if (!url) {
            canonicalProbe(); // play-/live-Routen: canonical-Seite async holen
            url = pending;
        }
        var liveMaster = /\/live\/.*master\.m3u8/i.test(url);
        // Live-Master: dem Seiten-Spieler nie anvertrauen (er haelt dran fest,
        // Servo haengt im HLS-Pfad) -> immer eigenes Overlay-Video mounten.
        var v = liveMaster ? null : emptyVideo();
        if (v && url) {
            adopt(v, url);
            return;
        }
        if (Date.now() - since < GRAZE_MS) {
            return; // erst mal den Seitenspieler gewaehren
        }
        if (window.__servoZdfHlsOff) {
            done = true; // Nutzer hat das Overlay geschlossen: Ruhe
            return;
        }
        if (!url) {
            // Mitleser und Probe bis 45 s wirken lassen: Befund Dez 2026 —
            // das graphql getActiveLiveStreams der Seite feuert erst ~45 s
            // nach Load (Consent + Hydration) und bringt den Live-Master.
            if (probeDone && Date.now() - since > 45000) {
                done = true; // Seite, canonical und Mitleser ohne HLS-Angebot
            }
            return;
        }
        if (!document.body) {
            return; // Spaeter noch einmal (Document-Body fehlt erst)
        }
        var box = makeOverlay();
        injected = box;
        adopt(box.getElementsByTagName("video")[0], url);
    }
    setInterval(tick, 800);
    tick();
})();
"##;

/// MIME-Typ-Eingriff (P21): "Unknown content type" in Rohtext wandeln.
///
/// Servos Kern kennt als Text nur `text/plain` und `text/vtt`
/// (`components/shared/net/mime_classifier.rs`, keine Pref, kein Sniffing bei
/// geliefertem Typ); alles andere landet auf der Fallback-Seite
/// "Unknown content type (...)". Der Hook laeuft Shim-seitig ueber
/// `WebViewDelegate::load_web_resource` + `WebResourceLoad::intercept` — der
/// einzige upstream-sanctionierte Hebel am Kern; `http`/`https` lassen sich als
/// Protokoll-Handler nicht registrieren (`FORBIDDEN_SCHEMES`).
///
/// Ablauf pro Last: Der Delegate prueft GET + Hauptframe + Dokument und ob eine
/// Regel (URL-Endung) greift; dann parkt er die Last (sie haelt einen
/// nicht-`Send`-Responder, also kein Umzug in andere Threads) und gibt einen
/// Vorabruf an einen eigenen Worker-Thread. Der naechste `pump`-Tick nimmt das
/// Ergebnis ab und beantwortet die Last: neuer `Content-Type` (Zieltyp, Standard
/// `text/plain`) + Body — oder Durchlassen (Last droppen; Servos Drop-Antwort
/// ist `DoNotIntercept`) ueberall, wo Servo allein besser faehrt: gelieferter
/// Typ schon verdaulich oder gar keiner (Sniffing), Abruffehler, Redirect-Kette
/// nicht durchgekommen, Brainsplit-Codierungen (br, zstd), Body ueber der
/// Groessengrenze.
///
/// Worker-Daten (Url, Header, Zieltyp) sind `Send`; die Last selbst bleibt im
/// Parkbereich auf dem Host-Thread.
mod mime_retype {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::io::{self, BufRead, BufReader, Cursor, Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc, LazyLock};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    use content_security_policy::Destination;
    use flate2::read::{DeflateDecoder, MultiGzDecoder, ZlibDecoder};
    use http::header::{self, HeaderMap, HeaderName, HeaderValue};
    use http::{Method, StatusCode};
    use rustls::pki_types::ServerName;
    use servo::{WebResourceLoad, WebResourceResponse};
    use url::Url;

    /// Maximale Body-Groesse des Vorabrufs; darueber lieber durchlassen.
    const MAX_BODY: usize = 8 * 1024 * 1024;
    /// Maximale Groesse des Kopfblocks (Schutz vor pathologischen Servern).
    const MAX_HEADER_BLOCK: usize = 64 * 1024;
    /// Socket-Timeouts (Verbindungsaufbau / je Lese-Schreib-Operation).
    const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
    const IO_TIMEOUT: Duration = Duration::from_secs(5);
    /// Gesamtzeitbudget des Vorabrufs inklusive Redirects.
    const TOTAL_BUDGET: Duration = Duration::from_secs(8);
    /// Hoechstzahl Redirects im Vorabruf; danach durchlassen (Servo kann es).
    const MAX_REDIRECTS: usize = 3;
    /// Obergrenzen des Parkbereichs (Puffer, falls der Worker ausfaellt).
    const PARKED_MAX: usize = 64;
    const PARKED_MAX_AGE: Duration = Duration::from_secs(20);
    /// User-Agent des Vorabrufs (gegenueber docs.github.com so verifiziert).
    const FETCH_USER_AGENT: &str = "Mozilla/5.0";
    // Endungen der eingebauten Defaults (case-insensitive); generiert aus der
    // MimeTypeExtension-Registry, siehe rust/tools/gen_mime_defaults.ps1.
    include!("mime_defaults.gen.rs");
    /// Query-Muster der Defaults (P22): (Parameter, Wert), beide kleingeschrie-
    /// ben; Treffer, wenn die URL das exakte Paar enthaelt. `displaymode=plain`
    /// ist der Klickpfad der GitHub-Doku ("Als Markdown anzeigen"), `plain=1`
    /// die Roh-Ansicht auf github.com. Der Verdaulichkeits-Check nach dem
    /// Vorabruf haelt weiterhin auch HTML-Seiten mit solchen Parametern aus.
    const DEFAULT_QUERY_FLAGS: &[(&str, &str)] = &[
        ("displaymode", "plain"),
        ("plain", "1"),
    ];
    /// P22 (Nachtrag 2): dritte Trefferquelle - Pfad-Muster (case-insensitiv,
    /// Ende des URL-Pfads). Der `link rel=alternate`-Ziel der GitHub-Doku
    /// lautet `/api/article/body?pathname=...` OHNE `displayMode`-Parameter,
    /// ohne Endung und ohne Query-Treffer; nur so ein Muster kann ihn treffen.
    /// Auch hier entscheidet erst der Verdaulichkeits-Check nach dem Vorabruf.
    const DEFAULT_PATH_ENDINGS: &[&str] = &[
        "/api/article/body",
    ];
    /// Zieltypen, die der Host setzen darf; es musten Typen sein, die Servo
    /// selbst rendert (sonst waere die ganze Muehe umsonst).
    const ALLOWED_TARGETS: &[&str] = &[
        "text/plain",
        "text/html",
        "text/xml",
        "application/xml",
        "application/json",
        "text/css",
    ];

    /// Liefert Servo diesen MediaType (Essenz, Kleinschreibung) selbst? Die
    /// Liste folgt `mime_classifier.rs::get_media_type()` plus den von
    /// Inhaltstyp-Handlern erkannten Typen; ihr Ende entscheidet, ob
    /// eingegriffen wird.
    fn servo_understands(essence: &str) -> bool {
        let e = essence.trim().to_ascii_lowercase();
        if e.ends_with("+xml") {
            return true;
        }
        match e.as_str() {
            "text/html"
            | "application/xhtml+xml"
            | "text/xml"
            | "application/xml"
            | "text/css"
            | "text/plain"
            | "text/vtt"
            | "text/javascript"
            | "text/ecmascript"
            | "application/javascript"
            | "application/x-javascript"
            | "application/ecmascript"
            | "application/json"
            | "text/json" => true,
            other => {
                let top = other.split('/').next().unwrap_or(other);
                matches!(top, "image" | "video" | "audio" | "font")
            }
        }
    }

    struct Rule {
        id: u64,
        suffix: String,
        target: Option<String>,
    }

    struct Job {
        id: u64,
        url: Url,
        headers: HeaderMap,
        target: Option<String>,
        tx: mpsc::Sender<OutcomeMsg>,
    }

    enum Outcome {
        Ok(Fetched),
        Skip,
    }

    struct OutcomeMsg {
        id: u64,
        outcome: Outcome,
    }

    struct Fetched {
        final_url: Url,
        status: StatusCode,
        content_type: Option<String>,
        set_cookies: Vec<HeaderValue>,
        body: Vec<u8>,
        target: Option<String>,
    }

    /// Der ganze Zustand der MIME-Eingriff-Maschine pro View; Delegate,
    /// Exporte und `pump` teilen sich die Instanz (Rc, Host-Thread).
    pub struct MimePool {
        enabled: Cell<bool>,
        defaults_on: Cell<bool>,
        rules: RefCell<Vec<Rule>>,
        next_id: Cell<u64>,
        parked: RefCell<HashMap<u64, (WebResourceLoad, Instant)>>,
        job_tx: RefCell<Option<mpsc::Sender<Job>>>,
        job_rx: RefCell<Option<mpsc::Receiver<Job>>>,
        result_tx: mpsc::Sender<OutcomeMsg>,
        result_rx: RefCell<mpsc::Receiver<OutcomeMsg>>,
        worker: RefCell<Option<JoinHandle<()>>>,
        stop: Arc<AtomicBool>,
    }

    impl MimePool {
        pub fn new() -> Rc<Self> {
            let (job_tx, job_rx) = mpsc::channel();
            let (result_tx, result_rx) = mpsc::channel();
            Rc::new(Self {
                enabled: Cell::new(true),
                defaults_on: Cell::new(true),
                rules: RefCell::new(Vec::new()),
                next_id: Cell::new(0),
                parked: RefCell::new(HashMap::new()),
                job_tx: RefCell::new(Some(job_tx)),
                job_rx: RefCell::new(Some(job_rx)),
                result_tx,
                result_rx: RefCell::new(result_rx),
                worker: RefCell::new(None),
                stop: Arc::new(AtomicBool::new(false)),
            })
        }

        pub fn set_enabled(&self, on: bool) {
            self.enabled.set(on);
        }

        pub fn set_defaults(&self, on: bool) {
            self.defaults_on.set(on);
        }

        /// Kind-View uebernimmt Schalter und Host-Regeln der Eltern-View
        /// (P22-Nachtrag: das zweite Fenster soll wie das erste konfiguriert
        /// sein). Laeuft im Host-Thread aus `servo_webview_accept_new_window`.
        pub fn inherit_from(&self, parent: &Self) {
            self.enabled.set(parent.enabled.get());
            self.defaults_on.set(parent.defaults_on.get());
            for rule in parent.rules.borrow().iter() {
                let id = self.next_id.get() + 1;
                self.next_id.set(id);
                self.rules.borrow_mut().push(Rule {
                    id,
                    suffix: rule.suffix.clone(),
                    target: rule.target.clone(),
                });
            }
        }

        /// Host-Regel anlegen; Suffix muss mit '.' beginnen (case-insensitive),
        /// `target` NULL/leer bedeutet `text/plain`. Rueckgabe None = abgelehnt.
        pub fn add_rule(&self, suffix: &str, target: Option<&str>) -> Option<u64> {
            let suffix = suffix.trim().to_ascii_lowercase();
            if !suffix.starts_with('.') || suffix.len() < 2 || !suffix.is_ascii() {
                return None;
            }
            let target = match target {
                None | Some("") => None,
                Some(t) => {
                    let t = t.trim().to_ascii_lowercase();
                    if ALLOWED_TARGETS.contains(&t.as_str()) {
                        Some(t)
                    } else {
                        return None;
                    }
                }
            };
            let id = self.next_id.get() + 1;
            self.next_id.set(id);
            self.rules.borrow_mut().push(Rule { id, suffix, target });
            Some(id)
        }

        pub fn remove_rule(&self, id: u64) -> bool {
            let before = self.rules.borrow().len();
            self.rules.borrow_mut().retain(|r| r.id != id);
            self.rules.borrow().len() < before
        }

        pub fn clear_rules(&self) {
            self.rules.borrow_mut().clear();
        }

        /// Delegate-Hook `load_web_resource`: parken + Vorabruf anstossen oder
        /// unbeantwortet lassen (der Drop beantwortet Servo selbst mit
        /// `DoNotIntercept`).
        pub fn consider(self: &Rc<Self>, load: WebResourceLoad) {
            if !self.enabled.get() {
                return;
            }
            let req = load.request();
            // Nur Hauptseiten-Navigationen (auch Popups/Kind-Views) und nur
            // GET; Unter-Ressourcen und POST/PUT bleiben Servo selbst.
            if req.method != Method::GET
                || !req.is_for_main_frame
                || !matches!(req.destination, Destination::Document | Destination::Frame)
            {
                return;
            }
            let Ok(url) = Url::parse(req.url.as_str()) else {
                return;
            };
            if url.scheme() != "http" && url.scheme() != "https" {
                return;
            }
            let Some(target) = self.match_rule(&url) else {
                return;
            };
            if self.parked.borrow().len() >= PARKED_MAX {
                return;
            }
            // Einzelne Header des Originalrequests mitnehmen — aber NICHT
            // `Accept`: das wuerde die Content-Negotiation zurueck auf HTML
            // biegen. `Cookie` erhaelt den Login-Status der Seite.
            let mut headers = HeaderMap::new();
            for name in [header::COOKIE, header::REFERER, header::ACCEPT_LANGUAGE] {
                if let Some(v) = req.headers.get(name.clone()) {
                    headers.insert(name, v.clone());
                }
            }
            let id = self.next_id.get() + 1;
            self.next_id.set(id);
            let Some(job_tx) = self.ensure_worker() else {
                return;
            };
            let tx = self.result_tx.clone();
            self.parked.borrow_mut().insert(id, (load, Instant::now()));
            let job = Job {
                id,
                url,
                headers,
                target,
                tx,
            };
            if job_tx.send(job).is_err() {
                // Worker fort: Last zurueck (durchlassen) und Kanal erneuern.
                self.parked.borrow_mut().remove(&id);
                self.rearm();
            }
        }

        /// Aus `pump`: fertige Vorabrufe beantworten, Altersfaelle freilassen.
        pub fn drain(&self) {
            let mut received: Vec<OutcomeMsg> = Vec::new();
            loop {
                match self.result_rx.borrow_mut().try_recv() {
                    Ok(o) => received.push(o),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        // Worker-Thread ist fort (Panic): alles Parkierte
                        // durchlassen und Kanal neu aufziehen.
                        self.parked.borrow_mut().clear();
                        *self.worker.borrow_mut() = None;
                        self.rearm();
                        break;
                    }
                }
            }
            for o in received {
                let Some((load, _)) = self.parked.borrow_mut().remove(&o.id) else {
                    continue;
                };
                match o.outcome {
                    Outcome::Ok(f) => Self::answer(load, f),
                    Outcome::Skip => drop(load),
                }
            }
            let now = Instant::now();
            let stale: Vec<u64> = self
                .parked
                .borrow()
                .iter()
                .filter(|(_, (_, at))| now.duration_since(*at) > PARKED_MAX_AGE)
                .map(|(id, _)| *id)
                .collect();
            if !stale.is_empty() {
                let mut parked = self.parked.borrow_mut();
                for id in stale {
                    parked.remove(&id);
                }
            }
        }

        /// Beim Destroy: Worker stoppen, kurz nachlaufen lassen, Parkierte
        /// freilassen (Drop => `DoNotIntercept`).
        pub fn shutdown(&self) {
            self.stop.store(true, Ordering::Relaxed);
            self.job_tx.borrow_mut().take();
            if let Some(h) = self.worker.borrow_mut().take() {
                let until = Instant::now() + Duration::from_millis(300);
                while !h.is_finished() && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            self.parked.borrow_mut().clear();
        }

        /// Passt eine Regel (erst Host-Regeln, dann Defaults) auf die URL?
        /// Some(target) = Treffer; target None = Standard `text/plain`.
        fn match_rule(&self, url: &Url) -> Option<Option<String>> {
            let path = url.path().to_ascii_lowercase();
            for r in self.rules.borrow().iter() {
                if path.ends_with(&r.suffix) {
                    return Some(r.target.clone());
                }
            }
            if self.defaults_on.get() {
                for s in GENERATED_DEFAULT_SUFFIXES {
                    if path.ends_with(s) {
                        return Some(None);
                    }
                }
                // P22 (Nachtrag 2): Pfad-Muster als dritte Trefferquelle.
                for s in DEFAULT_PATH_ENDINGS {
                    if path.ends_with(s) {
                        return Some(None);
                    }
                }
                // P22: zweite Trefferquelle - Query-Paar wie ?displayMode=plain
                // (URLs ohne Endungs-Treffer, bei denen der Server trotzdem
                // einen Rohtext-Typ liefert).
                for (key, value) in url.query_pairs() {
                    for (pk, pv) in DEFAULT_QUERY_FLAGS {
                        if key.eq_ignore_ascii_case(pk) && value.eq_ignore_ascii_case(pv)
                        {
                            return Some(None);
                        }
                    }
                }
            }
            None
        }

        fn ensure_worker(self: &Rc<Self>) -> Option<mpsc::Sender<Job>> {
            {
                let mut w = self.worker.borrow_mut();
                if let Some(h) = w.as_ref() {
                    if h.is_finished() {
                        *w = None;
                    }
                }
                if w.is_none() {
                    let Some(rx) = self.job_rx.borrow_mut().take() else {
                        return None;
                    };
                    let stop = self.stop.clone();
                    match std::thread::Builder::new()
                        .name("servo-shim-mime".to_string())
                        .spawn(move || worker_loop(rx, stop))
                    {
                        Ok(h) => *w = Some(h),
                        Err(_) => {
                            // Thread erzeug fehlgeschlagen: Kanal verwerfen
                            // und frischen aufziehen (naechster Versuch hat
                            // dann wieder einen Receiver).
                            self.rearm();
                            return None;
                        }
                    }
                }
            }
            self.job_tx.borrow().clone()
        }

        fn rearm(&self) {
            let (tx, rx) = mpsc::channel();
            *self.job_tx.borrow_mut() = Some(tx);
            *self.job_rx.borrow_mut() = Some(rx);
        }

        /// Auswertung des Vorabrufs: umbenennen und ausliefern oder durchlassen.
        fn answer(load: WebResourceLoad, f: Fetched) {
            if f.status.is_redirection() {
                // Kette nicht durchgekommen: Servo uebernimmt lieber selbst.
                return;
            }
            let ct_raw = f.content_type.unwrap_or_default();
            let essence = ct_raw
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            // Ohne gelieferten Typ snifft Servo selbst (landet oft bei
            // text/plain); ein verdaulicher Typ braucht keine Korrektur.
            if essence.is_empty() || servo_understands(&essence) {
                return;
            }
            let target = f.target.unwrap_or_else(|| "text/plain".to_string());
            // Parameter (insbesondere charset) des gelieferten Typs beibehalten.
            let params = ct_raw.split_once(';').map(|(_, p)| p.trim().to_string());
            let charset = match params {
                Some(p) if p.to_ascii_lowercase().contains("charset=") => p,
                _ => "charset=utf-8".to_string(),
            };
            let Ok(ct) = HeaderValue::from_str(&format!("{target}; {charset}")) else {
                return;
            };
            let Ok(len) = HeaderValue::from_str(&f.body.len().to_string()) else {
                return;
            };
            let mut hm = HeaderMap::new();
            hm.insert(header::CONTENT_TYPE, ct);
            hm.insert(header::CONTENT_LENGTH, len);
            for c in &f.set_cookies {
                hm.append(header::SET_COOKIE, c.clone());
            }
            let mut intercepted = load.intercept(
                WebResourceResponse::new(f.final_url)
                    .status_code(f.status)
                    .headers(hm),
            );
            intercepted.send_body_data(f.body);
            intercepted.finish();
        }
    }

    /// Worker-Schleife auf dem eigenen Thread; endet, wenn der Kanal schliesst
    /// (`shutdown`) oder die Antworten nicht mehr ankommen (View fort).
    fn worker_loop(rx: mpsc::Receiver<Job>, stop: Arc<AtomicBool>) {
        while let Ok(job) = rx.recv() {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let outcome = fetch_job(&job.url, job.target.clone(), &job.headers);
            if job
                .tx
                .send(OutcomeMsg {
                    id: job.id,
                    outcome,
                })
                .is_err()
            {
                break;
            }
        }
    }

    /// TLS-Config fuer den Vorabruf: dieselbe rustls-Instanz und
    /// Root-Auswahl wie Servos eigener Fetch (TLS 1.3 mit 1.2-Fallback).
    /// Gebuendelte Roots + Betriebssystem-Speicher (Servo nutzt auf Windows
    /// den Platform-Verifier auf demselben Bestand).
    static TLS_CONFIG: LazyLock<Option<Arc<rustls::ClientConfig>>> = LazyLock::new(|| {
        let provider = rustls::crypto::CryptoProvider::get_default()
            .cloned()
            .unwrap_or_else(|| Arc::new(rustls::crypto::aws_lc_rs::default_provider()));
        let mut roots =
            rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        let built = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .ok()?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Some(Arc::new(built))
    });

    /// Vorabruf mit Redirect-Kette (GET bleibt GET, Ziel muss http/https
    /// bleiben); Fehler jeder Art ergeben `Skip` (= durchlassen).
    fn fetch_job(url: &Url, target: Option<String>, headers: &HeaderMap) -> Outcome {
        let deadline = Instant::now() + TOTAL_BUDGET;
        let mut url = url.clone();
        for hop in 0..=MAX_REDIRECTS {
            let Some((status, resp_headers, body)) = fetch_once(&url, headers, deadline) else {
                return Outcome::Skip;
            };
            if hop < MAX_REDIRECTS && status.is_redirection() {
                let next = resp_headers
                    .get(header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|loc| url.join(loc.trim()).ok());
                match next {
                    Some(n) if n.scheme() == "http" || n.scheme() == "https" => {
                        url = n;
                        continue;
                    }
                    _ => return Outcome::Skip,
                }
            }
            let enc = resp_headers
                .get(header::CONTENT_ENCODING)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.trim().to_ascii_lowercase());
            let Some(body) = decode_body(body, enc.as_deref()) else {
                return Outcome::Skip;
            };
            let content_type = resp_headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.trim().to_string());
            let set_cookies = resp_headers
                .get_all(header::SET_COOKIE)
                .iter()
                .cloned()
                .collect();
            return Outcome::Ok(Fetched {
                final_url: url,
                status,
                content_type,
                set_cookies,
                body,
                target,
            });
        }
        Outcome::Skip
    }

    /// Ein HTTP/1.1-Request (ohne Redirect-Folge); None = Fehler.
    fn fetch_once(
        url: &Url,
        headers: &HeaderMap,
        deadline: Instant,
    ) -> Option<(StatusCode, HeaderMap, Vec<u8>)> {
        let host = url.host_str()?;
        let port = url.port_or_known_default()?;
        let request = build_request(url, headers);
        match url.scheme() {
            "http" => {
                let mut tcp = connect(host, port)?;
                tcp.write_all(&request).ok()?;
                let mut r = BufReader::new(tcp);
                read_http(&mut r, deadline).ok()
            }
            "https" => {
                let config = TLS_CONFIG.as_ref()?;
                let tcp = connect(host, port)?;
                let name = ServerName::try_from(host.to_string()).ok()?;
                let conn = rustls::ClientConnection::new(config.clone(), name).ok()?;
                let mut stream = rustls::StreamOwned::new(conn, tcp);
                stream.write_all(&request).ok()?;
                let mut r = BufReader::new(stream);
                read_http(&mut r, deadline).ok()
            }
            _ => None,
        }
    }

    fn host_authority(url: &Url) -> String {
        let host = url.host_str().unwrap_or("");
        match (url.scheme(), url.port_or_known_default()) {
            ("http", Some(80)) | ("https", Some(443)) | (_, None) => host.to_string(),
            (_, Some(p)) => format!("{host}:{p}"),
        }
    }

    fn request_target(url: &Url) -> String {
        let path = if url.path().is_empty() { "/" } else { url.path() };
        match url.query() {
            Some(q) => format!("{path}?{q}"),
            None => path.to_string(),
        }
    }

    fn build_request(url: &Url, extra: &HeaderMap) -> Vec<u8> {
        let mut req = format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: {FETCH_USER_AGENT}\r\nAccept: */*\r\nAccept-Encoding: gzip, deflate\r\nConnection: close\r\n",
            request_target(url),
            host_authority(url),
        );
        for (name, value) in extra {
            // HeaderValues enthalten per Bauart keine Kontrollzeichen;
            // Nicht-ASCII/DEL trotzdem raus: kein Request-Splitting.
            let clean: Vec<u8> = value
                .as_bytes()
                .iter()
                .copied()
                .filter(|b| (0x20..0x7f).contains(b))
                .collect();
            req.push_str(name.as_str());
            req.push_str(": ");
            req.push_str(&String::from_utf8_lossy(&clean));
            req.push_str("\r\n");
        }
        req.push_str("\r\n");
        req.into_bytes()
    }

    fn connect(host: &str, port: u16) -> Option<TcpStream> {
        let addrs: Vec<_> = (host, port).to_socket_addrs().ok()?.take(4).collect();
        for addr in addrs {
            if let Ok(tcp) = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
                let _ = tcp.set_read_timeout(Some(IO_TIMEOUT));
                let _ = tcp.set_write_timeout(Some(IO_TIMEOUT));
                let _ = tcp.set_nodelay(true);
                return Some(tcp);
            }
        }
        None
    }

    /// Kopfblock + Body (roh; Dekompression spaeter) lesen.
    fn read_http(r: &mut impl BufRead, deadline: Instant) -> io::Result<(StatusCode, HeaderMap, Vec<u8>)> {
        let mut lines: Vec<String> = Vec::new();
        let mut counted = 0usize;
        loop {
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "deadline"));
            }
            let mut line = Vec::new();
            let n = r.read_until(b'\n', &mut line)?;
            counted += n;
            if counted > MAX_HEADER_BLOCK {
                return Err(header_err());
            }
            let text = String::from_utf8_lossy(&line)
                .trim_end_matches(['\r', '\n'])
                .to_string();
            if text.is_empty() || n == 0 {
                break;
            }
            lines.push(text);
        }
        let status_line = lines.first().cloned().ok_or_else(header_err)?;
        let code = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|c| c.parse::<u16>().ok())
            .ok_or_else(header_err)?;
        let status = StatusCode::from_u16(code).map_err(|_| header_err())?;
        let mut headers = HeaderMap::new();
        for line in &lines[1..] {
            if let Some((name, value)) = line.split_once(':') {
                if let (Ok(n), Ok(v)) = (
                    name.trim().parse::<HeaderName>(),
                    HeaderValue::from_bytes(value.trim().as_bytes()),
                ) {
                    headers.append(n, v);
                }
            }
        }
        let body = read_body(r, &headers, deadline)?;
        Ok((status, headers, body))
    }

    fn header_err() -> io::Error {
        io::Error::new(io::ErrorKind::InvalidInput, "bad response")
    }

    fn read_body(r: &mut impl BufRead, headers: &HeaderMap, deadline: Instant) -> io::Result<Vec<u8>> {
        let te: Vec<String> = headers
            .get_all(header::TRANSFER_ENCODING)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .map(|s| s.trim().to_ascii_lowercase())
            .collect();
        if te.iter().any(|t| t.contains("chunked")) {
            return read_chunked(r, deadline);
        }
        if te.iter().any(|t| !t.is_empty()) {
            // Unbekanntes Transfer-Encoding: lieber aufgeben als raten.
            return Err(header_err());
        }
        let cl = headers
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<usize>().ok());
        match cl {
            Some(n) if n > MAX_BODY => Err(too_large()),
            Some(0) => Ok(Vec::new()),
            Some(n) => {
                let mut body = vec![0u8; n];
                read_fill(r, &mut body, deadline)?;
                Ok(body)
            }
            None => read_to_eof(r, deadline),
        }
    }

    fn too_large() -> io::Error {
        io::Error::new(io::ErrorKind::InvalidInput, "body too large")
    }

    fn read_fill(r: &mut impl Read, buf: &mut [u8], deadline: Instant) -> io::Result<()> {
        let mut got = 0;
        while got < buf.len() {
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "deadline"));
            }
            match r.read(&mut buf[got..]) {
                Ok(0) => {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "eof"));
                }
                Ok(n) => got += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn read_chunked(r: &mut impl BufRead, deadline: Instant) -> io::Result<Vec<u8>> {
        let mut body = Vec::new();
        loop {
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "deadline"));
            }
            let mut line = Vec::new();
            if r.read_until(b'\n', &mut line)? == 0 {
                return Err(header_err());
            }
            let text = String::from_utf8_lossy(&line)
                .trim_end_matches(['\r', '\n'])
                .to_string();
            let size_hex = text.split(';').next().unwrap_or("").trim();
            let size = usize::from_str_radix(size_hex, 16).map_err(|_| header_err())?;
            if size == 0 {
                // Trailer bis Leerzeile schlucken.
                loop {
                    let mut t = Vec::new();
                    let n = r.read_until(b'\n', &mut t)?;
                    if n == 0 || t == b"\r\n" || t == b"\n" {
                        break;
                    }
                }
                return Ok(body);
            }
            if body.len() + size > MAX_BODY {
                return Err(too_large());
            }
            let start = body.len();
            body.resize(start + size, 0);
            read_fill(r, &mut body[start..], deadline)?;
            // CRLF nach dem Chunk muss sein, sonst sind wir aus dem Takt.
            let mut sep = [0u8; 2];
            read_fill(r, &mut sep, deadline)?;
            if sep != *b"\r\n" && sep[0] != b'\n' {
                return Err(header_err());
            }
        }
    }

    fn read_to_eof(r: &mut impl Read, deadline: Instant) -> io::Result<Vec<u8>> {
        let mut body = Vec::new();
        let mut tmp = [0u8; 32 * 1024];
        loop {
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "deadline"));
            }
            match r.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => {
                    body.extend_from_slice(&tmp[..n]);
                    if body.len() > MAX_BODY {
                        return Err(too_large());
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(body)
    }

    /// Content-Encoding auspacken; br/zstd/compress koennen wir nicht -> None.
    fn decode_body(raw: Vec<u8>, encoding: Option<&str>) -> Option<Vec<u8>> {
        let e = encoding.unwrap_or("").trim().to_ascii_lowercase();
        if e.is_empty() || e == "identity" {
            return Some(raw);
        }
        if e.contains("br") || e.contains("zstd") || e.contains("compress") || e.contains('*') {
            return None;
        }
        if e.contains("gzip") {
            return read_all(MultiGzDecoder::new(Cursor::new(raw)));
        }
        if e.contains("deflate") {
            // RFC-konform als zlib, manche Server schicken nacktes deflate.
            read_all(ZlibDecoder::new(Cursor::new(raw.clone())))
                .or_else(|| read_all(DeflateDecoder::new(Cursor::new(raw))))
        } else {
            None
        }
    }

    fn read_all(mut d: impl Read) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut tmp = [0u8; 32 * 1024];
        loop {
            match d.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => {
                    out.extend_from_slice(&tmp[..n]);
                    if out.len() > MAX_BODY {
                        return None;
                    }
                }
                Err(_) => return None,
            }
        }
        Some(out)
    }
}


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
    /// P33: die bei der Erzeugung registrierten Bruecken-Skripte (Rc mit Id);
    /// der JavaScript-Schalter (P32) entfernt/setzt sie ueber den Manager.
    bridge_scripts: Vec<Rc<UserScript>>,
    /// Eingetragene Wirtsskripte: Host-Id -> Rc<UserScript> (Id zum Entfernen).
    user_scripts: RefCell<HashMap<u32, Rc<UserScript>>>,
    /// Zaehler fuer die Host-Ids der Wirtsskripte (Id bei Registrierung).
    next_script_id: Cell<u32>,
    /// MIME-Eingriff-Maschine (P21); Delegate, Exporte und `pump` teilen sie.
    mime: Rc<mime_retype::MimePool>,
    /// Favicon-Bridge (P34), Delegate und Export teilen die Instanz.
    favicon: Rc<HostFavicon>,
    /// Verlaufs-Bridge (P30, `notify_history_changed`).
    history: Rc<HostHistory>,
    /// Bridge fuer abgeschlossene Geschichts-Fahrten (P30).
    traversal: Rc<HostTraversal>,
    /// Bridge fuer Navigations-Anfragen (P30, `request_navigation`).
    navigation: Rc<HostNavigation>,
    /// Bridge fuer Unload-Anfragen (P30, `request_unload`).
    unload: Rc<HostUnload>,
    /// Konsole-Bridge (P31, `show_console_message`), Delegate und Export teilen sie.
    console: Rc<HostConsole>,
    /// P32: false = `servo_webview_evaluate_js` wird abgelehnt; P33 entfernt
    /// der Schalter zusaetzlich die Bruecken-Skripte (ab naechster Ladung).
    js_enabled: Rc<Cell<bool>>,
    /// P32: true = Skript-Lasten werden abgebrochen, `javascript:`-Fahrte
    /// verboten (Delegate schreibt mit, Export setzt).
    scripts_blocked: Rc<Cell<bool>>,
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
    mime: Rc<mime_retype::MimePool>,
    favicon: Rc<HostFavicon>,
    history: Rc<HostHistory>,
    traversal: Rc<HostTraversal>,
    navigation: Rc<HostNavigation>,
    unload: Rc<HostUnload>,
    console: Rc<HostConsole>,
    /// P32-Schalter (JS-Auswertung an/aus; Skript-Lasten blockieren) — werden
    /// an Delegate (scripts_blocked) und Handle (beide) weitergereicht.
    js_enabled: Rc<Cell<bool>>,
    scripts_blocked: Rc<Cell<bool>>,
    ucm: Rc<UserContentManager>,
    bridges: Vec<Rc<UserScript>>,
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

        // Der Wake-up-Waker (P29) haengt am geteilten Servo-Kern (siehe
        // `shared_servo`); er signalisiert dem Host Arbeit, bevor der naechste
        // Timer-Tick faellig waere. Servo ist pro Prozess genau einmal baubar
        // (globale `Opts`/Preferences als OnceLock); weitere Views teilen sich
        // die Instanz.
        let servo = shared_servo();

        // Servos eigene Logs auf stderr (RUST_LOG steuert die Stufe); nur einmal.
        static LOGGING: std::sync::Once = std::sync::Once::new();
        LOGGING.call_once(|| {
            let _ = panic::catch_unwind(AssertUnwindSafe(|| servo.setup_logging()));
        });

        let frame_ready = Rc::new(Cell::new(false));
        let menu = Rc::new(HostMenu::new());
        let cursor = Rc::new(Cell::new(NamedCursor::Default as u32));
        let status = Rc::new(HostStatus::new());
        let meta = Rc::new(HostMeta::new());
        let controls = Rc::new(HostControls::new());
        let animating = Rc::new(Cell::new(false));
        let fullscreen = Rc::new(HostFullscreen::new());
        let new_window = Rc::new(HostNewWindow::new());
        let eval = Rc::new(HostEval::new());
        let favicon = Rc::new(HostFavicon::new());
        let history = Rc::new(HostHistory::new());
        let traversal = Rc::new(HostTraversal::new());
        let navigation = Rc::new(HostNavigation::new());
        let unload = Rc::new(HostUnload::new());
        let console = Rc::new(HostConsole::new());
        // P32: JS-Auswertung ist an, Skript-Block aus (Defaults des Plans).
        let js_enabled = Rc::new(Cell::new(true));
        let scripts_blocked = Rc::new(Cell::new(false));
        let mime = mime_retype::MimePool::new();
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
            mime: mime.clone(),
            favicon: favicon.clone(),
            history: history.clone(),
            traversal: traversal.clone(),
            navigation: navigation.clone(),
            unload: unload.clone(),
            console: console.clone(),
            scripts_blocked: scripts_blocked.clone(),
        });

        // Inhalts-Manager mit der Bruecke fuer den Message-Kanal (P12): vor
        // `build()` eingetragen, damit die Skripte schon die Start-URL treffen
        // (der Constellation-Snapshot entsteht bei der Pipeline-Anlage).
        // P33: alle Rc bleiben in `bridges` erhalten — der JavaScript-Schalter
        // (P32) entfernt und setzt sie ueber diese Liste je View neu.
        let ucm = Rc::new(UserContentManager::new(&servo));
        let mut bridges: Vec<Rc<UserScript>> = Vec::new();
        bridges.push(Rc::new(UserScript::new(
            WEBVIEW_BRIDGE_SCRIPT.to_string(),
            None,
        )));
        // P23: SVG-Sprite-Polyfill (abschaltbar; der Stand des Schalters zum
        // Zeitpunkt der View-Erzeugung gilt, bestehende Views bleiben, wie sie
        // sind — dasselbe Muster wie bei den Pref-Schaltern).
        if SVG_SPRITE_ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
            bridges.push(Rc::new(UserScript::new(
                SVG_SPRITE_SCRIPT.to_string(),
                None,
            )));
        }
        // P25-Nachlese: HLS-Playlist-Rewrite (abschaltbar; gleiches
        // Schalter-Muster wie beim SVG-Sprite-Polyfill).
        if HLS_FIX_ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
            bridges.push(Rc::new(UserScript::new(
                HLS_FIX_SCRIPT.to_string(),
                None,
            )));
        }
        // P26: ZDF-HLS-Fallback (abschaltbar; gleiches Schalter-Muster).
        if ZDF_HLS_ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
            bridges.push(Rc::new(UserScript::new(
                ZDF_HLS_SCRIPT.to_string(),
                None,
            )));
        }
        for script in &bridges {
            ucm.add_script(script.clone());
        }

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
            bridges,
            mime,
            favicon,
            history,
            traversal,
            navigation,
            unload,
            console,
            js_enabled,
            scripts_blocked,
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
            bridge_scripts: self.bridges,
            user_scripts: RefCell::new(HashMap::new()),
            next_script_id: Cell::new(0),
            mime: self.mime,
            favicon: self.favicon,
            history: self.history,
            traversal: self.traversal,
            navigation: self.navigation,
            unload: self.unload,
            console: self.console,
            js_enabled: self.js_enabled,
            scripts_blocked: self.scripts_blocked,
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
        // P29: Wake-up-Meldungen gehen an das zuletzt angelegte Host-Fenster.
        WAKE_HWND.store(hwnd as isize, std::sync::atomic::Ordering::Relaxed);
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
        // P29: siehe `ServoWebView::new` — Kind-Fenster uebernehmen die Meldungen.
        WAKE_HWND.store(hwnd as isize, std::sync::atomic::Ordering::Relaxed);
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

/// Prozessweiter Schalter fuer CSS `aspect-ratio` an nicht-ersetzten Boxen
/// (Servos Pref `layout_css_aspect_ratio_enabled`); wirkt wie der
/// IntersectionObserver-Schalter: vor dem ersten `servo_webview_create` ueber
/// die Builder-Preferences, danach ueber `Servo::set_preference` - bestehende
/// Seiten brauchen ein Neuladen, weil das Layout die Pref beim Boxenbau
/// liest. Servos Layout-Code prueft sie in `components/layout/style_ext.rs`
/// (`pref!(layout_css_aspect_ratio_enabled)`); aus ist die Eigenschaft nur
/// ersetzten Elementen (Bild, Video) vorbehalten, Container-Hoehen aus
/// `height:auto` + Verhaeltnis bleiben dann bei 0 - das ZDF-artige Muster
/// `picture{aspect-ratio} > img{position:absolute}` kollabiert ohne diesen
/// Schalter vollstaendig (P24).
static ASPECT_RATIO_ENABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Prozessweiter Schalter fuer den SVG-Sprite-Polyfill (P23); `true` = an.
/// Kein Servo-Pref: der Hebel ist ein UserScript am UserContentManager, das
/// beim Anlegen jeder View gemaess diesem Stand eingetragen wird (bestehende
/// Views behalten ihren Stand).
static SVG_SPRITE_ENABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Prozessweiter Schalter fuer den HLS-Playlist-Workaround (P25-Nachlese);
/// `true` = an. Wie beim SVG-Sprite-Polyfill: kein Servo-Pref, der Hebel ist
/// ein UserScript am UserContentManager, das beim Anlegen jeder View gemaess
/// diesem Stand eingetragen wird (bestehende Views behalten ihren Stand).
static HLS_FIX_ENABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Prozessweiter Schalter fuer den ZDF-HLS-Fallback (P26); `true` = an.
/// Muster wie bei P23/P25: kein Servo-Pref, der Hebel ist ein UserScript am
/// UserContentManager, das beim Anlegen jeder View gemaess diesem Stand
/// eingetragen wird (bestehende Views behalten ihren Stand).
static ZDF_HLS_ENABLED: std::sync::atomic::AtomicBool =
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

/// P36: die drei Nachbarn von `STORAGE_DIR` in Servos `Opts`
/// (`components/config/opts.rs:71-78`) — desselbe Prozess-einmal-Muster.
/// `cache_directory` (HTTP-Disk-Cache), `certificate_path` (PEM-Datei mit
/// eigenen Root-Zertifikaten) und `host_file` (eigene Namensauflösung;
/// Servo ignoriert das Feld, wenn die Umgebungsvariable `HOST_FILE` steht).
/// `ignore_certificate_errors` wird bewusst NICHT exponiert (Sicherheit).
static CACHE_DIR: std::sync::Mutex<Option<std::path::PathBuf>> =
    std::sync::Mutex::new(None);
static CERT_PATH: std::sync::Mutex<Option<std::path::PathBuf>> =
    std::sync::Mutex::new(None);
static HOST_FILE: std::sync::Mutex<Option<std::path::PathBuf>> =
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

/// Hält die P16-/P24-Schalterstatiken konsistent, wenn dieselben Präfs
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
            "layout_css_aspect_ratio_enabled" => {
                ASPECT_RATIO_ENABLED.store(*on, std::sync::atomic::Ordering::Relaxed);
            }
            _ => {}
        }
    }
}

/// P31: Kernel-Bridge — die prozessweite ServoDelegate-Seite. Servo meldet
/// hier Kernel-Fehler (`notify_error`), den Start des eingebauten
/// DevTools-Servers (`notify_devtools_server_started`, Port gemerkt) und
/// externe DevTools-Verbindungsanfragen (`request_devtools_connection`), die
/// der Schalter `servo_webview_set_devtools_connections_allowed` erlaubt oder
/// abweist (Default: abweisen — der Server ist ohne Authentifizierung im
/// lokalen Loop erreichbar). Console-Meldungen ohne View-Bezug (z. B. aus
/// Workern) verwirft der Shim bewusst: ohne View-Kontext fuehrt kein Pfad zu
/// einem Host-Callback — Grenze, dokumentiert in Plan P31.
struct KernelDelegate;

/// Prozessweiter Fehler-Callback-Slot; `error_data` als usize getragen, damit
/// das Mutex sendbar bleibt (Zeiger kommt nur im Register-/Callback-Pfad
/// zurueck nach Rust).
struct KernelState {
    error_cb: Option<ServoErrorCallback>,
    error_data: usize,
}

static KERNEL: std::sync::Mutex<KernelState> = std::sync::Mutex::new(KernelState {
    error_cb: None,
    error_data: 0,
});

/// Vom DevTools-Server gemeldeter Port (0 = noch nicht gestartet).
static DEVTOOLS_PORT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);

/// 1 = externe DevTools-Verbindungen erlauben (Default 0 = abweisen).
static DEVTOOLS_ALLOW: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

impl ServoDelegate for KernelDelegate {
    fn notify_error(&self, error: ServoError) {
        // Kann aus jedem Servo-Thread feuern; der Slot wird atomar
        // herausgeloeset, der Aufruf selbst erfolgt ausserhalb des Locks.
        let (code, text) = match error {
            ServoError::LostConnectionWithBackend => (
                0,
                "Verbindung zum Servo-Backend verloren (nicht wiederherstellbar)",
            ),
            ServoError::DevtoolsFailedToStart => (1, "DevTools-Server konnte nicht starten"),
            ServoError::ResponseFailedToSend(_) => (
                2,
                "Antwort an Servo konnte nicht uebermittelt werden",
            ),
        };
        let (cb, user_data) = {
            let guard = KERNEL
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (guard.error_cb, guard.error_data)
        };
        if let Some(cb) = cb {
            let message = CString::new(text).unwrap_or_default();
            // cb ist ein gueltiger Funktionszeiger (Doku-Contract desExports);
            // der Aufruf selbst ist sicher, weil das Typ-Ziel keine `unsafe fn` ist.
            cb(user_data as *mut c_void, code, message.as_ptr());
        }
    }

    fn notify_devtools_server_started(&self, port: u16, _token: String) {
        DEVTOOLS_PORT.store(port, std::sync::atomic::Ordering::Relaxed);
    }

    fn request_devtools_connection(&self, request: AllowOrDenyRequest) {
        // Laeuft im Host-Eventloop (pump); Antwort muss jetzt fallen.
        if DEVTOOLS_ALLOW.load(std::sync::atomic::Ordering::Relaxed) == 1 {
            request.allow();
        } else {
            request.deny();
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
            prefs.layout_css_aspect_ratio_enabled =
                ASPECT_RATIO_ENABLED.load(std::sync::atomic::Ordering::Relaxed);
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
            let mut builder = ServoBuilder::default()
                .preferences(prefs)
                // P29: Servo ruft wake(), wann immer im Eventloop Arbeit
                // anfaellt — der Host muss ihre Ankunft nicht mehr raten.
                .event_loop_waker(Box::new(HostWaker));
            // P18/P36: persistente Opts-Ziele — nur die gesetzten Felder
            // werden gefüllt; ohne jeden Aufruf gilt exakt das Opts-Default,
            // das Servo::new auch ohne Builder-Opts verwenden wuerde.
            let mut opts = Opts::default();
            let mut opts_set = false;
            if let Some(dir) = STORAGE_DIR
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone()
            {
                opts.storage_directory = Some(dir);
                opts_set = true;
            }
            if let Some(dir) = CACHE_DIR
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone()
            {
                opts.cache_directory = Some(dir);
                opts_set = true;
            }
            if let Some(path) = CERT_PATH
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone()
            {
                // Opts-Feld ist ein String-Pfad (Upstream liest ihn direkt);
                // die UTF-8-Gueltigkeit stellte der Export beim Setzen sicher.
                opts.certificate_path = Some(path.display().to_string());
                opts_set = true;
            }
            if let Some(file) = HOST_FILE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone()
            {
                opts.host_file = Some(file);
                opts_set = true;
            }
            if opts_set {
                builder = builder.opts(opts);
            }
            let built = builder.build();
            // P31: Kernel-Bridge sofort nach dem build anhaengen — Fehler-,
            // DevTools-Port- und Verbindungs-Ereignisse koennen schon vor der
            // ersten View entstehen.
            built.set_delegate(Rc::new(KernelDelegate));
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
        // P21: MIME-Worker stoppen und parkierte Lasten auf dem Host-Thread
        // freilassen (Drop => DoNotIntercept), bevor das Objekt zerlegt wird.
        (*handle).mime.shutdown();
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

/// Prozessweiter Schalter fuer CSS `aspect-ratio` an nicht-ersetzten Boxen
/// (Servos Pref `layout_css_aspect_ratio_enabled`, Feldname wie bei allen
/// `--pref`-Angaben der servoshell-CLI); `1` = an, `0` = aus, immer
/// Rueckgabe `0`. Vor dem ersten `servo_webview_create` gesetzt wirkt er beim
/// Start (Builder-Preferences), danach ueber `Servo::set_preference` -
/// bestehende Seiten brauchen ein Neuladen, weil das Layout die Pref beim
/// Boxenbau liest. Servos Layout-Code prueft sie in
/// `components/layout/style_ext.rs` (`pref!(layout_css_aspect_ratio_enabled)`);
/// aus ist die Eigenschaft nur ersetzten Elementen vorbehalten, Container-
/// hoehen aus `height:auto` + Verhaeltnis bleiben bei 0.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_aspect_ratio(enabled: i32) -> i32 {
    let on = enabled != 0;
    ASPECT_RATIO_ENABLED.store(on, std::sync::atomic::Ordering::Relaxed);
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        SHARED_SERVO.with(|cell| {
            if let Some(servo) = cell.borrow().clone() {
                servo.set_preference(
                    "layout_css_aspect_ratio_enabled",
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

/// Prozessweiter Schalter fuer den SVG-Sprite-Polyfill (P23); `1` = an,
/// `0` = aus (Default: aus), Rueckgabe `0`. Servo loest `<use href>` nur auf
/// Gleichdokument-Fragmente `#id` auf, externe Sprite-Ziele (`datei.svg#id`)
/// bleiben leer — deshalb fehlen z. B. auf zdf.de viele Buttons. Der Schalter
/// tragt beim naechsten Anlegen einer View ein UserScript ein
/// (`SVG_SPRITE_SCRIPT`), das externe gleichurspruengliche Referenzen durch
/// Kopie ins Dokument + Umschreiben auf `#id` in den von Servo unterstuetzten
/// Pfad zwingt. Der Stand gilt pro View ab ihrer Erzeugung; in dieser View
/// trifft das Skript danach jedes neue Dokument (Navigation/Neuladen).
/// Bestehende Views aendern sich nicht — fuer sie hilft erst eine neue View.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_svg_sprite(enabled: i32) -> i32 {
    SVG_SPRITE_ENABLED.store(enabled != 0, std::sync::atomic::Ordering::Relaxed);
    0
}

/// Prozessweiter Schalter fuer den HLS-Playlist-Workaround (P25-Nachlese);
/// `1` = an, `0` = aus (Default: aus), Rueckgabe `0`. Servos HLS-Pfad
/// (`hlsdemux` ueber die `servosrc://`-Bridge) verliert die Basis-URI der
/// Playlist, relative Segment-Angaben fuehren zu "Invalid playlist" —
/// Wiedergabe scheitert, obwohl Decoder und Netzwerk da sind (servo/servo#22416
/// haengt, P25). Der Schalter tragt beim naechsten Anlegen einer View ein
/// UserScript ein (`HLS_FIX_SCRIPT`), das `HTMLMediaElement.src` auf `.m3u8`
/// faengt und die Playlist mit absoluten URIs als Blob unters Element legt.
/// Der Stand gilt pro View ab ihrer Erzeugung; in dieser View trifft das
/// Skript danach jedes neue Dokument (Navigation/Neuladen). Bestehende Views
/// aendern sich nicht — fuer sie hilft erst eine neue View.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_hls_fix(enabled: i32) -> i32 {
    HLS_FIX_ENABLED.store(enabled != 0, std::sync::atomic::Ordering::Relaxed);
    0
}

/// Prozessweiter Schalter fuer den ZDF-HLS-Fallback (P26); `1` = an,
/// `0` = aus (Default: aus), Rueckgabe `0`. Die ZDFmediathek spielt
/// MSE-basiert (NGPlayer) und bleibt damit an der P25-Grenze haengen; die
/// Seite bietet denselben Beitrag aber nativ: im ld+json steht oeffentlich
/// ein `master.m3u8` (MPEG-TS, ohne DRM, URIs absolut). Der Schalter traegt
/// beim naechsten Anlegen einer View ein UserScript ein (`ZDF_HLS_SCRIPT`),
/// das auf `*.zdf.de`/`*.zdfmedia.de` ein sichtbares, leeres `<video>`
/// uebernimmt; legt die Seite keins an, erscheint nach vier Sekunden ein
/// eigenes `<video controls>` als festes Overlay oben am Fensterrand (per
/// x-Knopf ausblendbar). Seit dem Nachtrag (22.12.) findet das Script auch
/// die Live-/play-Routen der neuen ZDF-App: fehlt im DOM ein VideoObject,
/// holt es pro Dokument hoechstens einmal die canonical-Seite per
/// same-origin-`fetch` und liest dort das oeffentliche Live-`master.m3u8`;
/// zusaetzlich lauscht ein passiver Netz-Mitleser (fetch-/XHR-Wraper) den
/// graphql-Antworten, die die Seite selbst von `api.zdf.de` erhaelt. Live-
/// Master werden nie direkt montiert (hlsdemux haengt daran, Servos Pipeline
/// kommt danach nicht mehr hoch) — geloest wird die beste Video-Variante
/// (auch aus nackten URI-Zeilen), montiert eine selbst geholte, absolutierte
/// Playlist als blob (Servos appsrc-Pfad kennt keine Basis-URI; der HLS-Fix
/// ist dafuer nicht noetig) plus Prognose-Fenster mit `ENDLIST`, das 1:1 mit
/// der echten Zeit laeuft; eine tick-Wache steckt vor dem Fensterende und
/// nach Aussetzern neu nach.
/// Grenzen: nur ZDF-Hosts, hoechstens ein Video pro Dokument,
/// Auth-/EME-pflichtige Inhalte bleiben zu; Live zeigt Fensterzeit statt
/// Sendezeit in der Zeitanzeige; Live-Stroeme sind geo-pflichtig
/// (CDN antwortet nur aus DE). Der Stand
/// gilt pro View ab ihrer Erzeugung; bestehende Views aendern sich nicht.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_zdf_hls(enabled: i32) -> i32 {
    ZDF_HLS_ENABLED.store(enabled != 0, std::sync::atomic::Ordering::Relaxed);
    0
}

/// Master-Schalter fuer den MIME-Typ-Eingriff (P21): `1` = an (Default),
/// `0` = aus. An benennt der Shim Dokument-Lasten um, deren URL-Endung auf
/// eine Regel passt und deren gelieferter Content-Type Servo unverstanden
/// ließe ("Unknown content type"); Aus laesst alles ungeaendert durch.
/// wirkt sofort auf die naechste Navigation. Rueckgabe: `0`.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_mime_retype(handle: *mut ServoWebView, enabled: i32) -> i32 {
    if handle.is_null() {
        return -3;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        (*handle).mime.set_enabled(enabled != 0);
    }));
    0
}

/// An/Aus der eingebauten Defaults (P21, verbreitert in P22): Endungen aus
/// der MimeTypeExtension-Registry mit text/*-Typ, den Servo nicht versteht
/// (u. a. `.md`, `.markdown`, `.csv`, `.tsv`, `.yaml`, `.yml`, `.log`, `.ini`,
/// `.toml`), die Query-Muster `?displayMode=plain` und `?plain=1` und das
/// Pfad-Muster `/api/article/body` (GitHub-Doku-Rohtext-Endpunkt), alle
/// -> `text/plain`. Aus laesst nur die Host-Regeln uebrig
/// (`servo_webview_add_mime_rule`). Rueckgabe: `0`.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_mime_defaults(
    handle: *mut ServoWebView,
    enabled: i32,
) -> i32 {
    if handle.is_null() {
        return -3;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        (*handle).mime.set_defaults(enabled != 0);
    }));
    0
}

/// Regel fuer den MIME-Eingriff (P21): URL-Endung `suffix` (muss mit `.`
/// beginnen, case-insensitive) zieht die Last in die Umbenennung; `target`
/// ist der Zieltyp (NULL oder leer = `text/plain`; erlaubt sind nur Typen,
/// die Servo selbst rendert: text/plain, text/html, text/xml,
/// application/xml, application/json, text/css). Rueckgabe: Id >= 1 zum
/// Entfernen, `0` = abgelehnt (ungueltige Endung/Zieltyp oder NULL).
///
/// # Safety
/// `suffix` muss ein gueltiger Zeiger auf NUL-terminiertes UTF-8 sein;
/// `target` ebenso oder NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_add_mime_rule(
    handle: *mut ServoWebView,
    suffix: *const c_char,
    target: *const c_char,
) -> u64 {
    if handle.is_null() || suffix.is_null() {
        return 0;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        let suffix = CStr::from_ptr(suffix).to_str().ok()?;
        let target = if target.is_null() {
            None
        } else {
            Some(CStr::from_ptr(target).to_str().ok()?)
        };
        obj.mime.add_rule(suffix, target)
    }));
    result.ok().flatten().unwrap_or(0)
}

/// Regel anhand ihrer Id entfernen (P21). Rueckgabe: `0` = entfernt,
/// `1` = unbekannter Id, `-3` = ungueltiger Handle.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_remove_mime_rule(handle: *mut ServoWebView, id: u64) -> i32 {
    if handle.is_null() {
        return -3;
    }
    let removed = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        (*handle).mime.remove_rule(id)
    }));
    match removed {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(_) => -3,
    }
}

/// Alle Host-Regeln loeschen (P21); die Defaults bleiben, wenn sie nicht per
/// `servo_webview_set_mime_defaults` ausgeschaltet sind. Rueckgabe: `0`.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_clear_mime_rules(handle: *mut ServoWebView) -> i32 {
    if handle.is_null() {
        return -3;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        (*handle).mime.clear_rules();
    }));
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

/// Schreibt `text` NUL-terminiert in `buf` (höchstens `buf_len` Bytes);
/// Rückgabe wie `servo_webview_get_pref`: `0` OK, `2` Puffer zu klein.
fn write_pref_str(text: &str, buf: *mut c_char, buf_len: usize) -> i32 {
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

/// Anzahl der aufzaehlbaren Servo-Pref-Felder (P28) — genau die Liste, die
/// servoshells Config-Seite zeigt (`Preferences::all_fields()`, macro-
/// generiert aus dem Struct, synchronisiert sich automatisch mit dem
/// Checkout). Stylos statische Prefs (P16/P20) sind keine Felder und
/// fehlen hier wie dort. Panikt niemals; Zaehlen tut nur die Static.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_pref_count() -> i32 {
    let n = panic::catch_unwind(Preferences::all_fields).map_or(0, |v| v.len());
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// Schreibt den Namen des `index`-ten Pref-Felds (Reihenfolge wie im
/// Struct, 0-basiert) in `buf` (Konventionen wie `servo_webview_get_pref`:
/// `0` OK, `1` Index ungueltig oder `buf` NULL, `3` interner Fehler).
///
/// # Safety
/// `buf` muss ein gueltiger Zeiger auf ein Feld von mindestens `buf_len`
/// Bytes sein oder NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_pref_name(
    index: i32,
    buf: *mut c_char,
    buf_len: usize,
) -> i32 {
    if buf.is_null() || index < 0 {
        return 1;
    }
    let fields = match panic::catch_unwind(Preferences::all_fields) {
        Ok(f) => f,
        Err(_) => return 3,
    };
    let Some(name) = fields.get(index as usize) else {
        return 1;
    };
    write_pref_str(name, buf, buf_len)
}

/// Schreibt den Feldtyp einer Pref ( Rueckgabe von `type_of`, z. B.
/// `bool`, `i64`, `f64`, `alloc::string::String`) in `buf`; dieselbe
/// Darstellung, die `servo_webview_set_pref` intern parst. Rueckgabe:
/// `0` OK, `1` unbekannter Name (auch NULL/ungueltiges UTF-8 oder `buf`
/// NULL), `2` Puffer zu klein, `3` interner Fehler.
///
/// # Safety
/// `name` muss ein gueltiger Zeiger auf NUL-terminiertes UTF-8 oder NULL
/// sein; `buf` auf ein Feld von mindestens `buf_len` Bytes oder NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_pref_type(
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
    let ty = panic::catch_unwind(|| Preferences::type_of(name_str));
    let Ok(ty) = ty else {
        return 3;
    };
    write_pref_str(ty, buf, buf_len)
}

/// Schreibt den Default-Wert einer Pref (wie `servo_webview_get_pref`
/// formatiert: bool als `true|false`, Zahlen kurz, Strings roh) —
/// gelesen aus `Preferences::default()`, also unabhaengig davon, was
/// Setzer (Schalter, `servo_webview_set_pref`, Startliste) inzwischen
/// geaendert haben. Rueckgabe: `0` OK, `1` unbekannter Name (auch
/// NULL/ungueltiges UTF-8 oder `buf` NULL), `2` Puffer zu klein, `3`
/// Werttyp nicht darstellbar (das eine Array-Pref) oder Panik.
///
/// # Safety
/// `name` muss ein gueltiger Zeiger auf NUL-terminiertes UTF-8 oder NULL
/// sein; `buf` auf ein Feld von mindestens `buf_len` Bytes oder NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_pref_default(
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
        Preferences::default().get_value(name_str)
    }));
    let Ok(value) = read else {
        return 3;
    };
    let Some(text) = pref_value_to_string(&value) else {
        return 3;
    };
    write_pref_str(&text, buf, buf_len)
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

/// Hilfsmuster (P36): Pfad-Argument pruefen, Option-Eintrag schreiben,
/// "Servo schon gebaut" als spaetest(en) Fehlercode melden. `want_dir`
/// legt ein Verzeichnis wie bei P18 sofort an; sonst wird eine vorhandene
/// Datei verlangt (stillschweigendes Ignorieren im Kern vorwegnehmen).
///
/// # Safety
/// `path` muss ein gueltiger Zeiger auf NUL-terminiertes UTF-8 oder NULL
/// sein.
unsafe fn set_opt_path(
    slot: &std::sync::Mutex<Option<std::path::PathBuf>>,
    path: *const c_char,
    want_dir: bool,
) -> i32 {
    if path.is_null() {
        return 1;
    }
    let Ok(path_str) = unsafe { CStr::from_ptr(path) }.to_str() else {
        return 1;
    };
    if path_str.is_empty() {
        return 1;
    }
    let p = std::path::PathBuf::from(path_str);
    if want_dir {
        if std::fs::create_dir_all(&p).is_err() {
            return 2;
        }
    } else if !p.is_file() {
        return 2;
    }
    slot.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .replace(p);
    if SHARED_SERVO.with(|cell| cell.borrow().is_some()) {
        return 3;
    }
    0
}

/// Setzt das Cache-Ziel Servos — `Opts.cache_directory` (P36): der HTTP-
/// Disk-Cache landet dort statt in einem temporaeren Verzeichnis, das beim
/// Beenden geloescht wird (der Profil-Verwandte von P18; Cookies/IndexedDB
/// bleiben beim `storage_dir`). Das Verzeichnis wird beim Aufruf sofort
/// angelegt. Wie bei P18 wirksam nur vor dem ersten `servo_webview_create`.
/// Rueckgabe: `0` OK, `1` ungeltiges Argument, `2` Verzeichnis nicht
/// anlegbar, `3` Servo bereits gebaut (zu spaet, Eintrag wirkungslos).
///
/// # Safety
/// `path` muss ein gueltiger Zeiger auf NUL-terminiertes UTF-8 oder NULL
/// sein.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_cache_dir(path: *const c_char) -> i32 {
    unsafe { set_opt_path(&CACHE_DIR, path, true) }
}

/// Eigener Root-Zertifikatsspeicher (PEM-Datei) — `Opts.certificate_path`
/// (P36), Erganzung zu den P19-Umgebungshebeln: Servo uebersteuert damit
/// die Plattform-Roots fuer samtliche Fahrten des Prozesses
/// (`resource_thread.rs:103`). Eine unlesbare oder ungueltige Datei
/// ignoriert der Kern stillschweigend — der Export prueft deshalb auf
/// Existenz (`2`), die PEM-Struktur selbst nicht. Rueckgabe wie bei
/// `servo_webview_set_cache_dir`. `ignore_certificate_errors` wird
/// bewusst nicht exponiert (Sicherheit).
///
/// # Safety
/// `path` muss ein gueltiger Zeiger auf NUL-terminiertes UTF-8 oder NULL
/// sein.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_certificate_path(path: *const c_char) -> i32 {
    unsafe { set_opt_path(&CERT_PATH, path, false) }
}

/// Eigene Namensauflösung — `Opts.host_file` (P36), wirkt wie eine
/// hosts-Datei (`IP Name` pro Zeile; ignoriert, wenn die
/// Umgebungsvariable `HOST_FILE` steht — die prueft der Export nicht).
/// Fuer Werbeblock/Offline-Tests; wirkt auf neue Fahrten. Rueckgabe wie
/// bei `servo_webview_set_cache_dir`.
///
/// # Safety
/// `path` muss ein gueltiger Zeiger auf NUL-terminiertes UTF-8 oder NULL
/// sein.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_host_file(path: *const c_char) -> i32 {
    unsafe { set_opt_path(&HOST_FILE, path, false) }
}

// ---------------------------------------------------------------------------
// Eventloop / Rendering / Geometrie
// ---------------------------------------------------------------------------

// Wake-up-Signal (P29): Servos `EventLoopWaker` meldet Arbeit, der Host holt
// den Tick sofort nach. Der Waker ist prozess-global (ein Servo-Kern, beliebig
// viele Views); die Fahne erlaubt Hosts auch das Pollen statt Meldungs-Fang.

/// `true` = eine Wake-up-Meldung steht aus (im `pump` geloescht).
static WAKE_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Zuletzt per `create`/`from_request` registriertes Host-HWND (Atomar, da
/// `wake()` aus Servo-Worker-Threads kommt); 0 = noch keines.
static WAKE_HWND: std::sync::atomic::AtomicIsize =
    std::sync::atomic::AtomicIsize::new(0);

/// WM_APP + 29: die Wake-up-Meldung des Wakers an das Host-Fenster.
const WM_APP_WAKE: u32 = 0x0400 + 29;

#[link(name = "user32")]
unsafe extern "system" {
    fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
}

/// Servos Signalgeber (P29): setzt die Wake-Fahne und weckt den
/// Wake-Dispatcher-Thread, der die WM_APP-Meldung auf das letzte Host-Fenster
/// wirft (mindestens-einmal-Semantik: jedes Wake fuehrt spaetestens zu einem
/// Host-Tick; mehrere Wakes duerfen zu einem Tick zusammenlaufen).
///
/// Das Posten liegt bewusst auf einem eigenen Thread: `wake()` kann aus
/// Servo-Threads bei gehaltenen Internalocks auflaufen, und ein PostMessage
/// unter einem Lock neben einem `present()`/`paint()`-Win32k-Pfad des Hosts
/// ist die klassische Sperrreihenfolge-Falle. Der Dispatcher haelt keine
/// Engine-Locks; `wake()` selbst bleibt lock- und syscall-frei.
struct HostWaker;

/// `true` = der Dispatcher soll eine Meldung posten (wird dort verbraucht).
static WAKE_ARM: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static WAKE_CONDVAR: std::sync::Condvar = std::sync::Condvar::new();
static WAKE_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Startet den Dispatcher genau einmal (prozess-global).
fn wake_dispatcher() {
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        std::thread::Builder::new()
            .name("servo-webview-wake".into())
            .spawn(|| loop {
                let mut guard = WAKE_MUTEX.lock().unwrap();
                while !WAKE_ARM.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    guard = WAKE_CONDVAR.wait(guard).unwrap();
                }
                drop(guard);
                let hwnd = WAKE_HWND.load(std::sync::atomic::Ordering::Relaxed);
                if hwnd != 0 {
                    // SAFETY: PostMessageW ist thread-sicher; ein totes oder
                    // falsches HWND fuehrt nur dazu, dass die Meldung verworfen
                    // wird — der Timer-Tick des Hosts holt die Arbeit
                    // spaetestens dann nach.
                    unsafe { PostMessageW(hwnd as *mut c_void, WM_APP_WAKE, 0, 0) };
                }
            })
            .expect("wake dispatcher thread");
    });
}

impl EventLoopWaker for HostWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(HostWaker)
    }

    fn wake(&self) {
        WAKE_PENDING.store(true, std::sync::atomic::Ordering::SeqCst);
        WAKE_ARM.store(true, std::sync::atomic::Ordering::SeqCst);
        WAKE_CONDVAR.notify_one();
        wake_dispatcher();
    }
}

/// Ein Servo-Eventloop-Tick; malt bei Bedarf den aktuellen Frame und
/// präsentiert ihn im Fenster. Vom Host periodisch aufrufen (~60 Hz).
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_pump(handle: *mut ServoWebView) {
    if handle.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        // P29: Signal raeumen — alles bis hierher Angemeldete holt der
        // folgende Spin; Neues setzt Fahne + Meldung neu.
        WAKE_PENDING.store(false, std::sync::atomic::Ordering::SeqCst);
        obj.servo.spin_event_loop();
        // P21: fertige MIME-Vorabrufe beantworten (parkierte Lasten).
        obj.mime.drain();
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

/// Testet und loescht die Wake-up-Fahne (P29): `1` = seit dem letzten `pump`
/// (oder Abfragen) hat Servo Arbeit signalisiert, `0` = nichts. Hosts ohne
/// WM_APP-Fang (Meldung `0x0400+29`) koennen damit im Idle-Takt pruefen, ob
/// ein sofortiger Zusatz-Tick lohnt. Prozess-global, kein Handle noetig.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_take_wakeup() -> i32 {
    i32::from(WAKE_PENDING.swap(false, std::sync::atomic::Ordering::SeqCst))
}

/// Presentet den aktuellen Frame ungefragt noch einmal (P29-Nachtrag).
///
/// Seit der Wake-up-Umstellung malt `pump` nur bei frischem Frame; validiert
/// der Fenster-Manager das Fenster (Aktivierung, Ueberlappung, Minimize/Restore)
/// ohne neuen Frame, bleibt ein weisser Hintergrund stehen — auf ruhigen
/// Seiten (pausierendes Video) bis zum naechsten echten Frame. Hosts rufen
/// diesen Export im WM_PAINT nach der Default-Bearbeitung; er zeichnet den
/// Inhalte-Stand der WebRender-Szene komplett neu ins Fenster.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_repaint(handle: *mut ServoWebView) {
    if handle.is_null() {
        return;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &mut *handle;
        obj.webview.paint();
        obj.rendering_context.present();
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
        obj.cursor.set(NamedCursor::Default as u32);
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
/// Rueckgabe = Auswertungs-Id (>= 1; 0 = abgelehnt, z. B. ohne gueltigen
/// UTF-8-Text oder bei `servo_webview_set_javascript_enabled(0)`, P32),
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
        // P32: Bei JS-Aus kann der Host nichts anfordern (0 = abgelehnt).
        if !obj.js_enabled.get() {
            return None;
        }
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

/// P32-Schalter: `0` = der Host kann keine JS-Auswertungen mehr anfordern —
/// `servo_webview_evaluate_js` liefert dann `0` (kein Id, kein Callback);
/// `1` = an (Default). P33: Zusätzlich entfernt/setzt der Shim dann alle
/// Bruecken-Skripte (Message-Kanal, Sprite-/HLS-Polyfills) aus dem
/// UserContentManager — wirkt erst ab der naechsten Ladung, im offenen
/// Dokument installierte Hooks bleiben stehen. Wirtsskripte aus
/// `servo_webview_add_user_script` folgen dem Schalter nicht (der Host
/// verwaltet sie selbst). Rueckgabe: `0` = ok, `-3` = Handle-Problem.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_javascript_enabled(
    handle: *mut ServoWebView,
    enabled: i32,
) -> i32 {
    if handle.is_null() {
        return -3;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        let on = enabled != 0;
        obj.js_enabled.set(on);
        // P33: erst immer entfernen (add = push,remove = retain — so bleiben
        // keine Duplikate, egal wie oft der Schalter umgelegt wurde) ...
        for script in &obj.bridge_scripts {
            obj.ucm.remove_script(script.clone());
        }
        // ... und bei `an` in urspruenglicher Reihenfolge wieder anhaengen.
        if on {
            for script in &obj.bridge_scripts {
                obj.ucm.add_script(script.clone());
            }
        }
    }));
    0
}

/// P32-Schalter: `1` = Skript-Lasten werden blockiert — der Delegate beantwortet
/// jede Netzlast mit Destination `script` mit Abbruch (Netzfehler, wie ein
/// blockierter Request); `0` = aus (Default). Grenzen: Inline-`<script>`-Blöcke
/// und On-Attribute laufen ohne Netzlast; `javascript:`-Fahrte loest der Kern
/// im ScriptThread aus, ohne den Host zu fragen (nur die CSP des Dokuments
/// greift dort); Worker-Lasten tragen eine andere Destination — nichts davon
/// ist erfasst. Wirkt auf die naechste Last; bereits laufende Laede blieben,
/// wie sie sind. Rueckgabe: `0` = ok, `-3` = Handle-Problem.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_scripts_blocked(
    handle: *mut ServoWebView,
    blocked: i32,
) -> i32 {
    if handle.is_null() {
        return -3;
    }
    let _ = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        (*handle).scripts_blocked.set(blocked != 0);
    }));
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

/// Zeiger-Codewert für den Host: `Cursor` ist inzwischen `Named(NamedCursor)`
/// oder `Image(CursorId)`; die NamedCursor-Diskriminanten (repr u8) entsprechen
/// exakt der alten flachen Reihenfolge (0=None, 1=Default, 2=Pointer, ...),
/// die das .NET-Steuerpult kennt. Eigene Bild-Zeiger können hier nicht als
/// Pixel durchgereicht werden und zählen als Standard-Zeiger.
#[inline]
fn cursor_code(cursor: &Cursor) -> u32 {
    match cursor {
        Cursor::Named(named) => *named as u32,
        Cursor::Image(_) => NamedCursor::Default as u32,
    }
}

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
// Pinch-Zoom (P40; Gesten-Erkennung bleibt beim Host)
// ---------------------------------------------------------------------------

/// Liest den aktuellen Pinch-Zoom (1.0 = keine Gesten-Zoomstufe). Rueckgabe:
/// >0 Faktor (Kern klemmt auf 1.0..10.0), <0 = Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_pinch_zoom(handle: *mut ServoWebView) -> f32 {
    if handle.is_null() {
        return -1.0;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.webview.pinch_zoom()
    }));
    result.unwrap_or(-3.0)
}

/// Wendet eine Pinch-Zoom-Stufe (Faktor, z. B. 1.1 rein / 0.9 raus) um einen
/// Mittelpunkt an; x/y in Client-Pixeln wie bei den Maus-Meldungen. Der Kern
/// klemmt das Ergebnis auf 1.0..10.0. Rueckgabe: 0 = ok, <0 = Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_adjust_pinch_zoom(
    handle: *mut ServoWebView,
    delta: f32,
    x: f32,
    y: f32,
) -> i32 {
    if handle.is_null() || !delta.is_finite() || delta <= 0.0 || !x.is_finite() || !y.is_finite() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.webview
            .adjust_pinch_zoom(delta, DevicePoint::new(x, y));
    }));
    if result.is_err() {
        return -3;
    }
    0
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

/// Registriert den Callback fuer Konsolenmeldungen der Seite (P31; `NULL` =
/// abmelden). Feuert synchron im `pump` fuer jede `console.*`-Ausgabe und
/// Kern-eigene Fehlermeldungen; Parameter siehe `ServoConsoleCallback`.
/// Rueckgabe: 0 = ok.
///
/// # Safety
/// `callback` muss ein gueltiger Funktionszeiger (oder null) sein; `user_data`
/// wird unveraendert an den Callback weitergegeben und muss dort gueltig sein,
/// solange es registriert ist.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_console_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoConsoleCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.console.callback.set(callback);
        obj.console.user_data.set(if callback.is_some() {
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

/// Registriert den prozessweiten Callback fuer Kernel-Fehler (P31, `NULL` =
/// abmelden). Anders als die View-Callbacks kann er aus einem beliebigen
/// Servo-Thread feuern — der Host muss in seinen UI-Thread hoepfen.
/// Rueckgabe: 0 = ok.
///
/// # Safety
/// `callback` muss ein gueltiger Funktionszeiger (oder null) sein; `user_data`
/// wird unveraendert an den Callback weitergegeben und muss dort gueltig sein,
/// solange es registriert ist.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_error_callback(
    callback: Option<ServoErrorCallback>,
    user_data: *mut c_void,
) -> i32 {
    let mut guard = KERNEL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.error_cb = callback;
    guard.error_data = if callback.is_some() {
        user_data as usize
    } else {
        0
    };
    0
}

/// P31: Erlaubt (1) oder verweist (0, Default) externe Verbindungen zum
/// eingebauten DevTools-Server ab. Der Server selbst startet unabhaengig
/// davon, wenn die Servo-Pref `devtools_server_enabled` vor der ersten
/// View-Erzeugung gesetzt wurde (Set Pref/`SERVO_PREF`); ohne Server bleibt
/// die Anfrage gegenstandslos. Rueckgabe: 0 = ok.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_set_devtools_connections_allowed(allowed: u32) -> i32 {
    DEVTOOLS_ALLOW.store(u8::from(allowed != 0), std::sync::atomic::Ordering::Relaxed);
    0
}

/// P31: Port des laufenden DevTools-Servers (0 = noch nicht gestartet/gelauscht).
/// Kommt aus `notify_devtools_server_started`; Firefox-DevTools verbindet sich
/// dann auf `localhost:PORT` (Token-Bindung: siehe Plan P31).
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_devtools_port() -> u32 {
    DEVTOOLS_PORT.load(std::sync::atomic::Ordering::Relaxed) as u32
}

/// Registriert den Callback fuer Favicon-Aenderungen (P34; `NULL` =
/// abmelden). Feuern synchron im `pump`, wenn Servo ein Icon dekodiert
/// hat. Rueckgabe: 0 = ok.
///
/// # Safety
/// `callback` muss ein gueltiger Funktionszeiger (oder null) sein; `user_data`
/// wird unveraendert an den Callback weitergegeben und muss dort gueltig sein,
/// solange es registriert ist.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_favicon_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoFaviconCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.favicon.callback.set(callback);
        obj.favicon.user_data.set(if callback.is_some() {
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
// Navigation und Verlauf (P30)
// ---------------------------------------------------------------------------

/// 1 = die Seite kann einen Schritt zurueck (Button-Zustand); 0 = nein,
/// <0 = Fehler. Aktualisiert sich mit dem naechsten `pump`.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_can_go_back(handle: *mut ServoWebView) -> i32 {
    query_flag(handle, |obj| obj.webview.can_go_back())
}

/// 1 = die Seite kann einen Schritt vor; 0 = nein, <0 = Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_can_go_forward(handle: *mut ServoWebView) -> i32 {
    query_flag(handle, |obj| obj.webview.can_go_forward())
}

fn query_flag(
    handle: *mut ServoWebView,
    f: impl FnOnce(&ServoWebView) -> bool,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        i32::from(f(&*handle))
    }));
    result.unwrap_or(-3)
}

/// Einen Schritt zurueck im Sitzungsverlauf dieses Views. Rueckgabe: 0 =
/// Fahrt gestartet, 1 = nichts zurueck moeglich, <0 = Fehler. Der Abschluss
/// meldet `servo_webview_set_traversal_callback`, Zieleinlage `page_info`.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_go_back(handle: *mut ServoWebView) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        if !obj.webview.can_go_back() {
            return 1;
        }
        obj.webview.go_back(1);
        0
    }));
    result.unwrap_or(-3)
}

/// Einen Schritt vor im Sitzungsverlauf; Werte wie bei `servo_webview_go_back`.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_go_forward(handle: *mut ServoWebView) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        if !obj.webview.can_go_forward() {
            return 1;
        }
        obj.webview.go_forward(1);
        0
    }));
    result.unwrap_or(-3)
}

/// Die aktuelle Seite neu laden (wie F5; zaehlt als Geschichts-Fahrt).
/// Rueckgabe: 0 = ok, <0 = Fehler. Ein laufendes Laden laesst sich seither
/// mit `servo_webview_stop` abbrechen (P40; Kern-API `WebView::stop` seit
/// servo/servo#51027).
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_reload(handle: *mut ServoWebView) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        (*handle).webview.reload();
    }));
    if result.is_err() {
        return -3;
    }
    0
}

/// Bricht eine laufende Fahrt ab (spec-konformes Load-Stopping im Kern;
/// Gegenstueck zum seiteanen `window.stop()`). Rueckgabe: 0 = ok, <0 =
/// Fehler. Das Ergebnis meldet der Kern ueber das normale
/// Ladestatus-Ereignis (`Stopped`, Wert 3; P1-Bruecke); gegen eine bereits
/// abgeschlossene Fahrt ist der Aufruf gefahrlos wirkungslos.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_stop(handle: *mut ServoWebView) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        (*handle).webview.stop();
    }));
    if result.is_err() {
        return -3;
    }
    0
}

/// Registriert den Callback fuer Verlaufs-Aenderungen (`NULL` = abmelden);
/// meldet `can_go_back`/`can_go_forward` (0/1), synchron im `pump`.
///
/// # Safety
/// `callback` muss ein gueltiger Funktionszeiger (oder null) sein; `user_data`
/// wird unveraendert weitergegeben und muss gelten, solange registriert.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_history_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoHistoryCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.history.callback.set(callback);
        obj.history.user_data.set(if callback.is_some() {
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

/// Registriert den Callback fuer abgeschlossene Geschichts-Fahrten
/// (`NULL` = abmelden), synchron im `pump`. Rueckgabe: 0 = ok.
///
/// # Safety
/// Wie bei `servo_webview_set_history_callback`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_traversal_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoTraversalCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.traversal.callback.set(callback);
        obj.traversal.user_data.set(if callback.is_some() {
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

/// Registriert den Callback fuer Navigations-Anfragen (`NULL` = abmelden =
/// alles zulassen). Laeuft synchron im `pump` (UI-Thread), waehrend die
/// Constellation auf die Antwort wartet: der Host kann innerhalb des
/// Callbacks `servo_webview_deny_navigation` aufrufen, um die Fahrt zu
/// verhindern; sonst laesst Servos Drop-Antwort sie durch. Rueckgabe: 0 = ok.
///
/// # Safety
/// Wie bei den anderen set-Callback-Exporten; `url` im Callback ist UTF-8
/// und nur waehrend des Callbacks gueltig.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_navigation_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoNavigationCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.navigation.callback.set(callback);
        obj.navigation.user_data.set(if callback.is_some() {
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

/// Lehnt die laufende Navigations-Anfrage ab (nur innerhalb des
/// Navigation-Callbacks sinnvoll). Rueckgabe: 0 = abgelehnt, 1 = keine
/// Anfrage offen, <0 = Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_deny_navigation(handle: *mut ServoWebView) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        i32::from(!obj.navigation.deny())
    }));
    result.unwrap_or(-3)
}

/// Registriert den Callback fuer Unload-Anfragen (`NULL` = abmelden = alles
/// zulassen); laeuft wie der Navigations-Callback synchron im `pump`, der
/// Host kann innerhalb mit `servo_webview_deny_unload` verhindern.
/// Rueckgabe: 0 = ok.
///
/// # Safety
/// Wie bei den anderen set-Callback-Exporte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn servo_webview_set_unload_callback(
    handle: *mut ServoWebView,
    callback: Option<ServoUnloadCallback>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        obj.unload.callback.set(callback);
        obj.unload.user_data.set(if callback.is_some() {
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

/// Verhindert die laufende Unload-Anfrage (nur im Unload-Callback
/// sinnvoll). Rueckgabe: 0 = verhindert, 1 = keine Anfrage offen, <0 = Fehler.
#[unsafe(no_mangle)]
pub extern "C" fn servo_webview_deny_unload(handle: *mut ServoWebView) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let result = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
        let obj = &*handle;
        i32::from(!obj.unload.deny())
    }));
    result.unwrap_or(-3)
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
            // Einstellungen der Eltern-View weiterreichen (Schalter + Regeln).
            view.mime.inherit_from(&obj.mime);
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
