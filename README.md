# Smart ATM in Rust

A coin bank for AED, JOD, BYN and USD with an OLED, four push buttons, a coin
acceptor and a PIN-protected lock.

| Folder | What's in it |
| :--- | :--- |
| `core` | State machine, balances, coin decoding, screens. No hardware, so it runs and is tested on a PC. |
| `firmware` | Connects `core` to the ESP32-S3 pins, using `esp-hal` (no Arduino, no ESP-IDF). |

Settings (PIN, coin tables, rates, timings) are in `core/src/config.rs`; pins
are at the top of `main` in `firmware/src/main.rs`.

## Buttons

Each button connects its pin to GND; no resistors needed.

| Button | Pin | Idle screen | PIN entry | Balances | "Box emptied?" |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Up | GPIO4 | next currency | digit +1 | | |
| Down | GPIO5 | previous currency | digit -1 | clear balances... | |
| OK | GPIO6 | enter PIN | next digit | | yes |
| Back | GPIO7 | | delete digit, or leave | lock | no |

The PIN is checked as soon as its last digit is confirmed.

Without buttons, type them in the serial monitor: `ok up up down`. Other
commands: `coin AED 0.50`, `pulse 2`, `status`.

## Build and flash

One-time setup, for the Xtensa version of Rust and the flashing tool:

```sh
cargo install espup espflash --locked
espup install --targets esp32s3
```

Then, with the board's "COM" USB port connected:

```sh
source ~/export-esp.sh      # in every new terminal; sh/bash/zsh syntax
cd firmware
cargo run --release         # builds, flashes, opens the serial monitor
```

`espflash.toml` makes it use the patched bootloader from `boot`, which this
board needs, and the partition layout of the Arduino version.

## Test on the PC

```sh
cd core
cargo test
```
