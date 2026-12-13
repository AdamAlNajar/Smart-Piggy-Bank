mod common;

use common::{FakeLock, MemStore, take_logs};
use esp_nvs::mem_flash::MemFlash;
use smart_atm_core::nvs_store::NvsStore;
use smart_atm_core::pulse::PulseDecoder;
use smart_atm_core::{
    App, Bank, Button, Currency, Money, buttons::Buttons, config::*, gfx::Canvas, line::LineReader,
};

const NVS_PAGES: usize = 5;

fn open(flash: MemFlash) -> NvsStore<MemFlash> {
    NvsStore::new(flash, 0, NVS_PAGES * 4096).unwrap()
}

/// Keeps only what is in the flash.
fn reboot(bank: Bank<NvsStore<MemFlash>>) -> Bank<NvsStore<MemFlash>> {
    Bank::new(Some(open(bank.into_store().unwrap().into_inner())))
}

#[test]
fn balances_survive_a_reboot() {
    let mut bank = Bank::new(Some(open(MemFlash::new(NVS_PAGES))));
    // Enough coins to fill the partition several times over.
    for _ in 0..1000 {
        bank = Bank::new(bank.into_store());
        bank.add(Currency::Byn, 20);
        bank.add(Currency::Usd, 5);
        bank.select(if bank.selected() == Currency::Usd { Currency::Jod } else { Currency::Usd });
    }
    let mut bank = reboot(bank);
    assert_eq!(bank.balance(Currency::Byn), Money(20_000));
    assert_eq!(bank.balance(Currency::Usd), Money(5_000));
    assert_eq!(bank.balance(Currency::Aed), Money(0));
    assert_eq!(bank.selected(), Currency::Jod);

    bank.clear_all();
    assert_eq!(reboot(bank).balance(Currency::Byn), Money(0));
}

#[test]
fn works_without_storage() {
    let mut bank = Bank::new(None::<MemStore>);
    bank.add(Currency::Aed, 25);
    assert_eq!(bank.balance(Currency::Aed), Money(25));
}

type TestApp = App<MemStore, FakeLock>;

fn new_app() -> (TestApp, FakeLock) {
    let lock = FakeLock::default();
    (App::new(Bank::new(Some(MemStore::default())), lock.clone(), 0), lock)
}

/// Enters a PIN the way a user does: OK, then Up until each digit is right.
fn enter_pin(app: &mut TestApp, pin: &[u8], now: u64) {
    for digit in pin {
        (b'0'..*digit).for_each(|_| app.on_button(Button::Up, now));
        app.on_button(Button::Ok, now);
    }
}

fn wrong_pin() -> Vec<u8> {
    PIN_CODE.iter().map(|d| if *d == b'9' { b'0' } else { d + 1 }).collect()
}

fn screen(app: &TestApp, now: u64) -> Vec<u8> {
    let mut canvas = Canvas::new();
    app.render(&mut canvas, now);
    canvas.bytes().to_vec()
}

fn log_of(app: &mut TestApp, line: &str) -> Vec<String> {
    take_logs();
    app.on_serial_line(line, 0);
    take_logs()
}

#[test]
fn lock_opens_only_for_the_right_pin_and_only_for_a_while() {
    let (mut app, lock) = new_app();
    app.on_button(Button::Ok, 0);
    enter_pin(&mut app, &wrong_pin(), 0);
    assert!(!lock.0.get());
    app.update(WRONG_PIN_MS);
    enter_pin(&mut app, PIN_CODE, WRONG_PIN_MS); // PIN entry starts over by itself
    assert!(lock.0.get());
    app.update(WRONG_PIN_MS + UNLOCK_MS - 1);
    assert!(lock.0.get());
    app.update(WRONG_PIN_MS + UNLOCK_MS);
    assert!(!lock.0.get());
}

#[test]
fn too_many_wrong_pins_lock_the_user_out() {
    let (mut app, lock) = new_app();
    let mut now = 0;
    app.on_button(Button::Ok, now);
    for _ in 0..MAX_PIN_ATTEMPTS {
        enter_pin(&mut app, &wrong_pin(), now);
        now += WRONG_PIN_MS;
        app.update(now);
    }
    app.on_button(Button::Ok, now);
    enter_pin(&mut app, PIN_CODE, now);
    assert!(!lock.0.get());

    now += LOCKOUT_MS;
    app.update(now);
    app.on_button(Button::Ok, now);
    enter_pin(&mut app, PIN_CODE, now);
    assert!(lock.0.get());
}

#[test]
fn digits_wrap_around_and_can_be_deleted() {
    let (mut app, lock) = new_app();
    let idle = screen(&app, 0);
    app.on_button(Button::Ok, 0);
    let empty = screen(&app, 0);

    app.on_button(Button::Down, 0); // 0 -> 9
    assert_ne!(screen(&app, 0), empty);
    app.on_button(Button::Up, 0); // 9 -> 0
    assert!(screen(&app, 0) == empty);

    app.on_button(Button::Ok, 0);
    app.on_button(Button::Back, 0);
    assert!(screen(&app, 0) == empty);
    enter_pin(&mut app, PIN_CODE, 0); // the deleted digit doesn't count
    assert!(lock.0.get());

    let (mut app, _) = new_app();
    app.on_button(Button::Ok, 0);
    app.on_button(Button::Back, 0); // nothing to delete: leave
    assert!(screen(&app, 0) == idle);
}

#[test]
fn up_and_down_cycle_through_the_currencies() {
    let (mut app, _) = new_app();
    assert_eq!(log_of(&mut app, "down"), ["[coin] counting coins as USD"]);
    assert_eq!(
        log_of(&mut app, "UP up"),
        ["[coin] counting coins as AED", "[coin] counting coins as JOD"]
    );
    assert_eq!(log_of(&mut app, "pulse 2"), ["[coin] +0.25 JOD"]);
}

#[test]
fn typed_coin_amounts() {
    let (mut app, _) = new_app();
    for (amount, added) in [("0.5", "0.50"), ("0.05", "0.05"), (".25", "0.25"), ("12", "12.00")] {
        let log = log_of(&mut app, &format!("coin AED {amount}"));
        assert_eq!(log, [format!("[coin] +{added} AED")]);
    }
    for bad in ["", "0", "-1", "-0.5", "1.", "1.255", "x", "nan", "99999"] {
        assert!(log_of(&mut app, &format!("coin AED {bad}"))[0].starts_with("usage"), "{bad}");
    }
}

#[test]
fn clearing_the_balances_needs_down_then_ok() {
    let (mut app, _) = new_app();
    app.on_serial_line("coin AED 1", 0);
    app.update(COIN_SCREEN_MS);
    app.on_button(Button::Ok, COIN_SCREEN_MS);
    enter_pin(&mut app, PIN_CODE, COIN_SCREEN_MS);
    app.update(COIN_SCREEN_MS + UNLOCK_MS);

    app.on_serial_line("ok ok down back", 0); // none of this clears
    assert_eq!(log_of(&mut app, "status")[0], "  AED 1.00");
    app.on_serial_line("down ok", 0);
    assert_eq!(log_of(&mut app, "status")[0], "  AED 0.00");
}

#[test]
fn buttons_report_each_press_once() {
    let mut buttons = Buttons::default();
    let mut read = |now, down| buttons.poll(now, || down);
    assert_eq!(read(0, 0), None);
    assert_eq!(read(10, 0b0001), None); // could still be noise
    assert_eq!(read(15, 0b0000), None); // too early, not read
    assert_eq!(read(20, 0b0001), Some(Button::Up));
    assert_eq!(read(30, 0b0001), None); // still held
    assert_eq!(read(40, 0b0000), None); // bounce while held...
    assert_eq!(read(50, 0b0001), None);
    assert_eq!(read(60, 0b0001), None); // ...is not a second press
    assert_eq!(read(70, 0b1101), None);
    assert_eq!(read(80, 0b1101), Some(Button::Ok)); // two more at once
    assert_eq!(read(90, 0b1101), Some(Button::Back));
    assert_eq!(read(100, 0), None);
    assert_eq!(read(110, 0), None);
    assert_eq!(read(120, 0b0001), None);
    assert_eq!(read(130, 0b0001), Some(Button::Up));
}

#[test]
fn pulse_bursts() {
    let mut decoder = PulseDecoder::new(10, 300);
    decoder.on_edge(false, 0); // end of a pulse that began before boot
    for start in [0, 100, 200] {
        decoder.on_edge(true, start);
        decoder.on_edge(false, start + 50);
    }
    assert_eq!(decoder.poll(549), None);
    assert_eq!(decoder.poll(550), Some(3));
    assert_eq!(decoder.poll(551), None);
}

#[test]
fn lines_are_split_and_capped() {
    let mut reader = LineReader::default();
    let mut lines = Vec::new();
    for byte in format!("status\r\n{}\n", "1".repeat(70)).bytes() {
        reader.push(byte, |line| lines.push(line.to_string()));
    }
    assert_eq!(lines, ["status".into(), String::new(), "1".repeat(64)]);
}
