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

//! Objective-aware move hint: previews the first clear of every valid swap and ranks it by what
//! it brings to the unfinished objectives. Refill runes and cascades are luck and are ignored.

use crate::balance::{add_pct_u32, BalanceConfig};
use crate::board::{Board, Booster, CellPos, MatchStepOutcome, RuneType};
use crate::level::{LevelSession, Objective};
use crate::retention::{weekly_medal_for_score, WEEKLY_GOLD_MEDAL, WEEKLY_MEDAL_THRESHOLDS};

/// Depth of the only clear the preview resolves.
const PREVIEW_COMBO_DEPTH: u32 = 1;

/// Value of one wanted rune.
const RUNE_VALUE: i64 = 100;
/// Value of one ice cell fully cleared.
const ICE_CELL_VALUE: i64 = 170;
/// Value of one ice layer removed from a cell that stays frozen.
const ICE_LAYER_VALUE: i64 = 100;
/// Value of one relic leaving the board.
const RELIC_DROP_VALUE: i64 = 700;
/// Value of one row gained by a relic towards its exit.
const RELIC_STEP_VALUE: i64 = 180;
/// Score points worth one unit of value.
const SCORE_POINTS_PER_VALUE: i64 = 10;
/// Value of one tile cleared during a boss fight.
const BOSS_TILE_VALUE: i64 = 60;
/// Value of one obstacle broken during a boss fight.
const BOSS_OBSTACLE_VALUE: i64 = 110;
const LINE_BOOSTER_VALUE: i64 = 150;
const BOMB_BOOSTER_VALUE: i64 = 200;
const BIFROST_BOOSTER_VALUE: i64 = 280;
/// Value of one hit on a crate, chain or fog tile standing next to an objective.
const OBSTACLE_HIT_VALUE: i64 = 45;
/// Value of one hit on a crate or chain that blocks the way of a relic.
const RELIC_BLOCKER_VALUE: i64 = 150;
/// Cost of each cursed rune left to fire at the end of this turn.
const CURSE_PENALTY: i64 = 260;
/// Cost of letting the frost spread on a frost level.
const FROST_PENALTY: i64 = 60;

/// What the unfinished objectives still need.
#[derive(Default)]
struct Needs {
    ice: u32,
    relics: u32,
    score: u32,
    runes: Vec<(RuneType, u32)>,
}

impl Needs {
    fn of(session: &LevelSession) -> Self {
        let mut needs = Self::default();
        for progress in &session.objectives {
            let left = progress.target.saturating_sub(progress.done);
            if left == 0 {
                continue;
            }
            match progress.objective {
                Objective::ClearIce { .. } => needs.ice = needs.ice.saturating_add(left),
                Objective::DropRelics { .. } => needs.relics = needs.relics.saturating_add(left),
                Objective::ReachScore { .. } => needs.score = needs.score.saturating_add(left),
                Objective::CollectRune { rune, .. } => needs.runes.push((rune, left)),
            }
        }
        // The weekly objective stops at Bronze; the run plays on for the next medal.
        if session.is_weekly_challenge() {
            let medal = weekly_medal_for_score(session.score).min(WEEKLY_GOLD_MEDAL - 1);
            needs.score = WEEKLY_MEDAL_THRESHOLDS[usize::from(medal)].saturating_sub(session.score);
        }
        // A Survival run plays on for its record past the Valkyrie score.
        if session.is_survival() {
            needs.score = u32::MAX;
        }
        needs
    }
}

#[derive(Clone, Copy)]
struct Rating {
    gain: i64,
    penalty: i64,
}

impl Rating {
    fn value(self) -> i64 {
        self.gain - self.penalty
    }
}

/// Best swap of the session, ties going to the first cell in row order. In Survival they go to
/// the lowest row instead, where a match moves the most runes.
pub(crate) fn best_move(
    session: &LevelSession,
    balance: &BalanceConfig,
) -> Option<(CellPos, CellPos)> {
    let board = &session.board;
    let needs = Needs::of(session);
    let lowest_wins = session.is_survival();
    let mut best: Option<(Rating, (CellPos, CellPos))> = None;
    let mut any_gain = false;
    let mut penalties: Option<(i64, i64)> = None;

    for row in 0..board.rows() {
        for col in 0..board.cols() {
            let a = CellPos::new(col, row);
            for b in [CellPos::new(col + 1, row), CellPos::new(col, row + 1)] {
                let Some(rating) = rate(session, balance, &needs, a, b) else {
                    continue;
                };
                any_gain |= rating.gain > 0;
                let (low, high) = penalties.unwrap_or((rating.penalty, rating.penalty));
                penalties = Some((low.min(rating.penalty), high.max(rating.penalty)));
                // `b` is right of or below `a`, so its row is the lowest one the swap touches.
                if best.is_none_or(|(current, (_, held))| {
                    rating.value() > current.value()
                        || (lowest_wins && rating.value() == current.value() && b.row > held.row)
                }) {
                    best = Some((rating, (a, b)));
                }
            }
        }
    }

    let penalties_differ = penalties.is_some_and(|(low, high)| low != high);
    if any_gain || penalties_differ {
        best.map(|(_, swap)| swap)
    } else {
        board.find_best_hint_move()
    }
}

/// Rates one swap, or `None` when the board would reject it.
fn rate(
    session: &LevelSession,
    balance: &BalanceConfig,
    needs: &Needs,
    a: CellPos,
    b: CellPos,
) -> Option<Rating> {
    let before = &session.board;
    if !before.can_initiate_swap(a, b) {
        return None;
    }
    let mut after = before.clone();
    let prepared = after.begin_swap_step(a, b)?;
    let mut outcome = after.commit_clear_step(&prepared, PREVIEW_COMBO_DEPTH, balance);
    let damage = obstacle_value(before, &after, needs);
    loop {
        after.apply_gravity_without_refill();
        let dropped = after.collect_bottom_relics(balance);
        if dropped.relics_dropped == 0 {
            break;
        }
        outcome.merge(&dropped);
    }

    let mut gain = damage;
    gain += objective_value(session, needs, before, &after, &outcome);
    gain += prepared
        .spawned_boosters
        .iter()
        .map(|&(_, _, booster)| match booster {
            Booster::LineHorizontal | Booster::LineVertical => LINE_BOOSTER_VALUE,
            Booster::Bomb => BOMB_BOOSTER_VALUE,
            Booster::BifrostShard => BIFROST_BOOSTER_VALUE,
            Booster::None => 0,
        })
        .sum::<i64>();

    let mut penalty = 0;
    for pos in cells(&after) {
        if after.get(pos).is_some_and(|cell| cell.curse_turns == 1) {
            penalty += CURSE_PENALTY;
        }
    }
    if session.level.frost_spread
        && needs.ice > 0
        && outcome.ice_broken == 0
        && session.overdrive_turns_left == 0
    {
        penalty += FROST_PENALTY;
    }
    Some(Rating { gain, penalty })
}

fn objective_value(
    session: &LevelSession,
    needs: &Needs,
    before: &Board,
    after: &Board,
    outcome: &MatchStepOutcome,
) -> i64 {
    let mut value = 0;
    if needs.ice > 0 {
        let broken = outcome.ice_broken.min(needs.ice);
        let layers = ice_layers(before).saturating_sub(ice_layers(after));
        let partial = layers
            .saturating_sub(outcome.ice_broken)
            .min(needs.ice - broken);
        value += i64::from(broken) * ICE_CELL_VALUE + i64::from(partial) * ICE_LAYER_VALUE;
    }
    for &(rune, left) in &needs.runes {
        let cleared = outcome.cleared_runes.get(&rune).copied().unwrap_or(0);
        value += i64::from(cleared.min(left)) * RUNE_VALUE;
    }
    if needs.relics > 0 {
        let rows = i64::from(relic_distance(before)) - i64::from(relic_distance(after));
        value += i64::from(outcome.relics_dropped.min(needs.relics)) * RELIC_DROP_VALUE;
        value += rows * RELIC_STEP_VALUE;
    }
    if let Some(boss) = &session.boss {
        let weakness = boss.active_weakness();
        for (&rune, &count) in &outcome.cleared_runes {
            let multiplier = if rune == weakness {
                i64::from(boss.tuning.weakness_multiplier)
            } else {
                1
            };
            value += i64::from(count) * BOSS_TILE_VALUE * multiplier;
        }
        let obstacles = outcome.ice_broken + outcome.chains_broken + outcome.crates_broken;
        value += i64::from(obstacles) * BOSS_OBSTACLE_VALUE;
    } else if needs.score > 0 {
        let scored = add_pct_u32(outcome.score_gained, session.score_bonus_pct).min(needs.score);
        value += i64::from(scored) / SCORE_POINTS_PER_VALUE;
    }
    value
}

/// Value of the hits dealt to crates, chains and fog that stand in the way of an objective.
fn obstacle_value(before: &Board, after: &Board, needs: &Needs) -> i64 {
    let mut value = 0;
    for pos in cells(before) {
        let (Some(old), Some(new)) = (before.get(pos), after.get(pos)) else {
            continue;
        };
        let hits = i64::from(old.crate_layers.saturating_sub(new.crate_layers))
            + i64::from(old.chained && !new.chained)
            + i64::from(old.fog && !new.fog);
        if hits == 0 {
            continue;
        }
        if needs.relics > 0 && blocks_relic(before, pos) {
            value += hits * RELIC_BLOCKER_VALUE;
        } else if !needs.runes.is_empty() || (needs.ice > 0 && near_ice(before, pos)) {
            value += hits * OBSTACLE_HIT_VALUE;
        }
    }
    value
}

fn cells(board: &Board) -> impl Iterator<Item = CellPos> {
    let cols = board.cols();
    (0..board.rows()).flat_map(move |row| (0..cols).map(move |col| CellPos::new(col, row)))
}

fn ice_layers(board: &Board) -> u32 {
    cells(board)
        .filter_map(|pos| board.get(pos))
        .map(|cell| u32::from(cell.ice_layers))
        .sum()
}

/// Sum over all relics of the playable rows left under them.
fn relic_distance(board: &Board) -> u32 {
    cells(board)
        .filter(|&pos| board.get(pos).is_some_and(|cell| cell.relic))
        .map(|pos| {
            (pos.row + 1..board.rows())
                .filter(|&row| {
                    board
                        .get(CellPos::new(pos.col, row))
                        .is_some_and(|cell| !cell.blocked)
                })
                .count() as u32
        })
        .sum()
}

fn blocks_relic(board: &Board, pos: CellPos) -> bool {
    (0..pos.row).any(|row| {
        board
            .get(CellPos::new(pos.col, row))
            .is_some_and(|cell| cell.relic)
    })
}

fn near_ice(board: &Board, pos: CellPos) -> bool {
    [
        Some(pos),
        pos.col.checked_sub(1).map(|c| CellPos::new(c, pos.row)),
        Some(CellPos::new(pos.col + 1, pos.row)),
        pos.row.checked_sub(1).map(|r| CellPos::new(pos.col, r)),
        Some(CellPos::new(pos.col, pos.row + 1)),
    ]
    .into_iter()
    .flatten()
    .any(|p| board.get(p).is_some_and(|cell| cell.ice_layers > 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::LevelDef;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    #[test]
    fn weekly_score_need_follows_the_next_medal() {
        let mut session = LevelSession::start_full(
            LevelDef::weekly_challenge(1),
            Default::default(),
            Default::default(),
            Default::default(),
            None,
            &mut StdRng::seed_from_u64(1),
        );
        let [bronze, silver, gold, _] = WEEKLY_MEDAL_THRESHOLDS;
        for (score, next) in [(0, bronze), (bronze + 10, silver), (silver, gold)] {
            session.score = score;
            assert_eq!(Needs::of(&session).score, next - score);
        }
    }
}
