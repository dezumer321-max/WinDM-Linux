//! The proxy's user name and password in Windows' own password store (Credential Manager), owner's choice
//! (Round H, 2026-11-30): never in settings.json. One generic credential, "WinDM proxy", for this Windows user.

#[cfg(any(windows, target_os = "linux"))]
const TARGET: &str = "WinDM proxy";

#[cfg(windows)]
mod imp {
    use super::TARGET;
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC};

    pub fn save(user: &str, password: &str) -> Result<(), String> {
        let target = HSTRING::from(TARGET);
        let mut user_w: Vec<u16> = user.encode_utf16().chain(Some(0)).collect();
        let mut blob: Vec<u8> = password.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_ptr() as *mut u16),
            UserName: PWSTR(user_w.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: every pointer in `cred` points into buffers that live until this call returns.
        let r = unsafe { CredWriteW(&cred, 0) };
        blob.iter_mut().for_each(|b| *b = 0);
        r.map_err(|e| format!("Windows couldn't save it: {e}"))
    }

    pub fn load() -> Option<(String, String)> {
        let target = HSTRING::from(TARGET);
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: CredReadW fills `p` with a buffer Windows owns; it is read, then freed with CredFree.
        unsafe {
            CredReadW(&target, CRED_TYPE_GENERIC, None, &mut p).ok()?;
            let c = &*p;
            let user = if c.UserName.is_null() { String::new() } else { c.UserName.to_string().unwrap_or_default() };
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
            let units: Vec<u16> = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
            let password = String::from_utf16_lossy(&units);
            CredFree(p as *const _);
            Some((user, password))
        }
    }

    pub fn delete() {
        let target = HSTRING::from(TARGET);
        // SAFETY: plain call with a NUL-terminated name.
        let _ = unsafe { CredDeleteW(&target, CRED_TYPE_GENERIC, None) };
    }
}

#[cfg(target_os = "linux")]
pub(crate) mod secret_service {
    use std::collections::HashMap;
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{ObjectPath, OwnedObjectPath, Value};

    const BUS: &str = "org.freedesktop.secrets";
    const SERVICE_PATH: &str = "/org/freedesktop/secrets";
    const DEFAULT_COLL: &str = "/org/freedesktop/secrets/aliases/default";
    const SERVICE_IFACE: &str = "org.freedesktop.Secret.Service";
    const COLL_IFACE: &str = "org.freedesktop.Secret.Collection";
    const ITEM_IFACE: &str = "org.freedesktop.Secret.Item";

    type SecretStruct = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

    fn open_session(conn: &Connection) -> Option<OwnedObjectPath> {
        let svc = Proxy::new(conn, BUS, SERVICE_PATH, SERVICE_IFACE).ok()?;
        let (_out, session): (zbus::zvariant::OwnedValue, OwnedObjectPath) =
            svc.call("OpenSession", &("plain", Value::from(""))).ok()?;
        Some(session)
    }

    fn search(conn: &Connection, app_key: &str) -> Vec<OwnedObjectPath> {
        let Ok(svc) = Proxy::new(conn, BUS, SERVICE_PATH, SERVICE_IFACE) else { return Vec::new() };
        let mut attrs = HashMap::new();
        attrs.insert("application", "app.windm.desktop");
        attrs.insert("key", app_key);
        let Ok((unlocked, locked)): Result<(Vec<OwnedObjectPath>, Vec<OwnedObjectPath>), _> =
            svc.call("SearchItems", &(attrs,))
        else {
            return Vec::new();
        };
        let mut all = unlocked;
        if !locked.is_empty() {
            let paths: Vec<ObjectPath<'_>> = locked.iter().map(|p| p.as_ref()).collect();
            if let Ok((now_unlocked, _prompt)) = svc.call::<_, _, (Vec<OwnedObjectPath>, OwnedObjectPath)>("Unlock", &(paths,)) {
                all.extend(now_unlocked);
            }
        }
        all
    }

    pub fn store(app_key: &str, label: &str, user: &str, secret: &[u8]) -> Result<(), String> {
        let conn = Connection::session().map_err(|e| format!("Couldn't connect to session keyring: {e}"))?;
        let session = open_session(&conn).ok_or("No Secret Service keyring is available in this session")?;
        let coll = Proxy::new(&conn, BUS, DEFAULT_COLL, COLL_IFACE).map_err(|e| e.to_string())?;
        let mut attrs = HashMap::new();
        attrs.insert("application", "app.windm.desktop");
        attrs.insert("key", app_key);
        if !user.is_empty() {
            attrs.insert("user", user);
        }
        let mut props: HashMap<&str, Value<'_>> = HashMap::new();
        props.insert("org.freedesktop.Secret.Item.Label", Value::from(label));
        props.insert("org.freedesktop.Secret.Item.Attributes", Value::from(attrs));
        let payload: SecretStruct = (session, Vec::new(), secret.to_vec(), "application/octet-stream".to_string());
        coll.call::<_, _, (OwnedObjectPath, OwnedObjectPath)>("CreateItem", &(props, payload, true))
            .map_err(|e| format!("Couldn't save in system keyring: {e}"))?;
        Ok(())
    }

    pub fn load(app_key: &str) -> Option<(String, Vec<u8>)> {
        let conn = Connection::session().ok()?;
        let session = open_session(&conn)?;
        let item_path = search(&conn, app_key).into_iter().next()?;
        let item = Proxy::new(&conn, BUS, item_path, ITEM_IFACE).ok()?;
        let user = item
            .get_property::<HashMap<String, String>>("Attributes")
            .ok()
            .and_then(|m| m.get("user").cloned())
            .unwrap_or_default();
        let (_s, _p, value, _ct): SecretStruct = item.call("GetSecret", &(session,)).ok()?;
        Some((user, value))
    }

    pub fn remove(app_key: &str) {
        let Ok(conn) = Connection::session() else { return };
        for item_path in search(&conn, app_key) {
            if let Ok(item) = Proxy::new(&conn, BUS, item_path, ITEM_IFACE) {
                let _ = item.call::<_, _, OwnedObjectPath>("Delete", &());
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::{secret_service, TARGET};

    pub fn save(user: &str, password: &str) -> Result<(), String> {
        secret_service::store("proxy", TARGET, user, password.as_bytes())
    }

    pub fn load() -> Option<(String, String)> {
        let (user, bytes) = secret_service::load("proxy")?;
        Some((user, String::from_utf8(bytes).ok()?))
    }

    pub fn delete() {
        secret_service::remove("proxy");
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    pub fn save(_: &str, _: &str) -> Result<(), String> {
        Err("Saving proxy passwords in the system keyring isn't supported on this platform yet".into())
    }
    pub fn load() -> Option<(String, String)> {
        None
    }
    pub fn delete() {}
}

/// Saves the proxy login; an empty user name removes it.
pub fn save_proxy_login(user: &str, password: &str) -> Result<(), String> {
    if user.trim().is_empty() {
        imp::delete();
        return Ok(());
    }
    imp::save(user.trim(), password)
}

pub fn proxy_login() -> Option<(String, String)> {
    imp::load().filter(|(u, _)| !u.is_empty())
}
