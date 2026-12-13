//! Smart Piggy Bank - main state machine
//!
//! ```text
//! IDLE --#/digit--> PIN_ENTRY --# correct--> PIN_OK (lock opens) --> OPEN (balances)
//!                      |  wrong                                      |  * or timeout
//!                      v                                             v
//!                   PIN_WRONG --too many--> LOCKOUT --wait--> IDLE  IDLE
//! ```
//!
//! A coin can be inserted at any time -> COIN_ADDED for a moment, then back.
//! On the idle screen A/B/C/D pick the currency (AED/JOD/BYN/USD) that the
//! inserted coins are counted in; the coin acceptor's pulse count is then
//! looked up in that currency's table (config.rs).
//!
//! Until the keypad and coin acceptor are wired, test from the serial monitor
//! (115200 baud, send with newline):
//!
//! ```text
//! 1234#            keypad keys: 0-9, * (delete/back), # (enter), A-D, C (clear balances)
//! pulse 2          simulate the coin acceptor sending 2 pulses
//! coin AED 0.50    add a coin directly
//! status           print balances
//! ```
//!
//! `now` is always the time since boot in milliseconds.

use crate::bank::{Bank, Currency, Money, Store};
use crate::config::*;
use crate::gfx::Canvas;
use crate::ui;

/// The solenoid lock.
pub trait Lock {
    fn set_open(&mut self, open: bool);
}

/// Where to go back to after a coin message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Resume {
    Idle,
    Open,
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
    CoinAdded { currency: Currency, amount: Money, resume: Resume },
    UnknownCoin { pulses: u8, resume: Resume },
}

/// The digits typed so far.
#[derive(Default)]
struct PinBuffer {
    digits: [u8; PIN_LENGTH],
    len: usize,
}

impl PinBuffer {
    fn push(&mut self, digit: u8) {
        if let Some(slot) = self.digits.get_mut(self.len) {
            *slot = digit;
            self.len += 1;
        }
    }

    fn matches(&self, pin: &[u8]) -> bool {
        &self.digits[..self.len] == pin
    }
}

pub struct App<S, L> {
    bank: Bank<S>,
    lock: L,
    state: State,
    /// When the current state started.
    state_since: u64,
    /// Last key press (or state change), for timeouts.
    last_activity: u64,
    pin: PinBuffer,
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
            last_activity: now,
            pin: PinBuffer::default(),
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

    /// Where to return to after a coin message, or `None` if the current
    /// screen must not be interrupted.
    fn resume_after_coin(&self) -> Option<Resume> {
        match self.state {
            State::PinOk | State::Lockout => None,
            State::CoinAdded { resume, .. } | State::UnknownCoin { resume, .. } => Some(resume),
            State::Open => Some(Resume::Open),
            _ => Some(Resume::Idle),
        }
    }

    fn on_coin(&mut self, currency: Currency, cents: i32, now: u64) {
        let amount = Money(cents);
        self.bank.add(currency, cents);
        log::info!("[coin] +{amount} {}", currency.name());
        if let Some(resume) = self.resume_after_coin() {
            self.set_state(State::CoinAdded { currency, amount, resume }, now);
        }
    }

    /// A finished pulse burst from the coin acceptor.
    pub fn on_pulses(&mut self, pulses: u8, now: u64) {
        let currency = self.bank.selected();
        if let Some(cents) = currency.coin_from_pulses(pulses) {
            self.on_coin(currency, cents, now);
            return;
        }
        log::info!("[coin] unknown: {pulses} pulses (currency {})", currency.name());
        if let Some(resume) = self.resume_after_coin() {
            self.set_state(State::UnknownCoin { pulses, resume }, now);
        }
    }

    pub fn on_key(&mut self, key: u8, now: u64) {
        self.last_activity = now;
        match (self.state, key) {
            (State::Idle, b'A'..=b'D' | b'a'..=b'd') => {
                if let Some(currency) = Currency::from_index(key.to_ascii_uppercase() - b'A') {
                    self.bank.select(currency);
                    log::info!("[coin] counting coins as {}", currency.name());
                }
            }
            (State::Idle, b'#' | b'0'..=b'9') => {
                self.pin = PinBuffer::default();
                if key != b'#' {
                    self.pin.push(key);
                }
                self.set_state(State::PinEntry, now);
            }

            (State::PinEntry, b'0'..=b'9') => self.pin.push(key),
            (State::PinEntry, b'*') => match self.pin.len {
                0 => self.set_state(State::Idle, now),
                _ => self.pin.len -= 1,
            },
            (State::PinEntry, b'#') => self.check_pin(now),

            (State::Open, b'*') => self.set_state(State::Idle, now),
            (State::Open, b'C' | b'c') => self.set_state(State::ConfirmClear, now),

            (State::ConfirmClear, b'#') => {
                self.bank.clear_all();
                log::info!("[bank] balances cleared");
                self.set_state(State::Open, now);
            }
            (State::ConfirmClear, b'*') => self.set_state(State::Open, now),

            _ => {} // the other screens ignore keys
        }
    }

    fn check_pin(&mut self, now: u64) {
        if self.pin.matches(PIN_CODE) {
            self.attempts_left = MAX_PIN_ATTEMPTS;
            self.set_lock(true);
            self.set_state(State::PinOk, now);
        } else {
            self.attempts_left -= 1;
            log::info!("[pin] wrong, {} tries left", self.attempts_left);
            let locked_out = self.attempts_left == 0;
            self.set_state(if locked_out { State::Lockout } else { State::PinWrong }, now);
        }
        self.pin = PinBuffer::default();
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
            State::CoinAdded { resume, .. } | State::UnknownCoin { resume, .. }
                if in_state >= COIN_SCREEN_MS =>
            {
                let next = match resume {
                    Resume::Idle => State::Idle,
                    Resume::Open => State::Open,
                };
                self.set_state(next, now);
            }
            _ => {}
        }
    }

    // ---------------------------------------------------------------- display

    pub fn render(&self, c: &mut Canvas, now: u64) {
        let in_state = now.saturating_sub(self.state_since);
        match self.state {
            State::Idle => ui::idle(c, self.bank.selected()),
            State::PinEntry => ui::enter_pin(c, self.pin.len, self.attempts_left),
            State::PinOk => ui::pin_correct(c, in_state as f32 / UNLOCK_MS as f32),
            State::PinWrong => ui::pin_wrong(c, self.attempts_left),
            State::Lockout => ui::locked_out(c, LOCKOUT_MS.saturating_sub(in_state) / 1000 + 1),
            State::Open => ui::balances(c, &self.bank),
            State::ConfirmClear => ui::confirm_clear(c),
            State::CoinAdded { currency, amount, .. } => ui::coin_added(c, currency, amount),
            State::UnknownCoin { pulses, .. } => ui::unknown_coin(c, pulses, self.bank.selected()),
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
            // treat the rest as keypad presses
            line.bytes().for_each(|key| self.on_key(key, now));
        }
    }
}

/// " AED 0.50" -> 50 fils
fn parse_coin(args: &str) -> Option<(Currency, i32)> {
    let mut words = args.split_whitespace();
    let currency = Currency::parse(words.next()?)?;
    let amount: f32 = words.next()?.parse().ok()?;
    (amount.is_finite() && amount > 0.0).then_some((currency, (amount * 100.0 + 0.5) as i32))
}
