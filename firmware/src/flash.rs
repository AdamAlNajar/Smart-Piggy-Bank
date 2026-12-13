//! Lets the NVS library use the internal flash.

use embedded_storage::nor_flash::{
    ErrorType, NorFlash, NorFlashError, NorFlashErrorKind, ReadNorFlash,
};
use esp_hal::{
    Blocking,
    flash::{Error, Flash},
};
use esp_nvs::platform::{Crc, software_crc32};

/// Position of the "nvs" partition in partitions.csv.
pub const NVS_OFFSET: usize = 0x9000;
pub const NVS_SIZE: usize = 0x5000;

const WORD: usize = 4;
/// Words copied at a time. The HAL only takes aligned words in RAM, while the
/// NVS library passes plain bytes.
const CHUNK: usize = 64;

pub struct NvsFlash(pub Flash<'static, Blocking>);

#[derive(Debug)]
pub struct FlashError(Error);

impl NorFlashError for FlashError {
    fn kind(&self) -> NorFlashErrorKind {
        match self.0 {
            Error::NotAligned => NorFlashErrorKind::NotAligned,
            Error::OutOfBounds => NorFlashErrorKind::OutOfBounds,
            _ => NorFlashErrorKind::Other,
        }
    }
}

impl ErrorType for NvsFlash {
    type Error = FlashError;
}

impl ReadNorFlash for NvsFlash {
    const READ_SIZE: usize = WORD;

    fn read(&mut self, mut offset: u32, bytes: &mut [u8]) -> Result<(), FlashError> {
        if !bytes.len().is_multiple_of(WORD) {
            return Err(FlashError(Error::NotAligned));
        }
        let mut words = [0; CHUNK];
        for chunk in bytes.chunks_mut(CHUNK * WORD) {
            let words = &mut words[..chunk.len() / WORD];
            self.0.read(offset, words).map_err(FlashError)?;
            for (bytes, word) in chunk.as_chunks_mut::<WORD>().0.iter_mut().zip(words) {
                *bytes = word.to_ne_bytes();
            }
            offset += chunk.len() as u32;
        }
        Ok(())
    }

    fn capacity(&self) -> usize {
        self.0.capacity()
    }
}

/// Writing anywhere else would destroy the program.
fn check_in_partition(from: usize, to: usize) -> Result<(), FlashError> {
    if from >= NVS_OFFSET && from <= to && to <= NVS_OFFSET + NVS_SIZE {
        Ok(())
    } else {
        Err(FlashError(Error::OutOfBounds))
    }
}

impl NorFlash for NvsFlash {
    const WRITE_SIZE: usize = WORD;
    const ERASE_SIZE: usize = 4096;

    fn erase(&mut self, from: u32, to: u32) -> Result<(), FlashError> {
        check_in_partition(from as usize, to as usize)?;
        // Safety: the NVS partition holds no code and is not memory-mapped.
        unsafe { self.0.erase(from, to) }.map_err(FlashError)
    }

    fn write(&mut self, mut offset: u32, bytes: &[u8]) -> Result<(), FlashError> {
        check_in_partition(offset as usize, offset as usize + bytes.len())?;
        if !bytes.len().is_multiple_of(WORD) {
            return Err(FlashError(Error::NotAligned));
        }
        let mut words = [0; CHUNK];
        for chunk in bytes.chunks(CHUNK * WORD) {
            let words = &mut words[..chunk.len() / WORD];
            for (word, bytes) in words.iter_mut().zip(chunk.as_chunks::<WORD>().0) {
                *word = u32::from_ne_bytes(*bytes);
            }
            // Safety: see `erase`.
            unsafe { self.0.write(offset, words) }.map_err(FlashError)?;
            offset += chunk.len() as u32;
        }
        Ok(())
    }
}

impl Crc for NvsFlash {
    fn crc32(init: u32, data: &[u8]) -> u32 {
        software_crc32(init, data)
    }
}
