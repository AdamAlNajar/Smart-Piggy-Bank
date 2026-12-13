//! Everything in the Smart ATM that doesn't touch hardware: the state machine,
//! the balances, the pulse decoder, the button debouncing and the screens.
//! The `firmware` crate connects it to the real pins.
#![no_std]

pub mod app;
pub mod bank;
pub mod buttons;
pub mod config;
pub mod fonts;
pub mod gfx;
pub mod line;
pub mod nvs_store;
pub mod pulse;
pub mod ui;

pub use app::{App, Lock};
pub use bank::{Bank, Currency, Money};
pub use buttons::Button;
