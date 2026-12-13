//! Turns raw readings of the push buttons into button presses.

use crate::config::BUTTON_SCAN_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Up,
    Down,
    Ok,
    Back,
}

impl Button {
    pub const ALL: [Self; 4] = [Self::Up, Self::Down, Self::Ok, Self::Back];

    pub fn name(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Ok => "ok",
            Self::Back => "back",
        }
    }

    /// "up", "OK", ... -> `Button::Up`, `Button::Ok`
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.name().eq_ignore_ascii_case(s))
    }
}

#[derive(Default)]
pub struct Buttons {
    next_scan: u64,
    /// The last reading, one bit per button in the order of [`Button::ALL`].
    last: u8,
    /// Buttons that are down and have been reported.
    held: u8,
}

impl Buttons {
    /// Calls `read` every [`BUTTON_SCAN_MS`] and returns a button that has just
    /// been pressed. A change only counts once two readings in a row agree, so
    /// contact bounce and short noise are ignored.
    /// `read` returns one bit per button, in the order of [`Button::ALL`].
    pub fn poll(&mut self, now: u64, read: impl FnOnce() -> u8) -> Option<Button> {
        if now < self.next_scan {
            return None;
        }
        self.next_scan = now + BUTTON_SCAN_MS;

        let down = read();
        if down != self.last {
            self.last = down;
            return None;
        }
        self.held &= down;
        // Report one button per scan; any other new one is picked up by the next.
        let pressed = down & !self.held;
        let index = (0..Button::ALL.len()).find(|i| pressed >> i & 1 == 1)?;
        self.held |= 1 << index;
        Some(Button::ALL[index])
    }
}
