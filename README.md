# Smart ATM in Rust

A port of the C++ firmware in `../src`, with the same screens, keys, serial
commands and saved balances.

| Folder | What's in it |
| :--- | :--- |
| `core` | State machine, balances, coin decoding, screens. No hardware, so it runs and is tested on a PC. |
| `firmware` | Connects `core` to the ESP32-S3 pins, using `esp-hal` (no Arduino, no ESP-IDF). |

Settings (PIN, coin tables, rates, timings) are in `core/src/config.rs`; pins
are at the top of `main` in `firmware/src/main.rs`.

## Build and flash

One-time setup, for the Xtensa version of Rust and the flashing tool:

```sh
cargo install espup espflash --locked
espup install --targets esp32s3
```

Then, with the board's "COM" USB port connected:

```sh
source ~/export-esp.sh      # in every new terminal; sh/bash/zsh syntax
cd rust/firmware
cargo run --release         # builds, flashes, opens the serial monitor
```

`espflash.toml` makes it use the patched bootloader from `../boot`, which this
board needs, and the partition layout of the Arduino version.

## Test on the PC

```sh
cd rust/core
cargo test
```

`tests/cpp_parity.rs` replays a recording of the original C++ code and checks
that every log line and every pixel is the same. If you change a screen or a
setting on purpose, that test will fail: delete it once the C++ version is gone.
