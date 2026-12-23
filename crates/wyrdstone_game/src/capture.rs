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

use crate::state::{now_unix_secs, today_day_index, ActiveModal, AppState, GameContext};
use bevy::input::InputSystem;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot, ScreenshotCaptured};
use bevy::window::PrimaryWindow;
use bevy::winit::{UpdateMode, WinitSettings};
use rand::rngs::StdRng;
use rand::SeedableRng;
use std::path::PathBuf;
use wyrdstone_core::{
    voyage_chest_id, voyage_stage_id, CityState, Language, LevelOutcome, ResourceBundle,
    HUB_BUILDING_ID,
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
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Phase {
    #[default]
    Begin,
    Boot,
    Settle,
    Keys,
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
        held_key: None,
    })
    .init_resource::<ShotSaved>()
    .add_systems(PreUpdate, drive_capture.after(InputSystem));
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
    shots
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
        Phase::Saving if world.resource::<ShotSaved>().0 => {
            run.index += 1;
            run.phase = Phase::Begin;
        }
        _ => {}
    }
    world.insert_resource(run);
}
