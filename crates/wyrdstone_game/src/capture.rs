/*
 * Copyright 2026 Julien Bombled
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! Headless-style visual review tool, compiled only with the `dev-capture` feature.
//!
//! Drives the real game in a hidden window through a fixed list of screens and viewports and
//! writes one PNG per screen. The player's save is never read nor written: with this feature
//! the save path resolves to `None`, so all progress stays in memory.

use crate::match3_scene::play_check::move_points;
use crate::match3_scene::{Match3Drawer, Match3UiAction};
use crate::scroll::UiScrollMemory;
use crate::state::{now_unix_secs, today_day_index, ActiveModal, AppState, GameContext};
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::input::InputSystem;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot, ScreenshotCaptured};
use bevy::ui::UiSystem;
use bevy::window::PrimaryWindow;
use bevy::winit::{UpdateMode, WinitSettings};
use rand::rngs::StdRng;
use rand::SeedableRng;
use std::path::PathBuf;
use wyrdstone_core::{
    voyage_chest_id, voyage_stage_id, CityState, EndlessMode, Language, LevelOutcome, PatronGod,
    ResourceBundle, HUB_BUILDING_ID,
};

/// Directory receiving the PNG files (created when missing).
const ENV_CAPTURE_DIR: &str = "WYRDSTONE_CAPTURE_DIR";
/// Optional comma-separated list of substrings; only matching shots are taken.
const ENV_CAPTURE_FILTER: &str = "WYRDSTONE_CAPTURE_FILTER";
/// Optional language override (`en` or `fr`, default `fr`).
const ENV_CAPTURE_LANG: &str = "WYRDSTONE_CAPTURE_LANG";
/// Set to `1` to play the real board with fake fingers instead of taking pictures.
const ENV_CAPTURE_PLAY: &str = "WYRDSTONE_CAPTURE_PLAY";
const DEFAULT_CAPTURE_DIR: &str = "local/captures";
const CAPTURE_SEED: u64 = 0x5EED;
/// Frames spent in `Boot` so every shot starts from a clean scene.
const BOOT_FRAMES: u32 = 4;
/// Finger which plays the moves of a shot.
const SWIPE_FINGER: u64 = 1;
/// Seconds between two moves of a shot, for the cascades to end.
const SWIPE_EVERY_SECS: f32 = 2.5;
/// Moves a shot plays before giving up on its line.
const PLAY_SWIPES: u32 = 24;
/// Seconds between the line floating and the picture.
const MOMENT_SECS: f32 = 0.35;
/// Seconds left for fades and entrance animations before keys are injected.
const SETTLE_SECS: f32 = 0.9;
/// Seconds left after the last injected key before the picture is taken.
const KEY_SETTLE_SECS: f32 = 0.5;

const DESKTOP: Viewport = Viewport("desktop", 1360.0, 860.0);
const WIDE: Viewport = Viewport("wide", 2560.0, 1080.0);
const PORTRAIT: Viewport = Viewport("portrait", 390.0, 844.0);
const PHONE: Viewport = Viewport("phone", 844.0, 390.0);
const HD: Viewport = Viewport("hd", 1920.0, 1080.0);
const TALL: Viewport = Viewport("tall", 412.0, 892.0);
const SMALL_PHONE: Viewport = Viewport("smallphone", 640.0, 360.0);
const HD720: Viewport = Viewport("hd720", 1280.0, 720.0);
const WXGA: Viewport = Viewport("wxga", 1366.0, 768.0);
const HDPLUS: Viewport = Viewport("hdplus", 1600.0, 900.0);
const NARROW: Viewport = Viewport("narrow", 360.0, 780.0);
const PHONE_16_9: Viewport = Viewport("phone667", 667.0, 375.0);

/// Adjusts the freshly installed profile right before a shot.
type Prepare = fn(&mut GameContext);

#[derive(Clone, Copy)]
struct Viewport(&'static str, f32, f32);

/// Progression profile installed before a shot.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Profile {
    /// Brand new save.
    Fresh,
    /// Two buildings rebuilt, some stars, a few modes unlocked.
    Mid,
    /// Everything rebuilt and most systems progressed.
    Late,
}

struct Shot {
    name: &'static str,
    viewport: Viewport,
    profile: Profile,
    state: AppState,
    prepare: Prepare,
    keys: &'static [KeyCode],
    /// Pointer move on a board button once the keys are done.
    pointer: Option<Pointer>,
}

/// What a shot does with the pointer on a board button.
#[derive(Clone, Copy)]
enum Pointer {
    Tap(TapPick),
    /// Rests on the button until the picture is taken, which shows its description.
    Hover(TapPick),
    /// Scrolls the panels down, to show what a short window leaves below.
    Scroll(f32),
    /// Swipes legal moves until the board floats the awaited line, for the passing moments.
    Play(Moment),
}

/// The start of a line floating over the board, in the language of the shot.
type Moment = fn(&GameContext) -> String;

/// Picks the board button of a shot.
type TapPick = fn(&Match3UiAction) -> bool;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Phase {
    #[default]
    Begin,
    Boot,
    Settle,
    Keys,
    /// A board button is held down.
    Held(Entity),
    /// Moves are being played. `step` counts the frames of the swipe under way, 0 between two.
    Playing {
        swipes: u32,
        step: u32,
        from: IVec2,
        to: IVec2,
    },
    Saving,
}

#[derive(Resource)]
struct CaptureRun {
    dir: PathBuf,
    shots: Vec<Shot>,
    index: usize,
    phase: Phase,
    frames: u32,
    deadline: f32,
    key_index: usize,
    pointed: bool,
    hovered: Option<Entity>,
    held_key: Option<KeyCode>,
}

#[derive(Resource, Default)]
struct ShotSaved(bool);

/// Registers the capture driver on the application.
pub fn install(app: &mut App) {
    if std::env::var(ENV_CAPTURE_PLAY).as_deref() == Ok("1") {
        crate::match3_scene::play_check::install(app);
        return;
    }
    let dir = std::env::var_os(ENV_CAPTURE_DIR)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_CAPTURE_DIR));
    if let Err(err) = std::fs::create_dir_all(&dir) {
        error!("Cannot create capture directory {}: {err}", dir.display());
    }
    let filter = std::env::var(ENV_CAPTURE_FILTER).unwrap_or_default();
    let wanted: Vec<&str> = filter.split(',').filter(|s| !s.is_empty()).collect();
    let shots = all_shots()
        .into_iter()
        .filter(|s| {
            let file = shot_file_stem(s);
            wanted.is_empty() || wanted.iter().any(|w| file.contains(w))
        })
        .collect();
    app.insert_resource(WinitSettings {
        focused_mode: UpdateMode::Continuous,
        unfocused_mode: UpdateMode::Continuous,
    })
    .insert_resource(CaptureRun {
        dir,
        shots,
        index: 0,
        phase: Phase::Begin,
        frames: 0,
        deadline: 0.0,
        key_index: 0,
        pointed: false,
        hovered: None,
        held_key: None,
    })
    .init_resource::<ShotSaved>()
    // After the UI focus, which would otherwise undo the tap of a shot.
    .add_systems(
        PreUpdate,
        drive_capture.after(InputSystem).after(UiSystem::Focus),
    );
}

fn shot_file_stem(shot: &Shot) -> String {
    format!("{}_{}", shot.name, shot.viewport.0)
}

/// Builds the full list of reviewed screens.
fn all_shots() -> Vec<Shot> {
    let mut shots = Vec::new();
    let every = [DESKTOP, PORTRAIT, PHONE];
    let mut add = |name, views: &[Viewport], profile, state, prepare, keys| {
        for &viewport in views {
            shots.push(Shot {
                name,
                viewport,
                profile,
                state,
                prepare,
                keys,
                pointer: None,
            });
        }
    };
    let none: Prepare = |_| {};
    let hub = AppState::FjordCity;

    add(
        "title_fresh",
        &every,
        Profile::Fresh,
        AppState::Title,
        none,
        &[],
    );
    add(
        "title_late",
        &[DESKTOP],
        Profile::Late,
        AppState::Title,
        none,
        &[],
    );
    let village = [DESKTOP, HD, PORTRAIT, TALL, PHONE];
    let first_screen = [
        DESKTOP,
        HD,
        PORTRAIT,
        TALL,
        PHONE,
        SMALL_PHONE,
        HD720,
        WXGA,
        HDPLUS,
        NARROW,
    ];
    add("city_fresh", &first_screen, Profile::Fresh, hub, none, &[]);
    add(
        "city_humble",
        &village,
        Profile::Late,
        hub,
        |c| grow_village(c, 1, 0),
        &[],
    );
    add(
        "city_grown",
        &[DESKTOP, PHONE],
        Profile::Late,
        hub,
        |c| grow_village(c, 2, 5),
        &[],
    );
    add(
        "city_mid",
        &[DESKTOP, WIDE, PORTRAIT, PHONE],
        Profile::Mid,
        hub,
        none,
        &[],
    );
    add(
        "city_late",
        &[
            DESKTOP,
            HD,
            WIDE,
            PORTRAIT,
            TALL,
            PHONE,
            SMALL_PHONE,
            HD720,
            WXGA,
        ],
        Profile::Late,
        hub,
        |c| grow_village(c, 3, 10),
        &[],
    );
    add(
        "inspector_raid",
        &every,
        Profile::Mid,
        hub,
        none,
        &[KeyCode::Digit2],
    );
    add(
        "drawer_modes",
        &every,
        Profile::Late,
        hub,
        none,
        &[KeyCode::KeyE],
    );
    add(
        "drawer_clan",
        &every,
        Profile::Late,
        hub,
        none,
        &[KeyCode::KeyG],
    );

    let modals: [(&'static str, Prepare); 15] = [
        ("modal_amulets", |c| c.active_modal = ActiveModal::Amulets),
        ("modal_collections", |c| {
            c.active_modal = ActiveModal::Collections
        }),
        ("modal_shop", |c| c.active_modal = ActiveModal::Shop),
        ("modal_stats", |c| c.active_modal = ActiveModal::Stats),
        ("modal_settings", |c| c.active_modal = ActiveModal::Settings),
        ("modal_help", |c| c.active_modal = ActiveModal::Help),
        ("modal_raids", |c| c.active_modal = ActiveModal::Raids),
        ("modal_trials", |c| c.active_modal = ActiveModal::Trials),
        ("modal_patrons", |c| c.active_modal = ActiveModal::Patrons),
        ("modal_feats", |c| {
            c.active_modal = ActiveModal::Achievements
        }),
        ("modal_login", |c| {
            c.city.last_login_claim_day = None;
            c.active_modal = ActiveModal::LoginCalendar;
        }),
        ("modal_bounties", |c| c.active_modal = ActiveModal::Bounties),
        ("modal_wonder", |c| c.active_modal = ActiveModal::Wonder),
        ("modal_ascension", |c| {
            c.active_modal = ActiveModal::Ascension
        }),
        ("modal_welcome", |c| {
            let now = now_unix_secs();
            c.pending_offline_vault = c.city.compute_offline_vault(
                &c.data.buildings,
                now.saturating_sub(36_000),
                now,
                &c.data.balance,
            );
            c.active_modal = ActiveModal::WelcomeBack;
        }),
    ];
    for (name, prepare) in modals {
        add(name, &every, Profile::Late, hub, prepare, &[]);
    }

    add(
        "match3_first",
        &every,
        Profile::Fresh,
        AppState::Match3,
        |c| start_level(c, "great_hall_1"),
        &[],
    );
    add(
        "match3_hard",
        &[DESKTOP, WIDE, PORTRAIT, PHONE],
        Profile::Late,
        AppState::Match3,
        |c| start_level(c, "shrine_3"),
        &[],
    );
    add(
        "match3_boss",
        &every,
        Profile::Late,
        AppState::Match3,
        |c| {
            if let Err(key) = c.start_boss_raid("boss_fenrir") {
                error!("Capture could not start the boss raid: {key}");
            }
        },
        &[],
    );
    add(
        "result_victory",
        &every,
        Profile::Mid,
        AppState::LevelResult,
        |c| fake_result(c, LevelOutcome::Victory),
        &[],
    );
    add(
        "result_defeat",
        &every,
        Profile::Mid,
        AppState::LevelResult,
        |c| fake_result(c, LevelOutcome::Defeat),
        &[],
    );
    let voyage_views = [DESKTOP, WIDE, PORTRAIT, TALL, PHONE];
    let screens: [(&'static str, Prepare); 7] = [
        ("voyage_midgard", |c| voyage_progress(c, 0, 3)),
        ("voyage_locked", |c| {
            voyage_progress(c, 0, 3);
            c.voyage_realm = 2;
        }),
        ("voyage_boss", |c| voyage_progress(c, 3, 5)),
        ("voyage_asgard", |c| voyage_progress(c, 8, 2)),
        ("voyage_card", |c| {
            voyage_progress(c, 0, 3);
            c.voyage_card = Some(voyage_stage_id("midgard", 4));
        }),
        ("voyage_story", |c| {
            voyage_progress(c, 1, 0);
            c.city.seen_chapters.clear();
            c.voyage_realm = 1;
        }),
        ("voyage_outro", |c| {
            voyage_progress(c, 1, 0);
            c.city.seen_chapters.remove("voyage_midgard_outro");
            c.voyage_realm = 0;
        }),
    ];
    for (name, prepare) in screens {
        add(
            name,
            &voyage_views,
            Profile::Mid,
            AppState::Voyage,
            prepare,
            &[],
        );
    }
    add(
        "voyage_bosscard",
        &voyage_views,
        Profile::Mid,
        AppState::Voyage,
        |c| {
            voyage_progress(c, 3, 5);
            c.voyage_card = Some(voyage_stage_id("jotunheim", 6));
        },
        &[],
    );
    add(
        "voyage_play",
        &voyage_views,
        Profile::Mid,
        AppState::Match3,
        |c| {
            voyage_progress(c, 3, 5);
            start_voyage(c, &voyage_stage_id("jotunheim", 3));
        },
        &[],
    );
    add(
        "voyage_bossplay",
        &voyage_views,
        Profile::Mid,
        AppState::Match3,
        |c| {
            voyage_progress(c, 3, 5);
            start_voyage(c, &voyage_stage_id("jotunheim", 6));
        },
        &[],
    );
    add(
        "voyage_furytip",
        &voyage_views,
        Profile::Mid,
        AppState::Match3,
        |c| {
            voyage_progress(c, 3, 5);
            start_voyage(c, &voyage_stage_id("jotunheim", 6));
            if let Some(session) = c.active_session.as_mut() {
                session.fury = session.fury_max;
            }
        },
        &[],
    );
    add(
        "voyage_result",
        &voyage_views,
        Profile::Mid,
        AppState::LevelResult,
        |c| {
            voyage_progress(c, 0, 3);
            start_voyage(c, &voyage_stage_id("midgard", 4));
            fake_outcome(c, LevelOutcome::Victory);
            let reward = c.last_rewards;
            c.record_voyage_win(&voyage_stage_id("midgard", 4), 2, &reward);
        },
        &[],
    );
    endless_shots(&mut shots);
    shots
}

/// Score of the Blitz and Survival boards shown in a shot.
const ENDLESS_SCORE: u32 = 48_250;
/// Longest cascade and best Survival score of a village which has played both modes.
const SEA_RECORD: u32 = 7;
const SURVIVAL_RECORD: u32 = 196_450;
/// Runes cleared over all seas in a village which has played Calm Sea.
const SEA_RUNES: u64 = 12_480;
/// How far the Modes drawer of a short window is scrolled to show each endless card.
const SCROLL_TO_SEA_PX: f32 = 180.0;
const SCROLL_TO_SURVIVAL_PX: f32 = 320.0;
/// Moves played by the Survival runs shown under way or over.
const RUN_MOVES_PLAYED: u32 = 26;

/// The two endless modes, and a Blitz board to compare them with.
fn endless_shots(shots: &mut Vec<Shot>) {
    const FURY: Pointer = Pointer::Hover(|a| matches!(a, Match3UiAction::TriggerFury));
    const RESTART: Pointer = Pointer::Tap(|a| matches!(a, Match3UiAction::RestartBoard));
    const VIEWS: [Viewport; 4] = [SMALL_PHONE, PHONE_16_9, TALL, DESKTOP];
    let mut add = |name, state, prepare: Prepare, keys: &'static [KeyCode], pointer| {
        for viewport in VIEWS {
            shots.push(Shot {
                name,
                viewport,
                profile: Profile::Late,
                state,
                prepare,
                keys,
                pointer,
            });
        }
    };
    let hub = AppState::FjordCity;
    let board = AppState::Match3;
    let result = AppState::LevelResult;
    let drawer: &[KeyCode] = &[KeyCode::KeyE];
    let pause: &[KeyCode] = &[KeyCode::Escape];

    add("endless_cards_new", hub, |_| {}, drawer, None);
    let to_sea = Some(Pointer::Scroll(SCROLL_TO_SEA_PX));
    let to_survival = Some(Pointer::Scroll(SCROLL_TO_SURVIVAL_PX));
    add("endless_scrolled_sea", hub, stored_boards, drawer, to_sea);
    add(
        "endless_scrolled_survival",
        hub,
        stored_boards,
        drawer,
        to_survival,
    );
    add("endless_scrolled_new", hub, |_| {}, drawer, to_survival);
    add("endless_cards_stored", hub, stored_boards, drawer, None);
    add(
        "endless_sea_board",
        board,
        |c| sea_board(c, PatronGod::Freya, SEA_RECORD),
        &[],
        None,
    );
    add(
        "endless_sea_norecord",
        board,
        |c| sea_board(c, PatronGod::Thor, 0),
        &[],
        None,
    );
    add(
        "endless_sea_furydesc",
        board,
        |c| sea_board(c, PatronGod::Freya, SEA_RECORD),
        &[],
        Some(FURY),
    );
    add(
        "endless_sea_pause",
        board,
        |c| sea_board(c, PatronGod::Freya, SEA_RECORD),
        pause,
        None,
    );
    add(
        "endless_sea_newsea",
        board,
        |c| sea_board(c, PatronGod::Freya, SEA_RECORD),
        pause,
        Some(RESTART),
    );
    add(
        "endless_survival_start",
        board,
        |c| start_board(c, EndlessMode::Survival, PatronGod::Thor),
        &[],
        None,
    );
    add(
        "endless_survival_furydesc",
        board,
        |c| survival_run(c, PatronGod::Freya, 9, 0),
        &[],
        Some(FURY),
    );
    add(
        "endless_survival_free",
        board,
        |c| {
            survival_run(c, PatronGod::Odin, 2, RUN_MOVES_PLAYED);
            if let Some(session) = c.active_session.as_mut() {
                session.fury = session.fury_max;
            }
        },
        &[],
        None,
    );
    add(
        "endless_survival_twoline",
        board,
        |c| {
            let most = c.data.balance.survival.start_max;
            survival_run(c, PatronGod::Loki, most, 1);
        },
        &[],
        None,
    );
    add(
        "endless_survival_pause",
        board,
        |c| survival_run(c, PatronGod::Thor, 9, RUN_MOVES_PLAYED),
        pause,
        None,
    );
    add(
        "endless_result_medal",
        result,
        |c| {
            let score = c.data.balance.survival.gold_score + 1_250;
            survival_over(c, score);
        },
        &[],
        None,
    );
    add(
        "endless_result_low",
        result,
        |c| {
            let score = c.data.balance.survival.bronze_score / 2;
            survival_over(c, score);
        },
        &[],
        None,
    );
    add(
        "endless_village_kept",
        hub,
        |c| {
            start_board(c, EndlessMode::CalmSea, PatronGod::Thor);
            c.leave_endless_board();
            c.celebration_message = Some(c.data.i18n.t("match3.endless.kept").to_string());
            c.celebration_timer_secs = 60.0;
        },
        &[],
        None,
    );
    add("endless_blitz_board", board, blitz_board, &[], None);
    add("endless_blitz_pause", board, blitz_board, pause, None);
    // Passing moments and the two other Survival Fury descriptions, on the phones.
    for viewport in [SMALL_PHONE, TALL] {
        let mut add = |name, prepare: Prepare, pointer| {
            shots.push(Shot {
                name,
                viewport,
                profile: Profile::Late,
                state: board,
                prepare,
                keys: &[],
                pointer: Some(pointer),
            });
        };
        add(
            "endless_survival_odindesc",
            |c| survival_run(c, PatronGod::Odin, 9, 0),
            FURY,
        );
        add(
            "endless_survival_lokidesc",
            |c| survival_run(c, PatronGod::Loki, 9, 0),
            FURY,
        );
        add(
            "endless_survival_movesback",
            |c| survival_run(c, PatronGod::Thor, 9, 0),
            Pointer::Play(|c| {
                let line = c.data.i18n.t("match3.hud.moves_back");
                line.split('{').next().unwrap_or(line).to_string()
            }),
        );
        add(
            "endless_survival_over",
            |c| survival_run(c, PatronGod::Thor, 1, RUN_MOVES_PLAYED),
            Pointer::Play(|c| c.data.i18n.t("result.survival.title").to_string()),
        );
    }
    // The only way to Leave and Hint on a phone.
    for viewport in [SMALL_PHONE, TALL] {
        shots.push(Shot {
            name: "endless_survival_menu",
            viewport,
            profile: Profile::Late,
            state: board,
            prepare: |c| survival_run(c, PatronGod::Thor, 9, RUN_MOVES_PLAYED),
            keys: &[],
            pointer: Some(Pointer::Tap(|a| {
                matches!(a, Match3UiAction::ToggleDrawer(Match3Drawer::Actions))
            })),
        });
    }
}

fn start_board(ctx: &mut GameContext, mode: EndlessMode, patron: PatronGod) {
    ctx.city.selected_patron = patron;
    ctx.city.seen_fury_tip = true;
    if let Err(key) = ctx.start_endless(mode) {
        error!("Capture could not start {}: {key}", mode.id());
    }
}

fn sea_board(ctx: &mut GameContext, patron: PatronGod, record: u32) {
    ctx.city.endless.best_sea_cascade = record;
    start_board(ctx, EndlessMode::CalmSea, patron);
    if let Some(session) = ctx.active_session.as_mut() {
        session.score = ENDLESS_SCORE;
    }
}

/// A Survival run with `moves` left after `played` moves.
fn survival_run(ctx: &mut GameContext, patron: PatronGod, moves: u32, played: u32) {
    start_board(ctx, EndlessMode::Survival, patron);
    if let Some(session) = ctx.active_session.as_mut() {
        session.score = ENDLESS_SCORE;
        session.moves_left = moves;
        if let Some(run) = session.endless.as_mut() {
            run.moves_played = played;
        }
    }
}

/// A Survival run which has just ended with `score`, recorded as the board would.
fn survival_over(ctx: &mut GameContext, score: u32) {
    survival_run(ctx, PatronGod::Thor, 0, RUN_MOVES_PLAYED);
    if let Some(session) = ctx.active_session.as_mut() {
        session.score = score;
        session.outcome = LevelOutcome::Victory;
    }
    ctx.record_finished_board();
}

/// A village which keeps one board of each mode and has a record in both.
fn stored_boards(ctx: &mut GameContext) {
    for mode in [EndlessMode::CalmSea, EndlessMode::Survival] {
        start_board(ctx, mode, PatronGod::Thor);
        ctx.leave_endless_board();
    }
    if let Some(board) = ctx.city.endless.survival.as_mut() {
        board.moves_left = 7;
    }
    ctx.city.endless.best_sea_cascade = SEA_RECORD;
    ctx.city.endless.sea_runes_cleared = SEA_RUNES;
    ctx.city.endless.best_survival_score = SURVIVAL_RECORD;
}

fn blitz_board(ctx: &mut GameContext) {
    ctx.city.seen_fury_tip = true;
    if let Err(key) = ctx.start_valhalla_blitz() {
        error!("Capture could not start the Blitz: {key}");
        return;
    }
    if let Some(session) = ctx.active_session.as_mut() {
        session.score = ENDLESS_SCORE;
    }
}

/// Opens the voyage with `realms` realms conquered and `stages` stages of the next one.
pub(crate) fn voyage_progress(ctx: &mut GameContext, realms: usize, stages: usize) {
    let voyage = ctx.data.voyage.clone();
    for (index, realm) in voyage.iter().enumerate().take(realms + 1) {
        let cleared = if index < realms {
            realm.stages.len()
        } else {
            stages
        };
        for (number, stage) in realm.stages.iter().take(cleared).enumerate() {
            ctx.city.completed_levels.insert(stage.id.clone());
            ctx.city
                .level_best_stars
                .insert(stage.id.clone(), [3, 2, 3, 1][number % 4]);
        }
        ctx.city
            .seen_chapters
            .insert(format!("voyage_{}_intro", realm.id));
        if index < realms {
            ctx.city
                .seen_chapters
                .insert(format!("voyage_{}_outro", realm.id));
            ctx.city
                .claimed_voyage_chests
                .insert(voyage_chest_id(&realm.id, 0));
        }
    }
    ctx.voyage_realm = realms.min(voyage.len().saturating_sub(1));
}

fn start_voyage(ctx: &mut GameContext, stage_id: &str) {
    if let Err(key) = ctx.start_voyage_stage(stage_id) {
        error!("Capture could not start {stage_id}: {key}");
    }
}

/// Sets every building to `tier` and the wonder to `wonder_stage`.
fn grow_village(ctx: &mut GameContext, tier: u32, wonder_stage: u8) {
    for building in &ctx.data.buildings {
        ctx.city.building_tiers.insert(building.id.clone(), tier);
    }
    ctx.city.wonder_stage = wonder_stage;
}

pub(crate) fn start_level(ctx: &mut GameContext, level_id: &str) {
    if let Err(key) = ctx.start_level(level_id) {
        error!("Capture could not start {level_id}: {key}");
    }
}

fn fake_result(ctx: &mut GameContext, outcome: LevelOutcome) {
    start_level(ctx, "forge_1");
    fake_outcome(ctx, outcome);
}

/// Fills the result fields of the running board.
fn fake_outcome(ctx: &mut GameContext, outcome: LevelOutcome) {
    let victory = outcome == LevelOutcome::Victory;
    ctx.last_outcome = Some(outcome);
    ctx.last_score = 12_450;
    ctx.last_stars = if victory { 2 } else { 0 };
    ctx.last_glory_reward = if victory { 10 } else { 0 };
    ctx.last_rewards = if victory {
        ResourceBundle {
            wood: 42,
            stone: 72,
            gold: 60,
            mead: 12,
        }
    } else {
        ResourceBundle::default()
    };
    ctx.last_skald_xp_gained = if victory { 40 } else { 0 };
}

pub(crate) fn install_profile(ctx: &mut GameContext, profile: Profile) {
    ctx.rng = StdRng::seed_from_u64(CAPTURE_SEED);
    ctx.city = CityState::new(&ctx.data.balance);
    ctx.roll_daily_bounties(today_day_index());
    ctx.has_existing_save = profile != Profile::Fresh;
    ctx.tutorial_step = if profile == Profile::Fresh { 0 } else { 3 };
    ctx.active_modal = ActiveModal::None;
    ctx.active_session = None;
    ctx.active_level_id = None;
    ctx.active_expedition = None;
    ctx.active_gauntlet = None;
    ctx.last_outcome = None;
    ctx.last_unlocked_modes.clear();
    ctx.pending_dialogue = None;
    ctx.pending_offline_vault = None;
    ctx.voyage_realm = 0;
    ctx.voyage_card = None;
    ctx.celebration_message = None;
    ctx.status_notice_key = None;
    ctx.selected_building_id = HUB_BUILDING_ID.to_string();
    ctx.audio_muted = true;
    if profile == Profile::Fresh {
        return;
    }

    let late = profile == Profile::Late;
    let city = &mut ctx.city;
    city.last_login_claim_day = Some(today_day_index());
    city.glory = if late { 760 } else { 130 };
    city.resources = if late {
        ResourceBundle {
            wood: 1840,
            stone: 1655,
            gold: 2310,
            mead: 420,
        }
    } else {
        ResourceBundle {
            wood: 210,
            stone: 185,
            gold: 240,
            mead: 35,
        }
    };
    city.stats.total_victories = if late { 64 } else { 7 };
    city.stats.total_runes_cleared = if late { 5_210 } else { 640 };
    city.stats.best_combo = if late { 7 } else { 4 };
    city.stats.best_score = if late { 38_400 } else { 9_800 };
    city.stats.win_streak = if late { 5 } else { 2 };
    city.stats.bosses_defeated = if late { 4 } else { 0 };
    city.stats.best_expedition_wave = if late { 6 } else { 0 };
    for (idx, building) in ctx.data.buildings.iter().enumerate() {
        let (tier, stars) = match (late, idx) {
            (true, _) => (building.max_tier, 3),
            (false, 0) => (1, 3),
            (false, 1) => (1, 1),
            _ => (0, 0),
        };
        if tier > 0 {
            city.building_tiers.insert(building.id.clone(), tier);
            city.building_wins.insert(building.id.clone(), tier + 2);
            city.level_best_stars
                .insert(building.level_id.clone(), stars);
            city.completed_levels.insert(building.level_id.clone());
        }
        if late {
            for id in [&building.mastery_level_id, &building.legendary_level_id]
                .into_iter()
                .flatten()
            {
                city.level_best_stars.insert(id.clone(), 2);
                city.completed_levels.insert(id.clone());
            }
        }
    }
    let claimed = if late { ctx.data.quests.len() } else { 4 };
    for quest in ctx.data.quests.iter().take(claimed) {
        city.claimed_quests.insert(quest.id.clone());
    }
    if late {
        city.wonder_stage = 5;
        for collection in ctx.data.collections.iter().take(2) {
            for relic in &collection.relic_ids {
                city.found_relics.insert(relic.clone());
            }
        }
        for amulet in ctx.data.amulets.iter().take(3) {
            city.crafted_amulets.insert(amulet.id.clone());
            city.amulet_tiers.insert(amulet.id.clone(), 2);
        }
        city.equipped_amulet = ctx.data.amulets.first().map(|a| a.id.clone());
    }
}

fn mark_saved(_trigger: Trigger<ScreenshotCaptured>, mut saved: ResMut<ShotSaved>) {
    saved.0 = true;
}

fn scroll_panels(world: &mut World, offset: f32) {
    // Kept in the memory too, so that a redraw does not jump back to the top.
    world.resource_mut::<UiScrollMemory>().inspector_offset_y = offset;
    let mut panels = world.query::<&mut ScrollPosition>();
    for mut panel in panels.iter_mut(world) {
        panel.offset_y = offset;
    }
}

/// One frame of [`Pointer::Play`]: leaves for the picture once the awaited line floats, else
/// carries on with the swipe under way or starts the next one.
#[allow(clippy::too_many_arguments)]
fn play(
    world: &mut World,
    deadline: &mut f32,
    now: f32,
    moment: Moment,
    swipes: u32,
    step: u32,
    from: IVec2,
    to: IVec2,
) -> Phase {
    let (mut swipes, mut step, mut from, mut to) = (swipes, step, from, to);
    if step == 0 {
        let wanted = moment(world.resource::<GameContext>());
        let floats = world
            .query::<&Text2d>()
            .iter(world)
            .any(|text| text.0.starts_with(&wanted));
        if floats || swipes == PLAY_SWIPES {
            if !floats {
                error!("Capture never saw the line {wanted:?}");
            }
            *deadline = now + MOMENT_SECS;
            return Phase::Keys;
        }
        if now >= *deadline {
            // Nothing to swipe while the runes fall: the next frame tries again.
            if let Some((_, a, b)) = move_points(world) {
                (from, to) = (a.as_ivec2(), b.as_ivec2());
                send_touch(world, TouchPhase::Started, from);
                step = 1;
            }
        }
    } else if step == 1 {
        send_touch(world, TouchPhase::Moved, to);
        step = 2;
    } else {
        send_touch(world, TouchPhase::Ended, to);
        swipes += 1;
        step = 0;
        *deadline = now + SWIPE_EVERY_SECS;
    }
    Phase::Playing {
        swipes,
        step,
        from,
        to,
    }
}

fn send_touch(world: &mut World, phase: TouchPhase, at: IVec2) {
    let Ok(window) = world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .get_single(world)
    else {
        return;
    };
    world.send_event(TouchInput {
        phase,
        position: at.as_vec2(),
        window,
        force: None,
        id: SWIPE_FINGER,
    });
}

/// Exclusive system advancing the shot list one phase at a time.
fn drive_capture(world: &mut World) {
    let now = world.resource::<Time<Real>>().elapsed_secs();
    let Some(mut run) = world.remove_resource::<CaptureRun>() else {
        return;
    };
    if let Some(key) = run.held_key.take() {
        world.resource_mut::<ButtonInput<KeyCode>>().release(key);
    }
    let Some(shot) = run.shots.get(run.index) else {
        world.send_event(AppExit::Success);
        return;
    };

    // Set again each frame: the UI focus clears it, there being no cursor over a hidden window.
    if let Some(button) = run.hovered {
        if let Ok(mut entity) = world.get_entity_mut(button) {
            entity.insert(Interaction::Hovered);
        }
    }

    match run.phase {
        Phase::Begin => {
            let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
            if let Ok(mut window) = windows.get_single_mut(world) {
                window.resolution.set_scale_factor_override(Some(1.0));
                window.resolution.set(shot.viewport.1, shot.viewport.2);
            }
            world
                .resource_mut::<NextState<AppState>>()
                .set(AppState::Boot);
            run.frames = 0;
            run.phase = Phase::Boot;
        }
        Phase::Boot => {
            run.frames += 1;
            if run.frames >= BOOT_FRAMES {
                let mut ctx = world.resource_mut::<GameContext>();
                let lang = match std::env::var(ENV_CAPTURE_LANG).as_deref() {
                    Ok("en") => Language::En,
                    _ => Language::Fr,
                };
                ctx.data.i18n.set_language(lang);
                install_profile(&mut ctx, shot.profile);
                (shot.prepare)(&mut ctx);
                world.resource_mut::<NextState<AppState>>().set(shot.state);
                run.deadline = now + SETTLE_SECS;
                run.key_index = 0;
                run.pointed = false;
                run.hovered = None;
                run.phase = Phase::Settle;
            }
        }
        Phase::Settle if now >= run.deadline => run.phase = Phase::Keys,
        Phase::Keys if now >= run.deadline => {
            if let Some(&key) = shot.keys.get(run.key_index) {
                world.resource_mut::<ButtonInput<KeyCode>>().press(key);
                run.held_key = Some(key);
                run.key_index += 1;
                run.deadline = now + KEY_SETTLE_SECS;
            } else if let Some(pointer) = shot.pointer.filter(|_| !run.pointed) {
                run.pointed = true;
                let button = match pointer {
                    Pointer::Tap(pick) | Pointer::Hover(pick) => world
                        .query::<(Entity, &Match3UiAction)>()
                        .iter(world)
                        .find(|(_, action)| pick(action))
                        .map(|(entity, _)| entity),
                    Pointer::Scroll(offset) => {
                        scroll_panels(world, offset);
                        run.deadline = now + KEY_SETTLE_SECS;
                        None
                    }
                    Pointer::Play(_) => None,
                };
                match (button, pointer) {
                    (Some(button), Pointer::Tap(_)) => {
                        world.entity_mut(button).insert(Interaction::Pressed);
                        world
                            .resource_mut::<ButtonInput<MouseButton>>()
                            .press(MouseButton::Left);
                        run.phase = Phase::Held(button);
                    }
                    (Some(button), Pointer::Hover(_)) => {
                        run.hovered = Some(button);
                        run.deadline = now + KEY_SETTLE_SECS;
                    }
                    (_, Pointer::Scroll(_)) => {}
                    (_, Pointer::Play(_)) => {
                        run.phase = Phase::Playing {
                            swipes: 0,
                            step: 0,
                            from: IVec2::ZERO,
                            to: IVec2::ZERO,
                        };
                    }
                    (None, _) => error!("Capture found no button to point at for {}", shot.name),
                }
            } else {
                let path = run.dir.join(format!("{}.png", shot_file_stem(shot)));
                world.resource_mut::<ShotSaved>().0 = false;
                world
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path))
                    .observe(mark_saved);
                run.phase = Phase::Saving;
            }
        }
        Phase::Held(button) => {
            if let Ok(mut entity) = world.get_entity_mut(button) {
                entity.insert(Interaction::Hovered);
            }
            world
                .resource_mut::<ButtonInput<MouseButton>>()
                .release(MouseButton::Left);
            run.deadline = now + KEY_SETTLE_SECS;
            run.phase = Phase::Keys;
        }
        Phase::Playing {
            swipes,
            step,
            from,
            to,
        } => {
            if let Some(Pointer::Play(moment)) = shot.pointer {
                run.phase = play(
                    world,
                    &mut run.deadline,
                    now,
                    moment,
                    swipes,
                    step,
                    from,
                    to,
                );
            }
        }
        Phase::Saving if world.resource::<ShotSaved>().0 => {
            run.index += 1;
            run.phase = Phase::Begin;
        }
        _ => {}
    }
    world.insert_resource(run);
}
