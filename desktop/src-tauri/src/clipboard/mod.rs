//! Clipboard history: every text copied anywhere is kept (the last 30), shown from a menu bar
//! icon or a global shortcut in a small popup, and pasted back into the app that was in front.
//!
//! Saved in `Clipboard/history.json` and `Clipboard/settings.json` next to the Terminal folder
//! (`CLEARSPACE_CLIPBOARD_DIR` overrides it). Copies password managers mark as private are skipped.

mod history;
#[cfg(target_os = "macos")]
mod mac;

use history::{Entry, History};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Rect, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent, Wry};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_clipboard_manager::ClipboardExt as _;
use tauri_plugin_global_shortcut::{GlobalShortcutExt as _, Shortcut, ShortcutEvent, ShortcutState};

pub const POPUP: &str = "clipboard";
const POPUP_WIDTH: f64 = 360.0;
const POPUP_HEIGHT: f64 = 440.0;
/// ⌘⌥V on macOS, Ctrl+Alt+V elsewhere.
pub const DEFAULT_SHORTCUT: &str = "CommandOrControl+Alt+V";
const POLL: Duration = Duration::from_millis(500);

/// Set once the menu bar icon exists; closing the window then hides it instead of quitting,
/// so copies keep being recorded.
static TRAY: AtomicBool = AtomicBool::new(false);
/// macOS's Accessibility prompt is shown at most once a run.
#[cfg(target_os = "macos")]
static ASKED_ACCESSIBILITY: AtomicBool = AtomicBool::new(false);

pub fn tray_active() -> bool {
    TRAY.load(Ordering::SeqCst)
}

fn dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CLEARSPACE_CLIPBOARD_DIR") {
        return PathBuf::from(dir);
    }
    if let Some(dir) = std::env::var_os("CLEARSPACE_SELFTEST_DIR") {
        return PathBuf::from(dir).join("clipboard");
    }
    dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("Clearspace").join("Clipboard")
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    shortcut: String,
    paused: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { shortcut: DEFAULT_SHORTCUT.into(), paused: false }
    }
}

pub struct Clipboard {
    history: Mutex<History>,
    settings: Mutex<Settings>,
    /// Why the shortcut couldn't be registered (another app owns it), if it couldn't.
    shortcut_error: Mutex<Option<String>>,
    /// The app in front when the popup opened, to paste into.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    previous_app: Mutex<Option<i32>>,
    /// When the popup last hid because it lost focus; a click on the menu bar icon does that just
    /// before its own click arrives, which must not reopen it.
    popup_hidden_at: Mutex<Option<Instant>>,
    pause_item: Mutex<Option<MenuItem<Wry>>>,
}

impl Clipboard {
    pub fn load() -> Self {
        let read = |name: &str| std::fs::read_to_string(dir().join(name)).ok();
        Self {
            history: Mutex::new(read("history.json").map(|j| History::from_json(&j)).unwrap_or_default()),
            settings: Mutex::new(read("settings.json").and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()),
            shortcut_error: Mutex::new(None),
            previous_app: Mutex::new(None),
            popup_hidden_at: Mutex::new(None),
            pause_item: Mutex::new(None),
        }
    }

    fn save_history(&self) {
        let json = self.history.lock().unwrap().to_json();
        let _ = crate::store::write_atomic(&dir().join("history.json"), &json);
    }

    fn save_settings(&self) {
        let json = serde_json::to_string(&*self.settings.lock().unwrap()).unwrap_or_default();
        let _ = crate::store::write_atomic(&dir().join("settings.json"), &json);
    }
}

/// Everything the windows show.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct View {
    entries: Vec<Entry>,
    shortcut: String,
    shortcut_error: Option<String>,
    paused: bool,
    open_at_login: bool,
    /// Whether Clearspace may type ⌘V into other apps; `None` where pasting isn't automatic.
    accessibility: Option<bool>,
}

fn view(app: &AppHandle) -> View {
    let state = app.state::<Clipboard>();
    let settings = state.settings.lock().unwrap().clone();
    #[cfg(target_os = "macos")]
    let accessibility = Some(mac::accessibility_allowed());
    #[cfg(not(target_os = "macos"))]
    let accessibility = None;
    View {
        entries: state.history.lock().unwrap().entries().to_vec(),
        shortcut: settings.shortcut,
        shortcut_error: state.shortcut_error.lock().unwrap().clone(),
        paused: settings.paused,
        open_at_login: app.autolaunch().is_enabled().unwrap_or(false),
        accessibility,
    }
}

fn changed(app: &AppHandle) {
    let _ = app.emit("clearspace://clipboard", view(app));
}

// MARK: Setup

/// Starts watching the clipboard and adds the menu bar icon, the popup and the shortcut.
pub fn install(app: &AppHandle) -> tauri::Result<()> {
    watch(app.clone());
    popup_window(app)?;
    let shortcut = app.state::<Clipboard>().settings.lock().unwrap().shortcut.clone();
    if let Err(e) = app.global_shortcut().register(shortcut.as_str()) {
        *app.state::<Clipboard>().shortcut_error.lock().unwrap() = Some(e.to_string());
    }
    tray(app)?;
    TRAY.store(true, Ordering::SeqCst);
    Ok(())
}

fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        #[cfg(target_os = "macos")]
        let mut board = mac::Pasteboard::new();
        #[cfg(not(target_os = "macos"))]
        let mut last = app.clipboard().read_text().ok();
        loop {
            std::thread::sleep(POLL);
            #[cfg(target_os = "macos")]
            let copied = board.new_text();
            #[cfg(not(target_os = "macos"))]
            let copied = {
                let now = app.clipboard().read_text().ok();
                if now == last { None } else { last = now.clone(); now }
            };
            let Some(text) = copied else { continue };
            let state = app.state::<Clipboard>();
            if state.settings.lock().unwrap().paused {
                continue;
            }
            let added = state.history.lock().unwrap().add(text, now_ms());
            if added {
                state.save_history();
                changed(&app);
            }
        }
    });
}

fn popup_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, POPUP, WebviewUrl::App("index.html".into()))
        .title("Clipboard History")
        .inner_size(POPUP_WIDTH, POPUP_HEIGHT)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .visible(false)
        .shadow(true)
        .build()
}

fn tray(app: &AppHandle) -> tauri::Result<()> {
    let paused = app.state::<Clipboard>().settings.lock().unwrap().paused;
    let pause = MenuItem::with_id(app, "clip:pause", pause_title(paused), true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "clip:show", "Show Clipboard History", true, None::<&str>)?,
            &MenuItem::with_id(app, "clip:open", "Open Clearspace", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &pause,
            &MenuItem::with_id(app, "clip:clear", "Clear History", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "clip:quit", "Quit Clearspace", true, None::<&str>)?,
        ],
    )?;
    *app.state::<Clipboard>().pause_item.lock().unwrap() = Some(pause);
    TrayIconBuilder::with_id("clipboard")
        .icon(tauri::image::Image::from_bytes(include_bytes!("../../icons/tray.png"))?)
        .icon_as_template(true)
        .tooltip("Clipboard History")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } = event {
                toggle_popup(tray.app_handle(), Some(rect));
            }
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            "clip:show" => toggle_popup(app, None),
            "clip:open" => open_main(app),
            "clip:pause" => {
                let paused = !app.state::<Clipboard>().settings.lock().unwrap().paused;
                set_paused(app, paused);
            }
            "clip:clear" => {
                let state = app.state::<Clipboard>();
                state.history.lock().unwrap().clear();
                state.save_history();
                changed(app);
            }
            "clip:quit" => crate::save_then_quit(app),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

fn pause_title(paused: bool) -> &'static str {
    if paused { "Resume Clipboard History" } else { "Pause Clipboard History" }
}

/// Shows the main window on the Clipboard space.
pub fn open_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    let _ = app.emit("clearspace://menu", "space:clipboard");
}

// MARK: Popup

/// The global shortcut was pressed.
pub fn on_shortcut(app: &AppHandle, _shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() == ShortcutState::Pressed {
        toggle_popup(app, None);
    }
}

/// Opens the popup under the menu bar icon (`near`) or at the pointer, or closes it if open.
fn toggle_popup(app: &AppHandle, near: Option<Rect>) {
    let Some(popup) = app.get_webview_window(POPUP) else { return };
    let state = app.state::<Clipboard>();
    if popup.is_visible().unwrap_or(false) {
        hide_popup(app, true);
        return;
    }
    if state.popup_hidden_at.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_millis(300)) {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        *state.previous_app.lock().unwrap() = mac::frontmost_app();
    }
    place_popup(app, &popup, near);
    let _ = popup.emit("clearspace://clipboard-open", view(app));
    let _ = popup.show();
    let _ = popup.set_focus();
}

fn place_popup(app: &AppHandle, popup: &WebviewWindow, near: Option<Rect>) {
    let scale = popup.scale_factor().unwrap_or(1.0);
    let (width, height) = (POPUP_WIDTH * scale, POPUP_HEIGHT * scale);
    let (mut x, mut y, anchor) = match near {
        Some(rect) => {
            let position = rect.position.to_physical::<f64>(scale);
            let size = rect.size.to_physical::<f64>(scale);
            (position.x + size.width / 2.0 - width / 2.0, position.y + size.height + 4.0 * scale, (position.x, position.y))
        }
        None => {
            let Ok(cursor) = app.cursor_position() else { return };
            (cursor.x - width / 2.0, cursor.y + 12.0 * scale, (cursor.x, cursor.y))
        }
    };
    // Kept on the screen the icon or pointer is on.
    let screens = app.available_monitors().unwrap_or_default();
    let screen = screens.iter().find(|m| {
        let (p, s) = (m.position(), m.size());
        anchor.0 >= p.x as f64 && anchor.0 < (p.x + s.width as i32) as f64 && anchor.1 >= p.y as f64 && anchor.1 < (p.y + s.height as i32) as f64
    });
    if let Some(m) = screen {
        let (p, s) = (m.position(), m.size());
        let margin = 8.0 * scale;
        x = x.clamp(p.x as f64 + margin, (p.x as f64 + s.width as f64 - width - margin).max(p.x as f64 + margin));
        y = y.clamp(p.y as f64 + margin, (p.y as f64 + s.height as f64 - height - margin).max(p.y as f64 + margin));
    }
    let _ = popup.set_position(PhysicalPosition::new(x, y));
}

/// Hides the popup; `restore_focus` gives the keyboard back to the app it opened over.
fn hide_popup(app: &AppHandle, restore_focus: bool) {
    if let Some(popup) = app.get_webview_window(POPUP) {
        let _ = popup.hide();
    }
    #[cfg(target_os = "macos")]
    if restore_focus {
        if let Some(pid) = app.state::<Clipboard>().previous_app.lock().unwrap().take() {
            let _ = app.run_on_main_thread(move || {
                mac::activate(pid);
            });
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = restore_focus;
}

/// The popup hides when it loses focus (a click anywhere else) and is never really closed.
pub fn on_popup_event(window: &Window, event: &WindowEvent) {
    match event {
        WindowEvent::Focused(false) => {
            if window.is_visible().unwrap_or(false) {
                *window.state::<Clipboard>().popup_hidden_at.lock().unwrap() = Some(Instant::now());
                let _ = window.hide();
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = window.hide();
        }
        _ => {}
    }
}

// MARK: Commands

#[tauri::command]
pub fn clipboard_state(app: AppHandle) -> View {
    view(&app)
}

fn text_of(app: &AppHandle, id: u64) -> Result<String, String> {
    let state = app.state::<Clipboard>();
    let history = state.history.lock().unwrap();
    history.get(id).map(|e| e.text.clone()).ok_or_else(|| "That copy is no longer in the history.".into())
}

/// Puts an entry back on the clipboard.
#[tauri::command]
pub fn clipboard_copy(app: AppHandle, id: u64) -> Result<(), String> {
    let text = text_of(&app, id)?;
    app.clipboard().write_text(text).map_err(|e| e.to_string())
}

/// From the popup: puts an entry on the clipboard, closes the popup and pastes it into the app
/// that was in front. Returns "pasted", or "copied" when it could only copy (no Accessibility
/// permission yet, or not macOS), leaving ⌘V/Ctrl+V to the person.
#[tauri::command]
pub async fn clipboard_paste(app: AppHandle, id: u64) -> Result<&'static str, String> {
    let text = text_of(&app, id)?;
    app.clipboard().write_text(text).map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    {
        let allowed = mac::accessibility_allowed();
        let target = *app.state::<Clipboard>().previous_app.lock().unwrap();
        hide_popup(&app, true);
        if !allowed {
            if !ASKED_ACCESSIBILITY.swap(true, Ordering::SeqCst) {
                mac::ask_for_accessibility();
            }
            return Ok("copied");
        }
        if target.is_none() {
            return Ok("copied");
        }
        // Give the app a moment to come back to the front before typing into it.
        tauri::async_runtime::spawn_blocking(|| {
            std::thread::sleep(Duration::from_millis(150));
            mac::press_paste();
        })
        .await
        .map_err(|e| e.to_string())?;
        Ok("pasted")
    }
    #[cfg(not(target_os = "macos"))]
    {
        hide_popup(&app, true);
        Ok("copied")
    }
}

#[tauri::command]
pub fn clipboard_hide(app: AppHandle) {
    hide_popup(&app, true);
}

#[tauri::command]
pub fn clipboard_remove(app: AppHandle, id: u64) {
    let state = app.state::<Clipboard>();
    if state.history.lock().unwrap().remove(id) {
        state.save_history();
        changed(&app);
    }
}

#[tauri::command]
pub fn clipboard_clear(app: AppHandle) {
    let state = app.state::<Clipboard>();
    state.history.lock().unwrap().clear();
    state.save_history();
    changed(&app);
}

fn set_paused(app: &AppHandle, paused: bool) {
    let state = app.state::<Clipboard>();
    state.settings.lock().unwrap().paused = paused;
    state.save_settings();
    if let Some(item) = state.pause_item.lock().unwrap().as_ref() {
        let _ = item.set_text(pause_title(paused));
    }
    changed(app);
}

#[tauri::command]
pub fn clipboard_set_paused(app: AppHandle, paused: bool) {
    set_paused(&app, paused);
}

/// Switches to a new shortcut, keeping the old one if the new one can't be registered.
#[tauri::command]
pub fn clipboard_set_shortcut(app: AppHandle, shortcut: String) -> Result<(), String> {
    let state = app.state::<Clipboard>();
    let old = state.settings.lock().unwrap().shortcut.clone();
    let keys = app.global_shortcut();
    let _ = keys.unregister_all();
    if let Err(e) = keys.register(shortcut.as_str()) {
        let _ = keys.register(old.as_str());
        return Err(format!("Couldn't use that shortcut: {e}"));
    }
    state.settings.lock().unwrap().shortcut = shortcut;
    *state.shortcut_error.lock().unwrap() = None;
    state.save_settings();
    changed(&app);
    Ok(())
}

#[tauri::command]
pub fn clipboard_set_open_at_login(app: AppHandle, on: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    let result = if on { launcher.enable() } else { launcher.disable() };
    changed(&app);
    result.map_err(|e| e.to_string())
}

/// Opens System Settings at Accessibility (macOS).
#[tauri::command]
pub fn clipboard_open_accessibility() {
    #[cfg(target_os = "macos")]
    {
        // The first time, macOS's own prompt adds Clearspace to the list and offers the way there.
        if !ASKED_ACCESSIBILITY.swap(true, Ordering::SeqCst) && !mac::accessibility_allowed() {
            mac::ask_for_accessibility();
            return;
        }
        let _ = std::process::Command::new("/usr/bin/open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility").spawn();
    }
}
