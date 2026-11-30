use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use crate::commands::content_window::build_window;
use crate::commands::spectra::{stored_token, ORIGIN, SITE};
use crate::error::AppResult;

const LABEL: &str = "chat";

/// The server pings every 25 seconds, so this much silence means a dead line.
const SILENCE: Duration = Duration::from_secs(60);
const MAX_WAIT: Duration = Duration::from_secs(120);
/// The site has no chat, or has it switched off. Nothing to hurry for.
const NO_CHAT_WAIT: Duration = Duration::from_secs(300);

static RUNNING: AtomicBool = AtomicBool::new(false);

fn changed() -> &'static Notify {
    static CHANGED: std::sync::OnceLock<Notify> = std::sync::OnceLock::new();
    CHANGED.get_or_init(Notify::new)
}

/// Drops the stream, so it can never outlive the account it was opened for.
pub fn account_changed() {
    changed().notify_waiters();
}

/// Keeps one live connection for the whole app. Every window hears the same
/// events; the session token stays on this side.
#[tauri::command]
pub fn chat_start(app: AppHandle) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        loop {
            let refused = run(&app).await;
            RUNNING.store(false, Ordering::SeqCst);
            // Signed in again while this was winding down.
            if refused || stored_token().is_none() || RUNNING.swap(true, Ordering::SeqCst) {
                return;
            }
        }
    });
}

/// Returns whether the server turned the session down.
async fn run(app: &AppHandle) -> bool {
    let mut wait = Duration::from_secs(1);
    while let Some(token) = stored_token() {
        let opened = Instant::now();
        let pause = tokio::select! {
            end = listen(app, &token) => match end {
                End::Dropped => {
                    if opened.elapsed() > SILENCE {
                        wait = Duration::from_secs(1);
                    }
                    let pause = wait;
                    wait = (wait * 2).min(MAX_WAIT);
                    pause
                }
                End::NoChat => NO_CHAT_WAIT,
                End::Refused => return true,
            },
            _ = changed().notified() => Duration::ZERO,
        };
        tokio::select! {
            _ = tokio::time::sleep(pause) => {}
            _ = changed().notified() => {}
        }
    }
    false
}

enum End {
    Dropped,
    NoChat,
    Refused,
}

async fn listen(app: &AppHandle, token: &str) -> End {
    let request = crate::http()
        .get(format!("{SITE}/api/chats/stream"))
        .header("origin", ORIGIN)
        .header("accept", "text/event-stream")
        .bearer_auth(token)
        .send();
    let Ok(Ok(response)) = tokio::time::timeout(SILENCE, request).await else {
        return End::Dropped;
    };
    match response.status().as_u16() {
        200 => {}
        401 | 403 => return End::Refused,
        404 | 503 => return End::NoChat,
        _ => return End::Dropped,
    }

    let mut parser = Parser::default();
    let mut body = response.bytes_stream();
    while let Ok(Some(Ok(chunk))) = tokio::time::timeout(SILENCE, body.next()).await {
        for (event, data) in parser.feed(&chunk) {
            match event.as_str() {
                "ready" => {
                    let _ = app.emit("chat://ready", ());
                }
                "chat" => {
                    if let Ok(value) = serde_json::from_str::<Value>(&data) {
                        let _ = app.emit("chat://event", value);
                    }
                }
                _ => {}
            }
        }
    }
    End::Dropped
}

/// Server-sent events: `field: value` lines, an empty line ends one event.
#[derive(Default)]
struct Parser {
    pending: Vec<u8>,
    event: String,
    data: String,
}

impl Parser {
    fn feed(&mut self, chunk: &[u8]) -> Vec<(String, String)> {
        self.pending.extend_from_slice(chunk);
        let mut out = Vec::new();
        while let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
            // Cut as bytes and decoded per line: a chunk may end inside a letter.
            let line: Vec<u8> = self.pending.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim_end_matches(['\n', '\r']);
            if line.is_empty() {
                if !self.data.is_empty() {
                    out.push((std::mem::take(&mut self.event), std::mem::take(&mut self.data)));
                }
                self.event.clear();
            } else if let Some(value) = line.strip_prefix("event:") {
                self.event = value.trim_start().to_string();
            } else if let Some(value) = line.strip_prefix("data:") {
                if !self.data.is_empty() {
                    self.data.push('\n');
                }
                self.data.push_str(value.strip_prefix(' ').unwrap_or(value));
            }
        }
        out
    }
}

fn pending_target() -> &'static std::sync::Mutex<Option<Value>> {
    static TARGET: std::sync::OnceLock<std::sync::Mutex<Option<Value>>> = std::sync::OnceLock::new();
    TARGET.get_or_init(Default::default)
}

/// Opens the chat window, on one conversation when a target is given. The
/// window takes the target once, when it is ready for it.
#[tauri::command]
pub async fn open_chat_window(app: AppHandle, target: Option<Value>) -> AppResult<()> {
    if target.is_some() {
        if let Ok(mut slot) = pending_target().lock() {
            *slot = target;
        }
    }
    if let Some(window) = app.get_webview_window(LABEL) {
        window.emit("chat://target", ()).map_err(|e| e.to_string())?;
        let _ = window.unminimize();
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    build_window(&app, LABEL, "chat", (980.0, 720.0), (720.0, 480.0))?;

    // Left on its own it would keep the launcher running with no way back to it.
    if let Some(main) = app.get_webview_window("main") {
        let app = app.clone();
        main.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                if let Some(window) = app.get_webview_window(LABEL) {
                    let _ = window.close();
                }
            }
        });
    }
    Ok(())
}

#[tauri::command]
pub fn take_chat_target() -> Option<Value> {
    pending_target().lock().ok().and_then(|mut slot| slot.take())
}

#[cfg(test)]
mod tests {
    use super::Parser;

    #[test]
    fn reads_events_however_they_are_cut() {
        let wire = "event: ready\ndata: 1\n\n: a comment\nevent: chat\r\ndata: {\"body\":\"zażółć\"}\r\n\r\ndata: a\ndata: b\n\n".as_bytes();
        let expected = vec![
            ("ready".to_string(), "1".to_string()),
            ("chat".to_string(), "{\"body\":\"zażółć\"}".to_string()),
            (String::new(), "a\nb".to_string()),
        ];
        for size in [1, 2, 3, 7, wire.len()] {
            let mut parser = Parser::default();
            let got: Vec<_> = wire.chunks(size).flat_map(|c| parser.feed(c)).collect();
            assert_eq!(got, expected, "chunks of {size}");
        }
    }

    #[test]
    fn keeps_an_unfinished_event_for_later() {
        let mut parser = Parser::default();
        assert!(parser.feed(b"event: chat\ndata: {}\n").is_empty());
        assert_eq!(parser.feed(b"\n"), vec![("chat".to_string(), "{}".to_string())]);
    }
}
