//! Smart ATM firmware for the ESP32-S3: connects the pins to `smart-atm-core`,
//! which has all the logic and the settings (PIN, coins, rates, timings).
#![no_std]
#![no_main]

mod flash;
mod oled;

use core::cell::RefCell;

use critical_section::Mutex;
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    delay::Delay,
    flash::Flash,
    gpio::{DriveMode, Event, Input, InputConfig, Io, Level, Output, OutputConfig, Pull},
    i2c::master::{Config as I2cConfig, I2c, SoftwareTimeout},
    time::{Duration, Instant, Rate},
};
use smart_atm_core::{
    App, Bank, Lock,
    config::{COIN_GAP_MS, COIN_MIN_PULSE_MS, FRAME_MS},
    gfx::Canvas,
    keypad::Keypad,
    line::LineReader,
    nvs_store::NvsStore,
    pulse::PulseDecoder,
    ui,
};

use flash::{NVS_OFFSET, NVS_SIZE, NvsFlash};
use oled::Oled;

esp_bootloader_esp_idf::esp_app_desc!();

/// Most 5V relay modules: `High` or `Low`, check yours.
const RELAY_ACTIVE_LEVEL: Level = Level::High;
const RELAY_IDLE_LEVEL: Level = match RELAY_ACTIVE_LEVEL {
    Level::High => Level::Low,
    Level::Low => Level::High,
};

/// The level of the coin signal during a pulse.
/// NO mode: the line is pulled low once per pulse.
const COIN_ACTIVE_LEVEL: Level = Level::Low;

#[esp_hal::main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(size: 64 * 1024); // for the NVS library

    // UART0 (TX 43, RX 44): the USB-C port marked "COM", 115200 baud.
    let mut serial = esp_log::init_uart_split!(p);
    let delay = Delay::new();
    delay.delay_millis(500); // let the display power up
    log::info!("=== Smart ATM boot ===");

    // ---------------------------------------------------------------- pins

    // Solenoid lock relay. Once it's wired, put its pin here:
    //   Some(Output::new(p.GPIO21, RELAY_IDLE_LEVEL, OutputConfig::default()))
    let relay = Relay(None);

    // 4x4 keypad: pins 1-8 (left to right, keys facing you) are rows 1-4, then
    // columns 1-4. If presses come out as the wrong key, swap the order here.
    let row = InputConfig::default().with_pull(Pull::Up);
    let col = OutputConfig::default().with_drive_mode(DriveMode::OpenDrain);
    let mut matrix = KeyMatrix {
        rows: [
            Input::new(p.GPIO4, row),
            Input::new(p.GPIO5, row),
            Input::new(p.GPIO6, row),
            Input::new(p.GPIO7, row),
        ],
        cols: [
            Output::new(p.GPIO15, Level::High, col),
            Output::new(p.GPIO16, Level::High, col),
            Output::new(p.GPIO17, Level::High, col),
            Output::new(p.GPIO18, Level::High, col),
        ],
        delay,
    };

    // Coin acceptor, 4-pin socket: DC12V | COIN | GND | COUNTER
    //   COIN -> GPIO10 with a 10k pull-up to 3.3V (NOT 12V)
    //   GND  -> ESP32 GND (shared with the 12V supply's GND)
    let pull = if COIN_ACTIVE_LEVEL == Level::Low { Pull::Up } else { Pull::Down };
    let mut coin_pin = Input::new(p.GPIO10, InputConfig::default().with_pull(pull));
    Io::new(p.IO_MUX).set_interrupt_handler(on_coin_edge);
    critical_section::with(|cs| {
        coin_pin.listen(Event::AnyEdge);
        COIN_ACCEPTOR.borrow_ref_mut(cs).replace(CoinAcceptor {
            pin: coin_pin,
            pulses: PulseDecoder::new(COIN_MIN_PULSE_MS, COIN_GAP_MS),
        });
    });

    // OLED. The timeout keeps a stuck bus from freezing the whole machine.
    let i2c_config = I2cConfig::default()
        .with_frequency(Rate::from_khz(400))
        .with_software_timeout(SoftwareTimeout::Transaction(Duration::from_millis(50)));
    let i2c =
        I2c::new(p.I2C0, i2c_config).expect("valid I2C config").with_sda(p.GPIO8).with_scl(p.GPIO9);

    // ---------------------------------------------------------------- start

    // If the flash can't be read, keep running: coins still count until the
    // power goes, and nothing that may be recoverable gets erased.
    let store = match Flash::new(p.FLASH, Default::default()) {
        Ok(flash) => NvsStore::new(NvsFlash(flash), NVS_OFFSET, NVS_SIZE)
            .inspect_err(|e| log::error!("[bank] can't read saved balances: {e}"))
            .ok(),
        Err(e) => {
            log::error!("[bank] no flash access: {e}");
            None
        }
    };
    let bank = Bank::new(store);

    let mut canvas = Canvas::new();
    let mut oled = Oled::new(i2c);
    if let Some(oled) = &mut oled {
        ui::boot(&mut canvas);
        let _ = oled.show(&canvas);
        delay.delay_millis(1200);
    } else {
        log::warn!("OLED not found - check wiring (SDA 8, SCL 9, VCC 3V3, GND).");
    }

    let mut app = App::new(bank, relay, millis());
    let mut keypad = Keypad::default();
    let mut line_reader = LineReader::default();
    let mut next_frame = 0;
    log::info!("Ready. Type keys (e.g. 1234#) or 'coin AED 0.50'.");

    loop {
        let mut buf = [0; 32];
        // A receive error is cleared by reading it; carry on next time round.
        if let Ok(len) = serial.read_buffered(&mut buf) {
            for &byte in &buf[..len] {
                line_reader.push(byte, |line| app.on_serial_line(line, millis()));
            }
        }

        if let Some(key) = keypad.poll(millis(), || matrix.scan()) {
            log::info!("[key] {}", key as char);
            app.on_key(key, millis());
        }

        if let Some(pulses) = poll_coin_acceptor() {
            app.on_pulses(pulses, millis());
        }

        let now = millis();
        app.update(now);

        if let Some(oled) = &mut oled
            && now >= next_frame
        {
            next_frame = now + FRAME_MS;
            app.render(&mut canvas, now);
            // A frame lost to a loose wire is redrawn by the next one.
            let _ = oled.show(&canvas);
        }
    }
}

/// Time since boot.
fn millis() -> u64 {
    Instant::now().duration_since_epoch().as_millis()
}

// -------------------------------------------------------------------- lock

/// `None` = not connected yet.
struct Relay(Option<Output<'static>>);

impl Lock for Relay {
    fn set_open(&mut self, open: bool) {
        if let Some(pin) = &mut self.0 {
            pin.set_level(if open { RELAY_ACTIVE_LEVEL } else { RELAY_IDLE_LEVEL });
        }
    }
}

// -------------------------------------------------------------------- keypad

struct KeyMatrix {
    rows: [Input<'static>; 4],
    cols: [Output<'static>; 4],
    delay: Delay,
}

impl KeyMatrix {
    /// Pulls one column low at a time; a pressed key pulls its row low with it.
    fn scan(&mut self) -> u16 {
        let mut down = 0;
        for (c, col) in self.cols.iter_mut().enumerate() {
            col.set_low();
            self.delay.delay_micros(5);
            for (r, row) in self.rows.iter().enumerate() {
                if row.is_low() {
                    down |= 1 << (r * 4 + c);
                }
            }
            col.set_high();
            self.delay.delay_micros(5); // let the pull-ups raise the rows again
        }
        down
    }
}

// -------------------------------------------------------------------- coin acceptor

struct CoinAcceptor {
    pin: Input<'static>,
    pulses: PulseDecoder,
}

/// Shared with the interrupt handler, so that no pulse is missed while the
/// display is being drawn.
static COIN_ACCEPTOR: Mutex<RefCell<Option<CoinAcceptor>>> = Mutex::new(RefCell::new(None));

#[esp_hal::handler]
fn on_coin_edge() {
    critical_section::with(|cs| {
        if let Some(acceptor) = COIN_ACCEPTOR.borrow_ref_mut(cs).as_mut() {
            acceptor.pin.clear_interrupt();
            let active = acceptor.pin.level() == COIN_ACTIVE_LEVEL;
            acceptor.pulses.on_edge(active, millis());
        }
    });
}

/// The pulse count of a coin that has just been fully received.
fn poll_coin_acceptor() -> Option<u8> {
    critical_section::with(|cs| COIN_ACCEPTOR.borrow_ref_mut(cs).as_mut()?.pulses.poll(millis()))
}
