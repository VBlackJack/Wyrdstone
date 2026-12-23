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

//! Rules, saved boards and numbers of Calm Sea and Survival.

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use serde_json::{json, Value};
use wyrdstone_core::save::{LoadOutcome, SAVE_SCHEMA_VERSION};
use wyrdstone_core::validate::validate_bundle;
use wyrdstone_core::{
    BalanceConfig, BlitzMedal, Booster, CellPos, CityBonuses, CityState, ClearStatsDelta,
    EndlessMode, GameDataBundle, Language, LevelOutcome, LevelSession, PatronGod, ResourceBundle,
    SaveData, SavedBoard, Turn, TurnEnd, TurnStep,
};

/// One way of spoiling a stored board.
type Damage = fn(&mut Value);
/// One way of spoiling the Survival numbers.
type Break = fn(&mut BalanceConfig);

const MODES: [EndlessMode; 2] = [EndlessMode::CalmSea, EndlessMode::Survival];

/// A match-free board with legal moves.
const QUIET_GRID: [&str; 8] = [
    "F F I I W W S S",
    "G G A A F F I I",
    "W W S S G G A A",
    "F F I I W W S S",
    "G G A A F F I I",
    "W W S S G G A A",
    "F F I I W W S S",
    "G G A A F F I I",
];

fn data() -> GameDataBundle {
    GameDataBundle::load_bundled(Language::En).unwrap()
}

fn balance() -> BalanceConfig {
    data().balance
}

fn rng(seed: u64) -> StdRng {
    StdRng::seed_from_u64(seed)
}

fn start(mode: EndlessMode, patron: PatronGod, seed: u64) -> LevelSession {
    LevelSession::start_endless(
        mode,
        patron,
        CityBonuses::default(),
        &balance(),
        &mut rng(seed),
    )
}

fn quiet_board() -> SavedBoard {
    SavedBoard {
        grid: QUIET_GRID.iter().map(|row| row.to_string()).collect(),
        moves_left: 5,
        ..SavedBoard::default()
    }
}

fn finish(
    session: &mut LevelSession,
    mut turn: Turn,
    balance: &BalanceConfig,
    rng: &mut StdRng,
) -> (TurnEnd, u32) {
    while let Some(step) = turn.advance(session, balance, rng) {
        if let TurnStep::Ended(end) = step {
            return (end, turn.combo());
        }
    }
    panic!("turn ended without reporting it");
}

/// Plays the hinted swap, returning the turn's end and deepest combo.
fn play_hint(
    session: &mut LevelSession,
    balance: &BalanceConfig,
    rng: &mut StdRng,
) -> (TurnEnd, u32) {
    let (a, b) = session.best_hint_move(balance).expect("a swap exists");
    let (turn, _) = session.begin_swap(a, b).expect("the hint is legal");
    finish(session, turn, balance, rng)
}

/// Casts a full gauge when there is one.
fn cast_if_ready(session: &mut LevelSession, balance: &BalanceConfig, rng: &mut StdRng) -> bool {
    let Some(outcome) = session.trigger_fury(&balance.session, rng) else {
        return false;
    };
    if let Some((turn, _)) = outcome.turn {
        finish(session, turn, balance, rng);
    }
    true
}

#[test]
fn new_sessions_of_both_modes() {
    let balance = balance();
    let sea = start(EndlessMode::CalmSea, PatronGod::Loki, 1);
    assert!(sea.is_calm_sea() && !sea.is_survival() && !sea.has_medals());
    assert_eq!(sea.level.id, "calm_sea");
    assert_eq!((sea.moves_left, sea.survival_max_moves()), (0, None));
    assert_eq!(sea.swaps_until_max_drops(), None);

    let run = start(EndlessMode::Survival, PatronGod::Odin, 1);
    assert!(run.is_survival() && run.has_medals() && !run.is_blitz);
    assert_eq!(run.level.building_id, "survival");
    assert_eq!(run.patron, PatronGod::Odin);
    assert_eq!(run.moves_left, 12);
    assert_eq!(run.survival_max_moves(), Some(16));
    assert_eq!(run.swaps_until_max_drops(), Some(6));
    for session in [&sea, &run] {
        assert!(!session.offers_tools() && !session.can_use_last_stand());
        assert_eq!(session.fury_max, balance.puzzle_fury_cost);
        assert_eq!((session.board.cols(), session.board.rows()), (8, 8));
        assert!(!session.board.has_pending_matches() && session.board.has_valid_moves());
    }
}

#[test]
fn only_the_village_spoils_bonus_reaches_a_survival_board() {
    let bonuses = CityBonuses {
        resource_bonus_pct: 30,
        score_bonus_pct: 40,
        extra_moves: 5,
        starting_fury: 90,
        fury_charge_bonus_pct: 20,
        starting_boosters: 3,
        ..CityBonuses::default()
    };
    for mode in MODES {
        let session =
            LevelSession::start_endless(mode, PatronGod::Thor, bonuses, &balance(), &mut rng(3));
        let spoils = if mode == EndlessMode::Survival { 30 } else { 0 };
        assert_eq!(session.resource_bonus_pct, spoils);
        assert_eq!(
            (
                session.score_bonus_pct,
                session.fury,
                session.fury_charge_bonus_pct
            ),
            (0, 0, 0)
        );
        assert!(session.board.find_remaining_boosters().is_empty());
    }
}

#[test]
fn survival_ends_within_its_bound_with_every_patron() {
    let balance = balance();
    let bound = balance.survival.swap_bound();
    assert_eq!(bound, 16 * 6);
    for patron in PatronGod::ALL {
        for seed in 0..50 {
            let mut rng = rng(seed);
            let mut session = start(EndlessMode::Survival, patron, seed);
            let mut swaps = 0;
            while session.outcome == LevelOutcome::InProgress {
                if cast_if_ready(&mut session, &balance, &mut rng) {
                    assert!(session.moves_left <= session.survival_max_moves().unwrap());
                    continue;
                }
                let max_before = session.survival_max_moves().unwrap();
                let (end, combo) = play_hint(&mut session, &balance, &mut rng);
                swaps += 1;
                assert!(swaps <= bound, "{patron:?} seed {seed} outran the bound");
                let max = session.survival_max_moves().unwrap();
                assert!(max <= max_before && session.moves_left <= max);
                if combo == 1 {
                    assert_eq!((end.moves_back, end.moves_gain_cut), (0, false));
                }
                assert_ne!(end.outcome, LevelOutcome::Defeat);
            }
            assert_eq!(session.outcome, LevelOutcome::Victory);
            assert_eq!(session.moves_left, 0);
        }
    }
}

/// A swap picked at random among the legal ones.
fn random_swap(session: &LevelSession, rng: &mut StdRng) -> (CellPos, CellPos) {
    let (cols, rows) = (session.board.cols(), session.board.rows());
    let swaps: Vec<(CellPos, CellPos)> = (0..rows)
        .flat_map(|row| (0..cols).map(move |col| CellPos { col, row }))
        .flat_map(|a| {
            [
                CellPos {
                    col: a.col + 1,
                    row: a.row,
                },
                CellPos {
                    col: a.col,
                    row: a.row + 1,
                },
            ]
            .map(|b| (a, b))
        })
        .filter(|&(a, b)| b.col < cols && b.row < rows && session.clone().begin_swap(a, b).is_ok())
        .collect();
    swaps[rng.gen_range(0..swaps.len())]
}

/// Median swaps of seeded runs, each swap picked by the hint or at random.
fn median_run(hinted: bool, balance: &BalanceConfig) -> u32 {
    let mut runs: Vec<u32> = (0..31)
        .map(|seed| {
            let mut rng = rng(seed);
            let mut session = start(EndlessMode::Survival, PatronGod::Thor, seed);
            let mut swaps = 0;
            while session.outcome == LevelOutcome::InProgress {
                if cast_if_ready(&mut session, balance, &mut rng) {
                    continue;
                }
                if hinted {
                    play_hint(&mut session, balance, &mut rng);
                } else {
                    let (a, b) = random_swap(&session, &mut rng);
                    let (turn, _) = session.begin_swap(a, b).expect("a legal swap");
                    finish(&mut session, turn, balance, &mut rng);
                }
                swaps += 1;
                assert!(swaps <= balance.survival.swap_bound(), "seed {seed}");
            }
            swaps
        })
        .collect();
    runs.sort_unstable();
    runs[runs.len() / 2]
}

#[test]
fn following_the_hint_outlasts_random_play() {
    let balance = balance();
    let (hinted, random) = (median_run(true, &balance), median_run(false, &balance));
    assert!(
        hinted * 10 >= random * 13,
        "median swaps: hint {hinted}, random {random}"
    );
}

#[test]
fn a_full_refill_on_every_turn_still_ends_exactly_at_the_bound() {
    let balance = balance();
    let bound = balance.survival.swap_bound();
    for patron in PatronGod::ALL {
        let mut rng = rng(7);
        let mut session = start(EndlessMode::Survival, patron, 7);
        for swap in 1..=bound {
            assert_eq!(session.outcome, LevelOutcome::InProgress, "swap {swap}");
            // One move more than the maximum: the swap spends it and leaves a full reserve.
            session.moves_left = session.survival_max_moves().unwrap() + 1;
            play_hint(&mut session, &balance, &mut rng);
        }
        assert_eq!(session.endless.unwrap().moves_played, bound);
        assert_eq!(session.outcome, LevelOutcome::Victory, "{patron:?}");
        assert_eq!(session.moves_left, 0);
    }
}

#[test]
fn a_cascading_fury_turn_gives_moves_back_and_plays_no_swap() {
    let balance = balance();
    let step = balance.survival.moves_per_cascade_step;
    for patron in [PatronGod::Thor, PatronGod::Freya] {
        let mut gained = false;
        for seed in 0..40 {
            let mut rng = rng(seed);
            let mut session = start(EndlessMode::Survival, patron, seed);
            session.moves_left = 3;
            session.fury = session.fury_max;
            let (turn, _) = session
                .trigger_fury(&balance.session, &mut rng)
                .and_then(|outcome| outcome.turn)
                .expect("a clearing Fury");
            let (end, combo) = finish(&mut session, turn, &balance, &mut rng);
            let gain = step * (combo - 1);
            let max = session.survival_max_moves().unwrap();
            assert_eq!(session.moves_left, (3 + gain).min(max));
            assert_eq!(end.moves_back, session.moves_left - 3);
            assert_eq!(session.endless.unwrap().moves_played, 0);
            assert_eq!(session.fury, 0);
            gained |= end.moves_back > 0;
        }
        assert!(gained, "{patron:?} never cascaded");
    }
}

#[test]
fn a_cascade_gives_moves_back_up_to_the_maximum() {
    let balance = balance();
    let (mut kept_seen, mut cut_seen) = (false, false);
    for seed in 0..40 {
        for moves_left in [4, 16] {
            let mut rng = rng(seed);
            let mut session = start(EndlessMode::Survival, PatronGod::Thor, seed);
            session.moves_left = moves_left;
            let (end, combo) = play_hint(&mut session, &balance, &mut rng);
            let gain = 2 * (combo - 1);
            let expected = (moves_left - 1 + gain).min(16);
            assert_eq!(session.moves_left, expected);
            assert_eq!(end.moves_back, expected - (moves_left - 1));
            assert_eq!(end.moves_gain_cut, end.moves_back < gain);
            kept_seen |= end.moves_back > 0;
            cut_seen |= end.moves_gain_cut;
        }
    }
    assert!(kept_seen && cut_seen, "both cases must be exercised");
}

#[test]
fn survival_has_one_ending_whatever_the_score() {
    let balance = balance();
    let mut session = start(EndlessMode::Survival, PatronGod::Thor, 5);
    session.moves_left = 0;
    session.finalize_turn(&balance);
    assert_eq!(session.outcome, LevelOutcome::Victory);
    assert!(session.earned_rewards(&balance).is_zero());
    assert_eq!(session.score, 0, "no remaining-move bonus");

    // The Valkyrie score does not stop a run that has moves left.
    let mut session = start(EndlessMode::Survival, PatronGod::Thor, 5);
    session.score = balance.survival.valkyrie_score * 2;
    session.objectives[0].done = session.objectives[0].target;
    session.finalize_turn(&balance);
    assert_eq!(session.outcome, LevelOutcome::InProgress);
}

#[test]
fn calm_sea_never_ends() {
    let balance = balance();
    let mut rng = rng(9);
    let mut session = start(EndlessMode::CalmSea, PatronGod::Odin, 9);
    for _ in 0..150 {
        cast_if_ready(&mut session, &balance, &mut rng);
        play_hint(&mut session, &balance, &mut rng);
        assert_eq!(session.outcome, LevelOutcome::InProgress);
        assert_eq!(session.moves_left, 0);
    }
    assert_eq!(session.endless.unwrap().moves_played, 150);
    assert!(session.earned_rewards(&balance).is_zero());
}

#[test]
fn survival_fury_never_charges_its_own_gauge() {
    let balance = balance();
    for patron in [PatronGod::Thor, PatronGod::Freya] {
        for seed in 0..10 {
            let mut rng = rng(seed);
            let mut session = start(EndlessMode::Survival, patron, seed);
            session.fury = session.fury_max;
            assert!(cast_if_ready(&mut session, &balance, &mut rng));
            assert_eq!(session.fury, 0, "{patron:?} seed {seed}");
        }
    }
}

#[test]
fn loki_places_the_survival_number_of_boosters_only_in_survival() {
    let balance = balance();
    for (mode, expected) in [(EndlessMode::Survival, 1), (EndlessMode::CalmSea, 2)] {
        let mut session = start(mode, PatronGod::Loki, 2);
        session.fury = session.fury_max;
        assert!(cast_if_ready(&mut session, &balance, &mut rng(2)));
        assert_eq!(session.board.find_remaining_boosters().len(), expected);
    }
    assert_eq!(balance.session.loki_fury_boosters, 2);
}

#[test]
fn odin_is_held_to_the_maximum() {
    let balance = balance();
    let mut session = start(EndlessMode::Survival, PatronGod::Odin, 2);
    session.moves_left = 16;
    session.fury = session.fury_max;
    assert!(cast_if_ready(&mut session, &balance, &mut rng(2)));
    assert_eq!(session.moves_left, 16);

    let mut sea = start(EndlessMode::CalmSea, PatronGod::Odin, 2);
    sea.fury = sea.fury_max;
    assert!(cast_if_ready(&mut sea, &balance, &mut rng(2)));
    assert_eq!(sea.moves_left, 0);
}

#[test]
fn equal_hints_go_to_the_lowest_row_in_survival_only() {
    let balance = balance();
    // Two identical three-rune swaps, one on the top rows and one on the bottom rows.
    let mut grid: Vec<String> = QUIET_GRID.iter().map(|row| row.to_string()).collect();
    grid[0] = "F F I F W S G A".to_string();
    grid[1] = "W S G A I W S G".to_string();
    grid[2] = "I W S G A I W S".to_string();
    grid[3] = "S G A I W S G A".to_string();
    grid[4] = "A I W S G A I W".to_string();
    grid[5] = "G A I W S G A I".to_string();
    grid[6] = "W S G A I W S G".to_string();
    grid[7] = "F F I F W S G A".to_string();
    let saved = SavedBoard {
        grid,
        moves_left: 5,
        ..SavedBoard::default()
    };
    let hint = |mode| {
        saved
            .restore(mode, CityBonuses::default(), &balance, &mut rng(1))
            .expect("playable")
            .best_hint_move(&balance)
            .expect("a swap")
    };
    assert_eq!(
        hint(EndlessMode::Survival),
        (CellPos::new(2, 7), CellPos::new(3, 7))
    );
    assert_eq!(
        hint(EndlessMode::CalmSea),
        (CellPos::new(2, 0), CellPos::new(3, 0))
    );

    let mut past_top = saved.clone();
    past_top.score = balance.survival.valkyrie_score * 2;
    let session = past_top
        .restore(
            EndlessMode::Survival,
            CityBonuses::default(),
            &balance,
            &mut rng(1),
        )
        .expect("playable");
    assert_eq!(
        session.best_hint_move(&balance),
        Some((CellPos::new(2, 7), CellPos::new(3, 7)))
    );
}

#[test]
fn every_stored_value_is_restored() {
    let balance = balance();
    let mut saved = quiet_board();
    saved.grid[0] = "Fh Fv Ib X W W S S".to_string();
    saved.moves_left = 9;
    saved.moves_played = 10;
    saved.score = 31_000;
    saved.patron = PatronGod::Freya;
    saved.fury = 120;
    saved.fury_resource_bonus_pct = 50;
    for (overdrive_charge, overdrive_turns_left) in [(40, 0), (0, 2)] {
        saved.overdrive_charge = overdrive_charge;
        saved.overdrive_turns_left = overdrive_turns_left;
        let session = saved
            .restore(
                EndlessMode::Survival,
                CityBonuses::default(),
                &balance,
                &mut rng(1),
            )
            .expect("playable");
        assert_eq!(session.moves_left, 9);
        assert_eq!(session.endless.unwrap().moves_played, 10);
        assert_eq!(session.score, 31_000);
        assert_eq!(session.objectives[0].done, 31_000);
        assert_eq!(session.patron, PatronGod::Freya);
        assert_eq!(session.fury, 120);
        assert_eq!(session.fury_resource_bonus_pct, 50);
        assert_eq!(session.overdrive_charge, overdrive_charge);
        assert_eq!(session.overdrive_turns_left, overdrive_turns_left);
        assert_eq!(SavedBoard::from_session(&session), Some(saved.clone()));
    }
}

#[test]
fn a_board_survives_the_save_round_trip() {
    let balance = balance();
    for mode in MODES {
        for patron in PatronGod::ALL {
            let mut rng = rng(4);
            let mut session = start(mode, patron, 4);
            for _ in 0..6 {
                cast_if_ready(&mut session, &balance, &mut rng);
                play_hint(&mut session, &balance, &mut rng);
            }
            let saved = SavedBoard::from_session(&session).expect("running board");

            let mut city = CityState::new(&balance);
            *city.endless.slot_mut(mode) = Some(saved.clone());
            let json = serde_json::to_string(&city).unwrap();
            let mut loaded: CityState = serde_json::from_str(&json).unwrap();
            loaded.sanitize(&data().buildings, &balance);
            assert_eq!(
                loaded.endless.slot(mode),
                Some(&saved),
                "{mode:?} {patron:?}"
            );

            let restored = saved
                .restore(mode, CityBonuses::default(), &balance, &mut rng)
                .expect("playable");
            assert_eq!(restored.board.rows(), session.board.rows());
            for row in 0..8 {
                for col in 0..8 {
                    let pos = CellPos::new(col, row);
                    assert_eq!(restored.board.get(pos), session.board.get(pos));
                }
            }
            assert_eq!(restored.moves_left, session.moves_left);
            assert_eq!(restored.score, session.score);
            assert_eq!(restored.patron, patron);
            assert_eq!(restored.fury, session.fury);
            assert_eq!(restored.overdrive_charge, session.overdrive_charge);
            assert_eq!(restored.overdrive_turns_left, session.overdrive_turns_left);
            assert_eq!(restored.survival_max_moves(), session.survival_max_moves());
            assert_eq!(SavedBoard::from_session(&restored), Some(saved));
        }
    }
}

#[test]
fn boosters_of_every_kind_are_kept() {
    let balance = balance();
    let mut saved = quiet_board();
    saved.grid[0] = "Fh Fv Ib X W W S S".to_string();
    let session = saved
        .restore(
            EndlessMode::Survival,
            CityBonuses::default(),
            &balance,
            &mut rng(1),
        )
        .expect("playable");
    let kinds: Vec<Booster> = session
        .board
        .find_remaining_boosters()
        .into_iter()
        .map(|(_, booster)| booster)
        .collect();
    assert_eq!(kinds.len(), 4);
    assert_eq!(SavedBoard::from_session(&session), Some(saved));
}

#[test]
fn only_a_running_endless_board_can_be_stored() {
    let mut session = start(EndlessMode::Survival, PatronGod::Thor, 1);
    session.outcome = LevelOutcome::Victory;
    assert_eq!(SavedBoard::from_session(&session), None);
    session.outcome = LevelOutcome::InProgress;
    session.endless = None;
    assert_eq!(SavedBoard::from_session(&session), None);
}

#[test]
fn the_survival_hint_still_values_score_past_the_top_medal() {
    let balance = balance();
    let mut saved = quiet_board();
    // Two boosters side by side on the top row, a plain three-rune swap on the bottom one.
    saved.grid[0] = "F F I Ib Wb W S S".to_string();
    saved.grid[7] = "G G A G F F I I".to_string();
    saved.score = balance.survival.valkyrie_score * 2;
    let session = saved
        .restore(
            EndlessMode::Survival,
            CityBonuses::default(),
            &balance,
            &mut rng(1),
        )
        .expect("playable");
    assert_eq!(
        session.best_hint_move(&balance),
        Some((CellPos::new(3, 0), CellPos::new(4, 0)))
    );
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "middle of a turn")]
fn a_board_cannot_be_stored_while_its_turn_resolves() {
    let balance = balance();
    let mut session = start(EndlessMode::CalmSea, PatronGod::Thor, 1);
    let (a, b) = session.best_hint_move(&balance).expect("a swap exists");
    let _unfinished = session.begin_swap(a, b).expect("the hint is legal");
    let _ = SavedBoard::from_session(&session);
}

#[test]
fn a_board_without_a_legal_move_is_kept_and_reshuffled() {
    let balance = balance();
    // A diagonal Latin pattern over six runes has no swap that lines up three.
    let tokens = ["F", "I", "W", "S", "G", "A"];
    let grid: Vec<String> = (0..8)
        .map(|row| {
            (0..8)
                .map(|col| tokens[(col + 2 * row) % 6])
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    let saved = SavedBoard {
        grid,
        moves_left: 5,
        ..SavedBoard::default()
    };
    let mut city = CityState::new(&balance);
    city.endless.survival = Some(saved.clone());
    city.sanitize(&data().buildings, &balance);
    assert_eq!(city.endless.survival, Some(saved.clone()));

    let session = saved
        .restore(
            EndlessMode::Survival,
            CityBonuses::default(),
            &balance,
            &mut rng(1),
        )
        .expect("kept");
    assert!(session.board.has_valid_moves() && !session.board.has_pending_matches());
}

/// A save holding one good board in each slot, then `damage` applied to the Survival one.
fn load_with_damaged_survival(damage: impl Fn(&mut Value)) -> SaveData {
    let balance = balance();
    let mut save = SaveData::new_game(&balance, Language::En);
    save.city.glory = 77;
    save.city.endless.calm_sea = Some(quiet_board());
    save.city.endless.survival = Some(quiet_board());
    save.city.endless.best_survival_score = 4200;
    let mut value = serde_json::to_value(&save).unwrap();
    damage(&mut value["city"]["endless"]["survival"]);
    SaveData::from_json_validated(&value.to_string()).expect("the rest of the save loads")
}

#[test]
fn a_damaged_slot_is_emptied_and_the_city_stays() {
    let damages: [(&str, Damage); 18] = [
        ("negative number", |b| b["score"] = json!(-1)),
        ("huge number", |b| b["fury"] = json!(99_999_999_999u64)),
        ("unknown patron", |b| b["patron"] = json!("Heimdall")),
        ("wrong type", |b| b["grid"] = json!(12)),
        ("missing grid", |b| {
            b.as_object_mut().unwrap().remove("grid");
        }),
        ("missing score", |b| {
            b.as_object_mut().unwrap().remove("score");
        }),
        ("not an object", |b| *b = json!("gone")),
        ("no moves left", |b| b["moves_left"] = json!(0)),
        ("past the bound", |b| b["moves_played"] = json!(5000)),
        ("short grid", |b| {
            b["grid"].as_array_mut().unwrap().pop();
        }),
        ("short row", |b| b["grid"][0] = json!("F F I")),
        ("bad token", |b| b["grid"][0] = json!("Z F I I W W S S")),
        ("blocked cell", |b| b["grid"][0] = json!("# F I I W W S S")),
        ("ice", |b| b["grid"][0] = json!("F1 F I I W W S S")),
        ("relic", |b| b["grid"][0] = json!("R F I I W W S S")),
        ("chain", |b| b["grid"][0] = json!("Fc F I I W W S S")),
        ("crate", |b| b["grid"][0] = json!("k F I I W W S S")),
        ("formed match", |b| b["grid"][0] = json!("F F F I W W S S")),
    ];
    for (name, damage) in damages {
        let save = load_with_damaged_survival(damage);
        assert_eq!(save.city.endless.survival, None, "{name}");
        assert_eq!(save.city.endless.calm_sea.map(|b| b.grid.len()), Some(8));
        assert_eq!(save.city.glory, 77, "{name}");
        assert_eq!(save.city.endless.best_survival_score, 4200, "{name}");
    }
}

#[test]
fn sanitize_caps_the_values_before_judging_the_board() {
    let balance = balance();
    let save = load_with_damaged_survival(|b| {
        b["moves_played"] = json!(20);
        b["moves_left"] = json!(400);
        b["fury"] = json!(9000);
        b["patron"] = json!("Freya");
        b["fury_resource_bonus_pct"] = json!(u32::MAX);
        b["overdrive_charge"] = json!(9000);
        b["overdrive_turns_left"] = json!(9000);
    });
    let board = save.city.endless.survival.expect("kept");
    // 20 swaps: the maximum has dropped three times.
    assert_eq!(board.moves_left, 13);
    assert_eq!(board.fury, balance.puzzle_fury_cost);
    assert_eq!(
        board.fury_resource_bonus_pct,
        balance.survival.max_fury_resource_bonus_pct
    );
    assert_eq!(
        board.overdrive_charge,
        balance.session.overdrive_charge_max - 1
    );
    assert_eq!(board.overdrive_turns_left, balance.session.overdrive_turns);

    // Only Freya raises the pay.
    let save = load_with_damaged_survival(|b| b["fury_resource_bonus_pct"] = json!(50));
    assert_eq!(
        save.city.endless.survival.unwrap().fury_resource_bonus_pct,
        0
    );
}

#[test]
fn survival_pay_is_proportional_to_the_score() {
    let balance = balance();
    let full = balance.survival.base_reward;
    let paid = |score, bonus_pct| {
        let mut session = start(EndlessMode::Survival, PatronGod::Thor, 1);
        session.score = score;
        session.resource_bonus_pct = bonus_pct;
        session.outcome = LevelOutcome::Victory;
        assert_eq!(session.reward_bonus_breakdown(&balance).0, 0);
        session.earned_rewards(&balance)
    };
    assert_eq!(paid(190_000, 0), full);
    assert_eq!(paid(u32::MAX, 0), full);
    assert_eq!(
        paid(95_000, 0),
        ResourceBundle {
            wood: 78,
            stone: 78,
            gold: 113,
            mead: 26
        }
    );
    // The village bonus raises the pay, never the score.
    assert_eq!(
        paid(190_000, 100),
        ResourceBundle {
            wood: 314,
            stone: 314,
            gold: 454,
            mead: 104
        }
    );

    let mut huge = balance.clone();
    huge.survival.base_reward.gold = u32::MAX;
    huge.survival.valkyrie_score = u32::MAX;
    let mut session = LevelSession::start_endless(
        EndlessMode::Survival,
        PatronGod::Thor,
        CityBonuses::default(),
        &huge,
        &mut rng(1),
    );
    session.score = u32::MAX - 1;
    session.outcome = LevelOutcome::Victory;
    assert_eq!(session.earned_rewards(&huge).gold, u32::MAX - 1);
}

#[test]
fn below_bronze_pays_resources_but_is_not_a_win() {
    let balance = balance();
    let mut city = CityState::new(&balance);
    city.stats.win_streak = 3;
    city.stats.best_win_streak = 3;
    let before = city.clone();
    let pay = ResourceBundle {
        wood: 2,
        stone: 2,
        gold: 3,
        mead: 1,
    };
    let receipt = city.record_survival_run(6_000, &pay, &balance);
    assert_eq!(receipt.medal, BlitzMedal::None);
    assert!(receipt.is_new_best && !receipt.counts_as_win);
    assert_eq!(receipt.glory, 0);
    assert_eq!(city.glory, before.glory);
    assert_eq!(city.resources.gold, before.resources.gold + 3);
    assert_eq!(city.stats.total_victories, before.stats.total_victories);
    assert_eq!(city.stats.win_streak, 3);
    assert_eq!(city.endless.best_survival_score, 6_000);

    let receipt = city.record_survival_run(36_000, &pay, &balance);
    assert_eq!(receipt.medal, BlitzMedal::Bronze);
    assert!(receipt.counts_as_win);
    assert_eq!(receipt.glory, balance.survival.glory_bronze);
    assert_eq!(city.stats.total_victories, before.stats.total_victories + 1);
    assert_eq!(
        (city.stats.win_streak, city.stats.best_win_streak),
        (3, 3),
        "the streak never moves"
    );

    let receipt = city.record_survival_run(100, &pay, &balance);
    assert!(!receipt.is_new_best);
    assert_eq!(city.endless.best_survival_score, 36_000);
    assert_eq!(city.stats.win_streak, 3);
}

#[test]
fn a_sea_clear_feeds_the_two_records_only() {
    let balance = balance();
    let mut city = CityState::new(&balance);
    let untouched = serde_json::to_value(&city).unwrap();
    let delta = |runes_cleared, combo| ClearStatsDelta {
        runes_cleared,
        combo,
    };
    assert!(
        !city.record_sea_clear(delta(3, 1)),
        "one match is no cascade"
    );
    assert_eq!(city.endless.best_sea_cascade, 0);
    assert!(city.record_sea_clear(delta(4, 3)));
    assert!(!city.record_sea_clear(delta(5, 3)));
    assert_eq!(city.endless.best_sea_cascade, 3);
    assert_eq!(city.endless.sea_runes_cleared, 12);
    let mut after = serde_json::to_value(&city).unwrap();
    after["endless"] = untouched["endless"].clone();
    assert_eq!(after, untouched);

    city.endless.sea_runes_cleared = u64::MAX;
    city.record_sea_clear(delta(1, 1));
    assert_eq!(city.endless.sea_runes_cleared, u64::MAX);
}

#[test]
fn a_version_5_save_loads_and_a_newer_one_is_refused() {
    assert_eq!(SAVE_SCHEMA_VERSION, 6);
    let save = SaveData::new_game(&balance(), Language::En);
    let mut value = serde_json::to_value(&save).unwrap();
    value["schema_version"] = json!(5);
    value["city"].as_object_mut().unwrap().remove("endless");
    let loaded = SaveData::from_json_validated(&value.to_string()).unwrap();
    assert_eq!(loaded.schema_version, 6);
    assert_eq!(loaded.city.endless, Default::default());

    value["schema_version"] = json!(7);
    assert!(SaveData::from_json_validated(&value.to_string()).is_err());
    let path = std::env::temp_dir().join(format!("wyrdstone_endless_{}.json", std::process::id()));
    std::fs::write(&path, value.to_string()).unwrap();
    let outcome = SaveData::load_with_recovery(&path);
    std::fs::remove_file(&path).unwrap();
    assert!(matches!(
        outcome,
        LoadOutcome::NewerVersion { found: 7, .. }
    ));
}

#[test]
fn survival_numbers_are_validated() {
    assert!(validate_bundle(&data()).is_ok());
    let breaks: [(&str, Break); 6] = [
        ("start_moves", |b| b.survival.start_moves = 0),
        ("start_max", |b| b.survival.start_max = 11),
        ("moves_per_max_loss", |b| b.survival.moves_per_max_loss = 0),
        ("moves_per_cascade_step", |b| {
            b.survival.moves_per_cascade_step = 0
        }),
        ("ascending", |b| b.survival.silver_score = 12_000),
        ("valkyrie_score", |b| b.survival.valkyrie_score = 0),
    ];
    for (name, apply) in breaks {
        let mut bundle = data();
        apply(&mut bundle.balance);
        let error = validate_bundle(&bundle).expect_err(name);
        assert!(error.contains(name), "{name}: {error}");
    }
}

/// Fills the gauge and casts Freya's Fury once.
fn cast_freya(session: &mut LevelSession, balance: &BalanceConfig, rng: &mut StdRng) {
    session.fury = session.fury_max;
    assert!(cast_if_ready(session, balance, rng), "Freya finds runes");
}

#[test]
fn freyas_pay_bonus_is_capped_in_survival_only() {
    let balance = balance();
    let step = balance.session.freya_fury_resource_pct;
    let cap = balance.survival.max_fury_resource_bonus_pct;
    let casts = cap / step + 3;

    let mut run = start(EndlessMode::Survival, PatronGod::Freya, 5);
    let mut draws = rng(5);
    for cast in 1..=casts {
        cast_freya(&mut run, &balance, &mut draws);
        assert_eq!(run.fury_resource_bonus_pct, (cast * step).min(cap));
    }

    let mut sea = start(EndlessMode::CalmSea, PatronGod::Freya, 5);
    for _ in 0..casts {
        cast_freya(&mut sea, &balance, &mut draws);
        assert_eq!(sea.fury_resource_bonus_pct, 0);
    }

    // The same rule on any other board keeps adding up.
    let mut blitz = LevelSession::start_valhalla_blitz_with(
        None,
        CityBonuses::default(),
        PatronGod::Freya,
        &balance,
        &mut draws,
    );
    for cast in 1..=casts {
        cast_freya(&mut blitz, &balance, &mut draws);
        assert_eq!(blitz.fury_resource_bonus_pct, cast * step);
    }
}

#[test]
fn a_stored_pay_bonus_is_cut_to_what_its_mode_allows() {
    let balance = balance();
    let cap = balance.survival.max_fury_resource_bonus_pct;
    let mut saved = quiet_board();
    saved.patron = PatronGod::Freya;
    saved.moves_played = 40;
    saved.fury_resource_bonus_pct = cap + 25;
    for (mode, kept) in [(EndlessMode::Survival, cap), (EndlessMode::CalmSea, 0)] {
        let session = saved
            .restore(mode, CityBonuses::default(), &balance, &mut rng(1))
            .expect("playable");
        assert_eq!(session.fury_resource_bonus_pct, kept, "{mode:?}");
    }
}

#[test]
fn a_pay_bonus_cap_above_a_hundred_percent_is_refused() {
    let mut bundle = data();
    bundle.balance.survival.max_fury_resource_bonus_pct = 101;
    let error = validate_bundle(&bundle).expect_err("out of range");
    assert!(error.contains("max_fury_resource_bonus_pct"), "{error}");
}
