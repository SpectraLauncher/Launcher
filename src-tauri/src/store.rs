use serde::de::DeserializeOwned;
use serde::Serialize;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use crate::error::{AppError, AppResult};

static PRIVATE_STORE: Mutex<()> = Mutex::new(());

pub fn read_json<T: DeserializeOwned>(path: &Path) -> AppResult<Option<T>> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("parse {}: {e}", path.display()))?;
    Ok(Some(value))
}

/// Reads a file written by [`write_json_private`].
///
/// Older JSON files are migrated after their credentials have been read.
pub fn read_json_private<T: DeserializeOwned + Serialize>(
    path: &Path,
    has_credentials: impl FnOnce(&T) -> bool,
) -> AppResult<Option<T>> {
    let _guard = PRIVATE_STORE.lock().map_err(|_| "credential store is unavailable")?;
    let Some(bytes) = read_optional(path)? else { return Ok(None) };

    if looks_like_json(&bytes) {
        let value: T = serde_json::from_slice(&bytes)
            .map_err(|e| format!("parse {}: {e}", path.display()))?;
        if has_credentials(&value) {
            write_private(path, &value, true)?;
        }
        return Ok(Some(value));
    }

    let plain = unseal(path, &bytes)
        .map_err(|e| format!("decrypt {}: {e}", path.display()))?;
    let value = serde_json::from_slice(&plain)
        .map_err(|e| format!("parse {}: {e}", path.display()))?;
    Ok(Some(value))
}

fn read_optional(path: &Path) -> AppResult<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("read {}: {e}", path.display()).into()),
    }
}

fn looks_like_json(bytes: &[u8]) -> bool {
    bytes.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'{')
}

#[cfg(windows)]
mod dpapi {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 }
    }

    // SAFETY: `out` is filled by the call above; Windows allocated pbData with
    // LocalAlloc, so it is copied out and freed here.
    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        if out.pbData.is_null() {
            return Vec::new();
        }
        let copied = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        copied
    }

    pub fn seal(plain: &[u8]) -> Result<Vec<u8>, String> {
        let input = blob(plain);
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
                .map_err(|e| format!("CryptProtectData: {e}"))?;
            Ok(take(out))
        }
    }

    pub fn unseal(sealed: &[u8]) -> Result<Vec<u8>, String> {
        let input = blob(sealed);
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
                .map_err(|e| format!("CryptUnprotectData: {e}"))?;
            Ok(take(out))
        }
    }
}

#[cfg(windows)]
fn unseal(_path: &Path, sealed: &[u8]) -> AppResult<Vec<u8>> {
    dpapi::unseal(sealed).map_err(Into::into)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
const KEYRING_MARKER: &[u8] = b"spectra-keyring-v1\n";

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn credential_entry(path: &Path) -> AppResult<keyring::Entry> {
    use sha2::{Digest, Sha256};

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let directory = parent.canonicalize().map_err(|e| format!("resolve {}: {e}", parent.display()))?;
    let name = path.file_name().ok_or("missing credentials filename")?;
    let identity = directory.join(name);
    let id = format!("{:x}", Sha256::digest(identity.as_os_str().as_encoded_bytes()));
    keyring::Entry::new("app.usespectra.launcher", &id)
        .map_err(|e| format!("open the system credential store: {e}").into())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn unseal(path: &Path, bytes: &[u8]) -> AppResult<Vec<u8>> {
    if bytes != KEYRING_MARKER {
        return Err("unrecognized credential file".into());
    }
    credential_entry(path)?.get_secret()
        .map_err(|e| format!("read from the system credential store: {e}").into())
}

/// The system credential store files a secret under the path it belongs to, so a file
/// copied to another folder needs one of its own.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn copy_private(from: &Path, to: &Path) -> AppResult<()> {
    let _guard = PRIVATE_STORE.lock().map_err(|_| "credential store is unavailable")?;
    let Some(bytes) = read_optional(from)?.filter(|bytes| bytes == KEYRING_MARKER) else { return Ok(()) };
    credential_entry(to)?.set_secret(&unseal(from, &bytes)?)
        .map_err(|e| format!("save to the system credential store: {e}").into())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn forget_private(path: &Path) {
    if path.is_file() {
        if let Ok(entry) = credential_entry(path) { let _ = entry.delete_credential(); }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn copy_private(_from: &Path, _to: &Path) -> AppResult<()> { Ok(()) }

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn forget_private(_path: &Path) {}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn unseal(_path: &Path, _bytes: &[u8]) -> AppResult<Vec<u8>> {
    Err("system credential storage is unavailable on this platform".into())
}

/// Stores credentials in DPAPI or in the platform's credential store.
pub fn write_json_private<T: Serialize>(path: &Path, value: &T, has_credentials: bool) -> AppResult<()> {
    let _guard = PRIVATE_STORE.lock().map_err(|_| "credential store is unavailable")?;
    write_private(path, value, has_credentials)
}

fn write_private<T: Serialize>(path: &Path, value: &T, has_credentials: bool) -> AppResult<()> {
    let json = serde_json::to_vec_pretty(value).map_err(|e| format!("serialize: {e}"))?;
    persist_private(path, json, has_credentials)
}

#[cfg(windows)]
fn persist_private(path: &Path, json: Vec<u8>, _has_credentials: bool) -> AppResult<()> {
    write_bytes(path, dpapi::seal(&json)?)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn persist_private(path: &Path, json: Vec<u8>, has_credentials: bool) -> AppResult<()> {
    let in_keyring = read_optional(path)?.as_deref() == Some(KEYRING_MARKER);
    if !has_credentials && !in_keyring {
        return write_bytes(path, json);
    }

    ensure_parent(path)?;
    credential_entry(path)?.set_secret(&json)
        .map_err(|e| format!("save to the system credential store: {e}"))?;
    if in_keyring {
        return Ok(());
    }
    // Replace the legacy file only once the credential store has accepted the data.
    write_bytes(path, KEYRING_MARKER.to_vec())
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn persist_private(path: &Path, json: Vec<u8>, has_credentials: bool) -> AppResult<()> {
    if has_credentials {
        return Err("system credential storage is unavailable on this platform".into());
    }
    write_bytes(path, json)
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
    let json = serde_json::to_vec_pretty(value).map_err(|e| format!("serialize: {e}"))?;
    write_bytes(path, json)
}

fn ensure_parent(path: &Path) -> AppResult<&Path> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    Ok(parent)
}

fn write_bytes(path: &Path, bytes: Vec<u8>) -> AppResult<()> {
    let parent = ensure_parent(path)?;
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = parent.join(format!(".{file_name}.{}.tmp", uuid::Uuid::new_v4()));

    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp).map_err(|e| format!("create {}: {e}", tmp.display()))?;
    let written = file.write_all(&bytes);
    drop(file);
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("write {}: {e}", tmp.display()).into());
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(AppError::new("io", format!("rename {} -> {}: {e}", tmp.display(), path.display())));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::looks_like_json;

    #[test]
    fn plaintext_and_sealed_files_are_told_apart() {
        assert!(looks_like_json(b"{\"token\":\"x\"}"));
        assert!(looks_like_json(b"\n  {\n  \"accounts\": []\n}"));

        // DPAPI output starts with its own header, never with `{`.
        assert!(!looks_like_json(&[0x01, 0x00, 0x00, 0x00, 0xd0, 0x8c, 0x9d, 0xdf]));
        assert!(!looks_like_json(b""));
        assert!(!looks_like_json(b"[1,2,3]"));
    }

    #[cfg(windows)]
    #[test]
    fn legacy_credentials_are_replaced_with_a_dpapi_file() {
        let path = std::env::temp_dir().join(format!("spectra-test-{}.json", uuid::Uuid::new_v4()));
        let value = serde_json::json!({ "token": "test-token" });
        super::write_json(&path, &value).unwrap();
        let migrated = super::read_json_private::<serde_json::Value>(&path, |_| true).unwrap();
        let sealed = std::fs::read(&path).unwrap();
        let reopened = super::read_json_private::<serde_json::Value>(&path, |_| true).unwrap();
        std::fs::remove_file(&path).unwrap();

        assert_eq!(migrated.as_ref(), Some(&value));
        assert_eq!(reopened, migrated);
        assert!(!looks_like_json(&sealed));
    }
}
