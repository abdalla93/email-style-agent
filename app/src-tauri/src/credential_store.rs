//! Credential storage seam for Provider keys and Network Source credentials.
//!
//! Secrets live only in Windows Credential Manager (generic credentials,
//! current-user local-machine persist scope), keyed by a stable target name:
//! the NVIDIA NIM fallback uses [`NIM_CREDENTIAL_TARGET`], and each Network
//! Source uses [`source_credential_target`] (`email-style-agent/source/<id>`).
//! Secrets are never written to app settings, the Workspace, logs, Tauri
//! outcomes, or error values. Headless tests inject
//! [`InMemoryCredentialStore`].

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Mutex;

/// Target name of the NVIDIA NIM API key in Windows Credential Manager.
pub const NIM_CREDENTIAL_TARGET: &str = "email-style-agent/nvidia-nim-api-key";

/// Prefix for per-Source secret targets in Windows Credential Manager.
pub const SOURCE_CREDENTIAL_TARGET_PREFIX: &str = "email-style-agent/source/";

/// Human-readable storage label reported to Settings (never the secret itself).
pub const CREDENTIAL_STORAGE_LABEL: &str = "Windows Credential Manager";

/// Windows Credential Manager target name for one Network Source's secret.
pub fn source_credential_target(source_id: &str) -> String {
    format!("{SOURCE_CREDENTIAL_TARGET_PREFIX}{source_id}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialError(pub String);

impl fmt::Display for CredentialError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for CredentialError {}

/// The seam tests use to stand in for Windows Credential Manager.
///
/// Operations are keyed by a stable target name so the NIM API key and each
/// Network Source credential have independent entries. Implementations must
/// never include the secret in error values.
pub trait CredentialStore: Send + Sync {
    fn save(&self, target: &str, secret: &str) -> Result<(), CredentialError>;
    fn load(&self, target: &str) -> Result<Option<String>, CredentialError>;
    fn delete(&self, target: &str) -> Result<(), CredentialError>;
}

/// In-memory test double for headless workflow tests.
#[derive(Default)]
pub struct InMemoryCredentialStore {
    secrets: Mutex<BTreeMap<String, String>>,
}

impl InMemoryCredentialStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seed the NVIDIA NIM target (compatibility helper for Provider tests).
    pub fn with_secret(secret: impl Into<String>) -> Self {
        Self::with_target_secret(NIM_CREDENTIAL_TARGET, secret)
    }

    /// Seed an arbitrary target.
    pub fn with_target_secret(target: impl Into<String>, secret: impl Into<String>) -> Self {
        let store = Self::new();
        store
            .secrets
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(target.into(), secret.into());
        store
    }

    /// Seed one Network Source's credential under its Credential Manager target.
    pub fn with_source_secret(source_id: &str, secret: impl Into<String>) -> Self {
        Self::with_target_secret(source_credential_target(source_id), secret)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, String>> {
        self.secrets.lock().unwrap_or_else(|err| err.into_inner())
    }
}

impl CredentialStore for InMemoryCredentialStore {
    fn save(&self, target: &str, secret: &str) -> Result<(), CredentialError> {
        self.lock().insert(target.to_string(), secret.to_string());
        Ok(())
    }

    fn load(&self, target: &str) -> Result<Option<String>, CredentialError> {
        Ok(self.lock().get(target).cloned())
    }

    fn delete(&self, target: &str) -> Result<(), CredentialError> {
        self.lock().remove(target);
        Ok(())
    }
}

/// Real Windows Credential Manager implementation.
#[cfg(windows)]
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsCredentialStore;

#[cfg(windows)]
impl WindowsCredentialStore {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(windows)]
mod wincred {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use super::{CREDENTIAL_STORAGE_LABEL, CredentialError};

    type Dword = u32;
    type Bool = i32;
    type LpWstr = *mut u16;

    const CRED_TYPE_GENERIC: Dword = 1;
    const CRED_PERSIST_LOCAL_MACHINE: Dword = 2;
    const ERROR_NOT_FOUND: i32 = 1168;

    #[repr(C)]
    #[allow(dead_code)]
    struct FileTime {
        low_date_time: Dword,
        high_date_time: Dword,
    }

    #[repr(C)]
    #[allow(dead_code)]
    struct CredentialW {
        flags: Dword,
        type_: Dword,
        target_name: LpWstr,
        comment: LpWstr,
        last_written: FileTime,
        credential_blob_size: Dword,
        credential_blob: *mut u8,
        persist: Dword,
        attribute_count: Dword,
        attributes: *mut c_void,
        target_alias: LpWstr,
        user_name: LpWstr,
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        #[link_name = "CredWriteW"]
        fn cred_write_w(credential: *const CredentialW, flags: Dword) -> Bool;
        #[link_name = "CredReadW"]
        fn cred_read_w(
            target_name: *const u16,
            type_: Dword,
            flags: Dword,
            credential: *mut *mut CredentialW,
        ) -> Bool;
        #[link_name = "CredDeleteW"]
        fn cred_delete_w(target_name: *const u16, type_: Dword, flags: Dword) -> Bool;
        #[link_name = "CredFree"]
        fn cred_free(buffer: *mut c_void);
    }

    fn wide(value: &str) -> Vec<u16> {
        std::ffi::OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn last_error(context: &str) -> CredentialError {
        let error = std::io::Error::last_os_error();
        CredentialError(format!("{context} ({CREDENTIAL_STORAGE_LABEL}): {error}"))
    }

    pub(super) fn save(target: &str, secret: &str) -> Result<(), CredentialError> {
        if secret.is_empty() {
            return Err(CredentialError(
                "The credential is empty and was not saved.".to_string(),
            ));
        }
        let target_wide = wide(target);
        let mut blob = secret.as_bytes().to_vec();
        let credential = CredentialW {
            flags: 0,
            type_: CRED_TYPE_GENERIC,
            target_name: target_wide.as_ptr() as LpWstr,
            comment: ptr::null_mut(),
            last_written: FileTime {
                low_date_time: 0,
                high_date_time: 0,
            },
            credential_blob_size: blob.len() as Dword,
            credential_blob: blob.as_mut_ptr(),
            persist: CRED_PERSIST_LOCAL_MACHINE,
            attribute_count: 0,
            attributes: ptr::null_mut(),
            target_alias: ptr::null_mut(),
            user_name: ptr::null_mut(),
        };
        let ok = unsafe { cred_write_w(&credential, 0) };
        blob.fill(0);
        if ok == 0 {
            return Err(last_error("Windows could not save the credential"));
        }
        Ok(())
    }

    pub(super) fn load(target: &str) -> Result<Option<String>, CredentialError> {
        let target_wide = wide(target);
        let mut credential_ptr: *mut CredentialW = ptr::null_mut();
        let ok = unsafe {
            cred_read_w(
                target_wide.as_ptr(),
                CRED_TYPE_GENERIC,
                0,
                &mut credential_ptr,
            )
        };
        if ok == 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_NOT_FOUND) {
                return Ok(None);
            }
            return Err(last_error("Windows could not read the credential"));
        }
        if credential_ptr.is_null() {
            return Ok(None);
        }
        let result = unsafe {
            let credential = &*credential_ptr;
            let size = credential.credential_blob_size as usize;
            if size == 0 || credential.credential_blob.is_null() {
                Ok(None)
            } else {
                let bytes = std::slice::from_raw_parts(credential.credential_blob, size).to_vec();
                match String::from_utf8(bytes) {
                    Ok(secret) => Ok(Some(secret)),
                    Err(_) => Err(CredentialError(
                        "The stored credential could not be decoded. Replace it and try again."
                            .to_string(),
                    )),
                }
            }
        };
        unsafe { cred_free(credential_ptr as *mut c_void) };
        result
    }

    pub(super) fn delete(target: &str) -> Result<(), CredentialError> {
        let target_wide = wide(target);
        let ok = unsafe { cred_delete_w(target_wide.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok == 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_NOT_FOUND) {
                return Ok(());
            }
            return Err(last_error("Windows could not remove the credential"));
        }
        Ok(())
    }
}

#[cfg(windows)]
impl CredentialStore for WindowsCredentialStore {
    fn save(&self, target: &str, secret: &str) -> Result<(), CredentialError> {
        wincred::save(target, secret)
    }

    fn load(&self, target: &str) -> Result<Option<String>, CredentialError> {
        wincred::load(target)
    }

    fn delete(&self, target: &str) -> Result<(), CredentialError> {
        wincred::delete(target)
    }
}

/// Non-Windows stub so the crate still compiles for tooling on other hosts.
#[cfg(not(windows))]
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsCredentialStore;

#[cfg(not(windows))]
impl WindowsCredentialStore {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(not(windows))]
impl CredentialStore for WindowsCredentialStore {
    fn save(&self, _target: &str, _secret: &str) -> Result<(), CredentialError> {
        Err(CredentialError(
            "Windows Credential Manager is only available on Windows.".to_string(),
        ))
    }

    fn load(&self, _target: &str) -> Result<Option<String>, CredentialError> {
        Err(CredentialError(
            "Windows Credential Manager is only available on Windows.".to_string(),
        ))
    }

    fn delete(&self, _target: &str) -> Result<(), CredentialError> {
        Err(CredentialError(
            "Windows Credential Manager is only available on Windows.".to_string(),
        ))
    }
}
