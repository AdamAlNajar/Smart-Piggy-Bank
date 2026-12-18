//! All user-tunable settings in one place, except the GPIO pins: those are
//! wired up at the top of `main` in the firmware crate.
//! All times are in milliseconds.

use crate::bank::{CURRENCY_COUNT, Currency};

// ---------- Push buttons ----------
/// Two readings this far apart must agree, which filters out contact bounce.
pub const BUTTON_SCAN_MS: u64 = 10;

// ---------- PIN / security ----------
pub const PIN_CODE: &[u8] = b"271010"; // change me; digits only, any length up to 6
const _: () =
    assert!(!PIN_CODE.is_empty() && PIN_CODE.len() <= 6, "1 to 6 digits fit on the screen");
pub const PIN_LENGTH: usize = PIN_CODE.len();
pub const MAX_PIN_ATTEMPTS: u8 = 3;
pub const LOCKOUT_MS: u64 = 30_000; // wait after too many wrong PINs

// ---------- Timings ----------
pub const UNLOCK_MS: u64 = 5_000; // how long the solenoid stays open
pub const COIN_SCREEN_MS: u64 = 2_000; // "+X added" message
pub const WRONG_PIN_MS: u64 = 1_500;
pub const PIN_ENTRY_TIMEOUT_MS: u64 = 15_000; // back to idle if nobody types
pub const OPEN_TIMEOUT_MS: u64 = 30_000; // auto-lock the balance screen
pub const FRAME_MS: u64 = 100; // ~10 fps is plenty for this UI

// ---------- Coin acceptor ("616" / CH-926 style, pulse output) ----------
// Acceptor switches: NO/NC switch on "NO", signal-width switch on "medium" (50ms).
pub const COIN_MIN_PULSE_MS: u64 = 10; // ignore glitches shorter than this
/// Silence after the last pulse = coin finished (covers 20/50/70ms pulses).
pub const COIN_GAP_MS: u64 = 300;

/// Pulses -> value for each currency. The user picks the currency with
/// the buttons, so the same pulse count can mean different coins in different
/// currencies. On the acceptor, set each coin's "P" value to the pulse count
/// listed here. It learns up to 6 coin types per A/B switch position.
pub struct CoinDef {
    pub pulses: u8,
    pub cents: i32,
}

const fn coin(pulses: u8, cents: i32) -> CoinDef {
    CoinDef { pulses, cents }
}

pub struct CurrencyDef {
    /// Shown on the display and used as the flash key: don't rename one that
    /// already holds a balance.
    pub name: &'static str,
    /// Exchange rate to AED (approximate - update as needed).
    pub rate_to_aed: f32,
    pub coins: &'static [CoinDef],
}

/// In the order of [`Currency`], which is also the order on the idle screen.
/// TO FIX : JOD AND BYN PULSES
pub const CURRENCIES: [CurrencyDef; CURRENCY_COUNT] = [
    CurrencyDef { name: "AED", rate_to_aed: 1.0, coins: &[coin(1, 25), coin(2, 50), coin(4, 100)] },
    CurrencyDef {
        name: "JOD",
        rate_to_aed: 5.18,
        coins: &[coin(1, 10), coin(2, 25), coin(3, 50), coin(4, 100)],
    },
    CurrencyDef {
        name: "BYN",
        rate_to_aed: 1.12,
        coins: &[coin(1, 10), coin(2, 20), coin(3, 50), coin(4, 100), coin(5, 200)],
    },
    CurrencyDef {
        name: "USD",
        rate_to_aed: 3.6725,
        coins: &[coin(1, 5), coin(2, 10), coin(3, 25), coin(4, 100)],
    },
];

pub const DEFAULT_CURRENCY: Currency = Currency::Aed;
