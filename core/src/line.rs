//! Collects serial input into lines.

const MAX_LINE: usize = 32;

#[derive(Default)]
pub struct LineReader {
    buf: [u8; MAX_LINE],
    len: usize,
}

impl LineReader {
    /// Adds a byte; calls `on_line` when it completes a line. Characters past
    /// the 32nd are dropped.
    pub fn push(&mut self, byte: u8, on_line: impl FnOnce(&str)) {
        if matches!(byte, b'\n' | b'\r') {
            // Only ASCII is stored, so this can't fail.
            on_line(core::str::from_utf8(&self.buf[..self.len]).unwrap_or_default());
            self.len = 0;
        } else if byte.is_ascii() && self.len < MAX_LINE {
            self.buf[self.len] = byte;
            self.len += 1;
        }
    }
}
