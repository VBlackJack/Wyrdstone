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

//! The board, pause menu and result screen of the two endless modes.

use super::*;
use std::path::PathBuf;
use wyrdstone_core::{EndlessMode, GameDataBundle, Language, PatronGod, SaveData, SavedBoard};

const MODES: [EndlessMode; 2] = [EndlessMode::CalmSea, EndlessMode::Survival];
const PHONE_LANDSCAPE: Vec2 = Vec2::new(640.0, 360.0);
/// One window of each HUD layout.
const WINDOWS: [Vec2; 4] = [DESKTOP, PHONE, PHONE_LANDSCAPE, Vec2::new(1000.0, 800.0)];
/// Charges of each tool held by the test village.
const STOCK: u32 = 3;
/// Turns tried before a test gives up waiting for a cascade.
const MAX_TURNS: usize = 80;

const RETREAT: Pick = |a| matches!(a, Match3UiAction::Retreat);
const RESTART: Pick = |a| matches!(a, Match3UiAction::RestartBoard);
const TOOLS: [ActiveTool; 6] = [
    ActiveTool::Mjolnir,
    ActiveTool::SurtrEmber,
    ActiveTool::ThorBolt,
    ActiveTool::BifrostPrism,
    ActiveTool::DrakkarCharge,
    ActiveTool::LokiShuffle,
];

fn tool_index(tool: ActiveTool) -> usize {
    TOOLS.iter().position(|t| *t == tool).expect("a tool")
}

fn stock(ctx: &GameContext) -> Vec<u32> {
    TOOLS.iter().map(|t| ctx.city.tools.count(*t)).collect()
}

fn board(mode: EndlessMode) -> GameContext {
    let mut ctx = context();
    for tool in TOOLS {
        for _ in 0..STOCK {
            ctx.city.tools.grant_one(tool);
        }
    }
    ctx.start_endless(mode).expect("the board starts");
    ctx
}

fn text(app: &App, key: &str) -> String {
    ctx(app).data.i18n.t(key).to_string()
}

fn text_with(app: &App, key: &str, name: &str, value: u32) -> String {
    ctx(app).data.i18n.t_fmt(key, &[(name, value.to_string())])
}

fn floating(app: &mut App, line: &str) -> usize {
    let world = app.world_mut();
    world
        .query_filtered::<&Text2d, Without<FloatingScoreShadow>>()
        .iter(world)
        .filter(|text| text.0 == line)
        .count()
}

fn marked<T: Component>(app: &mut App) -> String {
    let world = app.world_mut();
    world
        .query_filtered::<&Text, With<T>>()
        .single(world)
        .0
        .clone()
}

fn actions(app: &mut App, pick: Pick) -> usize {
    let world = app.world_mut();
    world
        .query::<&Match3UiAction>()
        .iter(world)
        .filter(|action| pick(action))
        .count()
}

fn redraw(app: &mut App) {
    state(app).dirty_hud = true;
    frame(app, 0.0);
}

fn press_key(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    frame(app, 0.0);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(key);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();
}

fn tap(app: &mut App, pick: Pick) {
    let button = hold(app, pick);
    let_go(app, button, Interaction::Hovered);
}

fn open_pause(app: &mut App) {
    press_key(app, KeyCode::Escape);
    assert!(ctx(app).active_modal == ActiveModal::Help);
}

fn start_swap(app: &mut App) {
    let (a, b) = ctx(app)
        .active_session
        .as_ref()
        .and_then(|s| s.board.find_hint_move())
        .expect("a move");
    state(app).phase = BoardAnimPhase::Swapping {
        a,
        b,
        elapsed: 0.0,
        duration: TICK_SECS,
    };
}

/// Clears the floating texts of earlier turns, then plays one swap to its end.
fn play_turn(app: &mut App) {
    for _ in 0..40 {
        frame(app, TICK_SECS);
    }
    start_swap(app);
    for _ in 0..MAX_TURN_FRAMES {
        frame(app, TICK_SECS);
        if !ctx(app).has_running_turn()
            && !matches!(state(app).phase, BoardAnimPhase::Swapping { .. })
        {
            return;
        }
    }
    panic!("the turn did not end");
}

/// Sets the run so that its next swap is its last one, whatever it clears.
fn last_move(app: &mut App) {
    session(app, |s| {
        s.moves_left = 1;
        if let Some(run) = s.endless.as_mut() {
            run.tuning.moves_per_cascade_step = 0;
        }
    });
}

#[test]
fn tools_and_undo_are_neither_drawn_nor_reachable() {
    const TOOL_OR_UNDO: Pick = |a| {
        matches!(
            a,
            Match3UiAction::Undo
                | Match3UiAction::SelectTool(_)
                | Match3UiAction::ToggleDrawer(Match3Drawer::Tools)
        )
    };
    for mode in MODES {
        for window in WINDOWS {
            let mut app = scene(board(mode), window);
            play_turn(&mut app);
            assert!(state(&mut app).undo_snapshot.is_none());
            for drawer in [Match3Drawer::None, Match3Drawer::Actions] {
                state(&mut app).active_drawer = drawer;
                redraw(&mut app);
                assert_eq!(actions(&mut app, TOOL_OR_UNDO), 0, "{mode:?} {window}");
                assert!(actions(&mut app, RETREAT) > 0 || drawer == Match3Drawer::None);
            }
            state(&mut app).active_drawer = Match3Drawer::None;
            let score = ctx(&app).active_session.as_ref().expect("a board").score;
            let stock = stock(ctx(&app));
            for key in [
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4,
                KeyCode::Digit5,
                KeyCode::Digit6,
                KeyCode::Digit6,
                KeyCode::Backspace,
            ] {
                press_key(&mut app, key);
                assert!(ctx(&app).armed_tool.is_none());
                assert!(!state(&mut app).confirm_loki_shuffle);
                assert!(state(&mut app).is_idle());
            }
            assert_eq!(
                ctx(&app).active_session.as_ref().expect("a board").score,
                score
            );
            for tool in TOOLS {
                assert_eq!(
                    ctx(&app).city.tools.count(tool),
                    stock[tool_index(tool)],
                    "{tool:?}"
                );
            }
        }
    }
}

#[test]
fn one_tap_leaves_and_says_the_board_is_kept() {
    for mode in MODES {
        let mut app = scene(board(mode), DESKTOP);
        let leave = text(&app, "match3.hud.leave");
        assert!(drawn_text(&mut app, &leave));
        tap(&mut app, RETREAT);
        assert!(ctx(&app).active_session.is_none(), "{mode:?}");
        assert!(ctx(&app).city.endless.slot(mode).is_some());
        assert_eq!(
            ctx(&app).celebration_message,
            Some(text(&app, "match3.endless.kept"))
        );
        assert!(matches!(
            app.world().resource::<NextState<AppState>>(),
            NextState::Pending(AppState::FjordCity)
        ));
    }
}

#[test]
fn leaving_a_read_only_session_does_not_say_the_board_is_kept() {
    let mut read_only = board(EndlessMode::CalmSea);
    read_only.save_read_only = true;
    let mut app = scene(read_only, DESKTOP);
    tap(&mut app, RETREAT);
    assert_eq!(ctx(&app).celebration_message, None);
    assert_eq!(
        ctx(&app).status_notice_key.as_deref(),
        ctx(&app).save_read_only_notice()
    );
    assert!(ctx(&app).status_notice_key.is_some());
}

#[test]
fn leaving_in_the_turn_which_ends_the_run_opens_its_result() {
    let mut app = scene(board(EndlessMode::Survival), DESKTOP);
    last_move(&mut app);
    start_swap(&mut app);
    frame(&mut app, TICK_SECS);
    assert!(ctx(&app).has_running_turn());

    tap(&mut app, RETREAT);

    assert!(matches!(
        app.world().resource::<NextState<AppState>>(),
        NextState::Pending(AppState::LevelResult)
    ));
    assert!(ctx(&app).city.endless.survival.is_none());
    assert!(ctx(&app).celebration_message.is_none());

    app.world_mut()
        .run_system_once(crate::result_ui::setup_result_ui)
        .expect("the result is drawn");
    let title = text(&app, "result.survival.title");
    let moves = text_with(&app, "result.survival.moves", "moves", 1);
    let bronze = ctx(&app).data.balance.survival.bronze_score;
    let below = text_with(&app, "result.survival.bronze", "target", bronze);
    let victory = text(&app, "result.victory.title");
    assert!(drawn_text(&mut app, &title));
    assert!(drawn_text(&mut app, &moves));
    assert!(
        drawn_text(&mut app, &below),
        "one turn does not reach Bronze"
    );
    assert!(!drawn_text(&mut app, &victory));
}

#[test]
fn the_end_of_a_run_is_not_announced_as_a_victory() {
    let mut app = scene(board(EndlessMode::Survival), DESKTOP);
    last_move(&mut app);
    play_turn(&mut app);
    assert!(matches!(
        state(&mut app).phase,
        BoardAnimPhase::VictoryCelebration { .. }
    ));
    let over = text(&app, "result.survival.title");
    let victory = text(&app, "result.victory.title");
    assert_eq!(floating(&mut app, &over), 1);
    assert_eq!(floating(&mut app, &victory), 0);
}

#[test]
fn a_new_run_is_told_the_rule_and_a_resumed_one_is_not() {
    let mut app = scene(board(EndlessMode::Survival), DESKTOP);
    let every = ctx(&app).data.balance.survival.moves_per_max_loss;
    let rule = text_with(&app, "match3.survival.rule", "every", every);
    assert!(drawn_text_2d_or_ui(&mut app, &rule));
    play_turn(&mut app);
    let mut played = ctx(&app).clone();
    played.leave_endless_board();
    played
        .start_endless(EndlessMode::Survival)
        .expect("resumes");
    let mut resumed = scene(played, DESKTOP);
    assert!(!drawn_text_2d_or_ui(&mut resumed, &rule));
}

fn drawn_text_2d_or_ui(app: &mut App, line: &str) -> bool {
    drawn_text(app, line) || floating(app, line) > 0
}

#[test]
fn the_maximum_note_follows_each_move_without_a_new_hud() {
    let mut app = scene(board(EndlessMode::Survival), DESKTOP);
    let every = ctx(&app).data.balance.survival.moves_per_max_loss;
    let note = |app: &App, swaps| text_with(app, "match3.hud.max_drops", "swaps", swaps);
    assert_eq!(
        marked::<Match3SurvivalNoteText>(&mut app),
        note(&app, every)
    );
    let root = hud_root(&mut app);
    for played in 1..every {
        session(&mut app, |s| {
            s.endless.as_mut().expect("a run").moves_played = played;
        });
        state(&mut app).dirty_hud_soft = true;
        frame(&mut app, 0.0);
        assert_eq!(
            marked::<Match3SurvivalNoteText>(&mut app),
            note(&app, every - played)
        );
        assert_eq!(hud_root(&mut app), root, "rebuilt after {played} moves");
    }
}

#[test]
fn the_low_moves_alarm_spares_a_run_which_holds_its_maximum() {
    let mut ctx = board(EndlessMode::Survival);
    let tuning = ctx.data.balance.survival;
    let session = ctx.active_session.as_mut().expect("a board");
    let alarm = |s: &mut LevelSession, moves| {
        s.moves_left = moves;
        hud::low_moves(s)
    };
    assert!(!alarm(session, 4));
    assert!(alarm(session, 3), "3 of {}", tuning.start_max);
    // The maximum has come down to 3.
    session.endless.as_mut().expect("a run").moves_played =
        (tuning.start_max - 3) * tuning.moves_per_max_loss;
    assert!(!alarm(session, 3));
    assert!(alarm(session, 2));
    assert!(alarm(session, 1));

    let mut sea = board(EndlessMode::CalmSea);
    assert!(!alarm(sea.active_session.as_mut().expect("a board"), 0));
}

#[test]
fn a_full_gauge_at_the_last_moves_points_at_the_fury() {
    let mut app = scene(board(EndlessMode::Survival), DESKTOP);
    session(&mut app, |s| {
        s.moves_left = LOW_MOVES_THRESHOLD;
        s.fury = s.fury_max;
    });
    redraw(&mut app);
    let free = text(&app, "match3.hud.free_fury");
    assert_eq!(marked::<Match3SurvivalNoteText>(&mut app), free);
}

#[test]
fn every_cascade_of_a_run_is_answered() {
    let max = board(EndlessMode::Survival).data.balance.survival.start_max;
    for full in [true, false] {
        let mut app = scene(board(EndlessMode::Survival), DESKTOP);
        let answered = (0..MAX_TURNS).any(|_| {
            session(&mut app, |s| {
                s.moves_left = if full { max } else { 5 };
                let run = s.endless.as_mut().expect("a run");
                run.moves_played = 0;
                // Each swap then lowers the maximum by the move it spends.
                run.tuning.moves_per_max_loss = if full { 1 } else { MAX_TURNS as u32 };
                run.tuning.start_max = max;
            });
            play_turn(&mut app);
            let combo = ctx(&app)
                .active_session
                .as_ref()
                .expect("a board")
                .last_combo;
            let line = if full {
                text(&app, "match3.hud.moves_full")
            } else {
                let step = ctx(&app).data.balance.survival.moves_per_cascade_step;
                text_with(
                    &app,
                    "match3.hud.moves_back",
                    "moves",
                    step * combo.saturating_sub(1),
                )
            };
            assert_eq!(floating(&mut app, &line), usize::from(combo > 1), "{line}");
            combo > 1
        });
        assert!(answered, "no cascade in {MAX_TURNS} turns");
    }
}

#[test]
fn the_beginner_help_stays_out_of_both_modes() {
    for mode in MODES {
        let mut app = scene(board(mode), PHONE);
        assert_eq!(ctx(&app).city.stats.total_victories, 0);
        for key in [
            "match3.ftue.first_swap",
            "match3.ftue.booster_trigger",
            "match3.ftue.booster_combo",
        ] {
            let line = text(&app, key);
            assert!(!drawn_text(&mut app, &line), "{mode:?}");
        }
        // Longer than the beginner delay, shorter than the usual one.
        frame(&mut app, HINT_IDLE_SECS * 0.5);
        assert!(!state(&mut app).hint_checked, "{mode:?}");
    }
}

#[test]
fn a_sea_record_is_told_once_per_turn_which_beats_it() {
    let mut app = scene(board(EndlessMode::CalmSea), DESKTOP);
    let record = text(&app, "result.blitz.new_best");
    let mut told = 0;
    let mut silent = 0;
    for _ in 0..MAX_TURNS {
        let before = ctx(&app).city.endless.best_sea_cascade;
        play_turn(&mut app);
        let beaten = ctx(&app).city.endless.best_sea_cascade > before;
        assert_eq!(floating(&mut app, &record), usize::from(beaten));
        told += usize::from(beaten);
        silent += usize::from(!beaten);
    }
    assert!(told > 0 && silent > 0, "told {told}, silent {silent}");
    let best = ctx(&app).city.endless.best_sea_cascade;
    let pill = text_with(&app, "match3.hud.best_cascade", "combo", best);
    assert_eq!(marked::<Match3SeaRecordText>(&mut app), pill);

    let mut left = ctx(&app).clone();
    left.leave_endless_board();
    left.start_endless(EndlessMode::CalmSea).expect("resumes");
    let mut resumed = scene(left, DESKTOP);
    for _ in 0..10 {
        frame(&mut resumed, TICK_SECS);
        assert_eq!(floating(&mut resumed, &record), 0);
    }
}

#[test]
fn a_new_sea_needs_two_taps_and_keeps_the_records() {
    let mut sea = board(EndlessMode::CalmSea);
    sea.city.energy = 0;
    sea.city.endless.best_sea_cascade = 7;
    sea.city.endless.sea_runes_cleared = 900;
    sea.active_session.as_mut().expect("a board").score = 1234;
    let mut app = scene(sea, DESKTOP);
    open_pause(&mut app);
    let ask = text(&app, "match3.pause.new_sea");
    assert!(drawn_text(&mut app, &ask), "free even with no Endurance");

    tap(&mut app, RESTART);
    let confirm = text(&app, "match3.pause.new_sea_confirm");
    assert!(drawn_text(&mut app, &confirm));
    assert_eq!(
        ctx(&app).active_session.as_ref().expect("a board").score,
        1234
    );

    frame(&mut app, RESTART_CONFIRM_MIN_SECS);
    tap(&mut app, RESTART);
    let after = ctx(&app);
    let fresh = after.active_session.as_ref().expect("a board");
    assert!(fresh.is_calm_sea());
    assert_eq!(fresh.score, 0);
    assert_eq!(after.city.endless.best_sea_cascade, 7);
    assert_eq!(after.city.endless.sea_runes_cleared, 900);
    assert_eq!(after.city.energy, 0);
}

#[test]
fn the_pause_menu_of_a_run_offers_no_restart() {
    for window in WINDOWS {
        let mut app = scene(board(EndlessMode::Survival), window);
        open_pause(&mut app);
        assert_eq!(actions(&mut app, RESTART), 0, "{window}");
        let restart = text(&app, "match3.hud.restart");
        assert!(!drawn_text(&mut app, &restart));
    }
}

#[test]
fn the_fury_of_a_calm_sea_feeds_no_bounty_and_no_decree() {
    for mode in MODES {
        for patron in [
            PatronGod::Thor,
            PatronGod::Freya,
            PatronGod::Loki,
            PatronGod::Odin,
        ] {
            let mut full = board(mode);
            full.roll_daily_bounties(crate::state::today_day_index());
            let session = full.active_session.as_mut().expect("a board");
            session.patron = patron;
            session.fury = session.fury_max;
            let bounties = format!("{:?}", full.city.daily_bounties);
            let decree = format!("{:?}", full.city.endless_decree);
            let mut app = scene(full, DESKTOP);

            press_key(&mut app, KeyCode::KeyF);

            assert_eq!(ctx(&app).active_session.as_ref().expect("a board").fury, 0);
            let fed = format!("{:?}", ctx(&app).city.daily_bounties) != bounties;
            assert_eq!(fed, mode == EndlessMode::Survival, "{mode:?} {patron:?}");
            if mode == EndlessMode::CalmSea {
                assert_eq!(format!("{:?}", ctx(&app).city.endless_decree), decree);
            }
        }
    }
}

/// A save file of its own, removed with its folder.
struct SaveDir(PathBuf);

impl SaveDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "wyrdstone_endless_test_{tag}_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn file(&self) -> PathBuf {
        self.0.join("save.json")
    }

    fn slot(&self, mode: EndlessMode) -> Option<SavedBoard> {
        let json = std::fs::read_to_string(self.file()).expect("saved");
        let city = SaveData::from_json(&json).expect("readable").city;
        city.endless.slot(mode).cloned()
    }
}

impl Drop for SaveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn saving_board(mode: EndlessMode, patron: PatronGod, dir: &SaveDir) -> GameContext {
    let mut ctx = context();
    ctx.save_path = Some(dir.file());
    ctx.city.selected_patron = patron;
    ctx.start_endless(mode).expect("the board starts");
    ctx
}

fn live_board(ctx: &GameContext) -> Option<SavedBoard> {
    SavedBoard::from_session(ctx.active_session.as_ref().expect("a board"))
}

#[test]
fn the_scene_saves_a_fury_which_takes_no_turn() {
    for mode in MODES {
        for patron in [PatronGod::Loki, PatronGod::Odin] {
            let dir = SaveDir::new(&format!("fury_{patron:?}_{}", mode.id()));
            let mut full = saving_board(mode, patron, &dir);
            let session = full.active_session.as_mut().expect("a board");
            session.fury = session.fury_max;
            full.persist();
            let mut app = scene(full, DESKTOP);

            press_key(&mut app, KeyCode::KeyF);

            assert!(!ctx(&app).has_running_turn());
            let slot = dir.slot(mode);
            assert_eq!(slot, live_board(ctx(&app)), "{mode:?} {patron:?}");
            assert_eq!(slot.map(|board| board.fury), Some(0));
        }
    }
}

#[test]
fn the_scene_saves_a_swap_as_it_lands() {
    for mode in MODES {
        let dir = SaveDir::new(&format!("swap_{}", mode.id()));
        let mut app = scene(saving_board(mode, PatronGod::Thor, &dir), DESKTOP);
        let before = dir.slot(mode);

        start_swap(&mut app);
        frame(&mut app, TICK_SECS);

        assert!(ctx(&app).has_running_turn(), "{mode:?}");
        let mut played = ctx(&app).clone();
        played.save_path = None;
        while played.advance_turn().is_some() {}
        assert_ne!(dir.slot(mode), before, "{mode:?}");
        assert_eq!(dir.slot(mode), live_board(&played), "{mode:?}");
    }
}

fn board_in(mode: EndlessMode, patron: PatronGod, language: Language) -> GameContext {
    let mut ctx = context();
    ctx.data = GameDataBundle::load_bundled(language).expect("bundled data loads");
    ctx.city.selected_patron = patron;
    ctx.start_endless(mode).expect("the board starts");
    ctx
}

#[test]
fn the_fury_is_described_as_it_works_on_each_endless_board() {
    for language in [Language::En, Language::Fr] {
        for mode in MODES {
            for patron in [
                PatronGod::Thor,
                PatronGod::Freya,
                PatronGod::Loki,
                PatronGod::Odin,
            ] {
                let mut app = scene(board_in(mode, patron, language), DESKTOP);
                let expected = {
                    let data = &ctx(&app).data;
                    let (i18n, balance) = (&data.i18n, &data.balance);
                    let count = ("count", balance.session.freya_fury_max_runes.to_string());
                    match (mode, patron) {
                        (EndlessMode::CalmSea, PatronGod::Freya) => {
                            i18n.t_fmt("patron.freya.desc_calm_sea", &[count])
                        }
                        (EndlessMode::CalmSea, PatronGod::Odin) => {
                            i18n.t("patron.odin.desc_calm_sea").to_string()
                        }
                        (EndlessMode::Survival, PatronGod::Freya) => i18n.t_fmt(
                            "patron.freya.desc_survival",
                            &[
                                count,
                                ("pct", balance.session.freya_fury_resource_pct.to_string()),
                                (
                                    "max",
                                    balance.survival.max_fury_resource_bonus_pct.to_string(),
                                ),
                            ],
                        ),
                        (EndlessMode::Survival, PatronGod::Odin) => i18n.t_fmt(
                            "patron.odin.desc_survival",
                            &[("moves", balance.session.odin_fury_extra_moves.to_string())],
                        ),
                        (EndlessMode::Survival, PatronGod::Loki) => i18n.t_fmt(
                            "patron.loki.desc_survival",
                            &[("count", balance.survival.loki_fury_boosters.to_string())],
                        ),
                        (_, patron) => {
                            wyrdstone_core::format_patron_desc(i18n, patron, &balance.session)
                        }
                    }
                };
                assert!(
                    !expected.contains('{') && expected.contains(' '),
                    "{expected}"
                );

                tap(&mut app, |a| matches!(a, Match3UiAction::TriggerFury));

                assert_eq!(
                    marked::<Match3TooltipText>(&mut app),
                    expected,
                    "{language:?} {mode:?} {patron:?}"
                );
            }
        }
    }
}

#[test]
fn the_pause_window_of_an_endless_board_does_not_speak_of_a_raid() {
    for language in [Language::En, Language::Fr] {
        for mode in MODES {
            for window in WINDOWS {
                let mut app = scene(board_in(mode, PatronGod::Thor, language), window);
                open_pause(&mut app);
                let title = text(&app, "match3.pause.title_endless");
                let resume = text(&app, "match3.pause.resume_endless");
                assert!(
                    drawn_text(&mut app, &title),
                    "{language:?} {mode:?} {window}"
                );
                assert!(drawn_text(&mut app, &resume));
                let raid_title = text(&app, "match3.pause.title");
                assert_ne!(title, raid_title);
                assert!(!drawn_text(&mut app, &raid_title));
            }
        }
    }
}

fn sea_pill(app: &mut App) -> Visibility {
    let world = app.world_mut();
    *world
        .query_filtered::<&Visibility, With<Match3SeaRecordPill>>()
        .single(world)
}

#[test]
fn a_sea_without_a_record_hides_the_pill_and_keeps_its_place() {
    for window in WINDOWS {
        let mut app = scene(board(EndlessMode::CalmSea), window);
        assert_eq!(sea_pill(&mut app), Visibility::Hidden, "{window}");
        let root = hud_root(&mut app);

        app.world_mut()
            .resource_mut::<GameContext>()
            .city
            .endless
            .best_sea_cascade = 5;
        state(&mut app).dirty_hud_soft = true;
        frame(&mut app, 0.0);

        assert_eq!(sea_pill(&mut app), Visibility::Inherited, "{window}");
        assert_eq!(hud_root(&mut app), root, "rebuilt for the record");
        redraw(&mut app);
        assert_eq!(sea_pill(&mut app), Visibility::Inherited, "{window}");
    }
}

#[test]
fn a_trial_keeps_its_hint_and_its_restart_on_the_desktop_rail() {
    let mut ctx = context();
    let trial = ctx.data.trials[0].clone();
    ctx.start_trial(&trial.id).expect("trial starts");
    let mut app = scene(ctx, DESKTOP);
    let hint = text(&app, &trial.hint_key);
    assert!(drawn_text(&mut app, &hint));
    assert_eq!(actions(&mut app, RESTART), 1);
}

#[test]
fn the_pause_window_of_an_endless_board_explains_that_board_only() {
    const ABSENT: [&str; 3] = [
        "city.panel.help.controls_body",
        "city.panel.help.obstacles_title",
        "city.panel.help.fog_curse_title",
    ];
    for language in [Language::En, Language::Fr] {
        for mode in MODES {
            for window in WINDOWS {
                let case = format!("{language:?} {mode:?} {window}");
                let mut app = scene(board_in(mode, PatronGod::Thor, language), window);
                open_pause(&mut app);
                let every = ctx(&app).data.balance.survival.moves_per_max_loss;
                let (name, rules) = match mode {
                    EndlessMode::CalmSea => (
                        text(&app, "endless.calm_sea.name"),
                        text(&app, "match3.pause.rules_calm_sea"),
                    ),
                    EndlessMode::Survival => (
                        text(&app, "endless.survival.name"),
                        text_with(&app, "match3.pause.rules_survival", "every", every),
                    ),
                };
                assert!(!rules.contains('{') && rules.contains(' '), "{rules}");
                assert!(drawn_text(&mut app, &name), "{case}");
                assert!(drawn_text(&mut app, &rules), "{case}");
                let controls = text(&app, "match3.pause.controls_endless");
                assert!(controls.contains(' '), "{controls}");
                assert!(drawn_text(&mut app, &controls), "{case}");
                for key in ABSENT {
                    let line = text(&app, key);
                    assert!(!drawn_text(&mut app, &line), "{case} {key}");
                }
            }
        }
    }
    let mut app = scene(level_context(), DESKTOP);
    open_pause(&mut app);
    for key in ABSENT {
        let line = text(&app, key);
        assert!(drawn_text(&mut app, &line), "{key}");
    }
}

#[test]
fn a_double_tap_does_not_replace_the_sea() {
    let mut sea = board(EndlessMode::CalmSea);
    sea.active_session.as_mut().expect("a board").score = 1234;
    let mut app = scene(sea, DESKTOP);
    open_pause(&mut app);
    let score = |app: &App| ctx(app).active_session.as_ref().expect("a board").score;

    tap(&mut app, RESTART);
    frame(&mut app, TICK_SECS);
    tap(&mut app, RESTART);
    assert_eq!(score(&app), 1234);
    let confirm = text(&app, "match3.pause.new_sea_confirm");
    assert!(drawn_text(&mut app, &confirm), "still asking");

    frame(&mut app, RESTART_CONFIRM_MIN_SECS);
    tap(&mut app, RESTART);
    assert_eq!(score(&app), 0);
}

#[test]
fn a_burst_of_taps_does_not_replace_the_sea() {
    let mut sea = board(EndlessMode::CalmSea);
    sea.active_session.as_mut().expect("a board").score = 1234;
    let mut app = scene(sea, DESKTOP);
    open_pause(&mut app);
    let score = |app: &App| ctx(app).active_session.as_ref().expect("a board").score;

    // Each tap comes too soon after the one before; together they last longer than the wait.
    tap(&mut app, RESTART);
    for _ in 0..4 {
        frame(&mut app, RESTART_CONFIRM_MIN_SECS / 2.0);
        tap(&mut app, RESTART);
        assert_eq!(score(&app), 1234);
    }

    frame(&mut app, RESTART_CONFIRM_MIN_SECS);
    tap(&mut app, RESTART);
    assert_eq!(score(&app), 0);
}

#[test]
fn the_result_of_a_run_does_not_credit_gear() {
    for language in [Language::En, Language::Fr] {
        let mut app = scene(
            board_in(EndlessMode::Survival, PatronGod::Thor, language),
            DESKTOP,
        );
        session(&mut app, |s| s.resource_bonus_pct = 25);
        last_move(&mut app);
        start_swap(&mut app);
        frame(&mut app, TICK_SECS);
        tap(&mut app, RETREAT);
        app.world_mut()
            .run_system_once(crate::result_ui::setup_result_ui)
            .expect("the result is drawn");
        let village = text_with(&app, "result.bonus.village_only", "pct", 25);
        let gear = text_with(&app, "result.bonus.village", "pct", 25);
        assert_ne!(village, gear);
        let drawn = |app: &mut App, part: &str| {
            let world = app.world_mut();
            world
                .query::<&Text>()
                .iter(world)
                .any(|text| text.0.contains(part))
        };
        assert!(drawn(&mut app, &village), "{language:?}");
        assert!(!drawn(&mut app, &gear), "{language:?}");
    }
}
