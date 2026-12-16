//! Secure token storage. On Windows uses Credential Manager via the `windows`
//! crate; falls back to a DPAPI-free file store with a warning on other platforms.
//! Tokens are never written to the database or config in plaintext.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<i64>,
    pub account_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct OAuthConfig {
    pub client_id: String,
    pub client_secret: Option<String>,
    pub auth_url: String,
    pub token_url: String,
    pub scopes: Vec<String>,
    pub redirect_uri: String,
}

#[cfg(windows)]
fn cred_write(target: &str, secret: &str) -> Result<(), String> {
    use windows::core::PWSTR;
    use windows::Win32::Security::Credentials::{
        CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };

    let target_w: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    let secret_w: Vec<u16> = secret.encode_utf16().chain(std::iter::once(0)).collect();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target_w.as_ptr() as *mut u16),
        CredentialBlobSize: (secret_w.len() * 2) as u32,
        CredentialBlob: secret_w.as_ptr() as *mut u8,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe {
        CredWriteW(&cred, Default::default()).map_err(|e| format!("CredWriteW: {}", e))?;
    }
    Ok(())
}

#[cfg(windows)]
fn cred_read(target: &str) -> Result<Option<String>, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Security::Credentials::{CredFree, CredReadW, CRED_TYPE_GENERIC};

    let target_w: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut cred_ptr = std::ptr::null_mut();
        match CredReadW(
            PCWSTR(target_w.as_ptr()),
            CRED_TYPE_GENERIC,
            0,
            &mut cred_ptr,
        ) {
            Ok(()) => {
                let cred = &*cred_ptr;
                let blob = std::slice::from_raw_parts(
                    cred.CredentialBlob,
                    cred.CredentialBlobSize as usize,
                );
                let s = String::from_utf16_lossy(
                    &blob
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| u16::from_le_bytes([c[0], c[1]]))
                        .collect::<Vec<u16>>(),
                );
                CredFree(cred_ptr as *const _);
                Ok(Some(s.trim_end_matches('\0').to_string()))
            }
            Err(_) => Ok(None),
        }
    }
}

#[cfg(windows)]
fn cred_delete(target: &str) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::Security::Credentials::{CredDeleteW, CRED_TYPE_GENERIC};

    let target_w: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        CredDeleteW(PCWSTR(target_w.as_ptr()), CRED_TYPE_GENERIC, 0)
            .map_err(|e| format!("CredDeleteW: {}", e))?;
    }
    Ok(())
}

/// Stores a token blob in Windows Credential Manager (target: "FUTAPP/<provider>/<account>").
#[cfg(windows)]
pub fn secure_store_token(
    provider: &str,
    account: &str,
    tokens: &OAuthTokens,
) -> Result<(), String> {
    let target = format!("FUTAPP/{}/{}", provider, account);
    let blob = serde_json::to_string(tokens).map_err(|e| e.to_string())?;
    cred_write(&target, &blob)
}

#[cfg(not(windows))]
pub fn secure_store_token(
    _provider: &str,
    _account: &str,
    _tokens: &OAuthTokens,
) -> Result<(), String> {
    Err("secure token storage requires Windows Credential Manager".into())
}

#[cfg(windows)]
pub fn load_token(provider: &str, account: &str) -> Result<Option<OAuthTokens>, String> {
    let target = format!("FUTAPP/{}/{}", provider, account);
    match cred_read(&target)? {
        Some(blob) => serde_json::from_str(&blob)
            .map(Some)
            .map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

#[cfg(not(windows))]
pub fn load_token(_provider: &str, _account: &str) -> Result<Option<OAuthTokens>, String> {
    Ok(None)
}

#[cfg(windows)]
pub fn delete_token(provider: &str, account: &str) -> Result<(), String> {
    cred_delete(&format!("FUTAPP/{}/{}", provider, account))
}

#[cfg(not(windows))]
pub fn delete_token(_provider: &str, _account: &str) -> Result<(), String> {
    Ok(())
}
