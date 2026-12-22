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

//! Compares what one hour of play earns with what waiting earns, for three villages.
//!
//! Usage: `cargo run --release -p wyrdstone_core --example economy_report -- [runs]`
//!
//! Play is the average reward of the `mixed` bot of `balance_report` (losses pay nothing), at one
//! game every 2.5 minutes unless Endurance regenerates slower. A village of tier N plays the
//! first N difficulties of its rebuilt buildings. No amulet, mastery star or Wonder is assumed.

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use wyrdstone_core::{
    BalanceConfig, CellPos, CityState, GameDataBundle, Language, LevelDef, LevelOutcome,
    LevelSession, ResourceBundle,
};

const DEFAULT_RUNS: u64 = 60;
const MIXED_RANDOM_SHARE: f64 = 0.4;
/// Thinking time of one move on timed levels.
const THINK_SECS: f32 = 3.5;
const MINUTES_PER_GAME: f64 = 2.5;
const NIGHT_SECS: u64 = 10 * 3_600;

struct Village {
    name: &'static str,
    /// Tier of each rebuilt building, the Great Hall first.
    tiers: &'static [(&'static str, u32)],
}

const VILLAGES: [Village; 3] = [
    Village {
        name: "early",
        tiers: &[("great_hall", 1), ("meadery", 1)],
    },
    Village {
        name: "middle",
        tiers: &[
            ("great_hall", 2),
            ("meadery", 2),
            ("forge", 2),
            ("longship_dock", 1),
            ("odin_shrine", 1),
            ("watchtower", 1),
        ],
    },
    Village {
        name: "late",
        tiers: &[
            ("great_hall", 3),
            ("meadery", 3),
            ("forge", 3),
            ("longship_dock", 3),
            ("odin_shrine", 3),
            ("watchtower", 3),
        ],
    },
];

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

fn mixed_move(
    session: &LevelSession,
    balance: &BalanceConfig,
    rng: &mut StdRng,
) -> Option<(CellPos, CellPos)> {
    if rng.gen_bool(MIXED_RANDOM_SHARE) {
        let swaps = valid_swaps(session);
        if !swaps.is_empty() {
            return Some(swaps[rng.gen_range(0..swaps.len())]);
        }
    }
    session.best_hint_move(balance)
}

/// Plays one game and returns whether it was won and what it paid.
fn play(
    level: &LevelDef,
    city: &CityState,
    balance: &BalanceConfig,
    seed: u64,
) -> (bool, ResourceBundle) {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut session = LevelSession::start_full(
        level.clone(),
        None,
        city.compute_bonuses(balance),
        city.selected_patron,
        None,
        &mut rng,
    );
    session.apply_session_tuning(&balance.session);
    session.set_fury_cost(balance.puzzle_fury_cost);
    while session.outcome == LevelOutcome::InProgress && session.moves_left > 0 {
        if session.can_trigger_fury() {
            if let Some(cast) = session.trigger_fury(&balance.session, &mut rng) {
                if let Some((mut turn, _)) = cast.turn {
                    while turn.advance(&mut session, balance, &mut rng).is_some() {}
                }
            }
            if session.outcome != LevelOutcome::InProgress {
                break;
            }
        }
        session.tick_timer(THINK_SECS);
        if session.outcome != LevelOutcome::InProgress {
            break;
        }
        let Some((a, b)) = mixed_move(&session, balance, &mut rng) else {
            break;
        };
        session.play_swap(a, b, balance, &mut rng);
    }
    (
        session.outcome == LevelOutcome::Victory,
        session.earned_rewards(balance),
    )
}

fn total(res: [f64; 4]) -> f64 {
    res.iter().sum()
}

fn amounts(res: ResourceBundle) -> [f64; 4] {
    [res.wood, res.stone, res.gold, res.mead].map(f64::from)
}

fn print_line(label: &str, res: [f64; 4]) {
    let [wood, stone, gold, mead] = res;
    println!(
        "  {label:<22} wood {wood:>6.0}  stone {stone:>6.0}  gold {gold:>6.0}  mead {mead:>5.0}  total {:>7.0}",
        total(res)
    );
}

fn main() {
    let runs = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(DEFAULT_RUNS)
        .max(1);
    let data = GameDataBundle::load_bundled(Language::En).expect("bundled data must load");
    let balance = &data.balance;
    println!(
        "harvest every {} s, offline cycle {} s",
        balance.harvest_interval_seconds, balance.offline_vault.cycle_secs
    );

    for village in VILLAGES {
        let mut city = CityState::new(balance);
        for &(id, tier) in village.tiers {
            city.building_tiers.insert(id.to_string(), tier);
        }
        let mut per_harvest = ResourceBundle::default();
        for def in &data.buildings {
            per_harvest.add(&city.harvest_reward(def));
        }
        let harvests_per_hour = 3_600.0 / balance.harvest_interval_seconds as f64;
        let harvest = amounts(per_harvest).map(|v| v * harvests_per_hour);

        let start = 1;
        let night = city
            .compute_offline_vault(&data.buildings, start, start + NIGHT_SECS, balance)
            .map_or([0.0; 4], |vault| amounts(vault.rewards));
        let night_hours = NIGHT_SECS as f64 / 3_600.0;
        let night_per_hour = night.map(|v| v / night_hours);

        let levels: Vec<&LevelDef> = village
            .tiers
            .iter()
            .filter_map(|&(id, tier)| {
                let def = data.buildings.iter().find(|b| b.id == id)?;
                let ids = [
                    Some(def.level_id.as_str()),
                    def.mastery_level_id.as_deref(),
                    def.legendary_level_id.as_deref(),
                ];
                Some(
                    ids.into_iter()
                        .take(tier as usize)
                        .flatten()
                        .filter_map(|level_id| data.level_by_id(level_id))
                        .collect::<Vec<_>>(),
                )
            })
            .flatten()
            .collect();
        let mut won = 0u64;
        let mut paid = [0.0; 4];
        for level in &levels {
            for seed in 0..runs {
                let (victory, reward) = play(level, &city, balance, seed);
                won += u64::from(victory);
                for (sum, value) in paid.iter_mut().zip(amounts(reward)) {
                    *sum += value;
                }
            }
        }
        let games = (levels.len() as u64 * runs).max(1) as f64;
        let speed = 1.0 + f64::from(city.compute_bonuses(balance).energy_regen_speed_pct) / 100.0;
        let regen_games = 3_600.0 * speed
            / balance.energy_regen_seconds as f64
            / f64::from(balance.energy_cost_per_level);
        let games_per_hour = (60.0 / MINUTES_PER_GAME).min(regen_games);
        let play_per_hour = paid.map(|v| v / games * games_per_hour);

        println!(
            "\n{} ({} levels, win rate {:.0}%, {games_per_hour:.0} games/h)",
            village.name,
            levels.len(),
            won as f64 * 100.0 / games
        );
        print_line("active harvest /h", harvest);
        print_line("offline, 10 h night", night);
        print_line("offline /h", night_per_hour);
        print_line("play /h", play_per_hour);
        println!(
            "  play / active harvest {:.2}   play / offline {:.2}",
            total(play_per_hour) / total(harvest).max(1.0),
            total(play_per_hour) / total(night_per_hour).max(1.0)
        );
    }
}
