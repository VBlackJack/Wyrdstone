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

//! Board moves measured through the real touch, focus and board systems, with one or two fingers.

use super::press_tests::{level_context, lock_the_board, set_up, PHONE};
use super::*;
use crate::scroll::two_finger_tests::{id_pairs, lay_out};
use bevy::ecs::system::RunSystemOnce;
use bevy::input::mouse::MouseButtonInput;
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::input::{ButtonState, InputPlugin};
use bevy::render::camera::{camera_system, ManualTextureViews};
use bevy::render::view::ViewVisibility;
use bevy::ui::{ui_focus_system, UiStack};
use bevy::window::{WindowCreated, WindowScaleFactorChanged};
use TouchPhase::{Canceled, Ended, Moved, Started};

const A: CellPos = CellPos { col: 2, row: 3 };
const RIGHT_OF_A: CellPos = CellPos { col: 3, row: 3 };
/// Neither next to A nor on its row or column.
const FAR: CellPos = CellPos { col: 5, row: 5 };
const RIGHT_OF_FAR: CellPos = CellPos { col: 6, row: 5 };

/// The bottom HUD bar and the Tools button in it, where a phone shows them.
const BAR_CENTRE: Vec2 = Vec2::new(200.0, 765.0);
const BAR_SIZE: Vec2 = Vec2::new(400.0, 70.0);
const BUTTON_CENTRE: Vec2 = Vec2::new(350.0, 765.0);
const BUTTON_SIZE: Vec2 = Vec2::new(60.0, 48.0);
const ON_BAR: Vec2 = Vec2::new(60.0, 765.0);
const ON_BUTTON: Vec2 = BUTTON_CENTRE;
/// Below the board, where nothing is drawn.
const EMPTY: Vec2 = Vec2::new(200.0, 690.0);
const EMPTY_ASIDE: Vec2 = Vec2::new(320.0, 690.0);

const IDLE_FRAMES: usize = 2;
/// Enough for the HUD to be redrawn, then measured, and for the board to fit under it.
const OPENING_FRAMES: usize = 4;
/// Longer than any test: an animation never ends by itself, as the frames carry no time.
const LONG_SECS: f32 = 100.0;

struct Board {
    app: App,
    window: Entity,
}

/// Where the next layout puts the bar and its Tools button: a test can move them over the board.
#[derive(Resource, Clone, Copy)]
struct HudPlacement {
    bar: Vec2,
    button: Vec2,
}

impl Default for HudPlacement {
    fn default() -> Self {
        Self {
            bar: BAR_CENTRE,
            button: BUTTON_CENTRE,
        }
    }
}

/// Stands in for the UI layout: places the bottom bar and its Tools button, and stacks them.
fn lay_out_hud(world: &mut World) {
    let bar = world
        .query_filtered::<Entity, With<Match3BottomHudBar>>()
        .single(world);
    let button = world
        .query::<(Entity, &Match3UiAction)>()
        .iter(world)
        .find(|(_, action)| matches!(action, Match3UiAction::ToggleDrawer(Match3Drawer::Tools)))
        .map(|(entity, _)| entity)
        .expect("a Tools button");
    let at = *world.resource::<HudPlacement>();
    for (entity, centre, size) in [(bar, at.bar, BAR_SIZE), (button, at.button, BUTTON_SIZE)] {
        lay_out(world, entity, centre, size);
        world
            .get_mut::<ViewVisibility>(entity)
            .expect("a view visibility")
            .set();
    }
    world.insert_resource(UiStack {
        uinodes: vec![bar, button],
    });
}

impl Board {
    /// A still board of plain runes on a phone, without any match.
    fn new() -> Self {
        let mut ctx = level_context();
        lock_the_board(ctx.active_session.as_mut().expect("a board"));
        let mut app = App::new();
        app.add_plugins(InputPlugin)
            .init_resource::<UiStack>()
            .init_resource::<ManualTextureViews>()
            .init_resource::<HudPlacement>()
            .add_event::<WindowCreated>()
            .add_event::<WindowScaleFactorChanged>()
            .add_event::<AssetEvent<Image>>()
            .add_systems(PreUpdate, ui_focus_system.after(bevy::input::InputSystem))
            .add_systems(
                Update,
                (
                    handle_match3_hud_buttons,
                    handle_board_pointer_input,
                    tick_board_animation,
                    secure_weekly_medal,
                    sync_match3_visuals,
                    update_fury_tip,
                    animate_particles,
                )
                    .chain(),
            )
            .add_systems(PostUpdate, lay_out_hud);
        app.world_mut().spawn(Camera2d);
        set_up(&mut app, ctx, PHONE);
        app.world_mut()
            .run_system_once(camera_system::<OrthographicProjection>)
            .expect("the camera sees the window");
        let window = {
            let world = app.world_mut();
            let mut windows = world.query_filtered::<Entity, With<PrimaryWindow>>();
            windows.single(world)
        };
        let mut board = Self { app, window };
        board.open();
        for (cell, right) in [(A, RIGHT_OF_A), (FAR, RIGHT_OF_FAR)] {
            let session = board.session();
            assert!(session.board.can_initiate_swap(cell, right));
        }
        board
    }

    /// Leaves the board and opens it again, every finger lifted: faster than a new one.
    fn reopen(&mut self) {
        let mut ctx = level_context();
        lock_the_board(ctx.active_session.as_mut().expect("a board"));
        let world = self.app.world_mut();
        world.insert_resource(ctx);
        world.resource_mut::<Touches>().reset_all();
        world
            .run_system_once(cleanup_match3_scene)
            .expect("the board closes");
        world
            .run_system_once(setup_match3_scene)
            .expect("the board opens");
        self.open();
    }

    fn open(&mut self) {
        for _ in 0..OPENING_FRAMES {
            self.frame(&[]);
        }
        let state = self.state();
        assert!(!state.dirty_board && !state.dirty_static_board && !state.dirty_hud);
    }

    fn state(&mut self) -> Mut<'_, Match3InputState> {
        self.app.world_mut().resource_mut::<Match3InputState>()
    }

    fn ctx(&mut self) -> Mut<'_, GameContext> {
        self.app.world_mut().resource_mut::<GameContext>()
    }

    fn session(&self) -> &LevelSession {
        self.app
            .world()
            .resource::<GameContext>()
            .active_session
            .as_ref()
            .expect("a board")
    }

    /// Sends all the events, then advances one frame.
    fn frame(&mut self, events: &[(TouchPhase, u64, Vec2)]) {
        for &(phase, id, position) in events {
            self.app.world_mut().send_event(TouchInput {
                phase,
                position,
                window: self.window,
                force: None,
                id,
            });
        }
        self.app.update();
    }

    fn idle(&mut self) {
        for _ in 0..IDLE_FRAMES {
            self.frame(&[]);
        }
    }

    /// Where the centre of a cell is in the window.
    fn at(&mut self, cell: CellPos) -> Vec2 {
        let world_pos = cell_to_world(cell, &self.state());
        let world = self.app.world_mut();
        let mut cameras = world.query::<(&Camera, &GlobalTransform)>();
        let (camera, transform) = cameras.single(world);
        camera
            .world_to_viewport(transform, world_pos.extend(0.0))
            .expect("the cell is on screen")
    }

    /// The two runes trading places, if a move started.
    fn swap(&mut self) -> Option<(CellPos, CellPos)> {
        match self.state().phase {
            BoardAnimPhase::Swapping { a, b, .. } => Some((a, b)),
            _ => None,
        }
    }

    /// Ends the current animation at once, without playing the move.
    fn settle(&mut self) {
        self.state().phase = BoardAnimPhase::Idle;
        self.frame(&[]);
    }

    /// The runes move back into place, and keep moving: the next move can be prepared.
    fn move_runes(&mut self) {
        self.state().phase = BoardAnimPhase::SwapRevert {
            a: RIGHT_OF_FAR,
            b: FAR,
            elapsed: 0.0,
            duration: LONG_SECS,
        };
        self.frame(&[]);
    }

    fn block(&mut self, cell: CellPos) {
        let mut ctx = self.ctx();
        let session = ctx.active_session.as_mut().expect("a board");
        session.board.get_mut(cell).expect("a cell").blocked = true;
    }

    fn swipe_threshold(&mut self) -> f32 {
        let step = self.state().cell_step;
        self.ctx().data.balance.swipe_threshold_px.max(step * 0.36)
    }

    fn arm_a_tool(&mut self) {
        let mut ctx = self.ctx();
        ctx.city.tools.mjolnir = 1;
        ctx.armed_tool = Some(ActiveTool::Mjolnir);
    }

    /// True when a tool just struck.
    fn struck(&mut self) -> bool {
        matches!(self.state().phase, BoardAnimPhase::Clearing { .. })
    }

    fn tips_show(&mut self, line: &str) -> bool {
        let world = self.app.world_mut();
        let mut tips = world.query_filtered::<&Text, With<Match3TooltipText>>();
        tips.iter(world).any(|text| text.0 == line)
    }

    fn move_cursor(&mut self, position: Vec2) {
        self.app
            .world_mut()
            .get_mut::<Window>(self.window)
            .expect("a window")
            .set_cursor_position(Some(position));
    }

    fn mouse(&mut self, state: ButtonState) {
        self.app.world_mut().send_event(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window: self.window,
        });
        self.app.update();
    }

    /// Swipes from a cell to the one on its right, and lifts.
    fn swipe(&mut self, id: u64, from: CellPos, to: CellPos) {
        let (start, end) = (self.at(from), self.at(to));
        self.frame(&[(Started, id, start)]);
        self.frame(&[(Moved, id, end)]);
        self.frame(&[(Ended, id, end)]);
    }
}

/// Collects a mismatch so that every id pair is measured before the test fails.
fn expect<T: PartialEq + std::fmt::Debug>(
    failures: &mut Vec<String>,
    step: String,
    found: T,
    expected: T,
) {
    if found != expected {
        failures.push(format!("{step}: expected {expected:?}, found {found:?}"));
    }
}

fn assert_no_failures(failures: &[String]) {
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

// Defect 1: a move that nobody made.

/// Finger 1 rests on A, then finger 2 lands at `spot`, moves a little and lifts.
fn a_second_finger_never_moves_the_rune_of_the_first(
    prepare: fn(&mut Board),
    spot: fn(&mut Board) -> Vec2,
) {
    let mut board = Board::new();
    let mut failures = Vec::new();
    for (first, second) in id_pairs() {
        let ids = format!("first={first} second={second}");
        board.reopen();
        prepare(&mut board);
        let (on_a, spot) = (board.at(A), spot(&mut board));
        board.frame(&[(Started, first, on_a)]);
        assert_eq!(board.state().selected, Some(A), "{ids}: A is held");

        board.frame(&[(Started, second, spot)]);
        board.idle();
        expect(&mut failures, format!("{ids}, lands"), board.swap(), None);
        board.frame(&[(Moved, second, spot + Vec2::ONE)]);
        board.idle();
        expect(&mut failures, format!("{ids}, moves"), board.swap(), None);
        board.frame(&[(Ended, second, spot + Vec2::ONE)]);
        board.idle();
        expect(&mut failures, format!("{ids}, lifts"), board.swap(), None);
        board.frame(&[(Ended, first, on_a)]);
        board.idle();
        expect(
            &mut failures,
            format!("{ids}, both lifted"),
            board.swap(),
            None,
        );
    }
    assert_no_failures(&failures);
}

#[test]
fn a_finger_landing_beside_the_board_never_moves_a_held_rune() {
    a_second_finger_never_moves_the_rune_of_the_first(|_| {}, |_| EMPTY);
}

#[test]
fn a_finger_landing_on_the_hud_never_moves_a_held_rune() {
    a_second_finger_never_moves_the_rune_of_the_first(|_| {}, |_| ON_BAR);
}

#[test]
fn a_finger_landing_on_a_blocked_cell_never_moves_a_held_rune() {
    a_second_finger_never_moves_the_rune_of_the_first(
        |board| board.block(FAR),
        |board| board.at(FAR),
    );
}

#[test]
fn a_finger_landing_on_the_next_rune_never_moves_a_held_rune() {
    a_second_finger_never_moves_the_rune_of_the_first(|_| {}, |board| board.at(RIGHT_OF_A));
}

#[test]
fn a_finger_landing_on_the_same_rune_never_moves_it() {
    let mut failures = Vec::new();
    let mut board = Board::new();
    for (first, second) in id_pairs() {
        board.reopen();
        // Both on A, but farther apart than the shortest swipe.
        let aside = Vec2::X * board.state().cell_step * 0.4;
        let on_a = board.at(A);
        assert!(aside.x * 2.0 > board.swipe_threshold());
        board.frame(&[(Started, first, on_a - aside)]);
        board.frame(&[(Started, second, on_a + aside)]);
        board.idle();
        let ids = format!("first={first} second={second}");
        expect(&mut failures, format!("{ids}, lands"), board.swap(), None);
        board.frame(&[(Ended, second, on_a + aside)]);
        board.frame(&[(Ended, first, on_a - aside)]);
        board.idle();
        expect(&mut failures, format!("{ids}, lifted"), board.swap(), None);
    }
    assert_no_failures(&failures);
}

#[test]
fn a_finger_landing_next_to_a_rune_swiped_off_the_edge_never_moves_it() {
    let mut failures = Vec::new();
    let mut board = Board::new();
    for (first, second) in id_pairs() {
        board.reopen();
        let edge = CellPos::new(board.session().board.cols() - 1, A.row);
        let beside = CellPos::new(edge.col, edge.row + 1);
        let (on_edge, on_beside) = (board.at(edge), board.at(beside));
        let off = on_edge + Vec2::X * board.swipe_threshold() * 1.1;
        board.frame(&[(Started, first, on_edge)]);
        board.frame(&[(Moved, first, off)]);
        assert_eq!(board.swap(), None, "there is no rune beyond the edge");
        board.frame(&[(Started, second, on_beside)]);
        board.idle();
        let step = format!("first={first} second={second}");
        expect(&mut failures, step, board.swap(), None);
    }
    assert_no_failures(&failures);
}

#[test]
fn two_fingers_landing_together_on_neighbours_never_swap_them() {
    let mut failures = Vec::new();
    let mut board = Board::new();
    for (first, second) in id_pairs() {
        board.reopen();
        let (on_a, next) = (board.at(A), board.at(RIGHT_OF_A));
        board.frame(&[(Started, first, on_a), (Started, second, next)]);
        board.idle();
        let step = format!("first={first} second={second}");
        expect(&mut failures, step, board.swap(), None);
    }
    assert_no_failures(&failures);
}

#[test]
fn a_finger_landing_as_another_lifts_never_moves_its_rune() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    for (first, second) in id_pairs().into_iter().chain([(0, 0), (7, 7)]) {
        let ids = format!("first={first} second={second}");
        for spot in [EMPTY, ON_BAR, ON_BUTTON] {
            board.reopen();
            let on_a = board.at(A);
            board.frame(&[(Started, first, on_a)]);
            board.frame(&[(Ended, first, on_a), (Started, second, spot)]);
            board.idle();
            expect(&mut failures, format!("{ids} {spot}"), board.swap(), None);
        }
    }
    assert_no_failures(&failures);
}

#[test]
fn a_finger_landing_while_runes_move_never_prepares_a_move() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    for (first, second) in id_pairs() {
        for spot in [EMPTY, ON_BAR] {
            let ids = format!("first={first} second={second} {spot}");
            board.reopen();
            let on_a = board.at(A);
            board.move_runes();
            board.frame(&[(Started, first, on_a)]);
            board.frame(&[(Started, second, spot)]);
            board.idle();
            let found = board.state().buffered_swap;
            expect(&mut failures, ids, found, None);
        }
    }
    assert_no_failures(&failures);
}

#[test]
fn a_finger_lifted_and_back_between_two_moves_starts_afresh() {
    let mut board = Board::new();
    let (on_a, on_far) = (board.at(A), board.at(FAR));
    board.move_runes();
    board.frame(&[(Started, 0, on_a)]);
    // The board does not listen while runes trade places: it misses both events.
    board.state().phase = BoardAnimPhase::Swapping {
        a: RIGHT_OF_FAR,
        b: FAR,
        elapsed: 0.0,
        duration: LONG_SECS,
    };
    board.frame(&[(Ended, 0, on_a)]);
    board.frame(&[(Started, 0, on_far)]);
    board.move_runes();
    board.idle();
    assert_eq!(board.state().buffered_swap, None);
}

// Defect 2: a move that was made and ignored.

#[test]
fn a_finger_resting_on_the_hud_does_not_stop_another_from_playing() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    for (rest, play) in id_pairs() {
        for spot in [ON_BAR, ON_BUTTON] {
            board.reopen();
            board.frame(&[(Started, rest, spot)]);
            board.idle();
            for turn in 1..=3 {
                board.swipe(play, A, RIGHT_OF_A);
                let step = format!("rest={rest} play={play} {spot}, move {turn}");
                expect(&mut failures, step, board.swap(), Some((A, RIGHT_OF_A)));
                board.settle();
            }
        }
    }
    assert_no_failures(&failures);
}

#[test]
fn a_finger_resting_on_the_hud_does_not_stop_a_move_prepared_while_runes_move() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    for (rest, play) in id_pairs() {
        for spot in [ON_BAR, ON_BUTTON] {
            board.reopen();
            board.frame(&[(Started, rest, spot)]);
            board.move_runes();
            for turn in 1..=2 {
                board.swipe(play, A, RIGHT_OF_A);
                let step = format!("rest={rest} play={play} {spot}, move {turn}");
                let found = board.state().buffered_swap.take();
                expect(&mut failures, step, found, Some((A, RIGHT_OF_A)));
            }
        }
    }
    assert_no_failures(&failures);
}

#[test]
fn a_finger_landing_off_the_board_does_not_stop_a_swipe() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    for (play, other) in id_pairs() {
        for spot in [EMPTY, ON_BAR, ON_BUTTON] {
            for lifts_first in [false, true] {
                board.reopen();
                let (start, end) = (board.at(A), board.at(RIGHT_OF_A));
                board.frame(&[(Started, play, start)]);
                board.frame(&[(Started, other, spot)]);
                board.idle();
                if lifts_first {
                    // Leaves the Tools button before lifting, so that no drawer opens.
                    let away = spot - Vec2::Y * BUTTON_SIZE.y;
                    board.frame(&[(Moved, other, away)]);
                    board.frame(&[(Ended, other, away)]);
                }
                board.frame(&[(Moved, play, end)]);
                board.idle();
                expect(
                    &mut failures,
                    format!("play={play} other={other} {spot} lifts_first={lifts_first}"),
                    board.swap(),
                    Some((A, RIGHT_OF_A)),
                );
            }
        }
    }
    assert_no_failures(&failures);
}

#[test]
fn a_finger_landing_on_a_cell_without_a_rune_does_not_stop_a_swipe() {
    let mut failures = Vec::new();
    let mut board = Board::new();
    for (play, other) in id_pairs() {
        board.reopen();
        board.block(FAR);
        let (start, end, far) = (board.at(A), board.at(RIGHT_OF_A), board.at(FAR));
        board.frame(&[(Started, play, start)]);
        board.frame(&[(Started, other, far)]);
        board.idle();
        let ids = format!("play={play} other={other}");
        let selected = board.state().selected;
        expect(&mut failures, format!("{ids}, lands"), selected, Some(A));
        board.frame(&[(Moved, play, end)]);
        expect(
            &mut failures,
            format!("{ids}, swipes"),
            board.swap(),
            Some((A, RIGHT_OF_A)),
        );
    }
    assert_no_failures(&failures);
}

#[test]
fn a_finger_landing_with_one_on_the_hud_still_plays() {
    let mut failures = Vec::new();
    let mut board = Board::new();
    for (rest, play) in id_pairs() {
        for spot in [EMPTY, ON_BAR, ON_BUTTON] {
            board.reopen();
            let (start, end) = (board.at(A), board.at(RIGHT_OF_A));
            board.frame(&[(Started, rest, spot), (Started, play, start)]);
            board.frame(&[(Moved, play, end)]);
            board.idle();
            let step = format!("rest={rest} play={play} {spot}");
            expect(&mut failures, step, board.swap(), Some((A, RIGHT_OF_A)));
        }
    }
    assert_no_failures(&failures);
}

// An armed tool is aimed by the finger that started to aim.

#[test]
fn a_finger_landing_off_the_board_neither_aims_nor_fires_a_tool() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    for (aim, other) in id_pairs() {
        for spot in [EMPTY, ON_BAR] {
            let ids = format!("aim={aim} other={other} {spot}");
            board.reopen();
            board.arm_a_tool();
            let on_a = board.at(A);
            board.frame(&[(Started, aim, on_a)]);
            board.frame(&[(Started, other, spot)]);
            board.idle();
            let aimed = board.state().touch_tool_cell;
            expect(&mut failures, format!("{ids}, lands"), aimed, Some(A));
            board.frame(&[(Ended, other, spot)]);
            board.idle();
            expect(
                &mut failures,
                format!("{ids}, lifts"),
                board.struck(),
                false,
            );
            board.frame(&[(Ended, aim, on_a)]);
            expect(&mut failures, format!("{ids}, aimed"), board.struck(), true);
        }
    }
    assert_no_failures(&failures);
}

#[test]
fn a_finger_resting_on_the_hud_does_not_stop_a_tool() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    for (rest, aim) in id_pairs() {
        for spot in [ON_BAR, ON_BUTTON] {
            board.reopen();
            board.arm_a_tool();
            let on_a = board.at(A);
            board.frame(&[(Started, rest, spot)]);
            board.idle();
            board.frame(&[(Started, aim, on_a)]);
            board.idle();
            board.frame(&[(Ended, aim, on_a)]);
            let step = format!("rest={rest} aim={aim} {spot}");
            expect(&mut failures, step, board.struck(), true);
        }
    }
    assert_no_failures(&failures);
}

// Two fingers on two runes: the last to land plays.

#[test]
fn the_last_finger_to_land_on_a_rune_plays_it() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    for (first, second) in id_pairs() {
        let ids = format!("first={first} second={second}");
        board.reopen();
        let (on_a, far, right_of_far) = (board.at(A), board.at(FAR), board.at(RIGHT_OF_FAR));
        board.frame(&[(Started, first, on_a)]);
        board.frame(&[(Started, second, far)]);
        let selected = board.state().selected;
        expect(&mut failures, format!("{ids}, lands"), selected, Some(FAR));
        board.frame(&[(Moved, second, right_of_far)]);
        expect(
            &mut failures,
            format!("{ids}, swipes"),
            board.swap(),
            Some((FAR, RIGHT_OF_FAR)),
        );
    }
    assert_no_failures(&failures);
}

// One finger, the mouse and an armed tool: as before.

#[test]
fn one_finger_swipes_a_rune() {
    let mut board = Board::new();
    for id in [0, 1, 9] {
        board.reopen();
        board.swipe(id, A, RIGHT_OF_A);
        assert_eq!(board.swap(), Some((A, RIGHT_OF_A)), "id {id}");
        board.settle();
        board.swipe(id, FAR, RIGHT_OF_FAR);
        assert_eq!(board.swap(), Some((FAR, RIGHT_OF_FAR)), "id {id}, again");
    }
}

#[test]
fn one_finger_taps_two_neighbours() {
    let mut board = Board::new();
    let (on_a, next) = (board.at(A), board.at(RIGHT_OF_A));
    board.frame(&[(Started, 0, on_a)]);
    board.frame(&[(Ended, 0, on_a)]);
    assert_eq!(board.state().selected, Some(A));
    board.idle();
    board.frame(&[(Started, 0, next)]);
    assert_eq!(board.swap(), Some((A, RIGHT_OF_A)));
}

#[test]
fn two_quick_taps_sharing_a_frame_swap_two_neighbours() {
    let mut board = Board::new();
    for (first, second) in [(0, 0), (0, 1), (1, 0)] {
        board.reopen();
        let (on_a, next) = (board.at(A), board.at(RIGHT_OF_A));
        board.frame(&[(Started, first, on_a)]);
        board.frame(&[(Ended, first, on_a), (Started, second, next)]);
        assert_eq!(board.swap(), Some((A, RIGHT_OF_A)), "{first} then {second}");
    }
}

#[test]
fn a_tap_within_one_frame_selects_and_a_second_one_deselects() {
    let mut board = Board::new();
    let on_a = board.at(A);
    board.frame(&[(Started, 0, on_a), (Ended, 0, on_a)]);
    board.idle();
    assert_eq!(board.state().selected, Some(A));
    board.frame(&[(Started, 0, on_a), (Ended, 0, on_a)]);
    board.idle();
    assert_eq!(board.state().selected, None);
}

#[test]
fn a_drag_too_short_to_swap_deselects_on_release() {
    let mut board = Board::new();
    let on_a = board.at(A);
    let short = on_a + Vec2::X * board.swipe_threshold() * 0.7;
    board.frame(&[(Started, 0, on_a)]);
    board.frame(&[(Moved, 0, short)]);
    assert_eq!(board.state().drag_highlight_cell, Some(RIGHT_OF_A));
    board.frame(&[(Ended, 0, short)]);
    assert_eq!(board.swap(), None);
    assert_eq!(board.state().selected, None);
    assert_eq!(board.state().drag_highlight_cell, None);
}

#[test]
fn one_finger_prepares_a_move_while_runes_move() {
    let mut board = Board::new();
    board.move_runes();
    board.swipe(0, A, RIGHT_OF_A);
    assert_eq!(board.state().buffered_swap, Some((A, RIGHT_OF_A)));
}

#[test]
fn one_finger_aims_a_tool_from_anywhere_and_fires_on_release() {
    let mut board = Board::new();
    board.arm_a_tool();
    let (on_a, far) = (board.at(A), board.at(FAR));
    board.frame(&[(Started, 0, EMPTY)]);
    assert_eq!(board.state().touch_tool_cell, None);
    board.frame(&[(Moved, 0, on_a)]);
    assert_eq!(board.state().touch_tool_cell, Some(A));
    board.frame(&[(Moved, 0, far)]);
    assert_eq!(board.state().touch_tool_cell, Some(FAR));
    assert!(!board.struck());
    board.frame(&[(Ended, 0, far)]);
    assert!(board.struck());
}

/// Finger 0 swipes, lifts while the board does not listen, and lands again at `spot`.
fn land_again_unheard(board: &mut Board, spot: Vec2) {
    land_again_while_runes_move(board, spot);
    board.settle();
}

/// The same, stopping before the runes do.
fn land_again_while_runes_move(board: &mut Board, spot: Vec2) {
    let (start, end) = (board.at(A), board.at(RIGHT_OF_A));
    board.frame(&[(Started, 0, start)]);
    board.frame(&[(Moved, 0, end)]);
    assert!(board.swap().is_some());
    board.frame(&[(Ended, 0, end)]);
    board.frame(&[(Started, 0, spot)]);
    board.arm_a_tool();
}

#[test]
fn a_tool_aimed_before_the_runes_stop_still_fires() {
    let mut board = Board::new();
    let far = board.at(FAR);
    land_again_unheard(&mut board, far);
    assert_eq!(board.state().touch_tool_cell, Some(FAR));
    board.frame(&[(Ended, 0, far)]);
    assert!(board.struck());
}

#[test]
fn a_finger_on_the_hud_before_the_runes_stop_never_fires_a_tool() {
    let mut board = Board::new();
    for spot in [ON_BAR, ON_BUTTON] {
        board.reopen();
        let far = board.at(FAR);
        land_again_unheard(&mut board, spot);
        board.frame(&[(Moved, 0, far)]);
        board.idle();
        board.frame(&[(Ended, 0, far)]);
        board.idle();
        assert!(!board.struck(), "{spot}");
    }
}

#[test]
fn a_finger_that_moves_to_the_hud_unheard_keeps_the_tool_aimed_before() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    for spot in [ON_BAR, ON_BUTTON] {
        board.reopen();
        land_again_while_runes_move(&mut board, spot);
        board.state().touch_tool_cell = Some(A);
        board.settle();
        board.idle();
        expect(
            &mut failures,
            format!("{spot}, struck"),
            board.struck(),
            false,
        );
        let armed = board.ctx().armed_tool.is_some();
        expect(&mut failures, format!("{spot}, armed"), armed, true);
    }
    assert_no_failures(&failures);
}

#[test]
fn a_cancelled_touch_keeps_the_tool_for_the_next_tap() {
    let mut board = Board::new();
    board.arm_a_tool();
    let on_a = board.at(A);
    board.frame(&[(Started, 0, on_a)]);
    board.frame(&[(Canceled, 0, on_a)]);
    board.idle();
    assert!(!board.struck());
    assert!(board.ctx().armed_tool.is_some());
    assert_eq!(board.state().touch_tool_cell, None);
    board.frame(&[(Started, 0, on_a)]);
    board.frame(&[(Ended, 0, on_a)]);
    assert!(board.struck());
}

#[test]
fn a_tool_fires_when_its_finger_lifts_and_lands_on_the_hud_in_one_frame() {
    let mut board = Board::new();
    board.arm_a_tool();
    let on_a = board.at(A);
    board.frame(&[(Started, 0, on_a)]);
    board.frame(&[(Ended, 0, on_a), (Started, 0, ON_BAR)]);
    assert!(board.struck());
}

#[test]
fn a_tap_within_one_frame_fires_a_tool() {
    let mut board = Board::new();
    board.arm_a_tool();
    let on_a = board.at(A);
    board.frame(&[(Started, 0, on_a), (Ended, 0, on_a)]);
    board.idle();
    assert!(board.struck());
}

#[test]
fn a_finger_that_starts_on_the_hud_never_plays() {
    let mut board = Board::new();
    for spot in [ON_BAR, ON_BUTTON] {
        for armed in [false, true] {
            board.reopen();
            if armed {
                board.arm_a_tool();
            }
            let on_a = board.at(A);
            board.frame(&[(Started, 0, spot)]);
            board.frame(&[(Moved, 0, on_a)]);
            board.idle();
            board.frame(&[(Ended, 0, on_a)]);
            board.idle();
            assert_eq!(board.swap(), None, "{spot} {armed}");
            assert_eq!(board.state().selected, None, "{spot} {armed}");
            assert!(!board.struck(), "{spot} {armed}");
        }
    }
}

#[test]
fn a_tap_on_the_hud_keeps_the_tooltip_and_one_beside_the_board_clears_it() {
    let mut board = Board::new();
    const TIP: &str = "tip";
    for (spot, kept) in [(ON_BAR, true), (ON_BUTTON, true), (EMPTY, false)] {
        board.reopen();
        let world = board.app.world_mut();
        let mut tips = world.query_filtered::<(&mut Text, &mut Node), With<Match3TooltipText>>();
        for (mut text, mut node) in tips.iter_mut(world) {
            text.0 = TIP.to_string();
            node.display = Display::Flex;
        }
        board.frame(&[(Started, 0, spot)]);
        assert!(board.tips_show(TIP), "{spot}: cleared before the release");
        // Leaves the Tools button before lifting, so that no drawer opens.
        board.frame(&[(Moved, 0, spot - Vec2::Y * BUTTON_SIZE.y)]);
        board.frame(&[(Ended, 0, spot - Vec2::Y * BUTTON_SIZE.y)]);
        assert_eq!(board.tips_show(TIP), kept, "{spot}");
    }
}

#[test]
fn the_mouse_drags_a_rune() {
    let mut board = Board::new();
    let (start, end) = (board.at(A), board.at(RIGHT_OF_A));
    board.move_cursor(start);
    board.mouse(ButtonState::Pressed);
    assert_eq!(board.state().selected, Some(A));
    board.move_cursor(end);
    board.frame(&[]);
    assert_eq!(board.swap(), Some((A, RIGHT_OF_A)));
}

#[test]
fn the_mouse_clicks_two_neighbours() {
    let mut board = Board::new();
    let (on_a, next) = (board.at(A), board.at(RIGHT_OF_A));
    board.move_cursor(on_a);
    board.mouse(ButtonState::Pressed);
    board.mouse(ButtonState::Released);
    assert_eq!(board.state().selected, Some(A));
    board.move_cursor(next);
    board.mouse(ButtonState::Pressed);
    assert_eq!(board.swap(), Some((A, RIGHT_OF_A)));
}

#[test]
fn the_mouse_held_on_the_hud_never_plays() {
    let mut board = Board::new();
    for spot in [ON_BAR, ON_BUTTON] {
        board.reopen();
        let (on_a, next) = (board.at(A), board.at(RIGHT_OF_A));
        board.move_cursor(spot);
        board.mouse(ButtonState::Pressed);
        board.move_cursor(on_a);
        board.idle();
        board.move_cursor(next);
        board.idle();
        board.mouse(ButtonState::Released);
        assert_eq!(board.swap(), None, "{spot}");
        assert_eq!(board.state().selected, None, "{spot}");
    }
}

#[test]
fn the_mouse_fires_a_tool_on_press() {
    let mut board = Board::new();
    board.arm_a_tool();
    let on_a = board.at(A);
    board.move_cursor(on_a);
    board.frame(&[]);
    assert_eq!(board.state().hover_cell, Some(A));
    board.mouse(ButtonState::Pressed);
    assert!(board.struck());
}

#[test]
fn a_finger_taking_over_from_the_mouse_never_moves_its_rune() {
    let mut board = Board::new();
    let on_a = board.at(A);
    board.move_cursor(on_a);
    board.mouse(ButtonState::Pressed);
    board.frame(&[(Started, 0, EMPTY)]);
    board.frame(&[(Moved, 0, EMPTY_ASIDE)]);
    board.idle();
    assert_eq!(board.swap(), None);
}

// One finger or the mouse: a move nobody asked for, or one swallowed.

/// Picks where a click lands, after preparing the board for it.
type Spot = fn(&mut Board) -> Vec2;

/// The mouse presses A while the runes move, and its release is lost while the board is deaf.
fn lose_a_mouse_release(board: &mut Board) {
    let on_a = board.at(A);
    board.move_runes();
    board.move_cursor(on_a);
    board.mouse(ButtonState::Pressed);
    board.state().phase = BoardAnimPhase::Swapping {
        a: RIGHT_OF_FAR,
        b: FAR,
        elapsed: 0.0,
        duration: LONG_SECS,
    };
    board.mouse(ButtonState::Released);
}

#[test]
fn a_click_after_a_lost_mouse_release_never_swaps() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    let spots: [(&str, Spot); 3] = [
        ("empty", |_| EMPTY),
        ("button", |_| ON_BUTTON),
        ("blocked", |board| {
            board.block(FAR);
            board.at(FAR)
        }),
    ];
    for (name, spot) in spots {
        board.reopen();
        lose_a_mouse_release(&mut board);
        board.settle();
        let spot = spot(&mut board);
        board.move_cursor(spot);
        board.mouse(ButtonState::Pressed);
        board.idle();
        expect(&mut failures, format!("{name}, swap"), board.swap(), None);
        let origin = board.state().drag_origin_cell;
        expect(&mut failures, format!("{name}, drag"), origin, None);
        board.mouse(ButtonState::Released);
    }
    assert_no_failures(&failures);
}

#[test]
fn a_click_after_a_lost_mouse_release_never_prepares_a_move() {
    let mut board = Board::new();
    lose_a_mouse_release(&mut board);
    board.move_runes();
    board.move_cursor(EMPTY);
    board.mouse(ButtonState::Pressed);
    board.idle();
    assert_eq!(board.state().buffered_swap, None);
}

#[test]
fn a_swipe_starting_on_the_selected_rune_moves_it() {
    let mut board = Board::new();
    let mut failures = Vec::new();

    let (on_a, next) = (board.at(A), board.at(RIGHT_OF_A));
    board.frame(&[(Started, 0, on_a)]);
    board.frame(&[(Ended, 0, on_a)]);
    board.swipe(0, A, RIGHT_OF_A);
    let swap = Some((A, RIGHT_OF_A));
    expect(&mut failures, "finger".to_string(), board.swap(), swap);

    board.reopen();
    board.move_cursor(on_a);
    board.mouse(ButtonState::Pressed);
    board.mouse(ButtonState::Released);
    board.mouse(ButtonState::Pressed);
    board.move_cursor(next);
    board.frame(&[]);
    expect(&mut failures, "mouse".to_string(), board.swap(), swap);
    assert_no_failures(&failures);
}

#[test]
fn a_wobbling_second_tap_still_deselects() {
    let mut board = Board::new();
    let on_a = board.at(A);
    let wobble = on_a + Vec2::X * board.swipe_threshold() * 0.2;
    board.frame(&[(Started, 0, on_a)]);
    board.frame(&[(Ended, 0, on_a)]);
    board.frame(&[(Started, 0, on_a)]);
    board.frame(&[(Moved, 0, wobble)]);
    board.frame(&[(Ended, 0, wobble)]);
    board.idle();
    assert_eq!(board.state().selected, None);
    assert_eq!(board.swap(), None);
}

#[test]
fn a_second_finger_beside_a_rune_being_deselected_never_moves_it() {
    let mut board = Board::new();
    let (on_a, next) = (board.at(A), board.at(RIGHT_OF_A));
    board.frame(&[(Started, 0, on_a)]);
    board.frame(&[(Ended, 0, on_a)]);
    board.frame(&[(Started, 0, on_a)]);
    board.frame(&[(Started, 1, next)]);
    board.idle();
    assert_eq!(board.swap(), None);
}

#[test]
fn a_swipe_off_the_edge_leaves_no_rune_selected() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    let edge = CellPos::new(board.session().board.cols() - 1, A.row);
    let below = CellPos::new(edge.col, edge.row + 1);
    let (on_edge, on_below) = (board.at(edge), board.at(below));
    let off = on_edge + Vec2::X * board.swipe_threshold() * 1.1;
    board.frame(&[(Started, 0, on_edge)]);
    board.frame(&[(Moved, 0, off)]);
    board.frame(&[(Ended, 0, off)]);
    expect(&mut failures, "swiped".to_string(), board.swap(), None);
    let selected = board.state().selected;
    expect(&mut failures, "swiped".to_string(), selected, None);

    board.frame(&[(Started, 0, on_below)]);
    expect(&mut failures, "next tap".to_string(), board.swap(), None);
    let selected = board.state().selected;
    expect(&mut failures, "next tap".to_string(), selected, Some(below));
    assert_no_failures(&failures);
}

// A HUD node lying over a rune owns every press on it.

/// Picks the HUD node that a test lays over A.
type HudNode = fn(&mut HudPlacement) -> &mut Vec2;

const OVER_A: [(&str, HudNode); 2] = [("bar", |at| &mut at.bar), ("button", |at| &mut at.button)];

/// Opens the board afresh with one HUD node centred on A, and returns where A is.
fn cover_a(board: &mut Board, node: HudNode) -> Vec2 {
    board.reopen();
    let on_a = board.at(A);
    let mut at = HudPlacement::default();
    *node(&mut at) = on_a;
    board.app.world_mut().insert_resource(at);
    board.idle();
    on_a
}

#[test]
fn the_mouse_never_plays_a_rune_under_the_hud() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    for (name, node) in OVER_A {
        let on_a = cover_a(&mut board, node);
        let next = board.at(RIGHT_OF_A);
        board.move_cursor(on_a);
        board.mouse(ButtonState::Pressed);
        let selected = board.state().selected;
        expect(&mut failures, format!("{name}, pressed"), selected, None);
        board.move_cursor(next);
        board.frame(&[]);
        expect(
            &mut failures,
            format!("{name}, dragged"),
            board.swap(),
            None,
        );
        board.mouse(ButtonState::Released);

        let on_a = cover_a(&mut board, node);
        board.arm_a_tool();
        board.move_cursor(on_a);
        board.frame(&[]);
        board.mouse(ButtonState::Pressed);
        expect(
            &mut failures,
            format!("{name}, tool"),
            board.struck(),
            false,
        );
        board.mouse(ButtonState::Released);
    }
    assert_no_failures(&failures);
}

#[test]
fn a_finger_never_plays_a_rune_under_the_hud() {
    let mut board = Board::new();
    let mut failures = Vec::new();
    for (name, node) in OVER_A {
        let on_a = cover_a(&mut board, node);
        let next = board.at(RIGHT_OF_A);
        board.frame(&[(Started, 0, on_a)]);
        let selected = board.state().selected;
        expect(&mut failures, format!("{name}, lands"), selected, None);
        board.frame(&[(Moved, 0, next)]);
        expect(&mut failures, format!("{name}, swipes"), board.swap(), None);
        board.frame(&[(Ended, 0, next)]);

        // Lifts off the Tools button, so that no drawer opens and hides a strike.
        let on_a = cover_a(&mut board, node);
        board.arm_a_tool();
        board.frame(&[(Started, 0, on_a)]);
        board.idle();
        let aimed = board.state().touch_tool_cell;
        expect(&mut failures, format!("{name}, aims"), aimed, None);
        board.frame(&[(Moved, 0, next)]);
        board.frame(&[(Ended, 0, next)]);
        expect(
            &mut failures,
            format!("{name}, tool"),
            board.struck(),
            false,
        );
    }
    assert_no_failures(&failures);
}
