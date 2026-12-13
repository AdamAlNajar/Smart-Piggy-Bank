//! Counts pulses from a pulse-output money acceptor (CH-926 coin acceptor,
//! TB74-style bill acceptor, ...). One item = a burst of N pulses followed by
//! silence.

pub struct PulseDecoder {
    min_pulse_ms: u64,
    gap_ms: u64,
    count: u8,
    /// When the current pulse went active.
    pulse_start: Option<u64>,
    /// Time of the last counted pulse.
    last_pulse: u64,
}

impl PulseDecoder {
    pub const fn new(min_pulse_ms: u64, gap_ms: u64) -> Self {
        Self { min_pulse_ms, gap_ms, count: 0, pulse_start: None, last_pulse: 0 }
    }

    /// Call on every edge of the signal, from the interrupt. A pulse is counted
    /// when it ENDS, and only if it lasted long enough, so short electrical
    /// noise on the wire is ignored.
    pub fn on_edge(&mut self, active: bool, now: u64) {
        if active {
            self.pulse_start = Some(now);
        } else if let Some(start) = self.pulse_start
            && now.saturating_sub(start) >= self.min_pulse_ms
        {
            self.count = self.count.saturating_add(1);
            self.last_pulse = now;
            self.pulse_start = None;
        }
    }

    /// Returns the pulse count of a finished burst (one coin/bill).
    pub fn poll(&mut self, now: u64) -> Option<u8> {
        if self.count == 0 || now.saturating_sub(self.last_pulse) < self.gap_ms {
            return None;
        }
        Some(core::mem::take(&mut self.count))
    }
}
