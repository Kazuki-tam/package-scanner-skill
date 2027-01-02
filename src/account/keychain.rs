//! Keeps the login in the keychain of the system: Keychain on macOS, the Credential Manager on
//! Windows, and the Secret Service elsewhere, such as GNOME Keyring and KWallet. There is no file to
//! fall back to, because everything that runs for the person could read it.

/// A single secret: the refresh token.
pub trait Keychain {
    fn read(&self) -> Result<Option<String>, String>;
    fn write(&self, secret: &str) -> Result<(), String>;
    fn delete(&self) -> Result<(), String>;
}

pub struct SystemKeychain;

const SERVICE: &str = "pkscan";
const ACCOUNT: &str = "www.package-scanner.dev";

impl Keychain for SystemKeychain {
    fn read(&self) -> Result<Option<String>, String> {
        system::read(SERVICE)
            .map_err(describe)?
            .map(String::from_utf8)
            .transpose()
            .map_err(|_| describe("the login in it cannot be read"))
    }

    fn write(&self, secret: &str) -> Result<(), String> {
        system::write(SERVICE, secret.as_bytes()).map_err(describe)
    }

    fn delete(&self) -> Result<(), String> {
        system::delete(SERVICE).map_err(describe)
    }
}

fn describe(error: impl std::fmt::Display) -> String {
    format!(
        "pkscan keeps the login in the keychain of the system, which could not be used: {error}"
    )
}

#[cfg(target_os = "macos")]
mod system {
    use security_framework::base::{Error, Result};
    use security_framework::passwords::{
        PasswordOptions, delete_generic_password, generic_password, set_generic_password,
    };

    use super::ACCOUNT;

    /// `errSecItemNotFound`
    const NOT_FOUND: i32 = -25300;

    fn allow_none<T>(result: Result<T>) -> Result<Option<T>> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.code() == NOT_FOUND => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn read(service: &str) -> Result<Option<Vec<u8>>, Error> {
        allow_none(generic_password(PasswordOptions::new_generic_password(
            service, ACCOUNT,
        )))
    }

    pub fn write(service: &str, secret: &[u8]) -> Result<(), Error> {
        set_generic_password(service, ACCOUNT, secret)
    }

    pub fn delete(service: &str) -> Result<(), Error> {
        allow_none(delete_generic_password(service, ACCOUNT)).map(|_| ())
    }
}

#[cfg(windows)]
mod system {
    use std::collections::HashMap;

    use keyring_core::api::CredentialStoreApi;
    use keyring_core::{Entry, Error, Result};
    use windows_native_keyring_store::Store;

    use super::ACCOUNT;

    /// Stays on this computer, also in a domain where others follow the person.
    fn open(service: &str) -> Result<Entry> {
        let options = HashMap::from([("persistence", "Local")]);
        Store::new()?.build(service, ACCOUNT, Some(&options))
    }

    fn allow_none<T>(result: Result<T>) -> Result<Option<T>> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn read(service: &str) -> Result<Option<Vec<u8>>> {
        allow_none(open(service)?.get_secret())
    }

    pub fn write(service: &str, secret: &[u8]) -> Result<()> {
        open(service)?.set_secret(secret)
    }

    pub fn delete(service: &str) -> Result<()> {
        allow_none(open(service)?.delete_credential()).map(|_| ())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod system {
    use std::collections::HashMap;

    use dbus_secret_service::{Collection, EncryptionType, Error, SecretService};

    use super::ACCOUNT;

    /// For the person to unlock the keychain.
    const SECONDS_TO_UNLOCK: u64 = 120;

    /// The secret goes over the bus of the person as it is. Who can listen there can also ask the
    /// keychain for it.
    fn with_keychain<T>(work: impl FnOnce(&Collection) -> Result<T, Error>) -> Result<T, Error> {
        let service = SecretService::connect_with_max_prompt_timeout(
            EncryptionType::Plain,
            SECONDS_TO_UNLOCK,
        )?;
        let collection = service.get_default_collection()?;
        collection.ensure_unlocked()?;
        work(&collection)
    }

    fn attributes(service: &str) -> HashMap<&str, &str> {
        HashMap::from([("service", service), ("username", ACCOUNT)])
    }

    pub fn read(service: &str) -> Result<Option<Vec<u8>>, Error> {
        with_keychain(|keychain| {
            let items = keychain.search_items(attributes(service))?;
            items.first().map(|item| item.get_secret()).transpose()
        })
    }

    pub fn write(service: &str, secret: &[u8]) -> Result<(), Error> {
        with_keychain(|keychain| {
            let label = "pkscan: login to PackageScanner";
            keychain
                .create_item(label, attributes(service), secret, true, "text/plain")
                .map(|_| ())
        })
    }

    pub fn delete(service: &str) -> Result<(), Error> {
        with_keychain(|keychain| {
            let items = keychain.search_items(attributes(service))?;
            items.iter().try_for_each(|item| item.delete())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::system::{delete, read, write};

    /// Only where the keychain is not that of a person, such as in CI.
    #[test]
    fn keeps_a_secret_in_the_keychain_of_the_system() {
        if std::env::var_os("PKSCAN_TEST_KEYCHAIN").is_none() {
            return;
        }
        let service = "pkscan-test";
        delete(service).unwrap();
        assert_eq!(read(service).unwrap(), None);
        write(service, b"first").unwrap();
        write(service, b"second").unwrap();
        assert_eq!(read(service).unwrap().unwrap(), b"second");
        delete(service).unwrap();
        assert_eq!(read(service).unwrap(), None);
    }
}
