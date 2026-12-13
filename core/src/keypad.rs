//! Turns raw scans of the 4x4 key matrix into key presses.

use crate::config::{KEYPAD_KEYMAP, KEYPAD_SCAN_MS};

#[derive(Default)]
pub struct Keypad {
    next_scan: u64,
    /// One bit per key (row * 4 + column) that was down in the last scan.
    down: u16,
}

impl Keypad {
    /// Calls `scan` every [`KEYPAD_SCAN_MS`] and returns a key that has just
    /// been pressed. The pause between scans is what debounces the contacts.
    /// `scan` returns the closed contacts, one bit per key (row * 4 + column).
    pub fn poll(&mut self, now: u64, scan: impl FnOnce() -> u16) -> Option<u8> {
        if now < self.next_scan {
            return None;
        }
        self.next_scan = now + KEYPAD_SCAN_MS;

        let down = scan();
        let pressed = down & !self.down;
        if pressed == 0 {
            self.down = down;
            return None;
        }
        // Report one key per scan; any other new key is picked up by the next.
        let key = pressed.trailing_zeros() as usize;
        self.down = (self.down & down) | (1 << key);
        Some(KEYPAD_KEYMAP[key / 4][key % 4])
    }
}
