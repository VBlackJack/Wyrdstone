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

//! Developer check playing the real game with fake fingers, compiled only with `dev-capture`.
//!
//! The unit tests use a fake layout at scale factor 1. This driver runs every real system on the
//! real layout with phone pixel ratios, in the hidden window of the capture tool. It only sends
//! input events; it reads the session to judge what they did. The operating system cursor is
//! never moved: the window cursor position is set for the duration of one frame and cleared
//! before the window backend looks at it.
//!
//! Three scenarios also judge the save file: a winning swipe on a board whose objective any
//! legal move meets, a swipe on a Calm Sea, and a Survival run left for the village and resumed
//! from there. `dev-capture` gives the game no save path, so each of them alone points it at a
//! scratch directory under the system temporary directory. The path is cleared and the
//! directory removed when it ends, and every other scenario fails if it finds a path or that
//! directory.

use super::{
    cell_to_world, world_to_cell, BoardAnimPhase, Match3BottomHudBar, Match3Drawer, Match3HudBar,
    Match3InputState, Match3TopHudBar, Match3UiAction,
};
use crate::capture::{install_profile, start_level, voyage_progress, Profile};
use crate::city_ui::{CityAction, CityDrawer};
use crate::state::{ActiveModal, AppState, GameContext};
use bevy::input::mouse::MouseButtonInput;
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::input::{ButtonState, InputSystem};
use bevy::math::DVec2;
use bevy::prelude::*;
use bevy::ui::{CalculatedClip, UiStack};
use bevy::window::{PrimaryWindow, WindowResizeConstraints};
use bevy::winit::{UpdateMode, WinitSettings};
use rand::rngs::StdRng;
use rand::SeedableRng;
use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;
use wyrdstone_core::save::SaveData;
use wyrdstone_core::{ActiveTool, CellPos, EndlessMode, Objective, ObjectiveProgress, SavedBoard};

/// The village board every touch scenario is played on: enough moves for ten swipes.
const LEVEL_ID: &str = "forge_1";
const ARMED_TOOL: ActiveTool = ActiveTool::Mjolnir;
/// Charges granted on top of the profile, so that "used once" differs from "used up".
const TOOL_STOCK: u32 = 2;
const CHAIN_LENGTH: u32 = 10;
/// Boards tried to find one with a legal move leaving from an edge rune.
const EDGE_BOARD_SEEDS: u64 = 64;
/// Voyage progress shown: the first realm, part of it sailed.
const VOYAGE_REALMS_CLEARED: usize = 0;
const VOYAGE_STAGES_CLEARED: usize = 3;
/// Share of the window width crossed by a voyage swipe, on each side of the middle.
const VOYAGE_SWIPE_REACH: f32 = 0.25;
/// Score asked by the board the next move wins.
const WINNING_SCORE_TARGET: u32 = 1;
/// Start of the name of the scratch save directory, followed by the process id.
const SCRATCH_DIR_PREFIX: &str = "wyrdstone_play_check_";
const SCRATCH_SAVE_FILE: &str = "save.json";
/// Longest wait, after the swipe, for the runes to start clearing.
const CASCADE_WAIT_LIMIT_SECS: f32 = 5.0;
/// A wait of no extra frame: the next step runs on the very next frame.
const NEXT_FRAME: u32 = 0;
/// Drags tried to bring a button of a scrolled panel into view.
const SCROLL_TRIES: u32 = 6;
/// Share of the height of a scrolled panel crossed by one drag.
const SCROLL_DRAG_SHARE: f32 = 0.5;
/// Windows or drawers which may have to be opened, one after the other, to reach Leave.
const LEAVE_DEPTH: u32 = 2;
/// Finger used to reach the buttons which leave a board and resume it.
const BUTTON_FINGER: u64 = 20;

/// Frames spent in `Boot` so every scenario starts from a clean scene.
const BOOT_FRAMES: u32 = 4;
/// Frames given to the window backend to apply a new size and factor.
const RESIZE_FRAMES: u32 = 20;
/// Frames a finger or a mouse button stays down before the next step.
const HOLD_FRAMES: u32 = 3;
/// Quiet time required after a screen change (fades, entrance animations).
const SCREEN_SETTLE_SECS: f32 = 0.9;
/// Quiet time required after an input before its effect is read.
const INPUT_SETTLE_SECS: f32 = 0.3;
/// Longest wait for the board to become quiet.
const SETTLE_LIMIT_SECS: f32 = 20.0;
/// Longest run of the whole check.
const RUN_LIMIT_SECS: f32 = 480.0;
/// Extra time before the watchdog kills a process that no longer draws frames.
const WATCHDOG_GRACE_SECS: f32 = 30.0;
/// Window size limit, far above any viewport checked: the system default would clamp a tall one.
const WINDOW_LIMIT_PX: f32 = 8192.0;
/// Allowed difference between the asked and the real logical window size.
const SIZE_TOLERANCE_PX: f32 = 1.0;
const FACTOR_TOLERANCE: f32 = 0.001;
/// Spacing of the points tried when looking for a free spot on screen.
const PROBE_STEP_PX: f32 = 6.0;
const EXIT_FAILED: i32 = 1;
const EXIT_HUNG: i32 = 2;

#[derive(Clone, Copy)]
struct Screen {
    name: &'static str,
    width: f32,
    height: f32,
    factor: f32,
}

const fn screen(name: &'static str, width: f32, height: f32, factor: f32) -> Screen {
    Screen {
        name,
        width,
        height,
        factor,
    }
}

const SCREENS: [Screen; 4] = [
    screen("412x892@2.625", 412.0, 892.0, 2.625),
    screen("844x390@3.0", 844.0, 390.0, 3.0),
    screen("640x360@2.0", 640.0, 360.0, 2.0),
    screen("1360x860@1.0", 1360.0, 860.0, 1.0),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bar {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy)]
enum Scenario {
    Swipe,
    TapTap,
    TapThenSwipe,
    ToolRelease,
    ToolCancel,
    RestingFinger(Bar),
    SecondFingerOffBoard,
    EdgeSwipeThenTap,
    MouseDrag,
    HudButton,
    SwipeChain,
    Voyage,
    SavedWin,
    SavedSea,
    ResumedRun,
}

const SCENARIOS: [Scenario; 18] = [
    Scenario::Swipe,
    Scenario::TapTap,
    Scenario::TapThenSwipe,
    Scenario::ToolRelease,
    Scenario::ToolCancel,
    Scenario::RestingFinger(Bar::Top),
    Scenario::RestingFinger(Bar::Bottom),
    Scenario::RestingFinger(Bar::Left),
    Scenario::RestingFinger(Bar::Right),
    Scenario::SecondFingerOffBoard,
    Scenario::EdgeSwipeThenTap,
    Scenario::MouseDrag,
    Scenario::HudButton,
    Scenario::SwipeChain,
    Scenario::Voyage,
    Scenario::SavedWin,
    Scenario::SavedSea,
    Scenario::ResumedRun,
];

impl Scenario {
    fn name(self) -> &'static str {
        match self {
            Self::Swipe => "01 one-finger swipe plays",
            Self::TapTap => "02 tap then tap neighbour plays",
            Self::TapThenSwipe => "03 tap then swipe same rune plays",
            Self::ToolRelease => "04 aimed tool released is used once",
            Self::ToolCancel => "05 cancelled tool touch keeps the tool",
            Self::RestingFinger(Bar::Top) => "06 finger resting on top bar",
            Self::RestingFinger(Bar::Bottom) => "06 finger resting on bottom bar",
            Self::RestingFinger(Bar::Left) => "06 finger resting on left rail",
            Self::RestingFinger(Bar::Right) => "06 finger resting on right rail",
            Self::SecondFingerOffBoard => "07 second finger beside the board plays nothing",
            Self::EdgeSwipeThenTap => "08 outward edge swipe then tap plays nothing",
            Self::MouseDrag => "09 mouse drag plays",
            Self::HudButton => "10 tap on a HUD button",
            Self::SwipeChain => "11 ten swipes in a row",
            Self::Voyage => "12 voyage swipe and two resting fingers",
            Self::SavedWin => "13 a winning swipe is in the save while the runes fall",
            Self::SavedSea => "14 a Calm Sea swipe is in the save while the runes fall",
            Self::ResumedRun => "15 a Survival run left and resumed is unchanged",
        }
    }
}

enum Verdict {
    Pass(String),
    Fail(String),
    Skip(String),
}

/// What a computed step leads to.
enum Next {
    /// Play these steps before the ones already queued.
    Play(Vec<Step>),
    /// The scenario is over.
    End(Verdict),
}

enum Step {
    Finger(TouchPhase, u64, Vec2),
    /// Moves the window cursor, which stays there until the next `LeaveMouse`.
    Cursor(Vec2),
    Button(ButtonState),
    LeaveMouse,
    Frames(u32),
    /// Waits until nothing moves any more for that many seconds.
    Settle(f32),
    Then(Box<dyn FnOnce(&mut World) -> Next + Send>),
}

fn then(action: impl FnOnce(&mut World) -> Next + Send + 'static) -> Step {
    Step::Then(Box::new(action))
}

struct PlayRun {
    screen: usize,
    scenario: usize,
    /// False until the window of the current screen was checked.
    sized: bool,
    steps: VecDeque<Step>,
    wait_frames: u32,
    quiet_since: Option<f32>,
    settle_started: Option<f32>,
    cursor: Option<Vec2>,
    passed: u32,
    failed: u32,
    skipped: u32,
}

/// Registers the play driver on the application.
pub(crate) fn install(app: &mut App) {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs_f32(
            RUN_LIMIT_SECS + WATCHDOG_GRACE_SECS,
        ));
        println!("PLAY FAIL watchdog: no end after {RUN_LIMIT_SECS} s and no frame to say why");
        let _ = std::fs::remove_dir_all(scratch_dir());
        std::process::exit(EXIT_HUNG);
    });
    app.insert_resource(WinitSettings {
        focused_mode: UpdateMode::Continuous,
        unfocused_mode: UpdateMode::Continuous,
    })
    .insert_non_send_resource(PlayRun {
        screen: 0,
        scenario: 0,
        sized: false,
        steps: VecDeque::new(),
        wait_frames: 0,
        quiet_since: None,
        settle_started: None,
        cursor: None,
        passed: 0,
        failed: 0,
        skipped: 0,
    })
    .add_systems(Startup, lift_window_limits)
    .add_systems(PreUpdate, drive.before(InputSystem))
    .add_systems(PostUpdate, hide_cursor_from_backend);
}

fn lift_window_limits(mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    for mut window in &mut windows {
        window.resize_constraints = WindowResizeConstraints {
            min_width: 1.0,
            min_height: 1.0,
            max_width: WINDOW_LIMIT_PX,
            max_height: WINDOW_LIMIT_PX,
        };
    }
}

/// A cursor position still set at the end of the frame would move the real mouse pointer.
fn hide_cursor_from_backend(mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    for mut window in &mut windows {
        if window.physical_cursor_position().is_some() {
            window.set_physical_cursor_position(None);
        }
    }
}

fn report(run: &mut PlayRun, scenario: &str, verdict: Verdict) {
    let screen = SCREENS[run.screen].name;
    let (word, detail) = match verdict {
        Verdict::Pass(detail) => {
            run.passed += 1;
            ("PASS", detail)
        }
        Verdict::Fail(detail) => {
            run.failed += 1;
            ("FAIL", detail)
        }
        Verdict::Skip(detail) => {
            run.skipped += 1;
            ("SKIP", detail)
        }
    };
    println!("PLAY {word} {screen} {scenario}: {detail}");
}

fn finish(run: &PlayRun, world: &mut World) {
    // The run limit can end the check in the middle of the scenario which saves.
    drop_scratch_save(world);
    println!(
        "PLAY SUMMARY: {} passed, {} failed, {} skipped",
        run.passed, run.failed, run.skipped
    );
    if run.failed == 0 {
        world.send_event(AppExit::Success);
    } else {
        // The entry point drops the exit value of the app, so the code is set here.
        let _ = std::io::stdout().flush();
        std::process::exit(EXIT_FAILED);
    }
}

fn scratch_dir() -> PathBuf {
    std::env::temp_dir().join(format!("{SCRATCH_DIR_PREFIX}{}", std::process::id()))
}

/// Takes the save path away from the game again and removes the scratch directory.
fn drop_scratch_save(world: &mut World) {
    if let Some(mut ctx) = world.get_resource_mut::<GameContext>() {
        ctx.save_path = None;
    }
    let _ = std::fs::remove_dir_all(scratch_dir());
}

/// True while the game could write a save file, or a scratch one is left on disk.
fn can_write_a_save(world: &World) -> bool {
    world.resource::<GameContext>().save_path.is_some() || scratch_dir().exists()
}

/// Ends the current scenario and forgets what it left queued.
fn close(run: &mut PlayRun, world: &mut World, mut verdict: Verdict) {
    let saves = matches!(
        SCENARIOS[run.scenario],
        Scenario::SavedWin | Scenario::SavedSea | Scenario::ResumedRun
    );
    if run.sized && saves {
        drop_scratch_save(world);
        if can_write_a_save(world) {
            verdict = Verdict::Fail("the scratch save outlived its scenario".into());
        }
    }
    run.steps.clear();
    run.cursor = None;
    run.wait_frames = 0;
    run.quiet_since = None;
    run.settle_started = None;
    if run.sized {
        report(run, SCENARIOS[run.scenario].name(), verdict);
        run.scenario += 1;
    } else {
        let usable = matches!(verdict, Verdict::Pass(_));
        report(run, "00 window size and factor", verdict);
        if usable {
            run.sized = true;
        } else {
            run.screen += 1;
        }
    }
    if run.scenario >= SCENARIOS.len() {
        run.scenario = 0;
        run.sized = false;
        run.screen += 1;
    }
}

/// Exclusive system playing one step per frame.
fn drive(world: &mut World) {
    let now = world.resource::<Time<Real>>().elapsed_secs();
    let Some(mut run) = world.remove_non_send_resource::<PlayRun>() else {
        return;
    };
    if now > RUN_LIMIT_SECS && run.screen < SCREENS.len() {
        run.failed += 1;
        println!("PLAY FAIL run: over the {RUN_LIMIT_SECS} s limit");
        run.screen = SCREENS.len();
        finish(&run, world);
    } else if run.screen < SCREENS.len() {
        advance(&mut run, world, now);
        if run.screen >= SCREENS.len() {
            finish(&run, world);
        }
    }
    if let Some(at) = run.cursor {
        for mut window in world
            .query_filtered::<&mut Window, With<PrimaryWindow>>()
            .iter_mut(world)
        {
            let physical = at * window.scale_factor();
            window.set_physical_cursor_position(Some(DVec2::new(
                physical.x.into(),
                physical.y.into(),
            )));
        }
    }
    world.insert_non_send_resource(run);
}

fn advance(run: &mut PlayRun, world: &mut World, now: f32) {
    if run.wait_frames > 0 {
        run.wait_frames -= 1;
        return;
    }
    if run.steps.is_empty() {
        let screen = SCREENS[run.screen];
        run.steps = if run.sized {
            opening(SCENARIOS[run.scenario]).into()
        } else {
            resizing(screen).into()
        };
    }
    loop {
        let Some(step) = run.steps.pop_front() else {
            let why = "the scenario gave no verdict".into();
            close(run, world, Verdict::Fail(why));
            return;
        };
        match step {
            Step::Finger(phase, id, position) => {
                let window = primary_window(world);
                world.send_event(TouchInput {
                    phase,
                    position,
                    window,
                    force: None,
                    id,
                });
            }
            Step::Button(state) => {
                let window = primary_window(world);
                world.send_event(MouseButtonInput {
                    button: MouseButton::Left,
                    state,
                    window,
                });
            }
            Step::Cursor(at) => {
                run.cursor = Some(at);
                continue;
            }
            Step::LeaveMouse => {
                run.cursor = None;
                continue;
            }
            Step::Frames(frames) => run.wait_frames = frames,
            Step::Settle(quiet) => {
                let started = *run.settle_started.get_or_insert(now);
                if !is_quiet(world) {
                    run.quiet_since = None;
                }
                let since = *run.quiet_since.get_or_insert(now);
                if now - since >= quiet && is_quiet(world) {
                    run.quiet_since = None;
                    run.settle_started = None;
                    continue;
                }
                if now - started > SETTLE_LIMIT_SECS {
                    let why = format!("still busy after {SETTLE_LIMIT_SECS} s");
                    close(run, world, Verdict::Fail(why));
                    return;
                }
                run.steps.push_front(Step::Settle(quiet));
            }
            Step::Then(action) => match action(world) {
                Next::Play(steps) => {
                    for step in steps.into_iter().rev() {
                        run.steps.push_front(step);
                    }
                    continue;
                }
                Next::End(verdict) => close(run, world, verdict),
            },
        }
        return;
    }
}

fn primary_window(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .iter(world)
        .next()
        .unwrap_or(Entity::PLACEHOLDER)
}

/// True when a board on screen waits for input and will not move by itself.
fn is_quiet(world: &World) -> bool {
    if *world.resource::<State<AppState>>().get() != AppState::Match3 {
        return true;
    }
    world
        .get_resource::<Match3InputState>()
        .is_some_and(|input| {
            input.is_idle()
                && input.buffered_swap.is_none()
                && input.shake_secs <= 0.0
                && input.hit_stop_secs <= 0.0
                && !input.dirty_board
                && !input.dirty_static_board
                && !input.dirty_hud
                && !input.dirty_hud_soft
                && !input.stale_hud
        })
}

/// The factor and the size are set apart: when the factor changes, the window backend rescales
/// whatever size it finds in the same frame.
fn resizing(screen: Screen) -> Vec<Step> {
    vec![
        then(move |world| {
            change_window(world, |window| {
                window
                    .resolution
                    .set_scale_factor_override(Some(screen.factor));
            });
            Next::Play(vec![Step::Frames(RESIZE_FRAMES)])
        }),
        then(move |world| {
            change_window(world, |window| {
                window.resolution.set(screen.width, screen.height);
            });
            Next::Play(vec![Step::Frames(RESIZE_FRAMES)])
        }),
        then(move |world| Next::End(check_window(world, screen))),
    ]
}

fn change_window(world: &mut World, change: impl Fn(&mut Window)) {
    for mut window in world
        .query_filtered::<&mut Window, With<PrimaryWindow>>()
        .iter_mut(world)
    {
        change(&mut window);
    }
}

fn check_window(world: &mut World, screen: Screen) -> Verdict {
    let Some((size, factor, physical)) = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .iter(world)
        .next()
        .map(|w| (w.size(), w.scale_factor(), w.physical_size()))
    else {
        return Verdict::Fail("no window".into());
    };
    let view = world
        .query::<&Camera>()
        .iter(world)
        .next()
        .and_then(Camera::logical_viewport_size)
        .unwrap_or_default();
    let wanted = Vec2::new(screen.width, screen.height);
    let detail = format!(
        "window {:.1}x{:.1} at {factor} ({}x{} physical), camera {:.1}x{:.1}",
        size.x, size.y, physical.x, physical.y, view.x, view.y
    );
    let fits = |real: Vec2| (real - wanted).abs().max_element() <= SIZE_TOLERANCE_PX;
    if fits(size) && fits(view) && (factor - screen.factor).abs() <= FACTOR_TOLERANCE {
        Verdict::Pass(detail)
    } else {
        Verdict::Fail(detail)
    }
}

/// Brings up a fresh screen for the scenario, then hands over to its plan.
fn opening(scenario: Scenario) -> Vec<Step> {
    vec![
        then(|world| {
            world
                .resource_mut::<NextState<AppState>>()
                .set(AppState::Boot);
            Next::Play(vec![Step::Frames(BOOT_FRAMES)])
        }),
        then(move |world| {
            if can_write_a_save(world) {
                let why = "a save file can be written outside its scenario".into();
                return Next::End(Verdict::Fail(why));
            }
            let state = {
                let mut ctx = world.resource_mut::<GameContext>();
                if matches!(scenario, Scenario::Voyage) {
                    install_profile(&mut ctx, Profile::Mid);
                    voyage_progress(&mut ctx, VOYAGE_REALMS_CLEARED, VOYAGE_STAGES_CLEARED);
                    AppState::Voyage
                } else {
                    start_board(&mut ctx, scenario);
                    if ctx.active_session.is_none() {
                        return Next::End(Verdict::Fail("the board did not start".into()));
                    }
                    AppState::Match3
                }
            };
            world.resource_mut::<NextState<AppState>>().set(state);
            Next::Play(vec![
                Step::Frames(BOOT_FRAMES),
                Step::Settle(SCREEN_SETTLE_SECS),
                then(move |world| plan(world, scenario)),
            ])
        }),
    ]
}

fn start_board(ctx: &mut GameContext, scenario: Scenario) {
    let needs_edge = matches!(scenario, Scenario::EdgeSwipeThenTap);
    for seed in 0..EDGE_BOARD_SEEDS {
        install_profile(ctx, Profile::Mid);
        // The player's own speed setting: it shortens the turns, not what an input does.
        ctx.fast_animations = true;
        if needs_edge {
            ctx.rng = StdRng::seed_from_u64(seed);
        }
        if matches!(scenario, Scenario::ToolRelease | Scenario::ToolCancel) {
            for _ in 0..TOOL_STOCK {
                ctx.city.tools.grant_one(ARMED_TOOL);
            }
        }
        match scenario {
            // A refused start leaves no session, which the caller reports.
            Scenario::SavedSea => drop(ctx.start_endless(EndlessMode::CalmSea)),
            Scenario::ResumedRun => drop(ctx.start_endless(EndlessMode::Survival)),
            _ => start_level(ctx, LEVEL_ID),
        }
        if matches!(scenario, Scenario::SavedWin) {
            win_on_the_next_move(ctx);
        }
        if !needs_edge || edge_move(ctx).is_some() {
            return;
        }
    }
}

/// Replaces the objective of the board by one which any legal move meets.
fn win_on_the_next_move(ctx: &mut GameContext) {
    let Some(session) = ctx.active_session.as_mut() else {
        return;
    };
    let goal = Objective::ReachScore {
        target: WINNING_SCORE_TARGET,
    };
    session.level.objectives = vec![goal.clone()];
    session.objectives = vec![ObjectiveProgress {
        objective: goal,
        done: 0,
        target: WINNING_SCORE_TARGET,
    }];
}

/// A rune on the border whose inward swap would match, and the outward direction.
fn edge_move(ctx: &GameContext) -> Option<(CellPos, CellPos, Vec2)> {
    let board = &ctx.active_session.as_ref()?.board;
    let (cols, rows) = (board.cols(), board.rows());
    let left = (0..rows).map(|r| (CellPos::new(0, r), CellPos::new(1, r), Vec2::NEG_X));
    let right = (0..rows).map(|r| {
        (
            CellPos::new(cols - 1, r),
            CellPos::new(cols - 2, r),
            Vec2::X,
        )
    });
    let top = (0..cols).map(|c| (CellPos::new(c, 0), CellPos::new(c, 1), Vec2::NEG_Y));
    let bottom = (0..cols).map(|c| {
        (
            CellPos::new(c, rows - 1),
            CellPos::new(c, rows - 2),
            Vec2::Y,
        )
    });
    left.chain(right)
        .chain(top)
        .chain(bottom)
        .find(|&(a, b, _)| {
            board.can_initiate_swap(a, b) && board.clone().begin_swap_step(a, b).is_some()
        })
}

/// What the session says, read before and after an input.
#[derive(Clone, Copy)]
struct Reading {
    moves: u32,
    stock: u32,
    armed: Option<ActiveTool>,
    selected: Option<CellPos>,
}

fn read(world: &World) -> Reading {
    let ctx = world.resource::<GameContext>();
    Reading {
        moves: ctx.active_session.as_ref().map_or(0, |s| s.moves_left),
        stock: ctx.city.tools.count(ARMED_TOOL),
        armed: ctx.armed_tool,
        selected: world
            .get_resource::<Match3InputState>()
            .and_then(|input| input.selected),
    }
}

fn rune_at(world: &World, cell: CellPos) -> String {
    let ctx = world.resource::<GameContext>();
    let found = ctx
        .active_session
        .as_ref()
        .and_then(|s| s.board.get(cell))
        .map(|c| format!("{:?}", c.rune));
    format!(
        "({},{})={}",
        cell.col,
        cell.row,
        found.unwrap_or_else(|| "none".into())
    )
}

fn legal_move(world: &World) -> Option<(CellPos, CellPos)> {
    world
        .resource::<GameContext>()
        .active_session
        .as_ref()
        .and_then(|s| s.board.find_hint_move())
}

/// Screen position of the middle of a cell, through the real camera.
fn cell_point(world: &mut World, cell: CellPos) -> Option<Vec2> {
    let at = cell_to_world(cell, world.get_resource::<Match3InputState>()?);
    let (camera, transform) = world
        .query::<(&Camera, &GlobalTransform)>()
        .iter(world)
        .next()?;
    camera.world_to_viewport(transform, at.extend(0.0)).ok()
}

pub(crate) fn move_points(world: &mut World) -> Option<((CellPos, CellPos), Vec2, Vec2)> {
    let (a, b) = legal_move(world)?;
    Some(((a, b), cell_point(world, a)?, cell_point(world, b)?))
}

fn window_size(world: &mut World) -> Vec2 {
    world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .iter(world)
        .next()
        .map_or(Vec2::ZERO, Window::size)
}

/// Logical rectangle of a UI node where the last layout put it.
fn node_rect(node: &ComputedNode, transform: &GlobalTransform) -> Rect {
    let scale = node.inverse_scale_factor();
    Rect::from_center_size(
        transform.translation().truncate() * scale,
        node.size() * scale,
    )
}

/// The drawn HUD button answering `wanted`, the topmost one when several do.
fn hud_button(world: &mut World, wanted: fn(&Match3UiAction) -> bool) -> Option<Vec2> {
    let window = Rect::from_corners(Vec2::ZERO, window_size(world));
    let found: Vec<(Entity, Vec2)> = world
        .query::<(
            Entity,
            &Match3UiAction,
            &ComputedNode,
            &GlobalTransform,
            &ViewVisibility,
        )>()
        .iter(world)
        .filter(|(_, action, node, _, visible)| wanted(action) && visible.get() && !node.is_empty())
        .map(|(entity, _, node, transform, _)| (entity, node_rect(node, transform).center()))
        .filter(|(_, center)| window.contains(*center))
        .collect();
    let stack = &world.resource::<UiStack>().uinodes;
    found
        .into_iter()
        .max_by_key(|(entity, _)| stack.iter().position(|e| e == entity))
        .map(|(_, center)| center)
}

/// Every HUD node which takes a finger: buttons and bars.
fn hud_rects(world: &mut World) -> Vec<Rect> {
    world
        .query_filtered::<(&ComputedNode, &GlobalTransform, &ViewVisibility), Or<(With<Button>, With<Match3HudBar>)>>()
        .iter(world)
        .filter(|(node, _, visible)| visible.get() && !node.is_empty())
        .map(|(node, transform, _)| node_rect(node, transform))
        .collect()
}

fn button_rects(world: &mut World) -> Vec<Rect> {
    world
        .query_filtered::<(&ComputedNode, &GlobalTransform, &ViewVisibility), With<Button>>()
        .iter(world)
        .filter(|(node, _, visible)| visible.get() && !node.is_empty())
        .map(|(node, transform, _)| node_rect(node, transform))
        .collect()
}

/// Grid of points inside `area`.
fn probes(area: Rect) -> impl Iterator<Item = Vec2> {
    let cols = (area.width() / PROBE_STEP_PX) as u32;
    let rows = (area.height() / PROBE_STEP_PX) as u32;
    (1..rows).flat_map(move |row| {
        (1..cols).map(move |col| area.min + Vec2::new(col as f32, row as f32) * PROBE_STEP_PX)
    })
}

fn nearest(points: impl Iterator<Item = Vec2>, to: Vec2) -> Option<Vec2> {
    points.min_by(|a, b| a.distance_squared(to).total_cmp(&b.distance_squared(to)))
}

/// A spot of the named HUD bar which holds no button.
fn bar_point(world: &mut World, wanted: Bar) -> Option<Vec2> {
    let middle = window_size(world).x * 0.5;
    let area = world
        .query_filtered::<(
            &ComputedNode,
            &GlobalTransform,
            &ViewVisibility,
            Has<Match3TopHudBar>,
            Has<Match3BottomHudBar>,
        ), With<Match3HudBar>>()
        .iter(world)
        .filter(|(node, _, visible, ..)| visible.get() && !node.is_empty())
        .map(|(node, transform, _, top, bottom)| {
            let rect = node_rect(node, transform);
            let bar = if top {
                Bar::Top
            } else if bottom {
                Bar::Bottom
            } else if rect.center().x < middle {
                Bar::Left
            } else {
                Bar::Right
            };
            (bar, rect)
        })
        .find(|(bar, _)| *bar == wanted)
        .map(|(_, rect)| rect)?;
    let buttons = button_rects(world);
    nearest(
        probes(area).filter(|&p| !buttons.iter().any(|b| b.contains(p))),
        area.center(),
    )
}

/// A spot next to the board which is neither a cell nor part of the HUD.
fn beside_board(world: &mut World) -> Option<Vec2> {
    let window = Rect::from_corners(Vec2::ZERO, window_size(world));
    let hud = hud_rects(world);
    let session = world.resource::<GameContext>().active_session.as_ref()?;
    let (cols, rows) = (session.board.cols(), session.board.rows());
    let middle = cell_point(world, CellPos::new(cols / 2, rows / 2))?;
    let (camera, transform) = world
        .query::<(&Camera, &GlobalTransform)>()
        .iter(world)
        .next()?;
    let layout = world.get_resource::<Match3InputState>()?;
    let off_board = probes(window).filter(|&p| {
        !hud.iter().any(|r| r.contains(p))
            && camera
                .viewport_to_world_2d(transform, p)
                .is_ok_and(|at| world_to_cell(at, cols, rows, layout).is_none())
    });
    nearest(off_board, middle)
}

fn tap(id: u64, at: Vec2) -> Vec<Step> {
    vec![
        Step::Finger(TouchPhase::Started, id, at),
        Step::Frames(HOLD_FRAMES),
        Step::Finger(TouchPhase::Ended, id, at),
        Step::Settle(INPUT_SETTLE_SECS),
    ]
}

fn swipe(id: u64, from: Vec2, to: Vec2) -> Vec<Step> {
    vec![
        Step::Finger(TouchPhase::Started, id, from),
        Step::Finger(TouchPhase::Moved, id, from.midpoint(to)),
        Step::Finger(TouchPhase::Moved, id, to),
        Step::Finger(TouchPhase::Ended, id, to),
        Step::Settle(INPUT_SETTLE_SECS),
    ]
}

/// Ends the scenario on whether exactly one move was spent.
fn expect_one_move(before: Reading, a: CellPos, b: CellPos, was: String) -> Step {
    then(move |world| {
        let after = read(world);
        let detail = format!(
            "moves {}->{}, cells {was} -> {} {}",
            before.moves,
            after.moves,
            rune_at(world, a),
            rune_at(world, b)
        );
        Next::End(if after.moves + 1 == before.moves {
            Verdict::Pass(detail)
        } else {
            Verdict::Fail(format!("{detail}, selected {:?}", after.selected))
        })
    })
}

fn no_move() -> Next {
    Next::End(Verdict::Fail("no legal move or no camera".into()))
}

/// Plays `input` on a legal move and expects it to be spent.
fn play_move(world: &mut World, input: impl FnOnce(CellPos, Vec2, Vec2) -> Vec<Step>) -> Next {
    let Some(((a, b), from, to)) = move_points(world) else {
        return no_move();
    };
    let before = read(world);
    let was = format!("{} {}", rune_at(world, a), rune_at(world, b));
    let mut steps = input(a, from, to);
    steps.push(expect_one_move(before, a, b, was));
    Next::Play(steps)
}

fn plan(world: &mut World, scenario: Scenario) -> Next {
    match scenario {
        Scenario::Swipe => play_move(world, |_, from, to| swipe(1, from, to)),
        Scenario::TapTap => play_move(world, |_, from, to| {
            let mut steps = tap(1, from);
            steps.extend(tap(2, to));
            steps
        }),
        Scenario::TapThenSwipe => play_move(world, |a, from, to| {
            let mut steps = tap(1, from);
            steps.push(then(move |world| {
                let selected = read(world).selected;
                if selected == Some(a) {
                    Next::Play(swipe(2, from, to))
                } else {
                    let why = format!("the tap selected {selected:?}, not {a:?}");
                    Next::End(Verdict::Fail(why))
                }
            }));
            steps
        }),
        Scenario::ToolRelease => arm(world, |world| use_tool(world, TouchPhase::Ended)),
        Scenario::ToolCancel => arm(world, |world| use_tool(world, TouchPhase::Canceled)),
        Scenario::RestingFinger(bar) => {
            let Some(rest) = bar_point(world, bar) else {
                return Next::End(Verdict::Skip("this layout has no such HUD bar".into()));
            };
            play_move(world, move |_, from, to| {
                let mut steps = vec![
                    Step::Finger(TouchPhase::Started, 1, rest),
                    Step::Frames(HOLD_FRAMES),
                ];
                steps.extend(swipe(2, from, to));
                steps.push(Step::Finger(TouchPhase::Ended, 1, rest));
                steps.push(Step::Settle(INPUT_SETTLE_SECS));
                steps
            })
        }
        Scenario::SecondFingerOffBoard => second_finger(world),
        Scenario::EdgeSwipeThenTap => edge_swipe(world),
        Scenario::MouseDrag => play_move(world, |_, from, to| {
            vec![
                Step::Cursor(from),
                Step::Button(ButtonState::Pressed),
                Step::Frames(HOLD_FRAMES),
                Step::Cursor(from.midpoint(to)),
                Step::Frames(1),
                Step::Cursor(to),
                Step::Frames(HOLD_FRAMES),
                Step::Button(ButtonState::Released),
                Step::Frames(1),
                Step::LeaveMouse,
                Step::Settle(INPUT_SETTLE_SECS),
            ]
        }),
        Scenario::HudButton => hud_tap(world),
        Scenario::SwipeChain => chain(world, 0),
        Scenario::Voyage => voyage(world),
        Scenario::SavedWin => saved_win(world),
        Scenario::SavedSea => saved_sea(world),
        Scenario::ResumedRun => resumed_run(world),
    }
}

/// Arms the tool with taps on the real HUD, opening the tools drawer when the layout has one.
fn arm(world: &mut World, after: fn(&mut World) -> Next) -> Next {
    let is_tool: fn(&Match3UiAction) -> bool =
        |a| matches!(a, Match3UiAction::SelectTool(tool) if *tool == ARMED_TOOL);
    let check = move || {
        then(move |world| {
            if read(world).armed == Some(ARMED_TOOL) {
                after(world)
            } else {
                Next::End(Verdict::Fail("the tool button did not arm the tool".into()))
            }
        })
    };
    let pick = move |world: &mut World| match hud_button(world, is_tool) {
        Some(at) => {
            let mut steps = tap(1, at);
            steps.push(check());
            Next::Play(steps)
        }
        None => Next::End(Verdict::Fail("no tool button on screen".into())),
    };
    if hud_button(world, is_tool).is_some() {
        return pick(world);
    }
    let Some(drawer) = hud_button(world, |a| {
        matches!(a, Match3UiAction::ToggleDrawer(Match3Drawer::Tools))
    }) else {
        return Next::End(Verdict::Fail("neither tool nor drawer button".into()));
    };
    let mut steps = tap(2, drawer);
    steps.push(then(pick));
    Next::Play(steps)
}

/// Aims the armed tool at a rune, then ends the touch with `ending`.
fn use_tool(world: &mut World, ending: TouchPhase) -> Next {
    let Some(((a, b), from, to)) = move_points(world) else {
        return no_move();
    };
    let before = read(world);
    let was = rune_at(world, b);
    let steps = vec![
        Step::Finger(TouchPhase::Started, 3, from),
        Step::Frames(HOLD_FRAMES),
        Step::Finger(TouchPhase::Moved, 3, to),
        Step::Frames(HOLD_FRAMES),
        Step::Finger(ending, 3, to),
        Step::Settle(INPUT_SETTLE_SECS),
        then(move |world| {
            let after = read(world);
            let detail = format!(
                "stock {}->{}, armed {:?}, moves {}->{}, aimed from {:?} to {was} -> {}",
                before.stock,
                after.stock,
                after.armed,
                before.moves,
                after.moves,
                (a.col, a.row),
                rune_at(world, b)
            );
            let held = if ending == TouchPhase::Ended {
                after.stock + 1 == before.stock && after.armed.is_none()
            } else {
                after.stock == before.stock && after.armed == Some(ARMED_TOOL)
            };
            Next::End(if held && after.moves == before.moves {
                Verdict::Pass(detail)
            } else {
                Verdict::Fail(detail)
            })
        }),
    ];
    Next::Play(steps)
}

fn second_finger(world: &mut World) -> Next {
    let Some(((a, b), from, _)) = move_points(world) else {
        return no_move();
    };
    let Some(off) = beside_board(world) else {
        return Next::End(Verdict::Skip("no free spot beside the board".into()));
    };
    let before = read(world);
    let was = format!("{} {}", rune_at(world, a), rune_at(world, b));
    Next::Play(vec![
        Step::Finger(TouchPhase::Started, 1, from),
        Step::Frames(HOLD_FRAMES),
        Step::Finger(TouchPhase::Started, 2, off),
        Step::Frames(HOLD_FRAMES),
        Step::Finger(TouchPhase::Ended, 2, off),
        Step::Frames(HOLD_FRAMES),
        Step::Finger(TouchPhase::Ended, 1, from),
        Step::Settle(INPUT_SETTLE_SECS),
        then(move |world| {
            let after = read(world);
            let now = format!("{} {}", rune_at(world, a), rune_at(world, b));
            let detail = format!(
                "moves {}->{}, cells {was} -> {now}, second finger at ({:.0},{:.0})",
                before.moves, after.moves, off.x, off.y
            );
            Next::End(if after.moves == before.moves && now == was {
                Verdict::Pass(detail)
            } else {
                Verdict::Fail(detail)
            })
        }),
    ])
}

fn edge_swipe(world: &mut World) -> Next {
    let Some((edge, inner, outward)) = edge_move(world.resource::<GameContext>()) else {
        return Next::End(Verdict::Fail(format!(
            "no edge move in {EDGE_BOARD_SEEDS} boards"
        )));
    };
    let (Some(from), Some(neighbour)) = (cell_point(world, edge), cell_point(world, inner)) else {
        return no_move();
    };
    // One cell beyond the border, which clears the swipe threshold.
    let out = from + outward * from.distance(neighbour);
    let before = read(world);
    let was = format!("{} {}", rune_at(world, edge), rune_at(world, inner));
    let mut steps = swipe(1, from, out);
    steps.extend(tap(2, neighbour));
    steps.push(then(move |world| {
        let after = read(world);
        let now = format!("{} {}", rune_at(world, edge), rune_at(world, inner));
        let detail = format!(
            "moves {}->{}, cells {was} -> {now}, selected {:?}",
            before.moves,
            after.moves,
            after.selected.map(|c| (c.col, c.row))
        );
        let untouched = after.moves == before.moves && now == was;
        Next::End(if untouched && after.selected == Some(inner) {
            Verdict::Pass(detail)
        } else {
            Verdict::Fail(detail)
        })
    }));
    Next::Play(steps)
}

/// A HUD window to open: its name, where to tap, how to see it open and which button closes it.
type HudWindow = (
    &'static str,
    Vec2,
    fn(&World) -> bool,
    fn(&Match3UiAction) -> bool,
);

/// Opens the tools drawer, or the pause window where the layout has no drawer, then closes it.
fn hud_tap(world: &mut World) -> Next {
    let drawer = hud_button(world, |a| {
        matches!(a, Match3UiAction::ToggleDrawer(Match3Drawer::Tools))
    });
    let (label, open_at, is_open, closer): HudWindow = if let Some(at) = drawer {
        (
            "tools drawer",
            at,
            |w| {
                w.get_resource::<Match3InputState>()
                    .is_some_and(|i| i.active_drawer == Match3Drawer::Tools)
            },
            |a| matches!(a, Match3UiAction::CloseDrawer),
        )
    } else if let Some(at) = hud_button(world, |a| matches!(a, Match3UiAction::ToggleHelp)) {
        (
            "pause window",
            at,
            |w| w.resource::<GameContext>().active_modal == ActiveModal::Help,
            |a| matches!(a, Match3UiAction::ToggleHelp),
        )
    } else {
        return Next::End(Verdict::Fail("no drawer nor pause button".into()));
    };
    let mut steps = tap(1, open_at);
    steps.push(then(move |world| {
        if !is_open(world) {
            let why = format!("the tap did not open the {label}");
            return Next::End(Verdict::Fail(why));
        }
        let Some(close_at) = hud_button(world, closer) else {
            let why = format!("the {label} shows no close button");
            return Next::End(Verdict::Fail(why));
        };
        let mut steps = tap(2, close_at);
        steps.push(then(move |world| {
            let detail = format!(
                "{label} opened by ({:.0},{:.0}), open after the close tap at ({:.0},{:.0}): {}",
                open_at.x,
                open_at.y,
                close_at.x,
                close_at.y,
                is_open(world)
            );
            Next::End(if is_open(world) {
                Verdict::Fail(detail)
            } else {
                Verdict::Pass(detail)
            })
        }));
        Next::Play(steps)
    }));
    Next::Play(steps)
}

fn chain(world: &mut World, played: u32) -> Next {
    let moves = read(world).moves;
    if played == CHAIN_LENGTH {
        let detail = format!("{played} of {CHAIN_LENGTH} played, {moves} moves left");
        return Next::End(Verdict::Pass(detail));
    }
    let Some(((a, b), from, to)) = move_points(world) else {
        let why = format!("{played} played, then no legal move");
        return Next::End(Verdict::Fail(why));
    };
    let mut steps = swipe(u64::from(played) + 1, from, to);
    steps.push(then(move |world| {
        let after = read(world).moves;
        if after + 1 == moves {
            chain(world, played + 1)
        } else {
            Next::End(Verdict::Fail(format!(
                "swipe {} of {CHAIN_LENGTH} from ({},{}) to ({},{}): moves {moves}->{after}",
                played + 1,
                a.col,
                a.row,
                b.col,
                b.row
            )))
        }
    }));
    Next::Play(steps)
}

fn voyage(world: &mut World) -> Next {
    let realm = |world: &World| world.resource::<GameContext>().voyage_realm;
    let before = realm(world);
    let size = window_size(world);
    let reach = Vec2::X * size.x * VOYAGE_SWIPE_REACH;
    let middle = size * 0.5;
    let mut steps = swipe(1, middle + reach, middle - reach);
    steps.push(then(move |world| {
        let swiped = realm(world);
        let buttons = button_rects(world);
        let free: Vec<Vec2> = probes(Rect::from_corners(Vec2::ZERO, size))
            .filter(|&p| !buttons.iter().any(|b| b.contains(p)))
            .collect();
        // As far apart as the screen allows, at about the same height.
        let ends = (
            nearest(free.iter().copied(), Vec2::new(0.0, middle.y)),
            nearest(free.iter().copied(), Vec2::new(size.x, middle.y)),
        );
        let (Some(left), Some(right)) = ends else {
            return Next::End(Verdict::Fail("no free spot for two fingers".into()));
        };
        Next::Play(vec![
            Step::Finger(TouchPhase::Started, 2, left),
            Step::Frames(HOLD_FRAMES),
            Step::Finger(TouchPhase::Started, 3, right),
            Step::Frames(HOLD_FRAMES),
            Step::Finger(TouchPhase::Ended, 2, left),
            Step::Frames(HOLD_FRAMES),
            Step::Finger(TouchPhase::Ended, 3, right),
            Step::Settle(INPUT_SETTLE_SECS),
            then(move |world| {
                let rested = realm(world);
                let detail = format!(
                    "realm {before} -> swipe {swiped} -> two fingers {:.0} px apart {rested}",
                    left.distance(right)
                );
                let changed_by_one = swiped.abs_diff(before) == 1;
                Next::End(if changed_by_one && rested == swiped {
                    Verdict::Pass(detail)
                } else {
                    Verdict::Fail(detail)
                })
            }),
        ])
    }));
    Next::Play(steps)
}

fn live_victories(world: &World) -> u32 {
    world.resource::<GameContext>().city.stats.total_victories
}

/// What the scratch save file holds.
fn read_save() -> Result<SaveData, String> {
    let json = std::fs::read_to_string(scratch_dir().join(SCRATCH_SAVE_FILE))
        .map_err(|e| format!("no readable save: {e}"))?;
    SaveData::from_json(&json).map_err(|e| format!("bad save: {e}"))
}

/// Victories held by the scratch save file.
fn saved_victories() -> Result<u32, String> {
    read_save().map(|save| save.city.stats.total_victories)
}

/// Gives the game a save file in an empty scratch directory and writes it once, so that it
/// starts without the win.
fn start_scratch_save(world: &mut World) -> Result<u32, String> {
    let dir = scratch_dir();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("no scratch directory: {e}"))?;
    let mut ctx = world.resource_mut::<GameContext>();
    ctx.save_path = Some(dir.join(SCRATCH_SAVE_FILE));
    ctx.persist();
    saved_victories()
}

/// The numbers taken in the first frame which shows the runes clearing or falling.
#[derive(Clone, Copy)]
struct CascadeReading {
    before: u32,
    phase: &'static str,
    live: u32,
    file: u32,
}

/// Wins the board with a one-finger swipe and reads the save file while the runes resolve.
fn saved_win(world: &mut World) -> Next {
    let Some((_, from, to)) = move_points(world) else {
        return no_move();
    };
    let before = live_victories(world);
    match start_scratch_save(world) {
        Ok(file) if file == before => {}
        Ok(file) => {
            let why = format!("the save starts with {file} victories, the city holds {before}");
            return Next::End(Verdict::Fail(why));
        }
        Err(why) => return Next::End(Verdict::Fail(why)),
    }
    swipe_into_cascade(from, to, move |world, phase| {
        let file = match saved_victories() {
            Ok(file) => file,
            Err(why) => return Next::End(Verdict::Fail(why)),
        };
        let reading = CascadeReading {
            before,
            phase,
            live: live_victories(world),
            file,
        };
        Next::Play(vec![
            Step::Settle(INPUT_SETTLE_SECS),
            then(move |world| judge_saved_win(world, reading)),
        ])
    })
}

/// What reads the game in the first frame which shows the runes clearing or falling.
type CascadeCheck = Box<dyn FnOnce(&mut World, &'static str) -> Next + Send>;

/// Swipes from `from` to `to`, then hands the first frame of the cascade to `check`.
fn swipe_into_cascade(
    from: Vec2,
    to: Vec2,
    check: impl FnOnce(&mut World, &'static str) -> Next + Send + 'static,
) -> Next {
    // No settling after the lift: it would wait past the moment to be read.
    let mut steps = swipe(1, from, to);
    steps.pop();
    let check: CascadeCheck = Box::new(check);
    steps.push(then(move |world| {
        let started = world.resource::<Time<Real>>().elapsed_secs();
        await_cascade(world, started, check)
    }));
    Next::Play(steps)
}

/// Looks at the board once per frame until it clears or falls.
fn await_cascade(world: &mut World, started: f32, check: CascadeCheck) -> Next {
    let phase = match world.get_resource::<Match3InputState>().map(|i| &i.phase) {
        Some(BoardAnimPhase::Clearing { .. }) => Some("Clearing"),
        Some(BoardAnimPhase::Falling { .. }) => Some("Falling"),
        _ => None,
    };
    let Some(phase) = phase else {
        if world.resource::<Time<Real>>().elapsed_secs() - started > CASCADE_WAIT_LIMIT_SECS {
            let why = format!("no Clearing or Falling seen in {CASCADE_WAIT_LIMIT_SECS} s");
            return Next::End(Verdict::Fail(why));
        }
        return Next::Play(vec![
            Step::Frames(NEXT_FRAME),
            then(move |world| await_cascade(world, started, check)),
        ]);
    };
    check(world, phase)
}

/// Passes when the file held the win during the cascade and the city records it once, later.
fn judge_saved_win(world: &mut World, reading: CascadeReading) -> Next {
    let CascadeReading {
        before,
        phase,
        live,
        file,
    } = reading;
    let on_result = *world.resource::<State<AppState>>().get() == AppState::LevelResult;
    let file_after = match saved_victories() {
        Ok(file) => file,
        Err(why) => return Next::End(Verdict::Fail(why)),
    };
    let live_after = live_victories(world);
    let detail = format!(
        "victories before {before}; read while {phase}: live {live}, file {file}; \
         result screen {on_result}: live {live_after}, file {file_after}"
    );
    let early = live == before && file == live + 1;
    let once = on_result && live_after == before + 1 && file_after == before + 1;
    Next::End(if early && once {
        Verdict::Pass(detail)
    } else {
        Verdict::Fail(detail)
    })
}

/// The endless board of the running session, as a save would keep it.
fn live_board(world: &World) -> Option<SavedBoard> {
    world
        .resource::<GameContext>()
        .active_session
        .as_ref()
        .and_then(SavedBoard::from_session)
}

/// The board a save holds for `mode`, and the runes cleared over all seas.
fn saved_board(mode: EndlessMode) -> Result<(Option<SavedBoard>, u64), String> {
    read_save().map(|save| {
        let endless = save.city.endless;
        (endless.slot(mode).cloned(), endless.sea_runes_cleared)
    })
}

fn shown_board(board: Option<&SavedBoard>) -> String {
    board.map_or_else(
        || "none".into(),
        |b| {
            format!(
                "[{} swaps, {} moves, score {}, top row {}]",
                b.moves_played,
                b.moves_left,
                b.score,
                b.grid.first().map_or("", String::as_str)
            )
        },
    )
}

/// What the file and the city say while the runes of a Calm Sea resolve.
struct SeaReading {
    phase: &'static str,
    before: SavedBoard,
    file: Option<SavedBoard>,
    file_runes: u64,
}

/// Swipes on a Calm Sea and reads the save file while the runes resolve.
fn saved_sea(world: &mut World) -> Next {
    let Some((_, from, to)) = move_points(world) else {
        return no_move();
    };
    if let Err(why) = start_scratch_save(world) {
        return Next::End(Verdict::Fail(why));
    }
    let before = match saved_board(EndlessMode::CalmSea) {
        Ok((Some(board), 0))
            if board.moves_played == 0 && live_board(world) == Some(board.clone()) =>
        {
            board
        }
        Ok((file, runes)) => {
            let why = format!(
                "the save starts with {} and {runes} sea runes",
                shown_board(file.as_ref())
            );
            return Next::End(Verdict::Fail(why));
        }
        Err(why) => return Next::End(Verdict::Fail(why)),
    };
    swipe_into_cascade(from, to, move |_, phase| {
        let (file, file_runes) = match saved_board(EndlessMode::CalmSea) {
            Ok(saved) => saved,
            Err(why) => return Next::End(Verdict::Fail(why)),
        };
        let reading = SeaReading {
            phase,
            before,
            file,
            file_runes,
        };
        Next::Play(vec![
            Step::Settle(INPUT_SETTLE_SECS),
            then(move |world| judge_saved_sea(world, reading)),
        ])
    })
}

/// Passes when the file held, during the cascade, the board and the record the move ends on.
fn judge_saved_sea(world: &mut World, reading: SeaReading) -> Next {
    let SeaReading {
        phase,
        before,
        file,
        file_runes,
    } = reading;
    let live = live_board(world);
    let live_runes = world
        .resource::<GameContext>()
        .city
        .endless
        .sea_runes_cleared;
    let detail = format!(
        "before {}; file read while {phase} {} with {file_runes} sea runes; \
         board at rest {} with {live_runes} sea runes",
        shown_board(Some(&before)),
        shown_board(file.as_ref()),
        shown_board(live.as_ref())
    );
    let landed = live
        .as_ref()
        .is_some_and(|b| b.moves_played == 1 && b.grid != before.grid);
    let early = file == live && file_runes == live_runes && file_runes > 0;
    Next::End(if landed && early {
        Verdict::Pass(detail)
    } else {
        Verdict::Fail(detail)
    })
}

/// The middle of the topmost drawn button answering `wanted`, and the area which clips it.
fn button_spot<A: Component>(world: &mut World, wanted: fn(&A) -> bool) -> Option<(Vec2, Rect)> {
    let window = Rect::from_corners(Vec2::ZERO, window_size(world));
    let found: Vec<(Entity, Vec2, Rect)> = world
        .query::<(
            Entity,
            &A,
            &ComputedNode,
            &GlobalTransform,
            &ViewVisibility,
            Option<&CalculatedClip>,
        )>()
        .iter(world)
        .filter(|(_, action, node, _, visible, _)| {
            wanted(action) && visible.get() && !node.is_empty()
        })
        .map(|(entity, _, node, transform, _, clip)| {
            let scale = node.inverse_scale_factor();
            let area = clip.map_or(window, |c| {
                Rect::from_corners(c.clip.min * scale, c.clip.max * scale).intersect(window)
            });
            (entity, node_rect(node, transform).center(), area)
        })
        .collect();
    let stack = &world.resource::<UiStack>().uinodes;
    found
        .into_iter()
        .max_by_key(|(entity, ..)| stack.iter().position(|e| e == entity))
        .map(|(_, center, area)| (center, area))
}

/// Taps the button answering `wanted`, dragging its panel first while it is out of view, then
/// goes on with `after`.
fn press<A: Component>(
    world: &mut World,
    name: &'static str,
    wanted: fn(&A) -> bool,
    drags: u32,
    after: Box<dyn FnOnce(&mut World) -> Next + Send>,
) -> Next {
    let Some((at, area)) = button_spot(world, wanted) else {
        return Next::End(Verdict::Fail(format!("no {name} button on screen")));
    };
    if area.contains(at) {
        let mut steps = tap(BUTTON_FINGER, at);
        steps.push(Step::Then(after));
        return Next::Play(steps);
    }
    if drags == SCROLL_TRIES || area.is_empty() {
        let why = format!("the {name} button stays out of view after {drags} drags");
        return Next::End(Verdict::Fail(why));
    }
    // A finger moving up brings what is below into view.
    let way = if at.y > area.max.y { -1.0 } else { 1.0 };
    let reach = Vec2::Y * area.height() * SCROLL_DRAG_SHARE * 0.5 * way;
    let from = area.center() - reach;
    let mut steps = swipe(BUTTON_FINGER, from, area.center() + reach);
    steps.push(then(move |world| {
        press(world, name, wanted, drags + 1, after)
    }));
    Next::Play(steps)
}

/// Plays one move of a Survival run, leaves it for the village and resumes it from there.
fn resumed_run(world: &mut World) -> Next {
    let Some((_, from, to)) = move_points(world) else {
        return no_move();
    };
    if let Err(why) = start_scratch_save(world) {
        return Next::End(Verdict::Fail(why));
    }
    let Some(fresh) = live_board(world) else {
        return Next::End(Verdict::Fail("no Survival board".into()));
    };
    let mut steps = swipe(1, from, to);
    steps.push(Step::Settle(SCREEN_SETTLE_SECS));
    steps.push(then(move |world| {
        let played = live_board(world);
        let Some(left) = played.filter(|b| b.moves_played == 1 && b.grid != fresh.grid) else {
            return Next::End(Verdict::Fail(format!(
                "the swipe did not land: {}",
                shown_board(live_board(world).as_ref())
            )));
        };
        leave_run(world, left)
    }));
    Next::Play(steps)
}

fn is_leave(action: &Match3UiAction) -> bool {
    matches!(action, Match3UiAction::Retreat)
}

/// Taps Leave, first opening the actions drawer or the pause window on the layouts which show
/// no such button on the board.
fn leave_run(world: &mut World, left: SavedBoard) -> Next {
    reach_leave(world, left, LEAVE_DEPTH)
}

fn reach_leave(world: &mut World, left: SavedBoard, openers: u32) -> Next {
    if button_spot(world, is_leave).is_some() {
        return press(
            world,
            "Leave",
            is_leave,
            0,
            Box::new(move |_| {
                Next::Play(vec![
                    Step::Frames(BOOT_FRAMES),
                    Step::Settle(SCREEN_SETTLE_SECS),
                    then(move |world| open_modes(world, left)),
                ])
            }),
        );
    }
    let pause: fn(&Match3UiAction) -> bool = |a| matches!(a, Match3UiAction::ToggleHelp);
    let actions: fn(&Match3UiAction) -> bool =
        |a| matches!(a, Match3UiAction::ToggleDrawer(Match3Drawer::Actions));
    let opener = if button_spot(world, pause).is_some() {
        pause
    } else {
        actions
    };
    if openers == 0 {
        return Next::End(Verdict::Fail("no Leave button on the board".into()));
    }
    press(
        world,
        "actions drawer or pause",
        opener,
        0,
        Box::new(move |_| {
            Next::Play(vec![
                Step::Settle(SCREEN_SETTLE_SECS),
                then(move |world| reach_leave(world, left, openers - 1)),
            ])
        }),
    )
}

/// Checks what leaving kept, then opens the Modes drawer of the village.
fn open_modes(world: &mut World, left: SavedBoard) -> Next {
    let state = *world.resource::<State<AppState>>().get();
    let ctx = world.resource::<GameContext>();
    let kept = ctx.city.endless.slot(EndlessMode::Survival);
    let file = match saved_board(EndlessMode::Survival) {
        Ok((file, _)) => file,
        Err(why) => return Next::End(Verdict::Fail(why)),
    };
    if state != AppState::FjordCity
        || ctx.active_session.is_some()
        || kept != Some(&left)
        || file.as_ref() != Some(&left)
    {
        return Next::End(Verdict::Fail(format!(
            "after Leave: state {state:?}, left {}, village {}, file {}",
            shown_board(Some(&left)),
            shown_board(kept),
            shown_board(file.as_ref())
        )));
    }
    let energy = ctx.city.energy;
    press::<CityAction>(
        world,
        "Modes",
        |a| matches!(a, CityAction::ToggleDrawer(CityDrawer::Modes)),
        0,
        Box::new(move |_| {
            Next::Play(vec![
                Step::Settle(SCREEN_SETTLE_SECS),
                then(move |world| resume_run(world, left, energy)),
            ])
        }),
    )
}

/// Taps the Survival card of the Modes drawer.
fn resume_run(world: &mut World, left: SavedBoard, energy: u32) -> Next {
    press::<CityAction>(
        world,
        "Survival card",
        |a| matches!(a, CityAction::StartEndless(EndlessMode::Survival)),
        0,
        Box::new(move |_| {
            Next::Play(vec![
                Step::Frames(BOOT_FRAMES),
                Step::Settle(SCREEN_SETTLE_SECS),
                then(move |world| judge_resumed_run(world, &left, energy)),
            ])
        }),
    )
}

/// Passes when the board on screen is the one which was left, resumed for free.
fn judge_resumed_run(world: &mut World, left: &SavedBoard, energy: u32) -> Next {
    let state = *world.resource::<State<AppState>>().get();
    let resumed = live_board(world);
    let energy_after = world.resource::<GameContext>().city.energy;
    let detail = format!(
        "left {}; state {state:?}, resumed {}, Endurance {energy}->{energy_after}",
        shown_board(Some(left)),
        shown_board(resumed.as_ref())
    );
    let same = state == AppState::Match3 && resumed.as_ref() == Some(left);
    Next::End(if same && energy_after == energy {
        Verdict::Pass(detail)
    } else {
        Verdict::Fail(detail)
    })
}
