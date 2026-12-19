//! Long-term device identity: a random device ID plus a static X25519 key pair.
//!
//! Persist `Identity::to_bytes()` in platform-protected storage (Windows DPAPI,
//! Android Keystore-wrapped file). It never leaves the device.

use std::fmt;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::session::SESSION_PATTERN;
use crate::util::{random_bytes, to_key};
use crate::{Error, Result};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DeviceId(pub [u8; 16]);

impl DeviceId {
    pub fn random() -> Result<Self> {
        Ok(Self(random_bytes()?))
    }
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }
    pub fn from_hex(s: &str) -> Result<Self> {
        let v = hex::decode(s).map_err(|_| Error::Protocol("bad device id"))?;
        Ok(Self(v.try_into().map_err(|_| Error::Protocol("bad device id"))?))
    }
}

impl fmt::Debug for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DeviceId({})", &self.to_hex()[..8])
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Platform {
    Android,
    Windows,
    Other,
}

/// Public, shareable description of a device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: DeviceId,
    pub name: String,
    pub platform: Platform,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Identity {
    pub info: DeviceInfo,
    public_key: [u8; 32],
    secret_key: Zeroizing<[u8; 32]>,
}

impl Identity {
    pub fn generate(name: impl Into<String>, platform: Platform) -> Result<Self> {
        let kp = snow::Builder::new(SESSION_PATTERN.parse()?).generate_keypair()?;
        let secret = Zeroizing::new(to_key(&kp.private)?);
        Ok(Self {
            info: DeviceInfo { id: DeviceId::random()?, name: name.into(), platform },
            public_key: to_key(&kp.public)?,
            secret_key: secret,
        })
    }

    pub fn id(&self) -> DeviceId {
        self.info.id
    }

    pub fn public_key(&self) -> &[u8; 32] {
        &self.public_key
    }

    pub(crate) fn secret_key(&self) -> &[u8; 32] {
        &self.secret_key
    }

    /// Serialize for storage. The output contains the private key.
    pub fn to_bytes(&self) -> Result<Zeroizing<Vec<u8>>> {
        Ok(Zeroizing::new(postcard::to_allocvec(self)?))
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Ok(postcard::from_bytes(bytes)?)
    }
}

impl fmt::Debug for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Identity")
            .field("info", &self.info)
            .field("public_key", &hex::encode(self.public_key))
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_roundtrip() {
        let id = Identity::generate("PC", Platform::Windows).unwrap();
        let back = Identity::from_bytes(&id.to_bytes().unwrap()).unwrap();
        assert_eq!(back.info, id.info);
        assert_eq!(back.public_key(), id.public_key());
        assert_eq!(back.secret_key(), id.secret_key());
        assert!(!format!("{id:?}").contains(&hex::encode(id.secret_key())));
    }

    #[test]
    fn device_id_hex() {
        let d = DeviceId::random().unwrap();
        assert_eq!(DeviceId::from_hex(&d.to_hex()).unwrap(), d);
    }
}
