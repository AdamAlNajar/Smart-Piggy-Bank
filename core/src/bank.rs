//! Coin balances, stored in the smallest unit (fils / qirsh / kopek / cents)
//! so there are no floating-point rounding errors. Every change is saved
//! through a [`Store`], so the balance survives power loss.

use core::fmt;

use crate::config::{CURRENCIES, DEFAULT_CURRENCY};

pub const CURRENCY_COUNT: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Currency {
    Aed,
    Jod,
    Byn,
    Usd,
}

impl Currency {
    pub const ALL: [Self; CURRENCY_COUNT] = [Self::Aed, Self::Jod, Self::Byn, Self::Usd];

    pub fn from_index(index: u8) -> Option<Self> {
        Self::ALL.get(index as usize).copied()
    }

    pub fn name(self) -> &'static str {
        CURRENCIES[self as usize].name
    }

    /// "aed", "AED", ... -> `Currency::Aed`
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name().eq_ignore_ascii_case(s))
    }

    /// Value of the coin that sends this many pulses, if there is one.
    pub fn coin_from_pulses(self, pulses: u8) -> Option<i32> {
        let coins = CURRENCIES[self as usize].coins;
        coins.iter().find(|c| c.pulses == pulses).map(|c| c.cents)
    }
}

/// Formats cents as a decimal amount: `Money(1250)` -> "12.50"
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Money(pub i32);

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        write!(f, "{sign}{}.{:02}", abs / 100, abs % 100)
    }
}

/// The value could not be written to persistent storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreError;

/// Persistent storage for the bank.
pub trait Store {
    /// `None` if nothing has been saved yet.
    fn load_balance(&mut self, currency: Currency) -> Option<i32>;
    fn save_balance(&mut self, currency: Currency, cents: i32) -> Result<(), StoreError>;
    fn load_selected(&mut self) -> Option<u8>;
    fn save_selected(&mut self, currency: Currency) -> Result<(), StoreError>;
}

impl<S: Store> Store for &mut S {
    fn load_balance(&mut self, currency: Currency) -> Option<i32> {
        (**self).load_balance(currency)
    }
    fn save_balance(&mut self, currency: Currency, cents: i32) -> Result<(), StoreError> {
        (**self).save_balance(currency, cents)
    }
    fn load_selected(&mut self) -> Option<u8> {
        (**self).load_selected()
    }
    fn save_selected(&mut self, currency: Currency) -> Result<(), StoreError> {
        (**self).save_selected(currency)
    }
}

/// `None` = storage is broken: starts at zero and every save reports an error.
impl<S: Store> Store for Option<S> {
    fn load_balance(&mut self, currency: Currency) -> Option<i32> {
        self.as_mut()?.load_balance(currency)
    }
    fn save_balance(&mut self, currency: Currency, cents: i32) -> Result<(), StoreError> {
        self.as_mut().ok_or(StoreError)?.save_balance(currency, cents)
    }
    fn load_selected(&mut self) -> Option<u8> {
        self.as_mut()?.load_selected()
    }
    fn save_selected(&mut self, currency: Currency) -> Result<(), StoreError> {
        self.as_mut().ok_or(StoreError)?.save_selected(currency)
    }
}

pub struct Bank<S> {
    store: S,
    balances: [i32; CURRENCY_COUNT],
    selected: Currency,
}

impl<S: Store> Bank<S> {
    /// Loads the saved balances.
    pub fn new(mut store: S) -> Self {
        let balances = Currency::ALL.map(|c| store.load_balance(c).unwrap_or(0));
        let selected =
            store.load_selected().and_then(Currency::from_index).unwrap_or(DEFAULT_CURRENCY);
        Self { store, balances, selected }
    }

    /// Adds a coin and saves.
    pub fn add(&mut self, currency: Currency, cents: i32) {
        let balance = &mut self.balances[currency as usize];
        *balance = balance.saturating_add(cents);
        self.save(currency);
    }

    /// After emptying the box.
    pub fn clear_all(&mut self) {
        self.balances = [0; CURRENCY_COUNT];
        Currency::ALL.into_iter().for_each(|c| self.save(c));
    }

    pub fn balance(&self, currency: Currency) -> Money {
        Money(self.balances[currency as usize])
    }

    /// Everything converted to AED.
    pub fn total_aed(&self) -> Money {
        let total: f32 = Currency::ALL
            .into_iter()
            .map(|c| self.balances[c as usize] as f32 * CURRENCIES[c as usize].rate_to_aed)
            .sum();
        Money((total + 0.5) as i32)
    }

    /// The currency the user chose on the keypad for the coins being inserted.
    pub fn selected(&self) -> Currency {
        self.selected
    }

    pub fn select(&mut self, currency: Currency) {
        if currency == self.selected {
            return;
        }
        self.selected = currency;
        if self.store.save_selected(currency).is_err() {
            log::error!("[bank] could not save the selected currency");
        }
    }

    fn save(&mut self, currency: Currency) {
        let cents = self.balances[currency as usize];
        if self.store.save_balance(currency, cents).is_err() {
            log::error!("[bank] could not save the {} balance", currency.name());
        }
    }
}
