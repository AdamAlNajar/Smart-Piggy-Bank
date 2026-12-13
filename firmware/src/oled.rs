//! SSD1306 128x64 OLED on I2C.

use esp_hal::{
    Blocking,
    i2c::master::{Error, I2c},
};
use smart_atm_core::gfx::Canvas;

/// First byte of every transfer: what the rest is.
const COMMANDS: u8 = 0x00;
const DATA: u8 = 0x40;

#[rustfmt::skip]
const INIT: &[u8] = &[
    COMMANDS,
    0xAE,       // display off
    0xD5, 0x80, // clock divider
    0xA8, 63,   // 64 rows
    0xD3, 0,    // no offset
    0x40,       // start at line 0
    0x8D, 0x14, // charge pump on (panel runs from 3.3V)
    0x20, 0,    // horizontal addressing
    0xA1, 0xC8, // rotate 180 degrees
    0xDA, 0x12, // COM pins
    0x81, 0xCF, // contrast
    0xD9, 0xF1, // precharge
    0xDB, 0x40, // VCOM level
    0xA4,       // show the RAM contents
    0xA6,       // not inverted
    0x2E,       // no scrolling
    0xAF,       // display on
];

/// Pages 0-7, columns 0-127: the next data byte is the top left corner.
const HOME: &[u8] = &[COMMANDS, 0x22, 0, 7, 0x21, 0, 127];

const PAGE: usize = 128;

pub struct Oled {
    i2c: I2c<'static, Blocking>,
    address: u8,
}

impl Oled {
    /// `None` if no OLED answers on either of the usual addresses.
    pub fn new(mut i2c: I2c<'static, Blocking>) -> Option<Self> {
        let address = [0x3C, 0x3D].into_iter().find(|&a| i2c.write(a, INIT).is_ok())?;
        Some(Self { i2c, address })
    }

    pub fn show(&mut self, canvas: &Canvas) -> Result<(), Error> {
        self.i2c.write(self.address, HOME)?;
        let mut buf = [DATA; 1 + PAGE];
        for page in canvas.bytes().as_chunks::<PAGE>().0 {
            buf[1..].copy_from_slice(page);
            self.i2c.write(self.address, &buf)?;
        }
        Ok(())
    }
}
