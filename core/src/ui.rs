//! Every screen the OLED can show. Each function expects a cleared canvas.
//! Layouts originally designed in Lopaka (AdafruitGFX Mono, SSD1306 128x64).

use crate::bank::{Bank, Currency, Money, Store};
use crate::config::{MAX_PIN_ATTEMPTS, PIN_LENGTH};
use crate::gfx::{Canvas, Color, Font, WIDTH};

const SMALL: Font = Font::Org;
const NORMAL: Font = Font::Classic(1);
const BIG: Font = Font::Classic(2);

/// 7x9 padlock icon at (x, y); open = shackle lifted to one side
fn lock_icon(c: &mut Canvas, x: i32, y: i32, open: bool) {
    c.fill_rect(x, y + 4, 7, 5, Color::White); // body
    c.pixel(x + 3, y + 6, Color::Black); // keyhole
    let sx = if open { x + 3 } else { x + 1 }; // shackle
    c.vline(sx, y + 1, if open { 2 } else { 3 });
    c.vline(sx + 4, y + 1, 3);
    c.hline(sx + 1, y, 3);
}

fn title_bar(c: &mut Canvas, unlocked: bool) {
    c.font = NORMAL;
    c.print(36, 1, "Smart ATM");
    lock_icon(c, 118, 0, unlocked);
}

fn tries_left(c: &mut Canvas, y: i32, attempts_left: u8) {
    let word = if attempts_left == 1 { "try" } else { "tries" };
    c.print_centered(y, format_args!("{attempts_left} {word} left"));
}

pub fn boot(c: &mut Canvas) {
    c.font = BIG;
    c.print_centered(18, "Smart ATM");
    c.font = SMALL;
    c.print_centered(48, "Starting...");
}

/// Locked, waiting for coins / PIN.
pub fn idle(c: &mut Canvas, currency: Currency) {
    title_bar(c, false);
    c.hline(0, 11, WIDTH);

    c.font = SMALL;
    c.print_centered(20, "Insert coins in:");

    // selected currency, white box with black text
    c.fill_round_rect(40, 24, 48, 18);
    c.text_color = Color::Black;
    c.font = BIG;
    c.print_centered(26, currency.name());
    c.text_color = Color::White;

    c.font = SMALL;
    c.print_centered(52, "Up/Down = currency");
    c.print_centered(61, "OK = enter PIN");
}

pub fn unknown_coin(c: &mut Canvas, pulses: u8, currency: Currency) {
    c.font = BIG;
    c.print_centered(10, "Unknown");
    c.print_centered(28, "coin");
    c.font = SMALL;
    c.print_centered(50, format_args!("{pulses} pulses as {}", currency.name()));
    c.print_centered(60, "Not counted - check table");
}

pub fn coin_added(c: &mut Canvas, currency: Currency, amount: Money) {
    c.font = BIG;
    c.print_centered(16, format_args!("+{amount} {}", currency.name()));
    c.font = SMALL;
    c.print_centered(46, "added to balance");
}

/// `entered` digits are done and hidden; `digit` (ASCII) is the one being chosen.
pub fn enter_pin(c: &mut Canvas, entered: usize, digit: u8, attempts_left: u8) {
    const BOX_W: i32 = 14;
    const BOX_H: i32 = 16;
    const GAP: i32 = 6;
    const COUNT: i32 = PIN_LENGTH as i32;

    c.font = SMALL;
    c.print(40, 9, "Enter Pin");

    // One box per PIN digit, the current one filled
    let left = (WIDTH - (COUNT * BOX_W + (COUNT - 1) * GAP)) / 2;
    let entered = entered as i32;
    c.font = BIG;
    for i in 0..COUNT {
        let x = left + i * (BOX_W + GAP);
        if i == entered {
            c.fill_rect(x, 18, BOX_W, BOX_H, Color::White);
            c.text_color = Color::Black;
            c.print(x + 2, 19, digit as char);
            c.text_color = Color::White;
        } else {
            c.rect(x, 18, BOX_W, BOX_H);
            if i < entered {
                c.print(x + 2, 19, "*");
            }
        }
    }

    c.font = SMALL;
    if attempts_left < MAX_PIN_ATTEMPTS {
        tries_left(c, 43, attempts_left);
    }
    c.print_centered(53, "Up/Down = digit");
    c.print_centered(61, "OK = next  Back = delete");
}

/// `progress` goes from 0 to 1 while the lock is open.
pub fn pin_correct(c: &mut Canvas, progress: f32) {
    lock_icon(c, 60, 12, true);
    c.font = SMALL;
    c.print(16, 34, "Correct Pin.. Opening");
    // progress bar shows how long the lock stays open
    c.rect(14, 44, 100, 6);
    c.fill_rect(14, 44, (100.0 * progress.clamp(0.0, 1.0)) as i32, 6, Color::White);
}

pub fn pin_wrong(c: &mut Canvas, attempts_left: u8) {
    c.font = SMALL;
    c.print(38, 34, "Wrong Pin...");
    tries_left(c, 48, attempts_left);
}

pub fn locked_out(c: &mut Canvas, seconds_left: u64) {
    lock_icon(c, 60, 6, false);
    c.font = SMALL;
    c.print_centered(30, "Too many wrong PINs");
    c.font = BIG;
    c.print_centered(40, format_args!("{seconds_left}s"));
}

/// Main screen after authentication.
pub fn balances<S: Store>(c: &mut Canvas, bank: &Bank<S>) {
    title_bar(c, true);

    for (y, currency) in (14..).step_by(9).zip(Currency::ALL) {
        c.print(7, y, currency.name());
        c.print_right(121, y, bank.balance(currency));
    }

    c.hline(0, 51, WIDTH);
    c.print(4, 55, "Total");
    c.print_right(124, 55, format_args!("{} AED", bank.total_aed()));
}

pub fn confirm_clear(c: &mut Canvas) {
    c.font = NORMAL;
    c.print_centered(10, "Box emptied?");
    c.font = SMALL;
    c.print_centered(32, "This resets all balances");
    c.print_centered(52, "OK = Yes    Back = No");
}
