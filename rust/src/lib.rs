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
    Code, ContextMenu, ContextMenuAction, ContextMenuItem, Cursor, DevicePoint, EmbedderControl,
    EmbedderControlId, ImeEvent, InputEvent, JSValue, Key, KeyState, KeyboardEvent, LoadStatus,
    Location, MouseButton as ServoMouseButton, MouseButtonAction, MouseButtonEvent,
    MouseLeftViewportEvent, MouseMoveEvent, Modifiers, NamedKey, RenderingContext, Servo,
    ServoBuilder, WebView, WebViewBuilder, WebViewDelegate, WheelDelta, WheelEvent, WheelMode,
    WebViewPoint, WindowRenderingContext,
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
/// Cursor-Wunsch der Seite nach und meldet Status-Text-Aenderungen
/// (Link-Hover) an `HostStatus`.
struct FrameDelegate {
    frame_ready: Rc<Cell<bool>>,
    menu: Rc<HostMenu>,
    cursor: Rc<Cell<u32>>,
    status: Rc<HostStatus>,
    meta: Rc<HostMeta>,
}

impl WebViewDelegate for FrameDelegate {
    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.frame_ready.set(true);
    }

    fn notify_cursor_changed(&self, _webview: WebView, cursor: Cursor) {
        // Laeuft auf dem Host-Thread (waehrend `pump`); billige Zellen-Aktualisierung.
        self.cursor.set(cursor as u32);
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
        // zu einem ContextMenu; andere Controls (Select-Dropdown, Tooltip, ...)
        // sind in dieser Beispiel-Bridge nicht umgesetzt.
        if let EmbedderControl::ContextMenu(menu) = control {
            self.menu.show(menu);
        }
    }

    fn hide_embedder_control(&self, _webview: WebView, control_id: EmbedderControlId) {
        self.menu.hide(control_id);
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
        // "In neuem WebView oeffnen" entfernt: dieser Host hat genau ein WebView.
        let entries: Vec<MenuEntry> = menu
            .items()
            .iter()
            .filter_map(|item| match item {
                ContextMenuItem::Separator => Some(MenuEntry {
                    label: String::new(),
                    action: None,
                    enabled: true,
                }),
                ContextMenuItem::Item {
                    label,
                    action,
                    enabled,
                } => match action {
                    ContextMenuAction::OpenLinkInNewWebView
                    | ContextMenuAction::OpenImageInNewView => None,
                    _ => Some(MenuEntry {
                        label: label.clone(),
                        action: Some(*action),
                        enabled: *enabled,
                    }),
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

/// Bruecke fuer Servos Status-Text (Link-Hover): haelft den Host-Callback und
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

/// Host-Callback, wenn die Seite sich per `window.close()` geschlossen hat
/// (`reason` = null) oder der Inhalts-Prozess gecrasht ist (`reason` = Grund,
/// UTF-8, nur waehrend des Callbacks gueltig). Der Host soll daraufhin
/// `servo_webview_destroy` aufrufen.
pub type ServoCloseCallback = extern "C" fn(user_data: *mut c_void, reason: *const c_char);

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

/// Eigentliches Objekt hinter dem opaken C-Handle. public, damit die Exporte
/// keine private Typen in ihrer Signatur tragen; alle Felder bleiben privat.
pub struct ServoWebView {
    /// Wird nur im Konstruktor ausgelesen, aber am Leben gehalten: Servo kann
    /// Window-Handles später erneut über die raw-window-handle-Traits abfragen.
    #[expect(dead_code, reason = "hält das Handle-Source-Objekt am Leben")]
    host: Rc<HostWindow>,
    servo: Servo,
    rendering_context: Rc<WindowRenderingContext>,
    webview: WebView,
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
}

impl ServoWebView {
    fn new(
        hwnd: *mut c_void,
        width: u32,
        height: u32,
        scale: f32,
        initial_url: Option<Url>,
    ) -> Option<Self> {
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
        let servo = ServoBuilder::default().build();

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
        let delegate = Rc::new(FrameDelegate {
            frame_ready: frame_ready.clone(),
            menu: menu.clone(),
            cursor: cursor.clone(),
            status: status.clone(),
            meta: meta.clone(),
        });

        let mut builder = WebViewBuilder::new(
            &servo,
            rendering_context.clone() as Rc<dyn RenderingContext>,
        )
        .delegate(delegate)
        .hidpi_scale_factor(Scale::new(scale));
        // URL direkt mit dem Builder uebergeben: ein nachtraglicher `load()` kurz
        // nach `create` wuerde im Constellation vor der asynchronen Registrierung
        // des Browsing-Contexts landen ("LoadUrl for unknown browsing context").
        if let Some(url) = initial_url {
            builder = builder.url(url);
        }
        let webview = builder.build();

        Some(Self {
            host,
            servo,
            rendering_context,
            webview,
            frame_ready,
            last_mouse_point: Cell::new(DevicePoint::zero()),
            scale: Cell::new(scale),
            scroll_metrics: Rc::new(RefCell::new(ServoScrollMetrics::default())),
            metrics_pending: Rc::new(Cell::new(false)),
            metrics_tick: Cell::new(0),
            menu,
            cursor,
            status,
            meta,
        })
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
