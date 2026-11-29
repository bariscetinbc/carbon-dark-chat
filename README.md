# Carbon

A dark desktop messaging companion built with Rust and `eframe`/`egui`.

Carbon opens on an empty session. You link a phone by scanning the QR code, and nothing from your chats is shown until that scan succeeds. Saved accounts stay in the switcher, but they are not opened automatically.

## Features

- Near-black and AMOLED dark themes with teal accents and roomy, soft controls
- QR linking with a real companion connection and text messages sent back to the phone
- Several saved accounts, an account switcher, search and chat filters
- Message delivery marks, replies, reactions, copy, forward and delete
- Settings for appearance and accounts; other messaging services open in their own app or web window
- A `--screenshot <file.png>` option that draws 120 frames, saves the window and exits

## Build and run

```sh
cargo build --release
cargo run --release
```

To capture a picture without taking focus:

```sh
cargo run -- --screenshot shots/now.png
```

On Windows the capture window is also placed behind other windows. On macOS and Linux it is left at its normal level because lowering it there can stop redraws.

## Privacy

At startup Carbon clears its stored companion links and local chat history. Chats, contact names and previews are ignored until a QR scan succeeds; a reconnect by itself never unlocks them. Local state lives in `data/`, which is not committed.

## Credits

The dark palette takes its colours from ZapFast and the feature set follows ZapZap. This is an independent rewrite, not affiliated with or endorsed by any messaging service. Built with [eframe](https://github.com/emilk/egui) and [whatsapp-rust](https://github.com/oxidezap/whatsapp-rust).
