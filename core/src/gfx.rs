//! A 128x64 framebuffer with the few drawing operations the screens need.
//! Pixel-compatible with Adafruit_GFX, from which the text and circle
//! algorithms are ported.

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
    /// Draws one character (if `canvas` is given), extends the horizontal
    /// `bounds` of the text by it and returns the x of the next one.
    fn put(self, c: u8, x: i32, y: i32, bounds: &mut Bounds, canvas: Option<&mut Canvas>) -> i32 {
        match self {
            Font::Classic(size) => {
                bounds.extend(x, x + 6 * size - 1);
                if let Some(canvas) = canvas {
                    for (col, bits) in fonts::classic(c).iter().enumerate() {
                        for row in (0..8).filter(|row| bits >> row & 1 == 1) {
                            let (px, py) = (x + col as i32 * size, y + row * size);
                            canvas.fill_rect(px, py, size, size, canvas.text_color);
                        }
                    }
                }
                x + 6 * size
            }
            Font::Org => {
                let Some(glyph) = fonts::org(c) else { return x };
                let (w, h) = (glyph.width as i32, glyph.height as i32);
                bounds.extend(x, x + w - 1);
                if let Some(canvas) = canvas {
                    for i in 0..w * h {
                        let byte = fonts::ORG_BITMAPS[glyph.offset as usize + i as usize / 8];
                        if byte << (i % 8) & 0x80 != 0 {
                            let (px, py) = (x + i % w, y + glyph.y_offset as i32 + i / w);
                            canvas.pixel(px, py, canvas.text_color);
                        }
                    }
                }
                x + glyph.advance as i32
            }
        }
    }
}

/// Leftmost and rightmost pixel column of a text.
#[derive(Clone, Copy)]
struct Bounds {
    min: i32,
    max: i32,
}

impl Bounds {
    const EMPTY: Self = Self { min: i32::MAX, max: -1 };

    fn extend(&mut self, min: i32, max: i32) {
        self.min = self.min.min(min);
        self.max = self.max.max(max);
    }

    fn width(self) -> i32 {
        if self.max >= self.min { self.max - self.min + 1 } else { 0 }
    }
}

/// Prints (or, without a canvas, only measures) formatted text.
struct TextWriter<'a> {
    font: Font,
    x: i32,
    y: i32,
    bounds: Bounds,
    canvas: Option<&'a mut Canvas>,
}

impl Write for TextWriter<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.bytes() {
            let canvas = self.canvas.as_deref_mut();
            self.x = self.font.put(c, self.x, self.y, &mut self.bounds, canvas);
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

    /// `r` must be at most half of the shorter side.
    pub fn fill_round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32) {
        self.fill_rect(x + r, y, w - 2 * r, h, Color::White);

        // Left and right edge, column by column along a midpoint circle.
        let (left, right, top) = (x + r, x + w - r - 1, y + r);
        let delta = h - 2 * r;
        let mut column = |dx: i32, dy: i32| {
            self.vline(right + dx, top - dy, 2 * dy + delta);
            self.vline(left - dx, top - dy, 2 * dy + delta);
        };
        let (mut f, mut ddf_x, mut ddf_y) = (1 - r, 1, -2 * r);
        let (mut cx, mut cy) = (0, r);
        let (mut px, mut py) = (cx, cy);
        while cx < cy {
            if f >= 0 {
                cy -= 1;
                ddf_y += 2;
                f += ddf_y;
            }
            cx += 1;
            ddf_x += 2;
            f += ddf_x;
            if cx < cy + 1 {
                column(cx, cy);
            }
            if cy != py {
                column(py, px);
                py = cy;
            }
            px = cx;
        }
    }

    pub fn print(&mut self, x: i32, y: i32, text: impl fmt::Display) {
        let font = self.font;
        let mut writer = TextWriter { font, x, y, bounds: Bounds::EMPTY, canvas: Some(self) };
        // TextWriter never fails.
        let _ = write!(writer, "{text}");
    }

    pub fn print_centered(&mut self, y: i32, text: impl fmt::Display) {
        let bounds = self.measure(&text);
        let x = (WIDTH - bounds.width()) / 2;
        self.print(x - if bounds.width() > 0 { bounds.min } else { 0 }, y, text);
    }

    /// Text that ends just before column `x_right`.
    pub fn print_right(&mut self, x_right: i32, y: i32, text: impl fmt::Display) {
        let width = self.measure(&text).width();
        self.print(x_right - width, y, text);
    }

    fn measure(&self, text: &impl fmt::Display) -> Bounds {
        let mut writer =
            TextWriter { font: self.font, x: 0, y: 0, bounds: Bounds::EMPTY, canvas: None };
        let _ = write!(writer, "{text}");
        writer.bounds
    }
}
