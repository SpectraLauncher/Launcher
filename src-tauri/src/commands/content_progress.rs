use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::ipc::Channel;

use super::jobs;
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

/// One file to fetch. `sha1` is checked, and a mod another instance already has is not
/// downloaded again.
#[derive(Clone, Copy, Default)]
pub struct Fetch<'a> {
    pub url: &'a str,
    pub filename: &'a str,
    pub size: Option<u64>,
    pub sha1: Option<&'a str>,
}

const TRIES: u32 = 4;
const SILENCE: Duration = Duration::from_secs(30);

pub async fn download(client: &reqwest::Client, file: Fetch<'_>, progress: Option<&Channel<ContentProgress>>) -> AppResult<Vec<u8>> {
    super::modrinth::https_only(file.url)?;
    if let Some(sha1) = file.sha1 {
        if let Some(bytes) = super::shared_files::find(sha1) {
            jobs::expect(bytes.len() as u64);
            jobs::received(bytes.len() as u64);
            return Ok(bytes);
        }
    }
    if let Some(size) = file.size { jobs::expect(size); }
    let bytes = fetch(client, file, progress).await?;
    let right = file.sha1.is_none_or(|sha1| {
        use sha1::{Digest, Sha1};
        format!("{:x}", Sha1::digest(&bytes)).eq_ignore_ascii_case(sha1)
    });
    if !right { return Err(AppError::network(format!("{} arrived damaged", file.filename))); }
    Ok(bytes)
}

/// A lost connection and a pause both continue where the file stopped.
async fn fetch(client: &reqwest::Client, file: Fetch<'_>, progress: Option<&Channel<ContentProgress>>) -> AppResult<Vec<u8>> {
    let mut bytes: Vec<u8> = Vec::new();
    let mut failures = 0;
    let mut told = Instant::now();
    loop {
        jobs::checkpoint().await;
        let mut request = client.get(file.url);
        if !bytes.is_empty() { request = request.header(reqwest::header::RANGE, format!("bytes={}-", bytes.len())); }
        let error: AppError = match request.send().await {
            Ok(mut response) if response.status().is_success() => {
                if response.status() != reqwest::StatusCode::PARTIAL_CONTENT && !bytes.is_empty() {
                    jobs::lost(bytes.len() as u64);
                    bytes.clear();
                }
                let whole = response.content_length().map(|rest| rest + bytes.len() as u64);
                let total = whole.or(file.size).filter(|n| *n > 0);
                let report = |current| if let Some(progress) = progress {
                    let _ = progress.send(ContentProgress::File { filename: file.filename.to_owned(), current, total });
                };
                report(bytes.len() as u64);
                loop {
                    if whole != Some(bytes.len() as u64) && jobs::paused() { break; }
                    match tokio::time::timeout(SILENCE, response.chunk()).await {
                        Ok(Ok(Some(chunk))) => {
                            bytes.extend_from_slice(&chunk);
                            jobs::received(chunk.len() as u64);
                            if told.elapsed() >= Duration::from_millis(100) {
                                report(bytes.len() as u64);
                                told = Instant::now();
                            }
                        }
                        Ok(Ok(None)) => {
                            report(bytes.len() as u64);
                            return Ok(bytes);
                        }
                        Ok(Err(e)) => { failures += 1; log::info!("{} stopped: {e}", file.filename); break; }
                        Err(_) => { failures += 1; log::info!("{} went silent", file.filename); break; }
                    }
                }
                AppError::network(format!("the download of {} kept stopping", file.filename))
            }
            Ok(response) => {
                failures += 1;
                let status = response.status();
                let error = AppError::network(format!("download failed ({status}): {}", file.url));
                if status.is_client_error() && status != reqwest::StatusCode::TOO_MANY_REQUESTS { return Err(error); }
                error
            }
            Err(e) => { failures += 1; e.into() }
        };
        if failures >= TRIES { return Err(error); }
        if failures > 0 && !jobs::paused() { tokio::time::sleep(Duration::from_secs(1 << failures)).await; }
    }
}

pub struct PackProgress {
    channel: Option<Channel<ContentProgress>>,
    total: u64,
    files: Mutex<(u64, Vec<String>)>,
}

impl PackProgress {
    pub fn new(channel: Option<&Channel<ContentProgress>>, total: u64) -> Self {
        jobs::files(0, total);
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
        let mut files = self.files.lock().unwrap_or_else(|e| e.into_inner());
        change(&mut files);
        jobs::files(files.0, self.total);
        let Some(channel) = &self.channel else { return };
        let _ = channel.send(ContentProgress::Pack {
            filename: files.1.last().cloned(),
            current: files.0,
            total: self.total,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// Sends half of the file and hangs up, then expects to be asked for the rest.
    #[tokio::test]
    async fn a_lost_connection_continues_where_it_stopped() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mod.jar", server.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for (head, body) in [("200 OK\r\ncontent-length: 8", "half"), ("206 Partial Content\r\ncontent-length: 4", "rest")] {
                let (mut stream, _) = server.accept().unwrap();
                let mut request = [0; 2048];
                let read = stream.read(&mut request).unwrap();
                asked.push(String::from_utf8_lossy(&request[..read]).to_lowercase());
                write!(stream, "HTTP/1.1 {head}\r\nconnection: close\r\n\r\n{body}").unwrap();
            }
            asked
        });
        let file = Fetch { url: &url, filename: "mod.jar", ..Default::default() };
        assert_eq!(fetch(&reqwest::Client::new(), file, None).await.unwrap(), b"halfrest");
        let asked = served.join().unwrap();
        assert!(!asked[0].contains("range:") && asked[1].contains("range: bytes=4-"));
    }
}
