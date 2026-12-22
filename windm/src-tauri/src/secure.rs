//! Small secrets kept on disk (a download's browser cookies, owner's §21): encrypted with
//! Windows' own per-user protection (DPAPI, `CryptProtectData`): only this Windows user on
//! this PC can read them back. https://learn.microsoft.com/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata
//! On other systems (development only) the file is written readable only by its owner.

#[cfg(windows)]
pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(&input, windows::core::PCWSTR::null(), None, None, None, 0, &mut out).ok()?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(bytes)
    }
}

#[cfg(windows)]
pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&input, None, None, None, None, 0, &mut out).ok()?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(bytes)
    }
}

#[cfg(target_os = "linux")]
const MAGIC: &[u8; 4] = b"WDM1";

#[cfg(target_os = "linux")]
fn keyring_key(create: bool) -> Option<[u8; 32]> {
    if let Some((_u, bytes)) = crate::credentials::secret_service::load("cookie-key") {
        if bytes.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&bytes);
            return Some(key);
        }
    }
    if !create {
        return None;
    }
    let mut key = [0u8; 32];
    key[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    key[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    crate::credentials::secret_service::store("cookie-key", "WinDM cookie key", "", &key).ok()?;
    Some(key)
}

#[cfg(target_os = "linux")]
pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
    // Encrypt with AES-256-GCM using a key stored in Secret Service; fall back to
    // plaintext (still protected by 0o600 owner-only permissions) if no keyring exists.
    let Some(key) = keyring_key(true) else {
        return Some(data.to_vec());
    };
    let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
    let nonce_uuid = uuid::Uuid::new_v4();
    let raw_nonce = &nonce_uuid.as_bytes()[..12];
    let nonce = Nonce::try_from(raw_nonce).ok()?;
    let ct = cipher.encrypt(&nonce, data).ok()?;
    let mut out = Vec::with_capacity(4 + 12 + ct.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(raw_nonce);
    out.extend_from_slice(&ct);
    Some(out)
}

#[cfg(target_os = "linux")]
pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
    if data.len() > 16 && &data[..4] == MAGIC {
        let key = keyring_key(false)?;
        let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
        let nonce = Nonce::try_from(&data[4..16]).ok()?;
        return cipher.decrypt(&nonce, &data[16..]).ok();
    }
    Some(data.to_vec())
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    Some(data.to_vec())
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    Some(data.to_vec())
}

/// Write a secret to `path` (encrypted on Windows; owner-only permissions elsewhere).
pub fn save(path: &std::path::Path, data: &[u8]) -> Option<()> {
    std::fs::create_dir_all(path.parent()?).ok()?;
    std::fs::write(path, protect(data)?).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).ok()?;
    }
    Some(())
}

pub fn load(path: &std::path::Path) -> Option<Vec<u8>> {
    unprotect(&std::fs::read(path).ok()?)
}
