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

//! Objective-aware hint.

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::time::Instant;
use wyrdstone_core::{
    Board, Cell, CellPos, GameDataBundle, Language, LevelOutcome, LevelSession, Objective,
    ObjectiveProgress, RuneType,
};

const SIZE: usize = 6;

fn data() -> GameDataBundle {
    GameDataBundle::load_bundled(Language::En).expect("bundled data must parse")
}

fn rune(letter: char) -> RuneType {
    match letter {
        'F' => RuneType::Fire,
        'I' => RuneType::Ice,
        'W' => RuneType::Wood,
        'S' => RuneType::Stone,
        'G' => RuneType::Gold,
        _ => RuneType::Water,
    }
}

/// Session on a hand-written 6x6 board; `R` marks a relic.
fn session(rows: [&str; SIZE], objective: Objective) -> LevelSession {
    let mut cells = Vec::new();
    for row in rows {
        for letter in row.chars() {
            let mut cell = Cell::playable(rune(letter));
            if letter == 'R' {
                cell.rune = None;
                cell.relic = true;
            }
            cells.push(cell);
        }
    }
    let level = data().levels[0].clone();
    let mut session = LevelSession::start(level, &mut StdRng::seed_from_u64(1));
    session.board = Board::from_cells(SIZE, SIZE, 6, cells);
    let target = match objective {
        Objective::ClearIce { target }
        | Objective::CollectRune { target, .. }
        | Objective::ReachScore { target }
        | Objective::DropRelics { target } => target,
    };
    session.objectives = vec![ObjectiveProgress {
        objective,
        done: 0,
        target,
    }];
    session
}

fn swap(a: (usize, usize), b: (usize, usize)) -> (CellPos, CellPos) {
    (CellPos::new(a.0, a.1), CellPos::new(b.0, b.1))
}

#[test]
fn prefers_an_objective_rune_over_a_bigger_useless_match() {
    // Row 0 offers four Fire, rows 3 offers three Wood.
    let session = session(
        ["FFSFIG", "IGFGSA", "SAIAGI", "WWGSIS", "GSWAGA", "AIAGSI"],
        Objective::CollectRune {
            rune: RuneType::Wood,
            target: 10,
        },
    );
    let balance = data().balance;
    assert_eq!(session.best_hint_move(&balance), Some(swap((2, 3), (2, 4))));
    assert_eq!(
        session.board.find_best_hint_move(),
        Some(swap((2, 0), (2, 1))),
        "the board hint takes the bigger match"
    );
}

#[test]
fn prefers_dropping_a_relic() {
    // A Fire line under the relic lets it fall out; Wood offers an equal match elsewhere.
    let session = session(
        ["WWGWSI", "IGSGIA", "SAIAGS", "GSGIAG", "ASRAIS", "FFSFGA"],
        Objective::DropRelics { target: 2 },
    );
    assert_eq!(
        session.best_hint_move(&data().balance),
        Some(swap((2, 5), (3, 5)))
    );
}

#[test]
fn falls_back_to_the_board_hint_when_nothing_scores() {
    let session = session(
        ["FFSFIG", "IGFGSA", "SAIAGI", "WWGSIS", "GSWAGA", "AIAGSI"],
        Objective::ClearIce { target: 4 },
    );
    assert_eq!(
        session.best_hint_move(&data().balance),
        session.board.find_best_hint_move()
    );
}

#[test]
fn returns_only_valid_swaps_and_never_mutates_the_session() {
    let data = data();
    let mut rng = StdRng::seed_from_u64(7);
    for _ in 0..200 {
        let level = data.levels[rng.gen_range(0..data.levels.len())].clone();
        let session = LevelSession::start(level, &mut rng);
        let board = session.board.clone();
        let score = session.score;
        let objectives = session.objectives.clone();

        let hint = session.best_hint_move(&data.balance);

        assert!(session.board == board);
        assert_eq!(session.score, score);
        assert_eq!(session.objectives, objectives);
        assert_eq!(hint, session.best_hint_move(&data.balance));
        let (a, b) = hint.expect("a fresh board has a move");
        assert!(session.clone().begin_swap(a, b).is_ok(), "{a:?} {b:?}");
    }
}

#[test]
fn stays_fast_on_a_full_board() {
    let data = data();
    let mut rng = StdRng::seed_from_u64(11);
    let sessions: Vec<LevelSession> = data
        .levels
        .iter()
        .map(|level| LevelSession::start(level.clone(), &mut rng))
        .collect();
    let started = Instant::now();
    for session in &sessions {
        let _ = session.best_hint_move(&data.balance);
    }
    let mean = started.elapsed() / sessions.len() as u32;
    println!("best_hint_move mean: {mean:?}");
    // Loose ceiling: the target is 2 ms, shared test machines are noisy.
    assert!(mean.as_millis() < 20, "{mean:?}");
}

/// Loose release-independent floor: a player with no bonus who always plays the hinted swap and
/// never casts Divine Fury must still be able to win every village level.
#[test]
fn every_village_level_stays_winnable_without_divine_fury() {
    const RUNS: u64 = 40;
    let data = data();
    let failures: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = data
            .levels
            .iter()
            .map(|level| {
                let balance = &data.balance;
                scope.spawn(move || {
                    let wins = (0..RUNS)
                        .filter(|&seed| {
                            let mut rng = StdRng::seed_from_u64(seed);
                            let mut session = LevelSession::start(level.clone(), &mut rng);
                            session.apply_session_tuning(&balance.session);
                            session.set_fury_cost(balance.puzzle_fury_cost);
                            while session.outcome == LevelOutcome::InProgress {
                                let Some((a, b)) = session.best_hint_move(balance) else {
                                    break;
                                };
                                session.play_swap(a, b, balance, &mut rng);
                            }
                            session.outcome == LevelOutcome::Victory
                        })
                        .count() as u64;
                    let floor_pct = match (level.id.as_str(), level.id.rsplit('_').next()) {
                        ("great_hall_1", _) => 75,
                        (_, Some("1")) => 40,
                        (_, Some("2")) => 25,
                        _ => 10,
                    };
                    (wins * 100 < floor_pct * RUNS).then(|| format!("{}: {wins}/{RUNS}", level.id))
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().expect("simulation thread must not panic"))
            .collect()
    });
    assert!(failures.is_empty(), "{failures:?}");
}
