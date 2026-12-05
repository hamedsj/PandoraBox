//! WebSocket listener. Connects to `ws://host/ws`, reads the `{type,data}`
//! envelopes the Go hub broadcasts (internal/api/ws.go), and forwards each to
//! the UI via an mpsc channel, waking the egui frame on every event. Auto
//! reconnects with a short backoff when the socket drops.

use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use tungstenite::Message;

/// One decoded event from the hub.
#[derive(Debug, Clone, Deserialize)]
pub struct Envelope {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub data: Value,
}

/// Spawn the listener thread. `ws_url` is e.g. `ws://localhost:7777/ws`.
/// `repaint` is an egui context used to wake the UI on each event.
pub fn spawn(ws_url: String, tx: Sender<Envelope>, repaint: egui::Context) {
    thread::spawn(move || loop {
        match tungstenite::connect(&ws_url) {
            Ok((mut socket, _resp)) => {
                log::info!("ws connected: {ws_url}");
                loop {
                    match socket.read() {
                        Ok(Message::Text(txt)) => {
                            if let Ok(env) = serde_json::from_str::<Envelope>(&txt) {
                                if tx.send(env).is_err() {
                                    return; // UI gone
                                }
                                repaint.request_repaint();
                            }
                        }
                        Ok(Message::Close(_)) | Err(_) => break,
                        _ => {}
                    }
                }
                log::warn!("ws disconnected; reconnecting");
            }
            Err(e) => {
                log::debug!("ws connect failed ({e}); retrying");
            }
        }
        thread::sleep(Duration::from_millis(1000));
    });
}
