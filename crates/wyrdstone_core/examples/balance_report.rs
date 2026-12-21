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

//! Plays every bundled level with three bots of increasing skill and prints win rates.
//!
//! Usage: `cargo run --release -p wyrdstone_core --example balance_report -- [runs] [filter]`
//!
//! Bots ignore the countdown (a human is limited by it, a bot is not), use no tool and no Divine
//! Fury, and start without any building, amulet or streak bonus: the figures are a floor.

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::thread;
use wyrdstone_core::{
    BalanceConfig, CellPos, GameDataBundle, Language, LevelDef, LevelOutcome, LevelSession,
    Objective,
};

const DEFAULT_RUNS: u64 = 60;
/// Share of moves the casual bot plays at random instead of following the hint.
const CASUAL_RANDOM_SHARE: f64 = 0.6;

#[derive(Clone, Copy)]
enum Bot {
    Casual,
    Hint,
    Planner,
}

struct Tally {
    wins: u64,
    stars: [u64; 4],
    moves_left: u64,
}

fn valid_swaps(session: &LevelSession) -> Vec<(CellPos, CellPos)> {
    let (cols, rows) = (session.board.cols(), session.board.rows());
    let mut out = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            let a = CellPos { col, row };
            for b in [CellPos { col: col + 1, row }, CellPos { col, row: row + 1 }] {
                if b.col < cols && b.row < rows && session.clone().begin_swap(a, b).is_ok() {
                    out.push((a, b));
                }
            }
        }
    }
    out
}

/// Weighted completion of every objective, used by the planner bot to rank swaps.
fn progress_value(session: &LevelSession) -> f64 {
    let mut value = session.score as f64 * 0.00005;
    if session.outcome == LevelOutcome::Victory {
        value += 100.0;
    }
    for objective in &session.objectives {
        let done = objective.done.min(objective.target) as f64 / objective.target.max(1) as f64;
        let weight = match objective.objective {
            Objective::DropRelics { .. } => 14.0,
            _ => 10.0,
        };
        value += done * weight;
    }
    value + session.board.find_remaining_boosters().len() as f64 * 0.35
}

fn choose(
    bot: Bot,
    session: &LevelSession,
    balance: &BalanceConfig,
    rng: &mut StdRng,
) -> Option<(CellPos, CellPos)> {
    match bot {
        Bot::Hint => session.board.find_best_hint_move(),
        Bot::Casual => {
            if rng.gen_bool(CASUAL_RANDOM_SHARE) {
                let swaps = valid_swaps(session);
                if !swaps.is_empty() {
                    return Some(swaps[rng.gen_range(0..swaps.len())]);
                }
            }
            session.board.find_best_hint_move()
        }
        Bot::Planner => valid_swaps(session)
            .into_iter()
            .map(|(a, b)| {
                let mut trial = session.clone();
                trial.play_swap(a, b, balance, rng);
                (progress_value(&trial), (a, b))
            })
            .max_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, swap)| swap),
    }
}

fn play(level: &LevelDef, bot: Bot, balance: &BalanceConfig, runs: u64) -> Tally {
    let mut tally = Tally {
        wins: 0,
        stars: [0; 4],
        moves_left: 0,
    };
    for seed in 0..runs {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut session = LevelSession::start(level.clone(), &mut rng);
        session.apply_session_tuning(&balance.session);
        while session.outcome == LevelOutcome::InProgress && session.moves_left > 0 {
            let Some((a, b)) = choose(bot, &session, balance, &mut rng) else {
                break;
            };
            session.play_swap(a, b, balance, &mut rng);
        }
        if session.outcome == LevelOutcome::Victory {
            tally.wins += 1;
            tally.moves_left += u64::from(session.moves_left);
        }
        tally.stars[usize::from(session.earned_stars_with(&balance.session))] += 1;
    }
    tally
}

fn main() {
    let mut args = std::env::args().skip(1);
    let runs = args
        .next()
        .and_then(|a| a.parse().ok())
        .unwrap_or(DEFAULT_RUNS);
    let filter = args.next().unwrap_or_default();
    let data = GameDataBundle::load_bundled(Language::En).expect("bundled data must load");
    let balance = data.balance.clone();
    let levels: Vec<LevelDef> = data
        .levels
        .iter()
        .filter(|l| l.id.contains(&filter))
        .cloned()
        .collect();

    println!(
        "{:<16}{:>6}{:>7} | {:>7} {:>6} | {:>7} {:>6} | {:>7} {:>6} {:>6} {:>6}",
        "level", "moves", "threat", "casual", "left", "hint", "left", "plan", "left", "2*", "3*"
    );
    let rows: Vec<String> = thread::scope(|scope| {
        let handles: Vec<_> = levels
            .iter()
            .map(|level| {
                let balance = &balance;
                scope.spawn(move || {
                    let pct = |n: u64| n as f64 * 100.0 / runs.max(1) as f64;
                    let left = |t: &Tally| t.moves_left as f64 / t.wins.max(1) as f64;
                    let casual = play(level, Bot::Casual, balance, runs);
                    let hint = play(level, Bot::Hint, balance, runs);
                    let planner = play(level, Bot::Planner, balance, runs);
                    format!(
                        "{:<16}{:>6}{:>7} | {:>6.0}% {:>6.1} | {:>6.0}% {:>6.1} | {:>6.0}% {:>6.1} {:>5.0}% {:>5.0}%",
                        level.id,
                        level.max_moves,
                        level.threat_score(),
                        pct(casual.wins),
                        left(&casual),
                        pct(hint.wins),
                        left(&hint),
                        pct(planner.wins),
                        left(&planner),
                        pct(planner.stars[2]),
                        pct(planner.stars[3]),
                    )
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("bot thread must not panic"))
            .collect()
    });
    for row in rows {
        println!("{row}");
    }
}
