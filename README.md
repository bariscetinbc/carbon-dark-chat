# Carbon

A dark desktop messaging companion built with Rust and `eframe`/`egui`.

Carbon opens straight into WhatsApp. A previously linked account reopens its saved chats and reconnects in the background; a brand-new or unlinked account opens the QR screen. Other saved services stay in the switcher and open when you pick them.

When you link, your phone's Linked Devices list shows **Carbon**. If an older link still says "rust", unlink that device on the phone and scan the new code again.

## Downloads

Ready-to-run files are attached to the [latest release](https://github.com/bariscetinbc/carbon-dark-chat/releases/latest):

- **Linux:** `carbon-linux-x86_64.tar.gz` (extract, then run `./carbon`) or `carbon-x86_64.AppImage` (make it executable, then run it)
- **Windows:** `carbon-windows-x86_64.zip` (extract, then run `carbon.exe`)
- **macOS:** `Carbon-macos-arm64.dmg` for Apple silicon or `Carbon-macos-x86_64.dmg` for Intel

The Mac builds are ad-hoc signed, not notarized. If macOS blocks the first open, right-click the app and choose **Open**.

Version 1.0.2 is tagged as `v1.0.2`; earlier releases are `v1.0.1` and `v1.0.0`. To make another release, push a tag starting with `v` (for example `v1.1.0`). GitHub builds all four downloads and attaches them to that release automatically.

## Features

- Near-black and AMOLED dark themes with teal accents and roomy, soft controls
- QR linking with a real companion connection and text messages sent back to the phone
- Several saved accounts, an account switcher, search and chat filters
- Message delivery marks, replies, reactions, copy, forward, and editing or deleting messages you sent
- A searchable emoji picker that stays open while you choose, and faint chat wallpaper doodles
- Find in the open chat (`Ctrl+F`), chat search (`Ctrl+K`), new chat (`Ctrl+N`) and Settings (`Ctrl+S`) shortcuts
- Star a chat for the Favorites filter, copy its history or save it as a text file
- Display, chat and notification choices remembered between launches, with a short sound for incoming messages; other messaging services open in their own app or web window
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

Carbon remembers which accounts were confirmed by a phone. Those accounts reopen with their saved chats on the next launch while the link reconnects quietly. A new or deliberately unlinked account is asked to scan a QR code; unlinking also clears its saved chats. Local state lives in your user data folder (`~/.local/share/carbon` on Linux, `%APPDATA%\carbon` on Windows and `~/Library/Application Support/carbon` on macOS), never in the folder the app was built in.

## Credits

The dark palette takes its colours from ZapFast and the feature set follows ZapZap. This is an independent rewrite, not affiliated with or endorsed by any messaging service. Built with [eframe](https://github.com/emilk/egui) and [whatsapp-rust](https://github.com/oxidezap/whatsapp-rust).
