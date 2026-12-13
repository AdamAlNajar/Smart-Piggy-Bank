//! A 128x64 framebuffer with the few drawing operations the screens need.
//! Pixel-compatible with Adafruit_GFX, from which the fonts come.

use core::fmt::{self, Write};

use crate::fonts;

pub const WIDTH: i32 = 128;
pub const HEIGHT: i32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Black,
    White,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    /// 5x7 font in a 6x8 cell, scaled by this factor. `y` is the TOP of the text.
    Classic(i32),
    /// Tiny proportional font. `y` is the BASELINE of the text.
    Org,
}

impl Font {
    /// Width of a character's pixels and the distance to the next character.
    fn size(self, c: u8) -> (i32, i32) {
        match self {
            Font::Classic(scale) => (6 * scale, 6 * scale),
            Font::Org => fonts::org(c).map_or((0, 0), |g| (g.width as i32, g.advance as i32)),
        }
    }
}

/// Prints (or, without a canvas, only measures) formatted text.
struct TextWriter<'a> {
    font: Font,
    x: i32,
    y: i32,
    /// Where the pixels of the text end.
    right: i32,
    canvas: Option<&'a mut Canvas>,
}

impl Write for TextWriter<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.bytes() {
            if let Some(canvas) = &mut self.canvas {
                canvas.draw_char(c, self.x, self.y);
            }
            let (width, advance) = self.font.size(c);
            self.right = self.right.max(self.x + width);
            self.x += advance;
        }
        Ok(())
    }
}

pub struct Canvas {
    /// SSD1306 layout: 8 pages of 128 bytes, each byte a column of 8 pixels
    /// with the top one in bit 0.
    buf: [u8; (WIDTH * HEIGHT / 8) as usize],
    pub font: Font,
    pub text_color: Color,
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

impl Canvas {
    pub const fn new() -> Self {
        Self {
            buf: [0; (WIDTH * HEIGHT / 8) as usize],
            font: Font::Classic(1),
            text_color: Color::White,
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.buf
    }

    pub fn clear(&mut self) {
        *self = Self::new();
    }

    /// Anything outside the screen is ignored.
    pub fn pixel(&mut self, x: i32, y: i32, color: Color) {
        if (0..WIDTH).contains(&x) && (0..HEIGHT).contains(&y) {
            let byte = &mut self.buf[(x + y / 8 * WIDTH) as usize];
            let bit = 1 << (y % 8);
            match color {
                Color::White => *byte |= bit,
                Color::Black => *byte &= !bit,
            }
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        for py in y..y + h {
            for px in x..x + w {
                self.pixel(px, py, color);
            }
        }
    }

    pub fn hline(&mut self, x: i32, y: i32, w: i32) {
        self.fill_rect(x, y, w, 1, Color::White);
    }

    pub fn vline(&mut self, x: i32, y: i32, h: i32) {
        self.fill_rect(x, y, 1, h, Color::White);
    }

    /// Outline only.
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.hline(x, y, w);
        self.hline(x, y + h - 1, w);
        self.vline(x, y, h);
        self.vline(x + w - 1, y, h);
    }

    /// White box with rounded corners.
    pub fn fill_round_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        // Three overlapping boxes, from widest to tallest.
        for (dx, dy) in [(0, 2), (1, 1), (2, 0)] {
            self.fill_rect(x + dx, y + dy, w - 2 * dx, h - 2 * dy, Color::White);
        }
    }

    fn draw_char(&mut self, c: u8, x: i32, y: i32) {
        let color = self.text_color;
        match self.font {
            Font::Classic(scale) => {
                for (col, bits) in (0..).zip(fonts::classic(c)) {
                    for row in (0..8).filter(|row| bits >> row & 1 == 1) {
                        self.fill_rect(x + col * scale, y + row * scale, scale, scale, color);
                    }
                }
            }
            Font::Org => {
                let Some(glyph) = fonts::org(c) else { return };
                let (w, h) = (glyph.width as i32, glyph.height as i32);
                let top = y + glyph.y_offset as i32;
                for i in 0..w * h {
                    let byte = fonts::ORG_BITMAPS[glyph.offset as usize + i as usize / 8];
                    if byte << (i % 8) & 0x80 != 0 {
                        self.pixel(x + i % w, top + i / w, color);
                    }
                }
            }
        }
    }

    pub fn print(&mut self, x: i32, y: i32, text: impl fmt::Display) {
        let font = self.font;
        // TextWriter never fails.
        let _ = write!(TextWriter { font, x, y, right: 0, canvas: Some(self) }, "{text}");
    }

    pub fn print_centered(&mut self, y: i32, text: impl fmt::Display) {
        self.print((WIDTH - self.text_width(&text)) / 2, y, text);
    }

    /// Text that ends just before column `x_right`.
    pub fn print_right(&mut self, x_right: i32, y: i32, text: impl fmt::Display) {
        self.print(x_right - self.text_width(&text), y, text);
    }

    fn text_width(&self, text: &impl fmt::Display) -> i32 {
        let mut writer = TextWriter { font: self.font, x: 0, y: 0, right: 0, canvas: None };
        let _ = write!(writer, "{text}");
        writer.right
    }
}
