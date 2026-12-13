//! Keeps the balances in an ESP-IDF "NVS" flash partition. Namespace, keys and
//! types are the ones the Arduino version used (`Preferences`), so balances
//! saved by the C++ firmware carry over, and back.

use esp_nvs::platform::Platform;
use esp_nvs::{Get, Key, Nvs, error::Error};

use crate::bank::{Currency, Store, StoreError};

/// Heap the NVS library needs, in bytes. It uses about 1 KB normally, but up to
/// 28 KB if the partition is full of other data (see tests/heap.rs).
pub const HEAP_SIZE: usize = 32 * 1024;

const NAMESPACE: Key = Key::from_str("bank");
const SELECTED: Key = Key::from_str("sel");

pub struct NvsStore<P: Platform>(Nvs<P>);

impl<P: Platform> NvsStore<P> {
    /// `offset` and `size` of the NVS partition in `flash`, in bytes.
    pub fn new(flash: P, offset: usize, size: usize) -> Result<Self, Error> {
        Nvs::new(offset, size, flash).map(Self)
    }

    pub fn into_inner(self) -> P {
        self.0.into_inner()
    }

    fn load<T>(&mut self, key: &Key) -> Option<T>
    where
        Nvs<P>: Get<T>,
    {
        match self.0.get(&NAMESPACE, key) {
            Ok(value) => Some(value),
            Err(Error::NamespaceNotFound | Error::KeyNotFound) => None,
            Err(e) => {
                log::error!("[bank] reading '{}' failed: {e}", key.as_str());
                None
            }
        }
    }
}

impl<P: Platform> Store for NvsStore<P> {
    fn load_balance(&mut self, currency: Currency) -> Option<i32> {
        self.load(&Key::from_str(currency.name()))
    }

    fn save_balance(&mut self, currency: Currency, cents: i32) -> Result<(), StoreError> {
        let key = Key::from_str(currency.name());
        self.0.set(&NAMESPACE, &key, cents).map_err(|_| StoreError)
    }

    fn load_selected(&mut self) -> Option<u8> {
        self.load(&SELECTED)
    }

    fn save_selected(&mut self, currency: Currency) -> Result<(), StoreError> {
        self.0.set(&NAMESPACE, &SELECTED, currency as u8).map_err(|_| StoreError)
    }
}
