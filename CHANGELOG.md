# Changelog

All notable changes to Wyrdstone are documented in this file.

## [0.3.1] - 2026-12-23

### Fixed
- **Two Browser Tabs**: When the game is open in two browser tabs, a tab left behind no longer overwrites the progress saved by the other one, nor the backup it exported. It stops saving and shows a message that asks you to reload the page. A tab opened before this version is not protected and can still overwrite your save: close it or reload it.
- **Browser Save Copies**: In the browser, a save that the game cannot read is copied before a new one replaces it, and the game now tells you about it. New Saga and Import Backup also copy a save made by a newer version before they replace it. The last three copies stay in the browser, until you clear the site data. If no copy can be made, for example because the browser storage is full, the save is left as it is and nothing is saved: a message says so.
- **Full Browser Storage**: In the browser, a message on the title screen, in the village and on the voyage map tells you when your progress is not saved because the browser storage is full.

## [0.3.0] - 2026-12-23

### Added
- **Calm Sea**: A board with unlimited moves and no defeat, found in the Modes drawer. It pays nothing, remembers your longest cascade and how many runes you cleared, and is kept for later when you leave.
- **Survival**: Make a few moves last: cascades give some back, up to a maximum that shrinks as you play. Your score decides the spoils and the medal. A run costs Endurance to start; if you leave it, it is kept and resumed for free.

### Changed
- **Save Format**: The save format is now version 6. v0.2.3 opens a save written by this version in read-only mode, on an empty village or on a copy kept from before the update, and does not save what you play there. Do not reset, import or export a backup in v0.2.3: a reset or an import replaces your save (the newer one is copied aside first), and an export can overwrite your backup file. On Android, going back to v0.2.3 requires uninstalling, which deletes your progress and your backup file.

### Fixed
- **Wins Kept on Close**: A win decided by a move is saved as soon as that move lands, so closing the game while the last runes fall no longer loses it. A close during the short slide of the swap itself still loses the move.
- **Weekly Retreat**: A retreat from a medalled Weekly Challenge confirmed just as the last runes land is no longer paid twice.
- **Board Notices**: In portrait, a long notice over the board is set in smaller type, so it hides fewer runes.
- **Long Descriptions**: In a wide window, a long description in the right-hand panel of the board wraps instead of running past its edges.

## [0.2.3] - 2026-12-23

### Fixed
- **Unwanted Rune Moves**: On the board, a swipe is measured only from the finger that started it, so a second finger landing, moving or lifting no longer moves a rune held by the first.
- **Ignored Rune Moves**: A finger resting on the bars and buttons around the board, or landing beside the runes, no longer blocks or drops a move made with another finger.
- **Voyage Swipes**: On the voyage map, two fingers that touch the screen without swiping no longer change the realm, and a second finger landing during a swipe no longer cancels it or turns the page the wrong way.
- **Tool Aim**: A tool being aimed is kept when the system cancels the touch, instead of striking.
- **Swipes from a Selected Rune**: A swipe that starts on the selected rune moves it, and a swipe past the edge of the board deselects the rune instead of leaving it ready to swap at the next tap.
- **Stray Mouse Moves**: A click no longer continues a drag whose release came while the board was busy.
- **New Saga**: The confirmation of New Saga ignores a tap that comes less than 0.6 seconds after the one before, so a double tap or a burst of taps no longer erases the progress.
- **Village Shortcuts**: The shortcut line of the village menu says what `C`, `E` and `G` really do: Harvest, Modes and Clan.
- **French Browser Messages**: The French error messages of the browser page are written with their accents.

## [0.2.2] - 2026-12-22

### Fixed
- **Two-Finger Taps**: A button held by one finger no longer fires when another finger taps or lifts elsewhere, a button pressed just as another finger lifts waits for its own release, and a cancelled touch no longer fires when another finger lifts. A press is dropped if a finger that landed later lifts first.

## [0.2.1] - 2026-12-22

### Fixed
- **Won Boards**: A win is saved as soon as its celebration starts, so closing the browser tab, a crash or a forced stop during the animation no longer loses it.
- **Voyage Taps**: A message that appears or disappears on the voyage map no longer swallows the tap in progress.
- **Village and Board Taps**: A button pressed in the village or around the board still answers when a message, a harvest or the end of a move redraws the screen before the finger lifts. Moves, score and objectives keep counting meanwhile. If Undo or Divine Fury becomes ready during the press, it is used on release, provided the runes have stopped moving.
- **Very Short Touches**: A touch that starts and ends within a single frame now presses its button on every screen.

## [0.2.0] - 2026-12-22

### Added
- **The Great Voyage**: A campaign of nine realms and 54 stages sails from the fjord, with a painted map for each realm, up to three stars per stage, star chests and short dialogues with the people of the saga. It opens from the village map, the action bar or the Modes drawer.
- **First Fury Tip**: The first time Divine Fury is full, a bubble points at the Fury button. It shows once, closes on any tap and never blocks a move.
- **One Painted Fjord**: The village is now a single painted landscape where every building stands on its own piece of land and changes look from ruin to tier 3. Buildings carry one short name plate with their tier and a harvest bubble above the roof, the top bar shows resources on one line, and the Yggdrasil Wonder grows on its own shore.
- **Next Goal Card**: The village always shows the single most useful next step (reward to claim, quest, upgrade, daily board, boss) with one button, instead of a quest banner and a strip of claim buttons.
- **Painted Title, Stars and Board Frame**: New title artwork for wide and tall screens, painted stars, and a thin frame around the board.
- **Objective-Aware Hint**: The hint now suggests the move that helps the current objectives most. Yggdrasil Trials keep the plain legal-move hint.
- **Balance Report and Screen Captures**: `cargo run --release -p wyrdstone_core --example balance_report` plays every level with simulated players and prints win rates per patron, with and without Divine Fury. The optional `dev-capture` feature renders every screen to PNG files without opening a window.

### Changed
- **Real Boss Fights**: Boss Raids, the Gauntlet and voyage bosses use a larger Divine Fury gauge and hit points tuned from simulated games, so a fight lasts until its last moves.
- **Growing Expedition**: Expedition rune targets keep rising by two per wave instead of stopping at 36, up to four runes per move.
- **Closing the Game**: On Windows and Android, closing or leaving the game during a victory animation records the win. Closing during a Gauntlet or a medalled Weekly run keeps what a retreat would have paid, without breaking the win streak.
- **Fairer Village Levels**: 17 of the 18 village levels were retuned from simulated games: each building gets harder step by step, and timed levels leave at least 5 seconds per move. Divine Fury fills more slowly on village levels so that it is a highlight instead of an every-third-move habit.
- **Balanced Patrons**: Freya's Fury clears at most 5 runes of the most frequent colour, those in the way of your objectives first, and Odin's grants 1 extra move instead of 2. Before that, Freya won almost every level.
- **Readable Screens**: Body text is at least 14 px, accent buttons reach 4.5:1 contrast, touch targets are at least 48 px, drawers and side panels no longer cut their content, and the result screen has one clear main button and says how close a lost board was.
- **Economy**: Playing now pays more than waiting. Active harvests are ready every 15 minutes instead of 2, and the Offline Harvest Vault pays one cycle per hour away instead of every 30 minutes, from 1 hour of absence; its caps in hours are unchanged.

### Fixed
- **Weekly Challenge**: Reaching Bronze no longer ends the run: it goes on until Gold, and a strong finish can reach Legend. A medal is paid and saved the moment its score is reached, and restarting or leaving a medalled run keeps it.
- **Progress Across Modes**: A Trial no longer fixes the random seed of the boards played after it, Expedition waves and Weekly runs count for bounties and decrees, leaving the Gauntlet pays like a defeat, and Last Stand works in an Expedition.
- **Bounties and Clock**: Completed bounties left unclaimed are paid at the next day change and announced once no window hides the message. A save opened while the clock was far ahead no longer freezes daily and weekly content. Streaks, bounty progress and the weekly record survive a clock that is briefly behind.
- **Save Parsing**: Updated `serde_json` to 1.0.157, which closes three published advisories (RUSTSEC-2026-0649, 0650 and 0659).
- **Clear Messages**: Board messages wrap inside a phone screen, a lost Gauntlet lists what it paid, and a board that cannot be restarted says why.
- **Small Landscape Phones**: Boss facts, stars, objectives and the scroll hint stay inside their panels on 640x360 and 667x375 screens, and the victory screen no longer cuts its last row of buttons.
- **Web App Icon**: The web manifest declares real 192 px and 512 px icons.

## [0.1.0] - 2026-11-27

### Added
- **Mobile Fullscreen Portrait/Landscape, Drawers & PhoneLandscape Layout**: Added selectable Web fullscreen orientation locking (Portrait / Landscape via Fullscreen API and screen orientation lock with automatic resize/orientation syncing), a dedicated `PhoneLandscape` layout with slim Match-3 side rails and non-overlapping Fjord map pins, scrollable Match-3 mobile drawers (Objectives, Runes/Tools, Pause), compact mobile HUD/inspector/modals across Title, City, Match-3, and Result screens, and a standalone PWA web manifest (`web/manifest.webmanifest`).
- **Web (WASM32 / WebGL2) & GitHub Pages**: Added full `wasm32-unknown-unknown` browser support (`web/index.html`, responsive PC and smartphone canvas with safe-area padding and touch-scroll lock, browser `localStorage` primary/backup saves via `SaveData`, `js_sys::Date` wall-clock regen, WebAudio gesture unlock, `.github/workflows/pages.yml`, and CI `check-web` job).
- **True Endgame Loop (Cyclic Skald Pass, Endless Decrees, Yggdrasil Wonder & Nine Realms Ascension)**: Added infinite **Cyclic Skald's Path** resets (+15% reward scaling per cycle up to +150% with preserved overflow XP), infinite **Endless Jarl's Decrees** after Saga quests (bonus tool every 5th decree), the **10-stage Yggdrasil World-Tree Wonder** monument on the Fjord map (+harvest & Boss damage bonuses), and **Nine Realms Ascension** (Midgard -> Jotunheim -> Nidavellir -> Vanaheim -> Asgard with distinct realm atmospheres, scaled enemies/rewards, and preserved permanent unlocks).
- **Building Mastery 5-Star, Repeatable Collections, Valkyrie's Aid & Quick-Claim Bar**: Extended building progression to 5-Star Mastery with passive perks, made Realm Collections repeatedly chargeable for Glory and resources, added **Valkyrie's Aid** defeat recovery tiers, and added a one-tap **Quick-Claim** Fjord reward strip.
- **Adaptive PC + Android UX/UI & Input Polish**: Added responsive viewport layouts (`Portrait`, `Compact`, and `DesktopWide` dual side-rail Match-3 layout dedicating ~94% of vertical height to the board), Android `SafeAreaInsets` + `HapticEvent` hooks, 5-tab portrait Fjord bottom navigation bar, desktop in-place hover tooltips (`Tab`, `Q`, `E`, `G`, `F1`, `F`), animated Fjord harvest fly-to-HUD orbs, live two-booster fusion blast footprint and Super-Combo previews during swipe drag, and a Skald's Path XP progress bar on the Victory screen.
- **Retention Loop & Guided 90s FTUE**: Added 4-tier **Valhalla Flame** win streaks, 1x/run **Last Stand** defeat revive (preserving live board and streak), **Offline Harvest Vault** (8h-14h scaled by Great Hall tier, >=30 min absence), **Daily Bounties** (3 UTC contracts), free 10-tier **Skald's Path** reward track, guided fast first-board FTUE coaching, and progressive **PlayMode** milestone unlocks.
- **Endgame Depth (Patron Devotion, Weekly Challenge & Legend Ranks)**: Added a 5-tier **Patron Devotion Altar** per deity (+Fury speed, +score, Tier 3 starting Fury, Tier 5 Boss damage), deterministic **Weekly Seeded Challenges** with Bronze/Silver/Gold/Legend medals, and **Legend Ranks** beyond High King (+2% spoils per 250 Glory, capped at +40%).
- **Yggdrasil Trials & Ragnarok Gauntlet**: Added **6 zero-RNG Yggdrasil Trials** (`assets/data/trials.ron`) with tight move budgets, Par Seals, free entry, and instant 1-click Retry; added the 4-Boss **Ragnarok Gauntlet** rush facing Fenrir, Jormungandr, Surtr, and Hel consecutively with shared moves (+8 per stage) and carried-over Divine Fury and Ragnarok Overdrive.
- **Dual-Slot Amulets, Divine Synergies & War Draughts**: Reaching Great Hall Tier 2 unlocks a 2nd Amulet Band slot (`equipped_amulet_secondary`); pairing matching Patrons or two Tier-3 Amulets activates 5 **Divine Synergies**; the Runic Forge brews 3 single-raid **War Draughts** (Mead of Poetry, Valkyrie Elixir, Surtr's Brew).
- **Drakkar Expedition 2.0**: Upgraded roguelite runs with **6 collectible Expedition Relics**, **3 risk-reward Skald's Oaths**, 6 rotating obstacle board layouts, and **Wave-5 Boss encounters**.
- **Valhalla Blitz (75s Arcade Mode)**: Added a fast-paced timed score-attack mode with infinite moves, a x1-x8 Momentum Multiplier, +2s combo/booster time extensions, Divine Fury timer freezes, Bronze/Silver/Gold/Valkyrie medals, and Blitz records in Chronicles.
- **Tactical Combat Depth**: Added Patron **Favored Runes** (+50% Fury gain), **Ragnarok Overdrive** (3 turns of 2x score, +50% boss damage, and frost spread immunity), and **Boss Stagger & Exposed Wards** interrupting imminent ripostes.
- **UX Overhaul**: Streamlined hub header into logical groups with claimable notification badges, redesigned Building Inspector around a hero banner + compact difficulty selector, added live Match-3 star pips, 50% Boss Phase-2 HP threshold ticks, Pause Restart shortcut, touch tool AoE previews, late input buffering, inline Mead refills on Defeat, and booster-combo hint prioritization.
- **4th Mythological Boss (Hel), Daily Fjord Blessings & Collection Crests**: Added **Hel, Queen of Helheim** (`boss_hel`, Fog of War + `CurseRunes` riposte + painted portrait), deterministic UTC **Daily Fjord Blessings** (Odin's Favor, Njord's Breeze, Fenrir's Eclipse, Idunn's Grace) shown in Fjord City and applied to every board, and 5 painted Realm Collection emblems in the Collections modal.
- **Match-3 Comfort & Accessibility**: Added **Fast Animations (1.5x)** toggle in Settings and Match-3 Pause (persisted in `SaveData`), **1 Free Undo** per board (`Backspace` or HUD button), live drag-target cell highlight, full **keyboard grid navigation** (Arrow keys + `Enter`), and separated static (`BoardStaticEntity`) vs dynamic Match-3 sprite layers to eliminate per-step board flicker.
- **Patron God Signature VFX, Amulet Artwork & Living Fjord Embers**: Distinct Divine Fury animations per Patron God (Thor lightning bolts, Freya golden sunburst, Loki spinning violet vortex, Odin runic ring), 5 painted Nordic Amulet medallion icons, and rising warm embers on rebuilt Fjord structures.
- **Win Streak, 2-Phase Mythological Bosses & Cursed Runes**: Consecutive victories (`win_streak >= 2`) award a free starting booster; Fenrir, Jormungandr, and Surtr enrage below 50% HP with a new weakness and stronger riposte; Legendary boards and late Expedition waves feature countdown Cursed Runes.
- **Portrait Ergonomics & Targeted Fjord Updates**: Compact icon-and-count Match-3 bottom bar on narrow portrait screens (`< 760px`) preserving board size, plus in-place Endurance text updates on Fjord City avoiding full UI rebuilds.
- **Release Automation & Save Backup**: Automated `.github/workflows/release.yml` building Windows `.exe` and Android ARM64 `.apk` on `v*` tags, plus one-click JSON Backup Export/Import (`wyrdstone_backup.json`) in Settings.
- **Heimdall's Watchtower (6th Fjord Building)**: New cliffside beacon building (`watchtower`) with painted artwork, 3 Match-3 boards (`watchtower_1..3`), passive tributes, and +15% Divine Fury charge per tier.
- **Saga Chapter 2 Quests (`q16`-`q18`)**: New quests tied to Mythological Boss Raids, Endless Drakkar Expeditions, and Heimdall's Watchtower.
- **Clan Rank Passive Perks & Live Feat Progress**: Clan Ranks (Scout -> Huscarl -> Jarl -> High King) now grant passive spoils (+5%/+10%/+15%) and starting Divine Fury (+10/+20/+30); locked Skalds' Feats display live numeric progress (`done/target`).
- **Persisted Endless Expedition**: Active runs are saved in `SaveData` (schema v5) and can be resumed directly from Fjord City without re-spending Endurance.
- **Dedicated Boss Raid Audio & VFX**: Intense Boss Raid BGM track, distinct Divine Fury war-horn and Boss Riposte roar SFX, 2-stage `Bifrost + Line/Bomb` super-combo charge animation, and golden halo highlights on adjacent booster pairs.
- **Match-3 Pause Quick Settings**: Mute, BGM/SFX volume, and Colorblind Badges toggles directly inside the Match-3 Guide/Pause overlay.
- **UI Scrolling & Typography Guard**: Full mouse-wheel and Android touch-drag scrolling with HiDPI clamping and scroll-offset memory across all modals and the Building Inspector; automated recursive Typography Guard test (`TEST-09`).
- **Data-Driven Gameplay Tuning**: Login tribute table, daily streak scaling and tools, win-streak boosters, clan rank perks, building bonuses and upgrade perks, amulet tier steps, mastery ladder, star thresholds, daily blessings, patron fury values, Daily Trial generation, Endless Expedition pacing and boons, and boss damage/phase/curse tuning now live in `balance.ron` and the content RON files; achievements declare their unlock condition in `achievements.ron`. Bundled data is validated at startup (cross-references, ranges, reserved ids), and golden tests pin the previous numbers so the move changed no value.
- **Externalized RON Data**: Moved Skalds' Feats (`achievements.ron`), Clan Rank thresholds (`balance.ron`), and per-building passive harvest yields (`buildings.ron`) out of Rust code.

### Changed
- **Mobile Play Area, UX & Contrast Polish**: Maximized Match-3 board size in both Portrait (`4px` side margins, compact mobile frame/HUD clearances) and PhoneLandscape fullscreen (board-first dynamic side rails from `122-210px`, scrollable right rail, compact top-bar mode below `760px` width, wide-phone `< 500px` tall landscape classification, Portrait Fjord aspect preservation without image stretching, orientation-aware Android safe areas in `PreUpdate`, `visualViewport` + `:fullscreen` web sync, full 44px Title utility hit targets, 1-tap City drawer switching above the scrim, and WCAG AA contrast on Title Fullscreen/Windowed buttons).
- **Dependabot & Dependencies**: Grouped weekly Dependabot updates by ecosystem (Cargo and GitHub Actions) with ignore rules for pinned `bevy`/`bevy_winit` (`=0.15.2`) and `rand >= 0.9.0`; updated `ron` to `0.12`, `directories` to `6.0`, and GitHub Actions workflow pins (`actions/checkout` v7, `actions/upload-artifact` v7, `actions/download-artifact` v8, `softprops/action-gh-release` v3).
- **Single Turn Engine**: Match-3 turn resolution (swaps, tools, Divine Fury, cascades, relic drops, end-of-turn hooks, victory boosters) now runs through one step machine in `wyrdstone_core`; the animation layer only plays its steps. A differential fuzz against the previous behaviour proves the move changed no rule. Clear order is now deterministic.

### Fixed
- **Web Fullscreen, Contrast & Mobile Layout Alignment**: Cleaned up pending fullscreen tap listeners on entry/exit and auto-localized Web loader/error copy (EN/FR), fixed Title teal `Windowed` button WCAG AA contrast on spawn and unhover, routed PhoneLandscape flying orbs into side rails, centered victory banners on `board_center_y`, preserved Gauntlet stage geometry across transitions, eliminated 16:9 Fjord backdrop stretch in Portrait, and wrapped narrow PhoneLandscape top bars cleanly.
- **Fjord Map Buildings**: Buildings fill their sprite box again and stay anchored to their terrain spot on every window size; rebuilt buildings show their tier stars and the chapter dialogue opens after the rise animation.
- **Board Clearance**: More space is reserved under the Match-3 board so the tool bar no longer overlaps it.
- **Unwinnable Content**: `meadery_1` now targets a rune that actually spawns; Expedition wave 1 only targets runes inside its pool; Daily Trial relics never land on blocked cells. Data-feasibility tests cover every bundled level, a full year of dailies, and Expedition waves.
- **Board Dead-Ends**: The shuffle fallback is verified, swaps must form a match involving a swapped cell (hints agree), and unshufflable boards are regenerated instead of soft-locking.
- **Save Safety**: An unreadable save is never overwritten: it is copied aside, the `.bak` is tried, and the session stays read-only (with a persistent warning) while the original could still load. Saves are fsynced and a rotating `.bak` is kept.
- **Newer-Version Saves**: A save written by a newer Wyrdstone is never treated as corrupt nor overwritten: the session is read-only with a dedicated warning, and an explicit New Saga or Import first preserves the newer files (`.newer-*`, `.bak-newer-*`) and aborts if that copy fails. Loaded saves are sanitized (tiers, stars, streaks, energy clamped; resource arithmetic saturates).
- **Login Tribute**: Rolling the clock back can no longer re-claim the daily tribute.
- **Match-3 Polish**: Stale hint glows reset, Undo restores the stats of the undone move, the countdown pauses during cascades, mute refreshes the HUD, HUD texts update in place during cascades, and embers/overlays follow window resizes.
- **UI Polish**: Scrollbars only appear when content overflows, BGM volume shows real percentages, Continue is offered only when real progress exists, Reduced Motion covers city build animations, and button enabled state is explicit.
- **Android Platform**: Save path from the app's internal data dir, BGM paused and progress saved on suspend, Back button mapped to Escape (City -> Title -> quit), packaging switched to NativeActivity with full `configChanges`, signed release APK via repository secrets, and CI now builds the Android APK.
- **Endurance Regen**: Driven by the wall clock, so time spent in the background or asleep is credited.
- **Touch & UI**: Buttons fire on release so touch scrolling never buys or picks anything; notices show as a toast on the hub and Title; portrait pins no longer overlap; every chapter speaker has a portrait; Undo state refreshes; HUD clicks no longer reach the board; text on accent buttons meets 4.5:1 contrast; tappable controls are at least 44 px; composite UI strings come from locale templates; the Windows build no longer opens a console.
- **Fog of War**: Prevented invisible matches inside fog, fog-targeted Bifrost Prisms, hidden starting/Fury boosters, and shuffle deadlocks on fogged tiles.
- **Free Tools & Divine Fury**: Stopped free tools and Patron Fury from ticking Boss Riposte counters or triggering Niflheim Frost spread.
- **Eye of Odin Amulet (Tiers 1-3)**: Scaled starting boosters from 1 to 3 across upgrade tiers and updated the Amulets modal to show live scaled effects.
- **Boss & Daily Rewards**: Applied reward multipliers (Freya's Fury, Amulets, Longship Dock, Clan Rank, remaining moves) to Boss Raids and displayed streak-scaled rewards on Daily Trial victory.
- **UI & State Polish**: Cleared `active_expedition` on Retreat and Expedition Boons close/Escape, timed Boss portrait hit-flash reset, prevented nested Harvest buttons from triggering parent pin selection, synced global `M` mute shortcut with Title/City labels, removed unused `city.panel.building.cost` locale key, and avoided full board rebuilds on invalid adjacent clicks.
