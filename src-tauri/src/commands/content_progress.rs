use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::ipc::Channel;

use crate::error::{AppError, AppResult};

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ContentProgress {
    File {
        filename: String,
        current: u64,
        total: Option<u64>,
    },
    Pack {
        filename: Option<String>,
        current: u64,
        total: u64,
    },
}

pub async fn download_body(
    response: reqwest::Response,
    url: &str,
    progress: Option<&Channel<ContentProgress>>,
    filename: &str,
    expected_size: Option<u64>,
) -> AppResult<Vec<u8>> {
    let mut response = response;
    if !response.status().is_success() {
        return Err(AppError::network(format!(
            "download failed ({}): {url}",
            response.status()
        )));
    }
    let Some(progress) = progress else {
        return Ok(response.bytes().await.map_err(|e| e.to_string())?.to_vec());
    };

    let total = response
        .content_length()
        .or(expected_size)
        .filter(|n| *n > 0);
    let report = |current| {
        let _ = progress.send(ContentProgress::File {
            filename: filename.to_owned(),
            current,
            total,
        });
    };
    let mut bytes = Vec::new();
    let mut last_update = Instant::now();
    report(0);
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        bytes.extend_from_slice(&chunk);
        if last_update.elapsed() >= Duration::from_millis(100) {
            report(bytes.len() as u64);
            last_update = Instant::now();
        }
    }
    report(bytes.len() as u64);
    Ok(bytes)
}

pub struct PackProgress {
    channel: Option<Channel<ContentProgress>>,
    total: u64,
    files: Mutex<(u64, Vec<String>)>,
}

impl PackProgress {
    pub fn new(channel: Option<&Channel<ContentProgress>>, total: u64) -> Self {
        Self {
            channel: channel.cloned(),
            total,
            files: Mutex::default(),
        }
    }

    pub fn started(&self, filename: &str) {
        self.update(|(_, active)| active.push(filename.to_owned()));
    }

    pub fn finished(&self, filename: &str) {
        self.update(|(done, active)| {
            *done += 1;
            if let Some(i) = active.iter().position(|name| name == filename) {
                active.remove(i);
            }
        });
    }

    fn update(&self, change: impl FnOnce(&mut (u64, Vec<String>))) {
        let Some(channel) = &self.channel else { return };
        let mut files = self.files.lock().unwrap_or_else(|e| e.into_inner());
        change(&mut files);
        let _ = channel.send(ContentProgress::Pack {
            filename: files.1.last().cloned(),
            current: files.0,
            total: self.total,
        });
    }
}
