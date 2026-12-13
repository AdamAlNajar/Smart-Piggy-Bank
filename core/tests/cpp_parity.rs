//! Replays a recording of the original C++ firmware (its real sources and the
//! real Adafruit GFX library, compiled for a PC) and checks that this port
//! logs the same lines and draws the same pixels.
//!
//! Trace format: input lines (`wait MS`, `pulse LOW_MS HIGH_MS`, `key K`,
//! `serial LINE`), each followed by what the C++ did: `< log TEXT` and
//! `< frame HASH` (FNV-1a of the framebuffer, only when the picture changed).

mod common;

use common::{FakeLock, MemStore, take_logs};
use smart_atm_core::config::{COIN_GAP_MS, COIN_MIN_PULSE_MS, FRAME_MS};
use smart_atm_core::{App, Bank, gfx::Canvas, line::LineReader, pulse::PulseDecoder};

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

#[test]
fn behaves_like_the_cpp_firmware() {
    let dir = std::env::var("TRACE_DIR")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden").into());
    let mut traces = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "trace") {
            replay(&path.display().to_string(), &std::fs::read_to_string(&path).unwrap());
            traces += 1;
        }
    }
    assert!(traces > 0);
}

fn replay(name: &str, trace: &str) {
    let mut now = 1700; // the C++ setup() takes this long
    let mut app = App::new(Bank::new(MemStore::default()), FakeLock::default(), now);
    let mut pulses = PulseDecoder::new(COIN_MIN_PULSE_MS, COIN_GAP_MS);
    let mut reader = LineReader::default();
    let mut canvas = Canvas::new();
    let (mut key, mut serial) = (None, String::new());
    let (mut last_draw, mut last_frame) = (0, None);
    take_logs();

    let mut lines = trace.lines().enumerate().peekable();
    while let Some((number, line)) = lines.next() {
        let mut actual = Vec::new();
        let (command, args) = line.split_once(' ').unwrap_or((line, ""));
        match command {
            "wait" => {
                let end = now + args.parse::<u64>().unwrap();
                while now < end {
                    now = end.min(now + 10);
                    for byte in std::mem::take(&mut serial).bytes() {
                        reader.push(byte, |line| app.on_serial_line(line, now));
                    }
                    if let Some(key) = key.take() {
                        log::info!("[key] {}", key as char);
                        app.on_key(key, now);
                    }
                    if let Some(count) = pulses.poll(now) {
                        app.on_pulses(count, now);
                    }
                    app.update(now);
                    actual.extend(take_logs().into_iter().map(|l| format!("< log {l}")));
                    if now - last_draw >= FRAME_MS {
                        last_draw = now;
                        app.render(&mut canvas, now);
                        let hash = fnv1a(canvas.bytes());
                        if last_frame.replace(hash) != Some(hash) {
                            actual.push(format!("< frame {hash:016x}"));
                        }
                    }
                }
            }
            "pulse" => {
                let (low, high) = args.split_once(' ').unwrap();
                pulses.on_edge(true, now);
                now += low.parse::<u64>().unwrap();
                pulses.on_edge(false, now);
                now += high.parse::<u64>().unwrap();
            }
            "key" => key = Some(args.as_bytes()[0]),
            "serial" => serial += &format!("{args}\n"),
            "#" | "" => {}
            _ => panic!("{name}:{}: unknown command {line:?}", number + 1),
        }
        let mut expected = Vec::new();
        while let Some((_, line)) = lines.next_if(|(_, l)| l.starts_with('<')) {
            expected.push(line.to_string());
        }
        assert_eq!(actual, expected, "{name}:{}: after {line:?}", number + 1);
    }
}
