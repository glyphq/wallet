//! Separate always-on-top window for Glyph notification cards.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewUrl,
    WebviewWindowBuilder,
};

const WINDOW_LABEL: &str = "notification-overlay";
const WINDOW_WIDTH: f64 = 360.0;
const WINDOW_PADDING: f64 = 10.0;
const CARD_HEIGHT: f64 = 120.0;
const CARD_GAP: f64 = 8.0;
const SCREEN_MARGIN: f64 = 12.0;
const MAX_PENDING: usize = 20;

fn default_sound_volume() -> f64 {
    0.65
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationPayload {
    pub id: String,
    pub title: String,
    pub body: String,
    pub kind: String,
    pub identity: Option<String>,
    pub tx_hash: Option<String>,
    pub duration_secs: u64,
    pub max_visible: usize,
    pub theme: String,
    pub position: String,
    #[serde(default)]
    pub sound_key: Option<String>,
    #[serde(default = "default_sound_volume")]
    pub sound_volume: f64,
    #[serde(default = "default_progress")]
    pub progress: u8,
    #[serde(default)]
    pub eta_seconds: Option<u64>,
}

fn default_progress() -> u8 {
    100
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NotificationProgressPayload {
    hash: String,
    progress: u8,
    resolved: bool,
    eta_seconds: Option<u64>,
}

#[derive(Default)]
pub struct NotificationOverlayState {
    pending: Mutex<Vec<NotificationPayload>>,
    position: Mutex<String>,
}

impl NotificationOverlayState {
    fn push(&self, payload: NotificationPayload) {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        let tx_hash = payload.tx_hash.clone();
        pending.retain(|item| {
            let same_transaction = tx_hash.is_some() && item.tx_hash.as_ref() == tx_hash.as_ref();
            item.id != payload.id && !same_transaction
        });
        pending.push(payload);
        let overflow = pending.len().saturating_sub(MAX_PENDING);
        if overflow > 0 {
            pending.drain(0..overflow);
        }
    }

    fn take_pending(&self) -> Vec<NotificationPayload> {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *pending)
    }

    fn dismiss(&self, id: &str) {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        pending.retain(|item| item.id != id);
    }

    fn set_position(&self, position: String) {
        *self.position.lock().unwrap_or_else(|e| e.into_inner()) = position;
    }

    fn position(&self) -> String {
        self.position
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// Pins the overlay to a screen corner as a Wayland layer surface.
///
/// Wayland compositors ignore absolute window positions. Tiling compositors
/// also place normal windows in the layout, which centers or tiles the overlay.
/// A layer surface stays floating and screen-anchored. Returns false on X11,
/// GNOME, or any compositor without wlr-layer-shell so the caller can fall back
/// to the native position path.
#[cfg(target_os = "linux")]
fn configure_wayland_layer(window: &tauri::WebviewWindow, position: &str) -> Result<bool, String> {
    use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
    use std::sync::mpsc;
    use std::time::Duration;

    let (tx, rx) = mpsc::channel();
    let window = window.clone();
    let position = position.to_owned();
    window
        .run_on_main_thread(move || {
            let result = (|| -> Result<bool, String> {
                if !gtk_layer_shell::is_supported() {
                    return Ok(false);
                }
                let gtk = window.gtk_window().map_err(|error| error.to_string())?;
                if !gtk.is_layer_window() {
                    gtk.init_layer_shell();
                    gtk.set_namespace("glyph-notification");
                    gtk.set_layer(Layer::Overlay);
                    gtk.set_keyboard_mode(KeyboardMode::None);
                    gtk.set_exclusive_zone(-1);
                }
                let right = position.ends_with("right");
                let bottom = position.starts_with("bottom");
                gtk.set_anchor(Edge::Left, !right);
                gtk.set_anchor(Edge::Right, right);
                gtk.set_anchor(Edge::Top, !bottom);
                gtk.set_anchor(Edge::Bottom, bottom);
                for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
                    gtk.set_layer_shell_margin(edge, SCREEN_MARGIN as i32);
                }
                Ok(true)
            })();
            let _ = tx.send(result);
        })
        .map_err(|error| error.to_string())?;
    rx.recv_timeout(Duration::from_secs(2))
        .map_err(|_| "timed out configuring the notification layer".to_string())?
}

fn overlay_window(app: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        return Ok(window);
    }
    WebviewWindowBuilder::new(
        app,
        WINDOW_LABEL,
        WebviewUrl::App("notification.html".into()),
    )
    .title("Glyph notifications")
    .inner_size(WINDOW_WIDTH, CARD_HEIGHT + WINDOW_PADDING * 2.0)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .focused(false)
    .focusable(false)
    .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
    .shadow(false)
    .visible(false)
    .build()
    .map_err(|error| error.to_string())
}

/// Receives a notification from the main webview and forwards it to the overlay.
#[tauri::command]
pub async fn show_notification_window(
    app: AppHandle,
    state: State<'_, NotificationOverlayState>,
    notification: NotificationPayload,
    position: String,
) -> Result<(), String> {
    state.set_position(position);
    state.push(notification.clone());
    let window = overlay_window(&app)?;
    window
        .emit("glyph:notification", &notification)
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Updates the progress bar of an existing transaction notification.
#[tauri::command]
pub fn update_notification_progress(
    app: AppHandle,
    hash: String,
    progress: u8,
    resolved: bool,
    eta_seconds: Option<u64>,
) -> Result<(), String> {
    let Some(window) = app.get_webview_window(WINDOW_LABEL) else {
        return Ok(());
    };
    window
        .emit(
            "glyph:notification-progress",
            NotificationProgressPayload {
                hash,
                progress: progress.min(100),
                resolved,
                eta_seconds,
            },
        )
        .map_err(|error| error.to_string())
}

/// Delivers notifications that arrived before the overlay webview was ready.
#[tauri::command]
pub fn get_pending_notifications(
    state: State<'_, NotificationOverlayState>,
) -> Vec<NotificationPayload> {
    state.take_pending()
}

#[tauri::command]
pub fn dismiss_notification(state: State<'_, NotificationOverlayState>, id: String) {
    state.dismiss(&id);
}

/// Resizes and anchors the overlay after its visible stack changes.
#[tauri::command]
pub async fn layout_notification_overlay(
    app: AppHandle,
    state: State<'_, NotificationOverlayState>,
    count: usize,
) -> Result<(), String> {
    let Some(window) = app.get_webview_window(WINDOW_LABEL) else {
        return Ok(());
    };
    if count == 0 {
        return window.hide().map_err(|error| error.to_string());
    }

    let position = state.position();
    let visible = count.min(5) as f64;
    let height = WINDOW_PADDING * 2.0 + visible * CARD_HEIGHT + (visible - 1.0).max(0.0) * CARD_GAP;
    #[cfg(target_os = "linux")]
    let wayland_layer = configure_wayland_layer(&window, &position).unwrap_or(false);
    #[cfg(not(target_os = "linux"))]
    let wayland_layer = false;

    window
        .set_size(LogicalSize::new(WINDOW_WIDTH, height))
        .map_err(|error| error.to_string())?;

    if !wayland_layer {
        let monitor = app
            .get_webview_window("main")
            .and_then(|main| main.current_monitor().ok().flatten())
            .or_else(|| window.current_monitor().ok().flatten())
            .or_else(|| window.primary_monitor().ok().flatten());
        let Some(monitor) = monitor else {
            return Ok(());
        };
        let scale = monitor.scale_factor();
        let work = monitor.work_area();
        let width = WINDOW_WIDTH * scale;
        let height = height * scale;
        let margin = SCREEN_MARGIN * scale;
        let x = if position.ends_with("right") {
            f64::from(work.position.x) + f64::from(work.size.width) - width - margin
        } else {
            f64::from(work.position.x) + margin
        };
        let y = if position.starts_with("bottom") {
            f64::from(work.position.y) + f64::from(work.size.height) - height - margin
        } else {
            f64::from(work.position.y) + margin
        };
        window
            .set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32))
            .map_err(|error| error.to_string())?;
    }
    window.show().map_err(|error| error.to_string())
}
