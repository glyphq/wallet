//! Native notification sound playback.
//!
//! WebKitGTK's media stack can block the renderer on Linux when the host has no
//! working GStreamer audio sink. Notification sounds therefore run through
//! rodio on a native thread; the UI never waits for the audio device.

use std::io::Cursor;
use std::thread;

const SENT: &[u8] =
    include_bytes!("../../../src/assets/sounds/01_glyph_terminal_transaction_sent.wav");
const RECEIVED: &[u8] =
    include_bytes!("../../../src/assets/sounds/02_glyph_terminal_transaction_received.wav");
const CONFIRMED: &[u8] =
    include_bytes!("../../../src/assets/sounds/03_glyph_terminal_transaction_confirmed.wav");
const EXPIRED: &[u8] =
    include_bytes!("../../../src/assets/sounds/04_glyph_terminal_transaction_expired.wav");
const PAIR_REQUEST: &[u8] =
    include_bytes!("../../../src/assets/sounds/05_glyph_terminal_account_pair_request.wav");
const INTERACTION_REQUEST: &[u8] =
    include_bytes!("../../../src/assets/sounds/06_glyph_terminal_account_interaction_request.wav");

fn sound_bytes(sound: &str) -> Option<&'static [u8]> {
    match sound {
        "sent" => Some(SENT),
        "received" => Some(RECEIVED),
        "confirmed" => Some(CONFIRMED),
        "expired" => Some(EXPIRED),
        "pair-request" => Some(PAIR_REQUEST),
        "interaction-request" => Some(INTERACTION_REQUEST),
        _ => None,
    }
}

fn play_blocking(bytes: &'static [u8], volume: f32) -> Result<(), String> {
    let sink = rodio::DeviceSinkBuilder::open_default_sink()
        .map_err(|error| format!("audio device unavailable: {error}"))?;
    let player = rodio::Player::connect_new(&sink.mixer());
    player.set_volume(volume);
    let source = rodio::Decoder::try_from(Cursor::new(bytes))
        .map_err(|error| format!("notification sound decode failed: {error}"))?;
    player.append(source);
    player.sleep_until_end();
    Ok(())
}

/// Plays one of the bundled terminal sounds without blocking the webview.
#[tauri::command]
pub fn play_notification_sound(sound: String, volume: f64) -> Result<(), String> {
    let bytes =
        sound_bytes(&sound).ok_or_else(|| format!("unknown notification sound: {sound}"))?;
    let volume = volume.clamp(0.0, 1.0) as f32;
    thread::Builder::new()
        .name("glyph-notification-sound".into())
        .spawn(move || {
            if let Err(error) = play_blocking(bytes, volume) {
                eprintln!("[glyph] {error}");
            }
        })
        .map_err(|error| format!("notification sound thread failed: {error}"))?;
    Ok(())
}
