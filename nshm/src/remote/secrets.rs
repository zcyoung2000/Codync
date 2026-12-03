//! Credential storage. The macOS implementation uses a separate NSH Keychain service;
//! tests inject MemorySecrets and never open the user's keychain. No plaintext fallback.

use anyhow::Result;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Mutex;
use zeroize::Zeroizing;

/// Debug output is always redacted. Expose only at the network/storage boundary.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(Zeroizing::new(value.into()))
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}
impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

pub trait SecretStore: Send + Sync {
    fn get(&self, name: &str) -> Result<Option<Secret>>;
    fn put(&self, name: &str, value: &Secret) -> Result<()>;
    fn delete(&self, name: &str) -> Result<()>;
}

/// Ephemeral store for tests or an explicitly non-persistent session.
#[derive(Default)]
pub struct MemorySecrets(Mutex<BTreeMap<String, Secret>>);
impl SecretStore for MemorySecrets {
    fn get(&self, name: &str) -> Result<Option<Secret>> {
        Ok(self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("secret store unavailable"))?
            .get(name)
            .cloned())
    }
    fn put(&self, name: &str, value: &Secret) -> Result<()> {
        self.0
            .lock()
            .map_err(|_| anyhow::anyhow!("secret store unavailable"))?
            .insert(name.into(), value.clone());
        Ok(())
    }
    fn delete(&self, name: &str) -> Result<()> {
        self.0
            .lock()
            .map_err(|_| anyhow::anyhow!("secret store unavailable"))?
            .remove(name);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
pub struct MacKeychain;
#[cfg(target_os = "macos")]
impl MacKeychain {
    const SERVICE: &'static str = "dev.codync.desktop.nsh.accounts.v1";
}
#[cfg(target_os = "macos")]
impl SecretStore for MacKeychain {
    fn get(&self, name: &str) -> Result<Option<Secret>> {
        match security_framework::passwords::get_generic_password(Self::SERVICE, name) {
            Ok(raw) => {
                let raw = Zeroizing::new(raw);
                Ok(Some(Secret::new(std::str::from_utf8(&raw)?.to_owned())))
            }
            Err(error) if error.code() == -25300 => Ok(None), // errSecItemNotFound
            Err(_) => anyhow::bail!("NSH Keychain read failed"),
        }
    }
    fn put(&self, name: &str, value: &Secret) -> Result<()> {
        security_framework::passwords::set_generic_password(
            Self::SERVICE,
            name,
            value.expose().as_bytes(),
        )
        .map_err(|_| anyhow::anyhow!("NSH Keychain write failed"))
    }
    fn delete(&self, name: &str) -> Result<()> {
        match security_framework::passwords::delete_generic_password(Self::SERVICE, name) {
            Ok(()) => Ok(()),
            Err(error) if error.code() == -25300 => Ok(()),
            Err(_) => anyhow::bail!("NSH Keychain delete failed"),
        }
    }
}
