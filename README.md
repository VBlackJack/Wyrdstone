[Version française](README.fr.md)

# Wyrdstone

**Wyrdstone** is a Norse mythology Match-3 and fjord village reconstruction game written in **Rust** with **Bevy 0.15**, targeting **Windows**, **Android**, and **Web (WASM32 / WebGL2)**.

## Play in Browser (PC & Smartphone)

Play directly without installing anything on desktop or mobile (maximized Portrait and PhoneLandscape board layouts including wide smartphones, selectable Portrait/Landscape fullscreen mode with `visualViewport` sync, collapsible scrollable mobile Match-3 drawers, touch gestures, standalone PWA support, and automatic browser `localStorage` progression):

- **Browser version**: <https://vblackjack.github.io/Wyrdstone/>. It follows the `main` branch, so it can be slightly ahead of the last release. Progress stays in this browser: clearing the site data deletes it.

## Download

- **Windows**: download `wyrdstone-vX.Y.Z-windows-x64.exe` from the [latest release](https://github.com/VBlackJack/Wyrdstone/releases/latest) and run it. There is nothing to install. 64-bit Windows.
- **Android**: install `wyrdstone-vX.Y.Z-android-arm64.apk` from the same page. Android 8.0 or later, 64-bit ARM. To update, install the new file over the old one: uninstalling deletes your progress.

What changed is in the [release notes](docs/release-notes) and the [changelog](CHANGELOG.md).

## Features

- **Match-3, Divine Fury & Ragnarok Overdrive**: 6 Norse elemental runes, Line Bolts, Surtr Bombs, Bifrost Shards (`Bifrost + Line/Bomb` super-combos with live drag fusion blast previews), Ice Plates, Fenrir Chains, Frost Crates, Buried Relics, Bifrost Portals, spreading Niflheim Frost, **Niflheim Fog of War**, countdown **Cursed Runes**, live AoE tool previews (mouse & touch), late swap buffering, hints that follow your objectives, guided FTUE onboarding, **1 Free Undo** (`Backspace`), **Fast Animations (1.5x)**, keyboard grid navigation (Arrows + `Enter`), adaptive **DesktopWide** / **PhoneLandscape** side-rails + **Portrait** drawer HUD, **Valhalla Bonus** victory lightning cascade, **Valkyrie's Aid** recovery tiers on defeat, **Colorblind badges**, **Patron Favored Runes** (+50% Fury), **Divine Fury** per Patron God (Thor, Freya, Loki, Odin) with **5-Tier Patron Devotion Altars**, and **Ragnarok Overdrive** (2x score, +50% boss damage, frost immunity).
- **Mythological Boss Raids, Ragnarok Gauntlet, Weekly Challenge, Valhalla Blitz, Calm Sea, Survival & Trials**: Challenge **Fenrir**, **Jormungandr**, **Surtr**, and **Hel, Queen of Helheim** (2-phase encounters with **Stagger & Exposed Wards**), enter the 4-Boss **Ragnarok Gauntlet** rush with shared moves and carried Fury/Overdrive, compete on deterministic **Weekly Seeded Challenges** for Bronze/Silver/Gold/Legend medals, sprint through **75s Valhalla Blitz** arcade runs (x1-x8 momentum, time extensions, Valkyrie medals), play the **Daily Trial**, a new board every day with growing streak rewards, drift on the **Calm Sea** with unlimited moves and no defeat, hold out in **Survival** on the few moves that cascades give back, or tackle **6 zero-RNG Yggdrasil Trials** with Gold Seals and instant 1-click resets.
- **The Great Voyage**: Sail from the fjord through a campaign of **nine realms** (from Midgard to Asgard) and **54 stages**, each realm with its own painted map, board shapes, short dialogues and **three star chests**. Boss stages close several realms, and every stage can be replayed for a better star rating.
- **Drakkar Expedition 2.0, Retention Loops & Living Fjord**: Push roguelite **Drakkar Expeditions** with **6 Expedition Relics**, **3 Skald's Oaths**, 6 rotating board layouts, and a **Boss every 5 waves**; build **Valhalla Flame** streaks, invoke **Last Stand**, claim the **Offline Harvest Vault**, follow the **Next Goal** card that leads to the closest reward or upgrade, complete rotating **Daily Bounties** on the infinite **Cyclic Skald's Path** (+15% reward scaling per cycle up to +150% with preserved overflow XP), rebuild 6 structures up to **5-Star Building Mastery** with **Dual-Slot Amulets** and **5 Divine Synergies**, brew **War Draughts**, complete 12 Skalds' Feats and 18 Saga quests followed by infinite **Endless Jarl's Decrees** (bonus tool every 5th decree), recharge **5 Repeatable Realm Collections**, grow the **10-Stage Yggdrasil World-Tree Wonder** (+spoils, harvest & Boss damage), start the village again through the **Nine Realms Ascension**, which visits five realms in turn (Midgard, Jotunheim, Nidavellir, Vanaheim, Asgard), each with its own atmosphere, and keeps permanent unlocks, and export/import JSON backups (a file on Windows and Android, a copy kept in the same browser on the web).

## Controls

- **Mouse and touch**: drag a rune towards its neighbour, or tap a rune and then the one next to it.
- **On the board**: arrows and `Enter` to pick and swap, `Space` or `F` for Divine Fury, `1` to `6` for the tools, `H` for a hint, `Backspace` to undo, `Esc` for the pause menu.
- **In the village**: `1` to `6` or `Tab` to open a building, then `Enter` to play its level, `C` to collect every harvest, `Q` for the quest (the `A` key on an AZERTY keyboard), `E` for the game modes, `G` for the clan, `F1` for the guide.
- **On the voyage map**: swipe or use the left and right arrows to change realm, `Enter` to open the next stage when its realm is on screen.
- **Everywhere**: `M` mutes the sound (the `,` key on an AZERTY keyboard) and `Esc` goes back, like the Android Back button. On Windows, `F11` switches to fullscreen.

## Your Progress

- **Windows**: `%LOCALAPPDATA%\julienbombled\Wyrdstone\data\wyrdstone_save.json`, with the previous save next to it in `wyrdstone_save.json.bak`.
- **Android**: in the private storage of the app. Uninstalling the game deletes it.
- **Browser**: in the `localStorage` of the site. Clearing the site data deletes it. Play in one tab at a time: once another tab has saved, a tab left open stops saving and asks you to reload the page. A save that the game cannot read, or one from a newer version that New Saga or Import Backup replaces, is first copied under the key `wyrdstone_save_copies`, a JSON list of the last three texts, oldest first.

Export Backup writes `wyrdstone_backup.json` next to the save on Windows, and in the external files folder of the app on Android. Uninstalling the game deletes that folder too: copy the file to a computer first if you want to keep it. In a browser, the backup stays in the same browser, and clearing the site data deletes it too.

## Architecture

- `crates/wyrdstone_core`: Pure Rust game logic (Great Voyage campaign, Match-3 board, gravity, portals, frost spread, cascades, boosters, Patron Gods, Ragnarok Overdrive, Boss Raids, Ragnarok Gauntlet, Valhalla Blitz, Calm Sea, Survival, Yggdrasil Trials, Endless Expedition 2.0, Cyclic Skald Pass, Endless Decrees, Yggdrasil Wonder, Nine Realms Ascension, Dual Amulets & Synergies, i18n EN/FR, atomic JSON save).
- `crates/wyrdstone_game`: Bevy 2D presentation layer with one painted fjord map and Norse artwork, modular `city_ui/` and `match3_scene/` scenes, mouse-wheel + touch scrolling, procedural WAV audio (with dedicated Boss Raid BGM), responsive mouse + touch input, Android `NativeActivity` integration (`cargo-apk`), and WASM32 WebGL2 browser support with `localStorage` persistence.
- `web/`: EN/FR auto-localized browser shell (`web/index.html`) and PWA manifest (`web/manifest.webmanifest`) supporting PC widescreen and mobile Portrait/Landscape fullscreen orientation lock with `visualViewport` / `:fullscreen` sync, safe-area padding, and touch-scroll lock.
- `assets/locales/`: English (`en.json`) and French (`fr.json`) localization tables.
- `assets/data/`: Externalized RON data (`balance.ron`, `buildings.ron`, `levels.ron`, `quests.ron`, `amulets.ron`, `collections.ron`, `tool_shop.ron`, `bosses.ron`, `achievements.ron`, `trials.ron`, `voyage.ron`).
- `assets/sprites/`, `assets/fonts/`: artwork and fonts, built into the game. The fonts (Cinzel Decorative, Inter) are under the SIL Open Font License 1.1.
- `android/res/`: Android launcher icon.
- `docs/release-notes/`, `docs/fr/release-notes/`: release notes in English and French.

## Build and Run (PowerShell)

Prerequisites: Rust 1.97.1, the version used by CI (older ones are not tested), and on Windows the Visual Studio C++ build tools with the Windows SDK.

### Checks

These checks run on every pull request:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

### Windows

```powershell
cargo run --bin wyrdstone
```

### Developer Tools

```powershell
cargo run --release -p wyrdstone_core --example balance_report
cargo run -p wyrdstone_game --bin wyrdstone --features dev-capture
```

The first command prints the win rates of simulated players. The second writes a picture of every screen to `local/captures`, without reading or changing your save.

To play the real board with simulated fingers in a hidden window, at phone sizes and pixel ratios (about five minutes, one `PLAY PASS` or `PLAY FAIL` line per check):

```powershell
$env:WYRDSTONE_CAPTURE_PLAY = "1"
cargo run -p wyrdstone_game --bin wyrdstone --features dev-capture
Remove-Item Env:WYRDSTONE_CAPTURE_PLAY
```

### Web (WASM32 / Browser)

Prerequisites: Rust target `wasm32-unknown-unknown` and `wasm-bindgen-cli` in the exact version of `wasm-bindgen` in `Cargo.lock` (0.2.130 today).

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo build --profile wasm-release --locked --target wasm32-unknown-unknown --bin wyrdstone
wasm-bindgen --out-dir dist --out-name wyrdstone --target web --no-typescript target/wasm32-unknown-unknown/wasm-release/wyrdstone.wasm
Copy-Item web/index.html dist/index.html
Copy-Item web/manifest.webmanifest dist/manifest.webmanifest
Copy-Item -Recurse -Force web/icons dist/
```

Serve `dist/` over any local HTTP server (for example `python -m http.server -d dist 8080`) and open `http://localhost:8080`. Automated deployments to GitHub Pages run via `.github/workflows/pages.yml` on pushes to `main`.

### Android (ARM64 APK)

Prerequisites: Android SDK with platform 35 and build-tools 35.0.0, NDK 27.2.12479018, a JDK, the environment variables `ANDROID_HOME` and `ANDROID_NDK_HOME`, the Rust target `aarch64-linux-android`, and `cargo-apk`.

```powershell
rustup target add aarch64-linux-android
cargo install cargo-apk --version 0.10.0 --locked
cargo apk build -p wyrdstone_game --lib
```

The APK is written to `target/debug/apk/wyrdstone_game.apk`. A release build (`--release`) needs a signing keystore, described in the next section.

### Release signing (Android)

The release workflow signs the APK with a keystore stored in two GitHub repository secrets:

- `ANDROID_KEYSTORE_BASE64`: the keystore file, base64 encoded.
- `ANDROID_KEYSTORE_PASSWORD`: the keystore password.

Create the keystore once and keep it safe (losing it prevents updating installed apps):

```powershell
keytool -genkeypair -v -keystore release.keystore -alias wyrdstone -keyalg RSA -keysize 2048 -validity 10000
[Convert]::ToBase64String([IO.File]::ReadAllBytes("release.keystore")) | Set-Clipboard
```

Paste the clipboard content into `ANDROID_KEYSTORE_BASE64`. The job fails with a clear error if either secret is missing. Locally, set `CARGO_APK_RELEASE_KEYSTORE` and `CARGO_APK_RELEASE_KEYSTORE_PASSWORD` before `cargo apk build -p wyrdstone_game --lib --release`.

## License

Copyright 2026 Julien Bombled - Licensed under the [Apache License 2.0](LICENSE).
