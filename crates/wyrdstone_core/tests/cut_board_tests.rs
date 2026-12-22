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

//! Refill and playability of every shipped board shape: no free cell stays empty, and no part of
//! a board is left without a match, since the engine only reshuffles a board with no move at all.

use rand::rngs::StdRng;
use rand::SeedableRng;
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use wyrdstone_core::{
    BalanceConfig, Board, BossState, CellPos, ExpeditionRun, GameDataBundle, Language, LevelDef,
    LevelOutcome, LevelSession, PatronGod,
};

const SEEDS: u64 = 5;
/// UTC day index of 2027-01-01, first of the Daily Trial boards checked.
const FIRST_DAY: u64 = 20_819;
const DAYS: u64 = 365;
/// UTC week index of the first Weekly Challenge boards checked, one year of them.
const FIRST_WEEK: u64 = 2_974;
const WEEKS: u64 = 52;
/// Waves covering every pairing of the six layouts with the boss wave every fifth one.
const EXPEDITION_WAVES: u32 = 30;

/// Moves played before the halves of a cut board are checked.
const CUT_BOARD_MOVES: usize = 30;

/// Connected regions of the playable cells of a board.
fn regions(board: &Board) -> Vec<HashSet<CellPos>> {
    let playable = |p: CellPos| board.get(p).is_some_and(|cell| !cell.blocked);
    let mut seen = HashSet::new();
    let mut regions = Vec::new();
    for row in 0..board.rows() {
        for col in 0..board.cols() {
            let start = CellPos { col, row };
            let mut open = vec![start];
            let mut region = HashSet::new();
            while let Some(p) = open.pop() {
                if !playable(p) || !seen.insert(p) {
                    continue;
                }
                region.insert(p);
                open.push(CellPos {
                    col: p.col + 1,
                    ..p
                });
                open.push(CellPos {
                    row: p.row + 1,
                    ..p
                });
                if p.col > 0 {
                    open.push(CellPos {
                        col: p.col - 1,
                        ..p
                    });
                }
                if p.row > 0 {
                    open.push(CellPos {
                        row: p.row - 1,
                        ..p
                    });
                }
            }
            if !region.is_empty() {
                regions.push(region);
            }
        }
    }
    regions
}

fn has_match_inside(session: &LevelSession, region: &HashSet<CellPos>) -> bool {
    region.iter().any(|&a| {
        [
            CellPos {
                col: a.col + 1,
                ..a
            },
            CellPos {
                row: a.row + 1,
                ..a
            },
        ]
        .into_iter()
        .any(|b| region.contains(&b) && session.clone().begin_swap(a, b).is_ok())
    })
}

/// One board to check.
enum Source {
    Level(Box<LevelDef>),
    Boss(usize),
    Wave(u32),
}

fn start(source: &Source, data: &GameDataBundle, rng: &mut StdRng) -> LevelSession {
    let balance: &BalanceConfig = &data.balance;
    let patron = PatronGod::default();
    match source {
        Source::Level(level) => LevelSession::start_full(
            (**level).clone(),
            None,
            Default::default(),
            patron,
            None,
            rng,
        ),
        Source::Boss(index) => {
            let boss = data.bosses[*index].clone();
            let level = boss.to_level_def();
            let state = BossState::new_with(boss, &balance.boss);
            LevelSession::start_full(level, None, Default::default(), patron, Some(state), rng)
        }
        Source::Wave(wave) => {
            let mut run = ExpeditionRun::new();
            run.wave = *wave;
            LevelSession::start_expedition_wave_full(
                &run,
                balance,
                &data.bosses,
                None,
                Default::default(),
                patron,
                rng,
            )
        }
    }
}

/// What went wrong with one seed of a board, if anything.
fn check(source: &Source, seed: u64, data: &GameDataBundle) -> Option<String> {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut session = start(source, data, &mut rng);
    let id = session.level.id.clone();
    let parts = regions(&session.board);

    // Only the board matters here: the game must not end before the last move.
    session.moves_left = u32::MAX;
    session.time_left_secs = None;
    for objective in &mut session.objectives {
        objective.target = u32::MAX;
    }
    if let Some(boss) = session.boss.as_mut() {
        boss.def.max_hp = u32::MAX;
        boss.hp = u32::MAX;
    }
    for turn in 0..CUT_BOARD_MOVES {
        let Some((a, b)) = session.board.find_best_hint_move() else {
            return Some(format!("{id} seed {seed}: no move at turn {turn}"));
        };
        session.play_swap(a, b, &data.balance, &mut rng);
        // The Weekly Challenge ends by itself on its top medal: keep playing its board.
        session.outcome = LevelOutcome::InProgress;
        for &pos in parts.iter().flatten() {
            let cell = session.board.get(pos).expect("cell");
            if cell.crate_layers == 0 && !cell.chained && !cell.has_movable_piece() {
                return Some(format!(
                    "{id} seed {seed}: ({}, {}) left empty at turn {turn}",
                    pos.col, pos.row
                ));
            }
        }
    }
    parts
        .iter()
        .position(|part| !has_match_inside(&session, part))
        .map(|index| format!("{id} seed {seed}: part {index} has no match left"))
}

#[test]
fn shipped_boards_refill_every_cell_and_keep_each_part_playable() {
    let data = GameDataBundle::load_bundled(Language::En).expect("bundled data");
    let sources: Vec<Source> = data
        .levels
        .iter()
        .cloned()
        .map(|level| Source::Level(Box::new(level)))
        .chain((0..data.bosses.len()).map(Source::Boss))
        .chain((1..=EXPEDITION_WAVES).map(Source::Wave))
        .chain((FIRST_DAY..FIRST_DAY + DAYS).map(|day| {
            Source::Level(Box::new(LevelDef::daily_challenge_with(
                day,
                &data.balance.daily,
            )))
        }))
        .chain(
            (FIRST_WEEK..FIRST_WEEK + WEEKS)
                .map(|week| Source::Level(Box::new(LevelDef::weekly_challenge(week)))),
        )
        .collect();

    let next = AtomicUsize::new(0);
    let workers = thread::available_parallelism().map_or(1, usize::from);
    let failures: Vec<String> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut failures = Vec::new();
                    while let Some(source) = sources.get(next.fetch_add(1, Ordering::Relaxed)) {
                        failures.extend((0..SEEDS).filter_map(|seed| check(source, seed, &data)));
                    }
                    failures
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("check thread must not panic"))
            .collect()
    });
    assert!(
        failures.is_empty(),
        "{} failures, first ones: {:#?}",
        failures.len(),
        &failures[..failures.len().min(20)]
    );
}
