//! Smart Piggy Bank - main state machine
//!
//! ```text
//! IDLE --OK--> PIN_ENTRY --last digit, correct--> PIN_OK (lock opens) --> OPEN (balances)
//!                  |  wrong                                                |  Back or timeout
//!                  v                                                       v
//!               PIN_WRONG --too many--> LOCKOUT --wait--> IDLE            IDLE
//! ```
//!
//! What the buttons do:
//!
//! | Screen        | Up / Down       | OK          | Back                  |
//! | :------------ | :-------------- | :---------- | :-------------------- |
//! | Idle          | change currency | enter PIN   | -                     |
//! | PIN entry     | change digit    | next digit  | delete digit / leave  |
//! | Balances      | Down: clear...  | -           | lock                  |
//! | Box emptied?  | -               | yes, clear  | no                    |
//!
//! A coin can be inserted at any time -> COIN_ADDED for a moment, then back.
//! The coin acceptor's pulse count is looked up in the table (config.rs) of the
//! currency chosen on the idle screen.
//!
//! Until the buttons and coin acceptor are wired, test from the serial monitor
//! (115200 baud, send with newline):
//!
//! ```text
//! ok up up down    button presses: up, down, ok, back
//! pulse 2          simulate the coin acceptor sending 2 pulses
//! coin AED 0.50    add a coin directly
//! status           print balances
//! ```
//!
//! `now` is always the time since boot in milliseconds.

use crate::bank::{Bank, Currency, Money, Store};
use crate::buttons::Button;
use crate::config::*;
use crate::gfx::Canvas;
use crate::ui;

/// The solenoid lock.
pub trait Lock {
    fn set_open(&mut self, open: bool);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    PinEntry,
    PinOk,
    PinWrong,
    Lockout,
    Open,
    ConfirmClear,
    CoinAdded { currency: Currency, amount: Money },
    UnknownCoin { pulses: u8 },
}

/// The PIN being entered, in ASCII.
struct PinInput {
    digits: [u8; PIN_LENGTH],
    /// How many digits are done.
    len: usize,
    /// The digit being chosen.
    current: u8,
}

impl PinInput {
    const EMPTY: Self = Self { digits: [0; PIN_LENGTH], len: 0, current: b'0' };

    fn up(&mut self) {
        self.current = if self.current == b'9' { b'0' } else { self.current + 1 };
    }

    fn down(&mut self) {
        self.current = if self.current == b'0' { b'9' } else { self.current - 1 };
    }

    /// Accepts the current digit. Returns the PIN once it is complete.
    fn confirm(&mut self) -> Option<[u8; PIN_LENGTH]> {
        self.digits[self.len] = self.current;
        self.len += 1;
        self.current = b'0';
        if self.len < PIN_LENGTH {
            return None;
        }
        let pin = self.digits;
        *self = Self::EMPTY;
        Some(pin)
    }

    /// Returns false if there was no digit left to delete.
    fn delete(&mut self) -> bool {
        self.current = b'0';
        let deleted = self.len > 0;
        self.len = self.len.saturating_sub(1);
        deleted
    }
}

pub struct App<S, L> {
    bank: Bank<S>,
    lock: L,
    state: State,
    /// When the current state started.
    state_since: u64,
    /// Where to go back to after a coin message.
    after_coin: State,
    /// Last button press (or state change), for timeouts.
    last_activity: u64,
    pin: PinInput,
    attempts_left: u8,
}

impl<S: Store, L: Lock> App<S, L> {
    /// Starts on the idle screen with the lock closed.
    pub fn new(bank: Bank<S>, lock: L, now: u64) -> Self {
        let mut app = Self {
            bank,
            lock,
            state: State::Idle,
            state_since: now,
            after_coin: State::Idle,
            last_activity: now,
            pin: PinInput::EMPTY,
            attempts_left: MAX_PIN_ATTEMPTS,
        };
        app.set_lock(false);
        app
    }

    fn set_state(&mut self, state: State, now: u64) {
        self.state = state;
        self.state_since = now;
        self.last_activity = now;
    }

    fn set_lock(&mut self, open: bool) {
        self.lock.set_open(open);
        log::info!("[lock] {}", if open { "OPEN" } else { "closed" });
    }

    // ---------------------------------------------------------------- events

    fn on_coin(&mut self, currency: Currency, cents: i32, now: u64) {
        let amount = Money(cents);
        self.bank.add(currency, cents);
        log::info!("[coin] +{amount} {}", currency.name());
        self.show_coin_message(State::CoinAdded { currency, amount }, now);
    }

    /// A finished pulse burst from the coin acceptor.
    pub fn on_pulses(&mut self, pulses: u8, now: u64) {
        let currency = self.bank.selected();
        if let Some(cents) = currency.coin_from_pulses(pulses) {
            self.on_coin(currency, cents, now);
        } else {
            log::info!("[coin] unknown: {pulses} pulses (currency {})", currency.name());
            self.show_coin_message(State::UnknownCoin { pulses }, now);
        }
    }

    fn show_coin_message(&mut self, message: State, now: u64) {
        match self.state {
            State::PinOk | State::Lockout => return, // must not be interrupted
            // Replaces the previous message; still go back to the same screen.
            State::CoinAdded { .. } | State::UnknownCoin { .. } => {}
            State::Open => self.after_coin = State::Open,
            _ => self.after_coin = State::Idle,
        }
        self.set_state(message, now);
    }

    pub fn on_button(&mut self, button: Button, now: u64) {
        self.last_activity = now;
        match (self.state, button) {
            (State::Idle, Button::Up) => self.select_currency(self.bank.selected().next()),
            (State::Idle, Button::Down) => self.select_currency(self.bank.selected().previous()),
            (State::Idle, Button::Ok) => {
                self.pin = PinInput::EMPTY;
                self.set_state(State::PinEntry, now);
            }

            (State::PinEntry, Button::Up) => self.pin.up(),
            (State::PinEntry, Button::Down) => self.pin.down(),
            (State::PinEntry, Button::Ok) => {
                if let Some(pin) = self.pin.confirm() {
                    self.check_pin(&pin, now);
                }
            }
            (State::PinEntry, Button::Back) => {
                if !self.pin.delete() {
                    self.set_state(State::Idle, now);
                }
            }

            (State::Open, Button::Back) => self.set_state(State::Idle, now),
            // Not OK: pressing OK twice by accident must not erase the balances.
            (State::Open, Button::Down) => self.set_state(State::ConfirmClear, now),

            (State::ConfirmClear, Button::Ok) => {
                self.bank.clear_all();
                log::info!("[bank] balances cleared");
                self.set_state(State::Open, now);
            }
            (State::ConfirmClear, Button::Back) => self.set_state(State::Open, now),

            _ => {} // the other screens ignore buttons
        }
    }

    fn select_currency(&mut self, currency: Currency) {
        self.bank.select(currency);
        log::info!("[coin] counting coins as {}", currency.name());
    }

    fn check_pin(&mut self, pin: &[u8], now: u64) {
        if pin == PIN_CODE {
            self.attempts_left = MAX_PIN_ATTEMPTS;
            self.set_lock(true);
            self.set_state(State::PinOk, now);
        } else {
            self.attempts_left -= 1;
            log::info!("[pin] wrong, {} tries left", self.attempts_left);
            let locked_out = self.attempts_left == 0;
            self.set_state(if locked_out { State::Lockout } else { State::PinWrong }, now);
        }
    }

    // ---------------------------------------------------------------- timers

    /// Call often: moves on from screens whose time is up.
    pub fn update(&mut self, now: u64) {
        let in_state = now.saturating_sub(self.state_since);
        let inactive = now.saturating_sub(self.last_activity);
        match self.state {
            State::PinEntry if inactive > PIN_ENTRY_TIMEOUT_MS => self.set_state(State::Idle, now),
            State::PinOk if in_state >= UNLOCK_MS => {
                self.set_lock(false);
                self.set_state(State::Open, now);
            }
            State::PinWrong if in_state >= WRONG_PIN_MS => self.set_state(State::PinEntry, now),
            State::Lockout if in_state >= LOCKOUT_MS => {
                self.attempts_left = MAX_PIN_ATTEMPTS;
                self.set_state(State::Idle, now);
            }
            State::Open | State::ConfirmClear if inactive > OPEN_TIMEOUT_MS => {
                self.set_state(State::Idle, now)
            }
            State::CoinAdded { .. } | State::UnknownCoin { .. } if in_state >= COIN_SCREEN_MS => {
                self.set_state(self.after_coin, now)
            }
            _ => {}
        }
    }

    // ---------------------------------------------------------------- display

    pub fn render(&self, c: &mut Canvas, now: u64) {
        c.clear();
        let in_state = now.saturating_sub(self.state_since);
        match self.state {
            State::Idle => ui::idle(c, self.bank.selected()),
            State::PinEntry => ui::enter_pin(c, self.pin.len, self.pin.current, self.attempts_left),
            State::PinOk => ui::pin_correct(c, in_state as f32 / UNLOCK_MS as f32),
            State::PinWrong => ui::pin_wrong(c, self.attempts_left),
            State::Lockout => ui::locked_out(c, LOCKOUT_MS.saturating_sub(in_state) / 1000 + 1),
            State::Open => ui::balances(c, &self.bank),
            State::ConfirmClear => ui::confirm_clear(c),
            State::CoinAdded { currency, amount } => ui::coin_added(c, currency, amount),
            State::UnknownCoin { pulses } => ui::unknown_coin(c, pulses, self.bank.selected()),
        }
    }

    // ---------------------------------------------------------------- serial test input

    pub fn on_serial_line(&mut self, line: &str, now: u64) {
        let line = line.trim();

        if let Some(args) = line.strip_prefix("coin") {
            match parse_coin(args) {
                Some((currency, cents)) => self.on_coin(currency, cents, now),
                None => log::info!("usage: coin <AED|JOD|BYN|USD> <amount>"),
            }
        } else if let Some(args) = line.strip_prefix("pulse") {
            match args.trim().parse() {
                Ok(pulses @ 1..) => self.on_pulses(pulses, now),
                _ => log::info!("usage: pulse <count>"),
            }
        } else if line == "status" {
            for currency in Currency::ALL {
                log::info!("  {} {}", currency.name(), self.bank.balance(currency));
            }
            log::info!("  Total {} AED", self.bank.total_aed());
        } else {
            for word in line.split_whitespace() {
                match Button::parse(word) {
                    Some(button) => self.on_button(button, now),
                    None => {
                        log::info!(
                            "unknown: '{word}'. Try up, down, ok, back, coin, pulse, status"
                        );
                        break;
                    }
                }
            }
        }
    }
}

/// " AED 0.50" -> 50 fils
fn parse_coin(args: &str) -> Option<(Currency, i32)> {
    let mut words = args.split_whitespace();
    let currency = Currency::parse(words.next()?)?;
    let cents = parse_cents(words.next()?)?;
    (cents > 0).then_some((currency, cents))
}

/// "12.50", "12.5" -> 1250, "12" -> 1200. Doesn't use `f32`, whose parser
/// would add 13 KB to the firmware.
fn parse_cents(amount: &str) -> Option<i32> {
    let (whole, fraction) = amount.split_once('.').unwrap_or((amount, "0"));
    let whole: u16 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let digits: u8 = fraction.parse().ok()?;
    let cents = match fraction.len() {
        1 => digits * 10,
        2 => digits,
        _ => return None,
    };
    Some(i32::from(whole) * 100 + i32::from(cents))
}
