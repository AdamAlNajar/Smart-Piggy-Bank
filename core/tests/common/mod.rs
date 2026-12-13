#![allow(dead_code)] // not every test file uses everything

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Once;

use smart_atm_core::bank::{Store, StoreError};
use smart_atm_core::{Currency, Lock};

#[derive(Default)]
pub struct MemStore {
    balances: [Option<i32>; 4],
    selected: Option<u8>,
}

impl Store for MemStore {
    fn load_balance(&mut self, currency: Currency) -> Option<i32> {
        self.balances[currency as usize]
    }
    fn save_balance(&mut self, currency: Currency, cents: i32) -> Result<(), StoreError> {
        self.balances[currency as usize] = Some(cents);
        Ok(())
    }
    fn load_selected(&mut self) -> Option<u8> {
        self.selected
    }
    fn save_selected(&mut self, currency: Currency) -> Result<(), StoreError> {
        self.selected = Some(currency as u8);
        Ok(())
    }
}

/// Clones share the same lock, so a test can keep one to look at.
#[derive(Default, Clone)]
pub struct FakeLock(pub Rc<Cell<bool>>);

impl Lock for FakeLock {
    fn set_open(&mut self, open: bool) {
        self.0.set(open);
    }
}

thread_local!(static LOGS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) });

struct Logger;

impl log::Log for Logger {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        LOGS.with_borrow_mut(|logs| logs.push(record.args().to_string()));
    }
    fn flush(&self) {}
}

/// Everything this test has logged since the last call.
pub fn take_logs() -> Vec<String> {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        log::set_logger(&Logger).unwrap();
        log::set_max_level(log::LevelFilter::Info);
    });
    LOGS.take()
}
