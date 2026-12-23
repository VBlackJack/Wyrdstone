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

//! Plays every bundled level with four bots and two player profiles and prints win rates.
//!
//! Usage: `cargo run --release -p wyrdstone_core --example balance_report -- [runs] [filter]
//! [--patron thor|freya|loki|odin] [--no-fury]
//! [--bosses] [--gauntlet] [--expedition] [--survival]`
//!
//! A filter starting with `voyage` reports the Great Voyage stages instead: each realm is played
//! by its reference profile with the `mixed` bot, with and without Divine Fury, next to the win
//! rate the stage aims for.
//!
//! Bots cast Divine Fury as soon as it is ready (never with `--no-fury`; the `nofury` column is
//! the mixed bot that never casts it) and use no tool. Village sessions get the village Fury gauge,
//! voyage sessions the one `start_voyage` gives them. On timed levels every move costs
//! them a fixed thinking time, the clock being stopped while the board animates, as in the game.
//! `new` has no building, amulet or win streak; `veteran` has every building at tier 3. Moves
//! left and star shares are those of the `mixed` bot, our model of an average player.
//!
//! `--bosses`, `--gauntlet` and `--expedition` play those modes instead, without amulet, war
//! draught or daily blessing, at the standard Fury gauge and under every patron. They can be
//! combined.
//!
//! `--survival` plays the Survival mode with the real turn rules, without amulet or village, under
//! every patron (or the one of `--patron`), with the bots above plus `random`, `hint low` (the
//! hint, which gives ties to the lowest row there), `visible` (counts the cascades visible before
//! the refill) and two bots that waste their moves after Bronze. Blitz is played beside it for
//! the pay. Minutes are thinking time plus the board animations.

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::thread;
use wyrdstone_core::{
    BalanceConfig, BlitzMedal, Board, Booster, BossDef, CellPos, CityBonuses, CityState,
    EndlessMode, ExpeditionRun, GameDataBundle, GauntletRun, Language, LevelDef, LevelOutcome,
    LevelSession, Objective, PatronGod, ResourceBundle, Turn, TurnStep, VoyageStageDef,
    VICTORY_SKIP_MAX_DETONATIONS,
};

const DEFAULT_RUNS: u64 = 60;
/// Share of moves the casual bot plays at random instead of following the board hint.
const CASUAL_RANDOM_SHARE: f64 = 0.6;
/// Share of moves the mixed bot plays at random instead of following the objective hint.
const MIXED_RANDOM_SHARE: f64 = 0.4;
/// Thinking time of one move on timed levels for the bots that follow a hint or plan.
const QUICK_THINK_SECS: f32 = 2.5;
/// Thinking time of one move on timed levels for the bots that model a human.
const SLOW_THINK_SECS: f32 = 3.5;
const VETERAN_TIER: u32 = 3;
/// Win rate aimed at by stages 1 to 6 of the first voyage realm.
const VOYAGE_GOALS: [u64; 6] = [90, 80, 70, 60, 75, 50];
/// Points taken off the goals for each further realm, and the lowest goal allowed.
const VOYAGE_GOAL_REALM_STEP: u64 = 2;
const VOYAGE_GOAL_FLOOR: u64 = 35;
/// Goal of the very first stage of the game.
const VOYAGE_FIRST_GOAL: u64 = 97;
/// Realms (0-based) from this one on are tuned for the veteran profile.
const VOYAGE_FIRST_VETERAN_REALM: usize = 4;
const RICH: u32 = 1_000_000;
/// First wave of the per-wave table of the Expedition.
const FIRST_TABLED_WAVE: u32 = 5;
/// Wave a simulated Expedition stops at, so that waves up to 60 are played.
const MAX_EXPEDITION_WAVE: u32 = 61;
/// Runs per bot and patron of the Survival report.
const DEFAULT_SURVIVAL_RUNS: u64 = 200;
/// Thinking time of one move once a bot only wants its run to end.
const WASTE_THINK_SECS: f32 = 1.0;
/// Longer clear of a step that fires boosters, as the board animates it.
const BOOSTER_CLEAR_FACTOR: f32 = 1.85;
/// Extra charge shown before a clear that converts boosters.
const CONVERSION_CHARGE_SECS: f32 = 0.64;
/// First swaps of a run, over which the kept gains are measured apart.
const OPENING_SWAPS: u32 = 8;

#[derive(Clone, Copy)]
enum Bot {
    Casual,
    Hint,
    Mixed,
    Planner,
}

impl Bot {
    const fn think_secs(self) -> f32 {
        match self {
            Bot::Hint | Bot::Planner => QUICK_THINK_SECS,
            Bot::Casual | Bot::Mixed => SLOW_THINK_SECS,
        }
    }
}

struct Profile {
    name: &'static str,
    bonuses: CityBonuses,
    patron: PatronGod,
}

#[derive(Default)]
struct Tally {
    wins: u64,
    timeouts: u64,
    stars: [u64; 4],
    moves_left: Vec<u32>,
}

fn new_profile(data: &GameDataBundle) -> Profile {
    let city = CityState::new(&data.balance);
    Profile {
        name: "new",
        bonuses: city.compute_bonuses(&data.balance),
        patron: city.selected_patron,
    }
}

fn veteran_profile(data: &GameDataBundle) -> Profile {
    let mut city = CityState::new(&data.balance);
    city.resources = ResourceBundle {
        wood: RICH,
        stone: RICH,
        gold: RICH,
        mead: RICH,
    };
    // Buildings unlock one another, so keep sweeping until a pass upgrades nothing.
    let mut upgraded = true;
    while upgraded {
        upgraded = false;
        for building in &data.buildings {
            if city.building_tier(&building.id) < VETERAN_TIER {
                upgraded |= city.try_upgrade_building(building, &data.balance).is_ok();
            }
        }
    }
    assert!(
        data.buildings
            .iter()
            .all(|b| city.building_tier(&b.id) >= VETERAN_TIER),
        "every building must reach the veteran tier"
    );
    Profile {
        name: "veteran",
        bonuses: city.compute_bonuses(&data.balance),
        patron: city.selected_patron,
    }
}

fn parse_patron(name: &str) -> Option<PatronGod> {
    PatronGod::ALL
        .into_iter()
        .find(|god| format!("{god:?}").eq_ignore_ascii_case(name))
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

fn random_or<R: Rng>(
    session: &LevelSession,
    share: f64,
    rng: &mut R,
    otherwise: impl FnOnce() -> Option<(CellPos, CellPos)>,
) -> Option<(CellPos, CellPos)> {
    if rng.gen_bool(share) {
        let swaps = valid_swaps(session);
        if !swaps.is_empty() {
            return Some(swaps[rng.gen_range(0..swaps.len())]);
        }
    }
    otherwise()
}

fn choose(
    bot: Bot,
    session: &LevelSession,
    balance: &BalanceConfig,
    rng: &mut StdRng,
) -> Option<(CellPos, CellPos)> {
    match bot {
        Bot::Hint => session.best_hint_move(balance),
        Bot::Casual => random_or(session, CASUAL_RANDOM_SHARE, rng, || {
            session.board.find_best_hint_move()
        }),
        Bot::Mixed => random_or(session, MIXED_RANDOM_SHARE, rng, || {
            session.best_hint_move(balance)
        }),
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

/// Casts Divine Fury with the same session calls as the game. It takes no target.
fn cast_fury(session: &mut LevelSession, balance: &BalanceConfig, rng: &mut StdRng) {
    let Some(outcome) = session.trigger_fury(&balance.session, rng) else {
        return;
    };
    if let Some((mut turn, _)) = outcome.turn {
        while turn.advance(session, balance, rng).is_some() {}
    }
}

fn play(
    level: &LevelDef,
    profile: &Profile,
    bot: Bot,
    casts: bool,
    balance: &BalanceConfig,
    runs: u64,
) -> Tally {
    simulate(bot, casts, balance, runs, |rng| {
        let mut session = LevelSession::start_full(
            level.clone(),
            None,
            profile.bonuses,
            profile.patron,
            None,
            rng,
        );
        session.apply_session_tuning(&balance.session);
        session.set_fury_cost(balance.puzzle_fury_cost);
        session
    })
}

/// Plays `runs` seeded games of the session built by `start`.
fn simulate(
    bot: Bot,
    casts: bool,
    balance: &BalanceConfig,
    runs: u64,
    start: impl Fn(&mut StdRng) -> LevelSession,
) -> Tally {
    let mut tally = Tally::default();
    for seed in 0..runs {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut session = start(&mut rng);
        while session.outcome == LevelOutcome::InProgress && session.moves_left > 0 {
            if casts && session.can_trigger_fury() {
                cast_fury(&mut session, balance, &mut rng);
                if session.outcome != LevelOutcome::InProgress {
                    break;
                }
            }
            session.tick_timer(bot.think_secs());
            if session.outcome != LevelOutcome::InProgress {
                tally.timeouts += 1;
                break;
            }
            let Some((a, b)) = choose(bot, &session, balance, &mut rng) else {
                break;
            };
            session.play_swap(a, b, balance, &mut rng);
        }
        if session.outcome == LevelOutcome::Victory {
            tally.wins += 1;
            tally.moves_left.push(session.moves_left);
        }
        tally.stars[usize::from(session.earned_stars_with(&balance.session))] += 1;
    }
    tally.moves_left.sort_unstable();
    tally
}

/// What one boss fight cost and showed.
#[derive(Default)]
struct Fight {
    won: bool,
    moves: u32,
    ripostes: u32,
    phase2: bool,
}

/// Plays `session` to its end, casting Divine Fury as soon as it is ready.
fn play_out(
    session: &mut LevelSession,
    bot: Bot,
    casts: bool,
    balance: &BalanceConfig,
    rng: &mut StdRng,
) -> Fight {
    let mut fight = Fight::default();
    while session.outcome == LevelOutcome::InProgress && session.moves_left > 0 {
        if casts && session.can_trigger_fury() {
            cast_fury(session, balance, rng);
            if session.outcome != LevelOutcome::InProgress {
                break;
            }
        }
        session.tick_timer(bot.think_secs());
        if session.outcome != LevelOutcome::InProgress {
            break;
        }
        let Some((a, b)) = choose(bot, session, balance, rng) else {
            break;
        };
        session.play_swap(a, b, balance, rng);
        fight.moves += 1;
        if session
            .boss
            .as_ref()
            .is_some_and(|boss| !boss.last_riposte_cells.is_empty())
        {
            fight.ripostes += 1;
        }
    }
    fight.won = session.outcome == LevelOutcome::Victory;
    fight.phase2 = session
        .boss
        .as_ref()
        .is_some_and(|boss| boss.phase2_triggered);
    fight
}

fn share(count: usize, runs: u64) -> f64 {
    count as f64 * 100.0 / runs.max(1) as f64
}

fn median(values: impl Iterator<Item = u32>) -> u32 {
    let mut values: Vec<u32> = values.collect();
    values.sort_unstable();
    quantile(&values, 50)
}

/// Runs `job` once per patron, in parallel, keeping the order of `PatronGod::ALL`.
fn per_patron<T: Send>(job: impl Fn(PatronGod) -> T + Sync) -> Vec<T> {
    thread::scope(|scope| {
        let job = &job;
        let handles: Vec<_> = PatronGod::ALL
            .into_iter()
            .map(|god| scope.spawn(move || job(god)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("bot thread must not panic"))
            .collect()
    })
}

fn boss_fights(
    boss: &BossDef,
    profile: &Profile,
    patron: PatronGod,
    bot: Bot,
    casts: bool,
    balance: &BalanceConfig,
    runs: u64,
) -> Vec<Fight> {
    (0..runs)
        .map(|seed| {
            let mut rng = StdRng::seed_from_u64(seed);
            let mut session = LevelSession::start_boss_with(
                boss.clone(),
                None,
                profile.bonuses,
                patron,
                balance,
                &mut rng,
            );
            session.apply_session_tuning(&balance.session);
            session.set_fury_cost(balance.boss_fury_cost);
            play_out(&mut session, bot, casts, balance, &mut rng)
        })
        .collect()
}

fn print_patron_header(first: &str) {
    print!("{first:<20}");
    for god in PatronGod::ALL {
        print!(" {:>6}", format!("{god:?}"));
    }
}

fn boss_report(data: &GameDataBundle, runs: u64) {
    let balance = &data.balance;
    let wins = |fights: &[Fight]| share(fights.iter().filter(|f| f.won).count(), runs);
    for profile in [new_profile(data), veteran_profile(data)] {
        println!(
            "\nboss raids, profile {} ({runs} runs, mixed bot; the Thor detail counts the \
             moves of won fights, all ripostes and fights reaching phase 2)",
            profile.name
        );
        print_patron_header("boss");
        println!(
            " | {:>6} {:>6} | {:>5} {:>8} {:>6} {:>6}",
            "nofury", "hint", "moves", "ripostes", "phase2", "max_hp"
        );
        let mut totals = [0.0; PatronGod::ALL.len()];
        for boss in &data.bosses {
            let fights =
                per_patron(|god| boss_fights(boss, &profile, god, Bot::Mixed, true, balance, runs));
            let thor = &fights[0];
            let without = boss_fights(
                boss,
                &profile,
                PatronGod::Thor,
                Bot::Mixed,
                false,
                balance,
                runs,
            );
            let hint = boss_fights(
                boss,
                &profile,
                PatronGod::Thor,
                Bot::Hint,
                true,
                balance,
                runs,
            );
            print!("{:<20}", boss.id);
            for (total, patron_fights) in totals.iter_mut().zip(&fights) {
                *total += wins(patron_fights);
                print!(" {:>5.0}%", wins(patron_fights));
            }
            println!(
                " | {:>5.0}% {:>5.0}% | {:>5} {:>8} {:>5.0}% {:>6}",
                wins(&without),
                wins(&hint),
                median(thor.iter().filter(|f| f.won).map(|f| f.moves)),
                median(thor.iter().map(|f| f.ripostes)),
                share(thor.iter().filter(|f| f.phase2).count(), runs),
                boss.max_hp,
            );
        }
        print!("{:<20}", "average");
        for total in totals {
            print!(" {:>5.1}%", total / data.bosses.len().max(1) as f64);
        }
        println!();
    }
}

/// Bosses beaten by one Gauntlet run, chaining the stages as the game does.
fn gauntlet_run(
    data: &GameDataBundle,
    profile: &Profile,
    patron: PatronGod,
    rng: &mut StdRng,
) -> usize {
    let balance = &data.balance;
    let mut run = GauntletRun::new(&data.bosses);
    while let Some(boss) = run.current_boss_id().and_then(|id| data.boss_by_id(id)) {
        let mut session = LevelSession::start_gauntlet_stage(
            &run,
            boss,
            balance,
            None,
            profile.bonuses,
            patron,
            rng,
        );
        session.set_fury_cost(balance.boss_fury_cost);
        if !play_out(&mut session, Bot::Mixed, true, balance, rng).won {
            break;
        }
        run.advance_after_stage(
            session.moves_left,
            session.fury,
            session.overdrive_turns_left,
            session.score,
            ResourceBundle::default(),
        );
    }
    run.stages_cleared() as usize
}

fn gauntlet_report(data: &GameDataBundle, runs: u64) {
    for profile in [new_profile(data), veteran_profile(data)] {
        println!(
            "\ngauntlet, profile {} ({runs} runs, mixed bot): share of runs beating N bosses",
            profile.name
        );
        print_patron_header("bosses beaten");
        println!();
        let cleared = per_patron(|god| {
            (0..runs)
                .map(|seed| gauntlet_run(data, &profile, god, &mut StdRng::seed_from_u64(seed)))
                .collect::<Vec<usize>>()
        });
        for stages in 1..=data.bosses.len() {
            print!("{stages:<20}");
            for runs_of_god in &cleared {
                let reached = runs_of_god.iter().filter(|&&n| n >= stages).count();
                print!(" {:>5.0}%", share(reached, runs));
            }
            println!();
        }
    }
}

/// Wave an Expedition ends on, taking a random boon after every win and declining the oaths.
fn expedition_run(
    data: &GameDataBundle,
    profile: &Profile,
    patron: PatronGod,
    rng: &mut StdRng,
) -> u32 {
    let balance = &data.balance;
    let mut city = CityState::new(balance);
    let mut run = ExpeditionRun::new();
    while run.wave < MAX_EXPEDITION_WAVE {
        let mut session = LevelSession::start_expedition_wave_full(
            &run,
            balance,
            &data.bosses,
            None,
            profile.bonuses,
            patron,
            rng,
        );
        if !play_out(&mut session, Bot::Mixed, true, balance, rng).won {
            break;
        }
        run.roll_boon_choices_v2(&balance.expedition, rng);
        let boon = run.pending_boons[rng.gen_range(0..run.pending_boons.len())];
        run.apply_boon(boon, &mut city);
    }
    run.wave
}

fn expedition_report(data: &GameDataBundle, runs: u64) {
    for profile in [new_profile(data), veteran_profile(data)] {
        println!(
            "\nexpedition, profile {} ({runs} runs, mixed bot): wave reached and boss waves passed",
            profile.name
        );
        print_patron_header("");
        println!();
        let waves = per_patron(|god| {
            (0..runs)
                .map(|seed| expedition_run(data, &profile, god, &mut StdRng::seed_from_u64(seed)))
                .collect::<Vec<u32>>()
        });
        for percent in [25, 50, 75] {
            print!("{:<20}", format!("wave reached p{percent}"));
            for runs_of_god in &waves {
                let mut sorted = runs_of_god.clone();
                sorted.sort_unstable();
                print!(" {:>6}", quantile(&sorted, percent));
            }
            println!();
        }
        for boss_wave in [5, 10] {
            print!("{:<20}", format!("passed wave {boss_wave}"));
            for runs_of_god in &waves {
                let passed = runs_of_god.iter().filter(|&&w| w > boss_wave).count();
                print!(" {:>5.0}%", share(passed, runs));
            }
            println!();
        }
        println!("win rate of each wave, over the runs that reach it (runs)");
        for wave in FIRST_TABLED_WAVE..MAX_EXPEDITION_WAVE {
            print!("{:<20}", format!("wave {wave}"));
            for runs_of_god in &waves {
                let reached = runs_of_god.iter().filter(|&&w| w >= wave).count();
                let passed = runs_of_god.iter().filter(|&&w| w > wave).count();
                let rate = passed as f64 * 100.0 / reached.max(1) as f64;
                print!(" {rate:>5.0}% ({reached:>3})");
            }
            println!();
        }
    }
}

fn quantile(sorted: &[u32], percent: usize) -> u32 {
    sorted
        .get(sorted.len().saturating_sub(1) * percent / 100)
        .copied()
        .unwrap_or(0)
}

struct Row {
    line: String,
    wins: [f64; 5],
}

fn row(
    level: &LevelDef,
    profile: &Profile,
    casts: bool,
    balance: &BalanceConfig,
    runs: u64,
) -> Row {
    let pct = |n: u64, of: u64| n as f64 * 100.0 / of.max(1) as f64;
    let [casual, hint, mixed, planner] = [Bot::Casual, Bot::Hint, Bot::Mixed, Bot::Planner]
        .map(|bot| play(level, profile, bot, casts, balance, runs));
    let without = play(level, profile, Bot::Mixed, false, balance, runs);
    let wins = [&casual, &hint, &mixed, &planner, &without].map(|t| pct(t.wins, runs));
    let line = format!(
        "{:<16}{:>6}{:>6} | {:>5.0}% {:>5.0}% {:>5.0}% {:>5.0}% {:>5.0}% | {:>3} {:>3} {:>3} | {:>4.0}% {:>4.0}% {:>4.0}% | {:>5.0}%",
        level.id,
        level.max_moves,
        level
            .time_limit_seconds
            .map_or_else(|| "-".to_string(), |s| s.to_string()),
        wins[0],
        wins[1],
        wins[2],
        wins[3],
        wins[4],
        quantile(&mixed.moves_left, 25),
        quantile(&mixed.moves_left, 50),
        quantile(&mixed.moves_left, 75),
        pct(mixed.stars[1], mixed.wins),
        pct(mixed.stars[2], mixed.wins),
        pct(mixed.stars[3], mixed.wins),
        pct(mixed.timeouts, runs),
    );
    Row { line, wins }
}

fn voyage_goal(realm: usize, stage: usize) -> u64 {
    if realm == 0 && stage == 0 {
        return VOYAGE_FIRST_GOAL;
    }
    VOYAGE_GOALS[stage % VOYAGE_GOALS.len()]
        .saturating_sub(realm as u64 * VOYAGE_GOAL_REALM_STEP)
        .max(VOYAGE_GOAL_FLOOR)
}

fn voyage_row(
    stage: &VoyageStageDef,
    goal: u64,
    profile: &Profile,
    data: &GameDataBundle,
    runs: u64,
) -> String {
    let balance = &data.balance;
    let [with_fury, without] = [true, false].map(|fury| {
        simulate(Bot::Mixed, fury, balance, runs, |rng| {
            LevelSession::start_voyage(
                stage,
                &data.bosses,
                balance,
                None,
                profile.bonuses,
                profile.patron,
                rng,
            )
            .expect("bundled stages must start")
        })
    });
    let pct = |n: u64, of: u64| n as f64 * 100.0 / of.max(1) as f64;
    format!(
        "{:<22}{:<8}{:>6}{:>6} | {:>4}% {:>5.0}% {:>7.0}% | {:>3} {:>3} {:>3} | {:>4.0}% {:>4.0}% {:>4.0}% | {:>4.0}%",
        stage.id,
        profile.name,
        stage.moves,
        stage
            .time_limit_seconds
            .map_or_else(|| "-".to_string(), |s| s.to_string()),
        goal,
        pct(with_fury.wins, runs),
        pct(without.wins, runs),
        quantile(&with_fury.moves_left, 25),
        quantile(&with_fury.moves_left, 50),
        quantile(&with_fury.moves_left, 75),
        pct(with_fury.stars[1], with_fury.wins),
        pct(with_fury.stars[2], with_fury.wins),
        pct(with_fury.stars[3], with_fury.wins),
        pct(with_fury.timeouts, runs),
    )
}

fn voyage_report(data: &GameDataBundle, filter: &str, runs: u64) {
    let new = new_profile(data);
    let veteran = veteran_profile(data);
    println!("voyage, mixed bot ({runs} runs)");
    println!(
        "{:<22}{:<8}{:>6}{:>6} | {:>5} {:>6} {:>8} | {:>11} | {:>17} | {:>5}",
        "stage",
        "profile",
        "moves",
        "time",
        "goal",
        "mixed",
        "no fury",
        "left 25/50/75",
        "stars 1/2/3",
        "late"
    );
    let rows: Vec<String> = thread::scope(|scope| {
        let handles: Vec<_> = data
            .voyage
            .iter()
            .enumerate()
            .flat_map(|(realm_index, realm)| {
                realm
                    .stages
                    .iter()
                    .enumerate()
                    .map(move |(stage_index, stage)| (realm_index, stage_index, stage))
            })
            .filter(|(_, _, stage)| stage.id.contains(filter))
            .map(|(realm_index, stage_index, stage)| {
                let profile = if realm_index < VOYAGE_FIRST_VETERAN_REALM {
                    &new
                } else {
                    &veteran
                };
                let goal = voyage_goal(realm_index, stage_index);
                scope.spawn(move || voyage_row(stage, goal, profile, data, runs))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("bot thread must not panic"))
            .collect()
    });
    for line in rows {
        println!("{line}");
    }
}

/// A player of the endless reports.
#[derive(Clone, Copy)]
enum Runner {
    Random,
    Standard(Bot),
    Visible,
    /// Plays as the bot until Bronze, then as fast and as badly as it can.
    Waster(Bot),
}

impl Runner {
    const fn name(self) -> &'static str {
        match self {
            Runner::Random => "random",
            Runner::Standard(Bot::Casual) => "casual",
            Runner::Standard(Bot::Hint) => "hint low",
            Runner::Standard(Bot::Mixed) => "mixed",
            Runner::Standard(Bot::Planner) => "planner",
            Runner::Visible => "visible",
            Runner::Waster(Bot::Hint) => "waste (hint)",
            Runner::Waster(_) => "waste (mixed)",
        }
    }

    const fn think_secs(self) -> f32 {
        match self {
            Runner::Random => SLOW_THINK_SECS,
            Runner::Standard(bot) | Runner::Waster(bot) => bot.think_secs(),
            Runner::Visible => QUICK_THINK_SECS,
        }
    }
}

const SURVIVAL_RUNNERS: [Runner; 8] = [
    Runner::Random,
    Runner::Standard(Bot::Casual),
    Runner::Standard(Bot::Mixed),
    Runner::Standard(Bot::Hint),
    Runner::Standard(Bot::Planner),
    Runner::Visible,
    Runner::Waster(Bot::Mixed),
    Runner::Waster(Bot::Hint),
];

/// Lets the loose runes of an endless board fall, without refilling: such a board has no
/// obstacle and no portal.
fn settle(board: &mut Board) {
    for col in 0..board.cols() {
        let mut write = board.rows();
        for row in (0..board.rows()).rev() {
            let from = CellPos { col, row };
            let Some(cell) = board.get(from).copied().filter(|c| c.has_movable_piece()) else {
                continue;
            };
            write -= 1;
            if write != row {
                if let Some(target) = board.get_mut(CellPos { col, row: write }) {
                    *target = cell;
                }
                if let Some(source) = board.get_mut(from) {
                    source.rune = None;
                    source.booster = Booster::None;
                }
            }
        }
    }
}

/// Cascade depth and runes cleared that a swap shows before anything new falls in.
fn visible_cascade(board: &Board, a: CellPos, b: CellPos, balance: &BalanceConfig) -> (u32, usize) {
    let mut after = board.clone();
    let mut next = after.begin_swap_step(a, b);
    let (mut combo, mut cleared) = (0, 0);
    while let Some(step) = next {
        combo += 1;
        cleared += step.cells.len();
        after.commit_clear_step(&step, combo, balance);
        settle(&mut after);
        next = after.prepare_cascade_step();
    }
    (combo, cleared)
}

/// The deepest visible cascade, then the hint's swap, then the most runes, then the lowest row.
fn visible_move(session: &LevelSession, balance: &BalanceConfig) -> Option<(CellPos, CellPos)> {
    let hint = session.best_hint_move(balance);
    valid_swaps(session).into_iter().max_by_key(|&(a, b)| {
        let (combo, cleared) = visible_cascade(&session.board, a, b, balance);
        (combo, hint == Some((a, b)), cleared, b.row)
    })
}

/// What one run of an endless report cost and brought.
#[derive(Default, Clone, Copy)]
struct Run {
    swaps: u32,
    secs: f32,
    score: u32,
    pay: u64,
    glory: u32,
    promised: u32,
    kept: u32,
    opening_promised: u32,
    opening_kept: u32,
    full_gauge: bool,
}

/// Resolves a turn, adding the time its animations take. Returns the moves given back and the
/// moves its cascade promised.
fn resolve(
    session: &mut LevelSession,
    mut turn: Turn,
    first: Option<TurnStep>,
    balance: &BalanceConfig,
    rng: &mut StdRng,
    secs: &mut f32,
) -> (u32, u32) {
    let mut step = first.or_else(|| turn.advance(session, balance, rng));
    let mut kept = 0;
    while let Some(current) = step {
        match current {
            TurnStep::ClearPending(preview) => {
                let mut clear = balance.clear_anim_seconds;
                if !preview.prepared.converted_boosters.is_empty() {
                    clear += CONVERSION_CHARGE_SECS;
                } else if !preview.fired_boosters.is_empty() {
                    clear *= BOOSTER_CLEAR_FACTOR;
                }
                *secs += clear;
            }
            TurnStep::Cleared(_) | TurnStep::RelicsDropped(_) => *secs += balance.fall_anim_seconds,
            TurnStep::Ended(end) => kept = end.moves_back,
        }
        step = turn.advance(session, balance, rng);
    }
    let per_step = session
        .endless
        .map_or(0, |run| run.tuning.moves_per_cascade_step);
    (kept, per_step * turn.combo().saturating_sub(1))
}

fn endless_run(
    runner: Runner,
    casts: bool,
    balance: &BalanceConfig,
    seed: u64,
    start: impl Fn(&mut StdRng) -> LevelSession,
) -> Run {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut session = start(&mut rng);
    let mut run = Run::default();
    while session.outcome == LevelOutcome::InProgress && session.moves_left > 0 {
        let wasting =
            matches!(runner, Runner::Waster(_)) && session.score >= balance.survival.bronze_score;
        if casts && !wasting && session.can_trigger_fury() {
            if let Some((turn, first)) = session
                .trigger_fury(&balance.session, &mut rng)
                .and_then(|cast| cast.turn)
            {
                let (kept, promised) = resolve(
                    &mut session,
                    turn,
                    Some(first),
                    balance,
                    &mut rng,
                    &mut run.secs,
                );
                run.kept += kept;
                run.promised += promised;
            }
            continue;
        }
        let think = if wasting {
            WASTE_THINK_SECS
        } else {
            runner.think_secs()
        };
        run.secs += think;
        session.tick_timer(think);
        if session.outcome != LevelOutcome::InProgress {
            break;
        }
        let swap = match runner {
            _ if wasting => valid_swaps(&session).first().copied(),
            Runner::Random => random_or(&session, 1.0, &mut rng, || None),
            Runner::Standard(bot) | Runner::Waster(bot) => choose(bot, &session, balance, &mut rng),
            Runner::Visible => visible_move(&session, balance),
        };
        let Some((turn, first)) = swap.and_then(|(a, b)| session.begin_swap(a, b).ok()) else {
            break;
        };
        run.secs += balance.swap_anim_seconds;
        run.swaps += 1;
        let (kept, promised) = resolve(
            &mut session,
            turn,
            Some(first),
            balance,
            &mut rng,
            &mut run.secs,
        );
        run.kept += kept;
        run.promised += promised;
        if run.swaps <= OPENING_SWAPS {
            run.opening_kept += kept;
            run.opening_promised += promised;
        }
    }
    run.full_gauge = session.fury >= session.fury_max;
    if session.outcome == LevelOutcome::Victory {
        session.detonate_bonus_boosters(balance, &mut rng, VICTORY_SKIP_MAX_DETONATIONS);
    }
    let pay = session.earned_rewards(balance);
    run.pay = [pay.wood, pay.stone, pay.gold, pay.mead]
        .into_iter()
        .map(u64::from)
        .sum();
    run.score = session.score;
    if session.outcome == LevelOutcome::Victory {
        run.glory = BlitzMedal::from_score(session.score, &session.blitz_tuning)
            .glory_reward(&session.blitz_tuning);
    }
    run
}

fn endless_runs(
    runner: Runner,
    casts: bool,
    balance: &BalanceConfig,
    runs: u64,
    start: impl Fn(&mut StdRng) -> LevelSession,
) -> Vec<Run> {
    (0..runs)
        .map(|seed| endless_run(runner, casts, balance, seed, &start))
        .collect()
}

fn sorted(runs: &[Run], value: impl Fn(&Run) -> u32) -> Vec<u32> {
    let mut values: Vec<u32> = runs.iter().map(value).collect();
    values.sort_unstable();
    values
}

fn percent_of(part: u32, whole: u32) -> f64 {
    f64::from(part) * 100.0 / f64::from(whole.max(1))
}

/// Resources per hour, a run lasting at least the time its Endurance takes to come back.
fn pay_per_hour(runs: &[Run], balance: &BalanceConfig) -> f64 {
    let refill = balance.energy_cost_per_level as f64 * balance.energy_regen_seconds as f64;
    let pay: u64 = runs.iter().map(|r| r.pay).sum();
    let secs: f64 = runs.iter().map(|r| f64::from(r.secs).max(refill)).sum();
    pay as f64 * 3_600.0 / secs.max(1.0)
}

fn medal_shares(runs: &[Run], balance: &BalanceConfig) -> [f64; 4] {
    let survival = &balance.survival;
    [
        survival.bronze_score,
        survival.silver_score,
        survival.gold_score,
        survival.valkyrie_score,
    ]
    .map(|target| {
        share(
            runs.iter().filter(|r| r.score >= target).count(),
            runs.len() as u64,
        )
    })
}

fn mean(runs: &[Run], value: impl Fn(&Run) -> f64) -> f64 {
    runs.iter().map(value).sum::<f64>() / runs.len().max(1) as f64
}

fn survival_line(label: &str, patron: &str, runs: &[Run], balance: &BalanceConfig) {
    let swaps = sorted(runs, |r| r.swaps);
    let millis = sorted(runs, |r| (r.secs * 1_000.0) as u32);
    let scores = sorted(runs, |r| r.score);
    let minutes = |p| f64::from(quantile(&millis, p)) / 60_000.0;
    let sum = |value: fn(&Run) -> u32| runs.iter().map(value).sum::<u32>();
    let [bronze, silver, gold, valkyrie] = medal_shares(runs, balance);
    println!(
        "{label:<14}{patron:<6}| {:>3} {:>3} {:>3} {:>3} | {:>4.1} {:>4.1} {:>4.1} | {:>6} {:>6} {:>6} {:>6} {:>6} | \
         {bronze:>3.0} {silver:>3.0} {gold:>3.0} {valkyrie:>3.0} | {:>3.0}% {:>3.0}% {:>3.0}% | {:>4.0} {:>3.0} {:>6.0}",
        quantile(&swaps, 10),
        quantile(&swaps, 50),
        quantile(&swaps, 90),
        quantile(&swaps, 100),
        minutes(10),
        minutes(50),
        minutes(90),
        quantile(&scores, 10),
        quantile(&scores, 25),
        quantile(&scores, 50),
        quantile(&scores, 75),
        quantile(&scores, 90),
        percent_of(sum(|r| r.promised - r.kept), sum(|r| r.promised)),
        percent_of(sum(|r| r.opening_kept), sum(|r| r.opening_promised)),
        share(runs.iter().filter(|r| r.full_gauge).count(), runs.len() as u64),
        mean(runs, |r| r.pay as f64),
        mean(runs, |r| f64::from(r.glory)),
        pay_per_hour(runs, balance),
    );
}

fn survival_report(data: &GameDataBundle, patron: Option<PatronGod>, casts: bool, runs: u64) {
    let balance = &data.balance;
    let tuning = balance.survival;
    let gods: Vec<PatronGod> = PatronGod::ALL
        .into_iter()
        .filter(|&god| patron.is_none_or(|asked| asked == god))
        .collect();
    let runners = &SURVIVAL_RUNNERS;
    // One thread per bot and patron, each playing Survival then Blitz.
    let results: Vec<Vec<(Vec<Run>, Vec<Run>)>> = thread::scope(|scope| {
        let handles: Vec<Vec<_>> = runners
            .iter()
            .map(|&runner| {
                gods.iter()
                    .map(|&god| {
                        scope.spawn(move || {
                            let survival = endless_runs(runner, casts, balance, runs, |rng| {
                                LevelSession::start_endless(
                                    EndlessMode::Survival,
                                    god,
                                    CityBonuses::default(),
                                    balance,
                                    rng,
                                )
                            });
                            let blitz = if matches!(runner, Runner::Waster(_)) {
                                Vec::new()
                            } else {
                                endless_runs(runner, casts, balance, runs, |rng| {
                                    LevelSession::start_valhalla_blitz_with(
                                        None,
                                        CityBonuses::default(),
                                        god,
                                        balance,
                                        rng,
                                    )
                                })
                            };
                            (survival, blitz)
                        })
                    })
                    .collect()
            })
            .collect();
        handles
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|h| h.join().expect("bot thread must not panic"))
                    .collect()
            })
            .collect()
    });

    println!(
        "survival: {} moves of {}, maximum -1 every {} swaps, +{} per cascade step, medals \
         {}/{}/{}/{} ({runs} runs per bot and patron, fury {})",
        tuning.start_moves,
        tuning.start_max,
        tuning.moves_per_max_loss,
        tuning.moves_per_cascade_step,
        tuning.bronze_score,
        tuning.silver_score,
        tuning.gold_score,
        tuning.valkyrie_score,
        if casts { "cast" } else { "never cast" }
    );
    println!(
        "{:<20}| {:<15} | {:<14} | {:<34} | {:<15} | {:<14} | pay, glory, per hour",
        "bot and patron",
        "swaps 10/50/90/max",
        "min 10/50/90",
        "score 10/25/50/75/90",
        "B/S/G/V %",
        "cut, open, fury"
    );
    let all = |row: &[(Vec<Run>, Vec<Run>)]| -> Vec<Run> {
        row.iter().flat_map(|(s, _)| s.iter().copied()).collect()
    };
    for (&runner, row) in runners.iter().zip(&results) {
        for (god, (survival, _)) in gods.iter().zip(row) {
            survival_line(runner.name(), &format!("{god:?}"), survival, balance);
        }
        survival_line(runner.name(), "all", &all(row), balance);
    }

    println!("\nblitz, same bots (all patrons): median score, pay, glory, minutes, per hour");
    for (&runner, row) in runners.iter().zip(&results) {
        let blitz: Vec<Run> = row.iter().flat_map(|(_, b)| b.iter().copied()).collect();
        if blitz.is_empty() {
            continue;
        }
        println!(
            "{:<14}| {:>6} {:>5.0} {:>3.0} {:>4.1} {:>6.0}",
            runner.name(),
            quantile(&sorted(&blitz, |r| r.score), 50),
            mean(&blitz, |r| r.pay as f64),
            mean(&blitz, |r| f64::from(r.glory)),
            mean(&blitz, |r| f64::from(r.secs)) / 60.0,
            pay_per_hour(&blitz, balance),
        );
    }

    println!("\nchecks (all patrons unless said)");
    let find = |name: &str| {
        let index = runners
            .iter()
            .position(|r| r.name() == name)
            .expect("a listed bot");
        all(&results[index])
    };
    let median_swaps = |name: &str| quantile(&sorted(&find(name), |r| r.swaps), 50);
    let longest = results
        .iter()
        .flat_map(|row| all(row))
        .map(|r| r.swaps)
        .max()
        .unwrap_or(0);
    println!(
        "1 longest run {longest} swaps, bound {}",
        tuning.swap_bound()
    );
    let mixed = find("mixed");
    println!(
        "2 mixed median {:.1} min",
        f64::from(quantile(&sorted(&mixed, |r| (r.secs * 1_000.0) as u32), 50)) / 60_000.0
    );
    println!(
        "3 opening gains kept, mixed {:.0}%",
        percent_of(
            mixed.iter().map(|r| r.opening_kept).sum(),
            mixed.iter().map(|r| r.opening_promised).sum()
        )
    );
    println!(
        "4 hint low / random median swaps {:.2}",
        f64::from(median_swaps("hint low")) / f64::from(median_swaps("random").max(1))
    );
    println!(
        "5 visible / mixed median swaps {:.2}",
        f64::from(median_swaps("visible")) / f64::from(median_swaps("mixed").max(1))
    );
    print!("6 highest / lowest patron median score:");
    for (&runner, row) in runners.iter().zip(&results) {
        let medians: Vec<u32> = row
            .iter()
            .map(|(s, _)| quantile(&sorted(s, |r| r.score), 50))
            .collect();
        let high = medians.iter().max().copied().unwrap_or(0);
        let low = medians.iter().min().copied().unwrap_or(0).max(1);
        print!(
            " {} {:.2};",
            runner.name(),
            f64::from(high) / f64::from(low)
        );
    }
    println!();
    let [b, s, g, v] = medal_shares(&mixed, balance);
    let half = quantile(&sorted(&mixed, |r| r.score), 50) / 2;
    println!(
        "7 mixed medals {b:.0}/{s:.0}/{g:.0}/{v:.0}%, half its median score {half}, visible \
         Valkyrie {:.0}%",
        medal_shares(&find("visible"), balance)[3]
    );
    println!("8 per patron: survival pay per run, per hour, blitz per hour, ratio");
    for (&runner, row) in runners.iter().zip(&results) {
        for (god, (survival, blitz)) in gods.iter().zip(row) {
            if blitz.is_empty() {
                continue;
            }
            let (run_hour, blitz_hour) = (
                pay_per_hour(survival, balance),
                pay_per_hour(blitz, balance),
            );
            println!(
                "  {:<10}{:<6}{:>6.0} {:>7.0} {:>7.0} {:>5.2}  (blitz {:.1} min)",
                runner.name(),
                format!("{god:?}"),
                mean(survival, |r| r.pay as f64),
                run_hour,
                blitz_hour,
                run_hour / blitz_hour.max(1.0),
                mean(blitz, |r| f64::from(r.secs)) / 60.0,
            );
        }
    }
    print!("8 highest survival / blitz pay per hour over patrons:");
    for (&runner, row) in runners.iter().zip(&results) {
        let worst = row
            .iter()
            .filter(|(_, blitz)| !blitz.is_empty())
            .map(|(s, blitz)| pay_per_hour(s, balance) / pay_per_hour(blitz, balance).max(1.0))
            .fold(0.0, f64::max);
        if worst > 0.0 {
            print!(" {} {worst:.2};", runner.name());
        }
    }
    println!();
    for (waste, base) in [("waste (mixed)", "mixed"), ("waste (hint)", "hint low")] {
        println!(
            "8 per hour, {waste} {:.0} against {base} to the end {:.0}",
            pay_per_hour(&find(waste), balance),
            pay_per_hour(&find(base), balance)
        );
    }
}

fn main() {
    let mut positional = Vec::new();
    let mut casts = true;
    let mut bosses = false;
    let mut gauntlet = false;
    let mut expedition = false;
    let mut survival = false;
    let mut patron = None;
    let mut raw = std::env::args().skip(1);
    while let Some(arg) = raw.next() {
        match arg.as_str() {
            "--no-fury" => casts = false,
            "--bosses" => bosses = true,
            "--gauntlet" => gauntlet = true,
            "--expedition" => expedition = true,
            "--survival" => survival = true,
            "--patron" => {
                let name = raw.next().unwrap_or_default();
                patron = Some(parse_patron(&name).expect("patron is thor, freya, loki or odin"));
            }
            _ => positional.push(arg),
        }
    }
    let mut args = positional.into_iter();
    let asked: Option<u64> = args.next().and_then(|a| a.parse().ok());
    let runs = asked.unwrap_or(DEFAULT_RUNS);
    let filter = args.next().unwrap_or_default();
    let data = GameDataBundle::load_bundled(Language::En).expect("bundled data must load");
    if survival {
        let runs = asked.unwrap_or(DEFAULT_SURVIVAL_RUNS).max(1);
        survival_report(&data, patron, casts, runs);
        return;
    }
    if filter.starts_with("voyage") {
        voyage_report(&data, &filter, runs);
        return;
    }
    if bosses {
        boss_report(&data, runs);
    }
    if gauntlet {
        gauntlet_report(&data, runs);
    }
    if expedition {
        expedition_report(&data, runs);
    }
    if bosses || gauntlet || expedition {
        return;
    }
    let balance = &data.balance;
    let levels: Vec<&LevelDef> = data
        .levels
        .iter()
        .filter(|l| l.id.contains(&filter))
        .collect();

    for mut profile in [new_profile(&data), veteran_profile(&data)] {
        profile.patron = patron.unwrap_or(profile.patron);
        println!(
            "\nprofile {} ({runs} runs, patron {:?}, fury {})",
            profile.name,
            profile.patron,
            if casts { "cast" } else { "never cast" }
        );
        println!(
            "{:<16}{:>6}{:>6} | {:>6} {:>6} {:>6} {:>6} {:>6} | {:>11} | {:>17} | {:>6}",
            "level",
            "moves",
            "time",
            "casual",
            "hint",
            "mixed",
            "plan",
            "nofury",
            "left 25/50/75",
            "stars 1/2/3",
            "late"
        );
        let rows: Vec<Row> = thread::scope(|scope| {
            let profile = &profile;
            let handles: Vec<_> = levels
                .iter()
                .map(|&level| scope.spawn(move || row(level, profile, casts, balance, runs)))
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("bot thread must not panic"))
                .collect()
        });
        for row in &rows {
            println!("{}", row.line);
        }
        let mean =
            |i: usize| rows.iter().map(|r| r.wins[i]).sum::<f64>() / rows.len().max(1) as f64;
        println!(
            "{:<28} | {:>5.1}% {:>5.1}% {:>5.1}% {:>5.1}% {:>5.1}%",
            "average",
            mean(0),
            mean(1),
            mean(2),
            mean(3),
            mean(4)
        );
    }
}
