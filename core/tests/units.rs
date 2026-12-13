mod common;

use common::{FakeLock, MemStore};
use esp_nvs::mem_flash::MemFlash;
use smart_atm_core::nvs_store::NvsStore;
use smart_atm_core::pulse::PulseDecoder;
use smart_atm_core::{App, Bank, Currency, Money, keypad::Keypad, line::LineReader};

const NVS_PAGES: usize = 5;

fn open(flash: MemFlash) -> NvsStore<MemFlash> {
    NvsStore::new(flash, 0, NVS_PAGES * 4096).unwrap()
}

#[test]
fn balances_survive_a_reboot() {
    let mut store = open(MemFlash::new(NVS_PAGES));
    // Enough coins to fill the partition several times over.
    for _ in 0..1000 {
        let mut bank = Bank::new(&mut store);
        bank.add(Currency::Byn, 20);
        bank.add(Currency::Usd, 5);
        bank.select(if bank.selected() == Currency::Usd { Currency::Jod } else { Currency::Usd });
    }
    let mut store = open(store.into_inner());
    let mut bank = Bank::new(&mut store);
    assert_eq!(bank.balance(Currency::Byn), Money(20_000));
    assert_eq!(bank.balance(Currency::Usd), Money(5_000));
    assert_eq!(bank.balance(Currency::Aed), Money(0));
    assert_eq!(bank.selected(), Currency::Jod);

    bank.clear_all();
    assert_eq!(Bank::new(&mut open(store.into_inner())).balance(Currency::Byn), Money(0));
}

#[test]
fn works_without_storage() {
    let mut bank = Bank::new(None::<MemStore>);
    bank.add(Currency::Aed, 25);
    assert_eq!(bank.balance(Currency::Aed), Money(25));
}

#[test]
fn lock_opens_only_for_the_right_pin_and_only_for_a_while() {
    let lock = FakeLock::default();
    let mut app = App::new(Bank::new(MemStore::default()), lock.clone(), 0);
    app.on_serial_line("1235#", 0);
    assert!(!lock.0.get());
    app.update(1_500);
    app.on_serial_line("1234#", 1_500);
    assert!(lock.0.get());
    app.update(6_499);
    assert!(lock.0.get());
    app.update(6_500);
    assert!(!lock.0.get());
}

#[test]
fn keypad_reports_each_press_once() {
    let mut keypad = Keypad::default();
    let mut scan = |now, down| keypad.poll(now, || down).map(char::from);
    assert_eq!(scan(0, 0), None);
    assert_eq!(scan(10, 1 << 1), Some('2'));
    assert_eq!(scan(15, 0), None); // too early to scan: contact bounce is not seen
    assert_eq!(scan(20, 1 << 1), None); // still held
    assert_eq!(scan(30, 0), None);
    assert_eq!(scan(40, 1 << 1 | 1 << 15), Some('2'));
    assert_eq!(scan(50, 1 << 1 | 1 << 15), Some('D'));
    assert_eq!(scan(60, 1 << 12), Some('*'));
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
    for byte in format!("status\r\n{}\n", "1".repeat(40)).bytes() {
        reader.push(byte, |line| lines.push(line.to_string()));
    }
    assert_eq!(lines, ["status".into(), String::new(), "1".repeat(32)]);
}
