//! Secret storage for the YouTube OAuth credential (`TC-KRX-034`).
#![allow(unsafe_code)]
//!
//! [`WindowsCredentialStore`] reads and writes Windows Credential Manager entries exactly the way
//! Python `keyring` (`WinVaultKeyring`) does, so Keryx reuses the token that the old SermonProcessor
//! stored under service `SermonProcessor` / key `youtube_oauth_token`:
//!
//! - read: target `<service>` when its `UserName == <key>`, otherwise target `<key>@<service>`;
//! - write: the existing `<service>` entry is first re-saved under `<existing user>@<service>`,
//!   then the new secret is stored at target `<service>` (UTF-16LE blob, enterprise persistence).
//!
//! Secret values are never logged, formatted or returned in error messages.

use crate::error::KeryxError;
use std::sync::Mutex;

/// Storage for a single secret string.
pub trait CredentialStore: Send + Sync {
    /// Reads the secret; `Ok(None)` when no entry exists.
    fn read_secret(&self) -> Result<Option<String>, KeryxError>;
    /// Writes (replaces) the secret.
    fn write_secret(&self, secret: &str) -> Result<(), KeryxError>;
    /// Human-readable, secret-free description of the storage location.
    fn describe(&self) -> String;
}

/// Python-keyring compatible Windows Credential Manager store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsCredentialStore {
    service: String,
    key: String,
}

impl WindowsCredentialStore {
    /// Creates a store for keyring `service` and account `key`.
    pub fn new(service: &str, key: &str) -> Self {
        Self {
            service: service.to_string(),
            key: key.to_string(),
        }
    }

    /// Generic-credential target names in Python `keyring` lookup order.
    pub fn lookup_targets(&self) -> [String; 2] {
        [self.service.clone(), self.compound_target(&self.key)]
    }

    fn compound_target(&self, user: &str) -> String {
        format!("{user}@{}", self.service)
    }
}

impl CredentialStore for WindowsCredentialStore {
    fn read_secret(&self) -> Result<Option<String>, KeryxError> {
        let [primary, compound] = self.lookup_targets();
        if let Some((user, secret)) = win::read(&primary)? {
            if user == self.key {
                return Ok(Some(secret));
            }
        }
        Ok(win::read(&compound)?.map(|(_, secret)| secret))
    }

    fn write_secret(&self, secret: &str) -> Result<(), KeryxError> {
        if let Some((existing_user, existing_secret)) = win::read(&self.service)? {
            let target = self.compound_target(&existing_user);
            win::write(&target, &existing_user, &existing_secret)?;
        }
        win::write(&self.service, &self.key, secret)
    }

    fn describe(&self) -> String {
        format!(
            "Windows Credential Manager ({} / {})",
            self.service, self.key
        )
    }
}

/// In-memory store for tests and dry runs.
#[derive(Default)]
pub struct MemoryCredentialStore {
    secret: Mutex<Option<String>>,
    writes: Mutex<usize>,
}

impl MemoryCredentialStore {
    /// Creates a store holding `secret`.
    pub fn new(secret: Option<String>) -> Self {
        Self {
            secret: Mutex::new(secret),
            writes: Mutex::new(0),
        }
    }

    /// Number of `write_secret` calls so far.
    pub fn write_count(&self) -> usize {
        self.writes.lock().map(|w| *w).unwrap_or_default()
    }
}

impl CredentialStore for MemoryCredentialStore {
    fn read_secret(&self) -> Result<Option<String>, KeryxError> {
        Ok(self.secret.lock().ok().and_then(|s| s.clone()))
    }

    fn write_secret(&self, secret: &str) -> Result<(), KeryxError> {
        if let Ok(mut s) = self.secret.lock() {
            *s = Some(secret.to_string());
        }
        if let Ok(mut w) = self.writes.lock() {
            *w += 1;
        }
        Ok(())
    }

    fn describe(&self) -> String {
        "in-memory credential store".to_string()
    }
}

#[cfg(windows)]
mod win {
    use crate::error::KeryxError;
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_FOUND};
    use windows_sys::Win32::Security::Credentials::{
        CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_ENTERPRISE, CRED_TYPE_GENERIC,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn from_wide_ptr(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }

    /// Reads `(user_name, secret)` of a generic credential.
    pub fn read(target: &str) -> Result<Option<(String, String)>, KeryxError> {
        let target_w = wide(target);
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: valid NUL-terminated target, out-pointer freed with CredFree below.
        let ok = unsafe { CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) };
        if ok == 0 {
            // SAFETY: plain FFI call without arguments.
            let err = unsafe { GetLastError() };
            if err == ERROR_NOT_FOUND {
                return Ok(None);
            }
            return Err(KeryxError::YouTube(format!(
                "Credential Manager lezen mislukt voor `{target}` (Win32 fout {err})"
            )));
        }
        // SAFETY: CredReadW succeeded, so `cred` points to a valid CREDENTIALW.
        let result = unsafe {
            let c = &*cred;
            let user = from_wide_ptr(c.UserName);
            let units = c.CredentialBlobSize as usize / std::mem::size_of::<u16>();
            let blob = std::slice::from_raw_parts(c.CredentialBlob as *const u16, units);
            let secret = String::from_utf16(blob).map_err(|_| {
                KeryxError::YouTube(format!("Credential `{target}` is geen geldige UTF-16"))
            });
            CredFree(cred as *const std::ffi::c_void);
            secret.map(|s| (user, s))
        };
        result.map(Some)
    }

    /// Writes a generic credential with a UTF-16LE blob (Python keyring format).
    pub fn write(target: &str, user: &str, secret: &str) -> Result<(), KeryxError> {
        let mut target_w = wide(target);
        let mut user_w = wide(user);
        let mut comment_w = wide("Stored by Keryx (python-keyring compatible)");
        let mut blob: Vec<u8> = secret.encode_utf16().flat_map(u16::to_le_bytes).collect();
        // SAFETY: zero-initialised POD struct; all pointers below outlive the CredWriteW call.
        let mut cred: CREDENTIALW = unsafe { std::mem::zeroed() };
        cred.Type = CRED_TYPE_GENERIC;
        cred.TargetName = target_w.as_mut_ptr();
        cred.UserName = user_w.as_mut_ptr();
        cred.Comment = comment_w.as_mut_ptr();
        cred.CredentialBlobSize = blob.len() as u32;
        cred.CredentialBlob = blob.as_mut_ptr();
        cred.Persist = CRED_PERSIST_ENTERPRISE;
        // SAFETY: `cred` is fully initialised and valid for the duration of the call.
        let ok = unsafe { CredWriteW(&cred, 0) };
        if ok == 0 {
            // SAFETY: plain FFI call without arguments.
            let err = unsafe { GetLastError() };
            return Err(KeryxError::YouTube(format!(
                "Credential Manager schrijven mislukt voor `{target}` (Win32 fout {err})"
            )));
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod win {
    use crate::error::KeryxError;

    pub fn read(_target: &str) -> Result<Option<(String, String)>, KeryxError> {
        Err(KeryxError::YouTube(
            "Windows Credential Manager is alleen beschikbaar op Windows".to_string(),
        ))
    }

    pub fn write(_target: &str, _user: &str, _secret: &str) -> Result<(), KeryxError> {
        read(_target).map(|_| ())
    }
}
