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

//! The two endless modes, Calm Sea and Survival: their rules, sessions and saved boards.
//!
//! Each mode is one 8x8 board of 6 runes with no obstacle, kept in the village until it is
//! resumed. Start one with [`LevelSession::start_endless`], keep it with
//! [`SavedBoard::from_session`] and bring it back with [`SavedBoard::restore`].
//!
//! Only the chosen patron counts on these boards. A caller must not apply an amulet, a village
//! play bonus, a blessing, the win-streak flame, a War Draught, Valkyrie's Aid, a mastery or
//! legend bonus, or the realm era scaling on top of the session built here.

use crate::balance::{BalanceConfig, SurvivalTuning};
use crate::board::{Board, Cell};
use crate::city::{CityBonuses, ResourceBundle};
use crate::level::{LevelDef, LevelOutcome, LevelSession, Objective};
use crate::patron::PatronGod;
use crate::trials::{cell_token, parse_cell_token};
use rand::Rng;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// Level and building identifier of the Calm Sea board.
pub const CALM_SEA_ID: &str = "calm_sea";
/// Level and building identifier of the Survival board.
pub const SURVIVAL_ID: &str = "survival";

/// Side of an endless board, in cells.
const BOARD_SIDE: usize = 8;
/// Rune types on an endless board.
const RUNE_TYPES: usize = 6;
/// Fields a stored board must carry. A field added after save schema 6 stays out of this list,
/// so that older boards take its default.
const SAVED_BOARD_FIELDS: [&str; 9] = [
    "grid",
    "moves_left",
    "moves_played",
    "score",
    "patron",
    "fury",
    "fury_resource_bonus_pct",
    "overdrive_charge",
    "overdrive_turns_left",
];

/// Which endless mode a board belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EndlessMode {
    /// Unlimited moves, no defeat, no pay.
    CalmSea,
    /// Few moves and a shrinking maximum; the run is paid by its score.
    Survival,
}

impl EndlessMode {
    /// Level and building identifier of the mode.
    pub const fn id(self) -> &'static str {
        match self {
            Self::CalmSea => CALM_SEA_ID,
            Self::Survival => SURVIVAL_ID,
        }
    }

    /// Highest resource bonus Freya's Fury can build up on a board of this mode. A Calm Sea
    /// pays nothing and holds none.
    const fn max_fury_resource_bonus_pct(self, tuning: &SurvivalTuning) -> u32 {
        match self {
            Self::CalmSea => 0,
            Self::Survival => tuning.max_fury_resource_bonus_pct,
        }
    }

    /// The mode whose boards carry `id`.
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            CALM_SEA_ID => Some(Self::CalmSea),
            SURVIVAL_ID => Some(Self::Survival),
            _ => None,
        }
    }
}

/// Endless state carried by a running session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndlessRun {
    pub mode: EndlessMode,
    /// Swaps played on this board since it started.
    pub moves_played: u32,
    /// Survival numbers captured when the board was started or resumed.
    pub tuning: SurvivalTuning,
}

/// A board kept between two sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedBoard {
    /// Rows of cell tokens, in the notation of the Trials grids.
    pub grid: Vec<String>,
    pub moves_left: u32,
    pub moves_played: u32,
    pub score: u32,
    pub patron: PatronGod,
    pub fury: u32,
    pub fury_resource_bonus_pct: u32,
    pub overdrive_charge: u32,
    pub overdrive_turns_left: u32,
}

/// Stored boards and records of the endless modes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EndlessProgress {
    /// The sea left under way. A damaged entry reads as none.
    #[serde(deserialize_with = "lenient_board")]
    pub calm_sea: Option<SavedBoard>,
    /// The Survival run left under way. A damaged entry reads as none.
    #[serde(deserialize_with = "lenient_board")]
    pub survival: Option<SavedBoard>,
    /// Longest cascade ever made on a Calm Sea.
    pub best_sea_cascade: u32,
    /// Runes cleared over all seas.
    pub sea_runes_cleared: u64,
    pub best_survival_score: u32,
}

/// A stored board that cannot be read empties its slot instead of failing the whole save.
fn lenient_board<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<SavedBoard>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    if !SAVED_BOARD_FIELDS
        .iter()
        .all(|field| value.get(field).is_some())
    {
        return Ok(None);
    }
    Ok(serde_json::from_value(value).ok())
}

impl EndlessProgress {
    /// The stored board of `mode`.
    pub fn slot(&self, mode: EndlessMode) -> Option<&SavedBoard> {
        match mode {
            EndlessMode::CalmSea => self.calm_sea.as_ref(),
            EndlessMode::Survival => self.survival.as_ref(),
        }
    }

    /// The slot of `mode`, to store a board in it or take the board out.
    pub fn slot_mut(&mut self, mode: EndlessMode) -> &mut Option<SavedBoard> {
        match mode {
            EndlessMode::CalmSea => &mut self.calm_sea,
            EndlessMode::Survival => &mut self.survival,
        }
    }

    /// Caps the values of the stored boards, then drops the boards that cannot be played.
    pub fn sanitize(&mut self, balance: &BalanceConfig) {
        for mode in [EndlessMode::CalmSea, EndlessMode::Survival] {
            let slot = self.slot_mut(mode);
            if let Some(saved) = slot.as_mut() {
                saved.clamp(mode, balance);
                if !saved.is_playable(mode) {
                    *slot = None;
                }
            }
        }
    }
}

impl SavedBoard {
    /// The board of a running endless session. `None` for any other session and once the run
    /// is over.
    ///
    /// The session must be between turns. While a turn resolves, the live board holds matches
    /// that a load would reject, and a move already spent: pass the played-out copy of the
    /// session instead.
    pub fn from_session(session: &LevelSession) -> Option<Self> {
        let run = session.endless?;
        if session.outcome != LevelOutcome::InProgress {
            return None;
        }
        let board = &session.board;
        debug_assert!(
            !board.has_pending_matches(),
            "stored in the middle of a turn"
        );
        let grid = (0..board.rows())
            .map(|row| {
                (0..board.cols())
                    .map(|col| {
                        board
                            .get(crate::board::CellPos::new(col, row))
                            .and_then(cell_token)
                    })
                    .collect::<Option<Vec<_>>>()
                    .map(|tokens| tokens.join(" "))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            grid,
            moves_left: session.moves_left,
            moves_played: run.moves_played,
            score: session.score,
            patron: session.patron,
            fury: session.fury,
            fury_resource_bonus_pct: session.fury_resource_bonus_pct,
            overdrive_charge: session.overdrive_charge,
            overdrive_turns_left: session.overdrive_turns_left,
        })
    }

    /// Brings the board back as a running session, without changing `self`. Values out of range
    /// are capped, and a board with no legal move is reshuffled. `None` when the board cannot be
    /// played. `city_bonuses` only supplies the village spoils bonus of a Survival run.
    pub fn restore<R: Rng>(
        &self,
        mode: EndlessMode,
        city_bonuses: CityBonuses,
        balance: &BalanceConfig,
        rng: &mut R,
    ) -> Option<LevelSession> {
        let mut saved = self.clone();
        saved.clamp(mode, balance);
        if !saved.is_playable(mode) {
            return None;
        }
        let mut board = saved.parse_board()?;
        if !board.has_valid_moves() {
            board.ensure_playable(rng);
        }
        let mut session =
            LevelSession::start_endless(mode, saved.patron, city_bonuses, balance, rng);
        session.board = board;
        session.moves_left = saved.moves_left;
        session.score = saved.score;
        session.fury = saved.fury;
        session.fury_resource_bonus_pct = saved.fury_resource_bonus_pct;
        session.overdrive_charge = saved.overdrive_charge;
        session.overdrive_turns_left = saved.overdrive_turns_left;
        if let Some(run) = session.endless.as_mut() {
            run.moves_played = saved.moves_played;
        }
        for progress in &mut session.objectives {
            progress.done = saved.score.min(progress.target);
        }
        Some(session)
    }

    fn clamp(&mut self, mode: EndlessMode, balance: &BalanceConfig) {
        match mode {
            EndlessMode::CalmSea => self.moves_left = 0,
            EndlessMode::Survival => {
                let tuning = &balance.survival;
                self.moves_played = self.moves_played.min(tuning.swap_bound());
                self.moves_left = self
                    .moves_left
                    .min(tuning.max_moves_after(self.moves_played));
            }
        }
        let session = &balance.session;
        self.fury = self.fury.min(balance.puzzle_fury_cost.max(1));
        self.overdrive_charge = self
            .overdrive_charge
            .min(session.overdrive_charge_max.max(1) - 1);
        self.overdrive_turns_left = self.overdrive_turns_left.min(session.overdrive_turns);
        // Only Freya raises the pay.
        let freya_cap = if self.patron == PatronGod::Freya {
            mode.max_fury_resource_bonus_pct(&balance.survival)
        } else {
            0
        };
        self.fury_resource_bonus_pct = self.fury_resource_bonus_pct.min(freya_cap);
    }

    fn is_playable(&self, mode: EndlessMode) -> bool {
        (mode == EndlessMode::CalmSea || self.moves_left > 0) && self.parse_board().is_some()
    }

    /// The stored grid as a board: the right size, only runes and boosters, no formed match.
    fn parse_board(&self) -> Option<Board> {
        if self.grid.len() != BOARD_SIDE {
            return None;
        }
        let mut cells: Vec<Cell> = Vec::with_capacity(BOARD_SIDE * BOARD_SIDE);
        for row in &self.grid {
            let tokens: Vec<&str> = row.split_whitespace().collect();
            if tokens.len() != BOARD_SIDE {
                return None;
            }
            for token in tokens {
                let cell = parse_cell_token(token).ok()?;
                if cell.blocked
                    || cell.relic
                    || cell.chained
                    || cell.ice_layers > 0
                    || cell.crate_layers > 0
                {
                    return None;
                }
                cells.push(cell);
            }
        }
        let board = Board::from_cells(BOARD_SIDE, BOARD_SIDE, RUNE_TYPES, cells);
        (!board.has_pending_matches()).then_some(board)
    }
}

impl LevelDef {
    /// The open board of an endless mode. Calm Sea has no objective and no pay.
    pub fn endless(mode: EndlessMode, tuning: &SurvivalTuning) -> Self {
        let (max_moves, objectives, base_reward) = match mode {
            EndlessMode::CalmSea => (0, Vec::new(), ResourceBundle::default()),
            EndlessMode::Survival => (
                tuning.start_moves,
                vec![Objective::ReachScore {
                    target: tuning.valkyrie_score,
                }],
                tuning.base_reward,
            ),
        };
        Self {
            id: mode.id().to_string(),
            building_id: mode.id().to_string(),
            cols: BOARD_SIDE,
            rows: BOARD_SIDE,
            max_moves,
            time_limit_seconds: None,
            rune_types_count: RUNE_TYPES,
            objectives,
            ice_cells: vec![],
            chained_cells: vec![],
            crate_cells: vec![],
            relic_cells: vec![],
            portals: vec![],
            frost_spread: false,
            fog_cells: vec![],
            cursed_cells: vec![],
            blocked_cells: vec![],
            base_reward,
        }
    }
}

impl LevelSession {
    /// Starts a new endless board. The patron is fixed for the life of the board. Of
    /// `city_bonuses` only the village spoils bonus is read, and only by Survival.
    pub fn start_endless<R: Rng>(
        mode: EndlessMode,
        patron: PatronGod,
        city_bonuses: CityBonuses,
        balance: &BalanceConfig,
        rng: &mut R,
    ) -> Self {
        let tuning = balance.survival;
        let level = LevelDef::endless(mode, &tuning);
        let mut session = Self::start_full(level, None, CityBonuses::default(), patron, None, rng);
        session.apply_session_tuning(&balance.session);
        session.set_fury_cost(balance.puzzle_fury_cost);
        if mode == EndlessMode::Survival {
            session.resource_bonus_pct = city_bonuses.resource_bonus_pct;
            session.blitz_tuning = tuning.medal_tuning();
        }
        session.endless = Some(EndlessRun {
            mode,
            moves_played: 0,
            tuning,
        });
        session
    }

    pub fn is_calm_sea(&self) -> bool {
        self.endless
            .is_some_and(|run| run.mode == EndlessMode::CalmSea)
    }

    pub fn is_survival(&self) -> bool {
        self.endless
            .is_some_and(|run| run.mode == EndlessMode::Survival)
    }

    /// True on the boards ranked by a score medal, read with `blitz_tuning`.
    pub fn has_medals(&self) -> bool {
        self.is_blitz || self.is_survival()
    }

    /// True when the inventory tools, and Undo with them, are offered on this board.
    pub fn offers_tools(&self) -> bool {
        !self.is_trial && self.endless.is_none()
    }

    /// Most moves a Survival run can hold now; `None` on any other board.
    pub fn survival_max_moves(&self) -> Option<u32> {
        self.endless
            .filter(|run| run.mode == EndlessMode::Survival)
            .map(|run| run.tuning.max_moves_after(run.moves_played))
    }

    /// Swaps left before the Survival maximum drops by 1; `None` on any other board.
    pub fn swaps_until_max_drops(&self) -> Option<u32> {
        self.endless
            .filter(|run| run.mode == EndlessMode::Survival)
            .map(|run| {
                let every = run.tuning.moves_per_max_loss.max(1);
                every - run.moves_played % every
            })
    }

    /// `raised`, held to what an endless board may hold. Other boards keep it whole.
    pub(crate) fn hold_fury_resource_bonus(&self, raised: u32) -> u32 {
        self.endless.map_or(raised, |run| {
            raised.min(run.mode.max_fury_resource_bonus_pct(&run.tuning))
        })
    }

    /// Cuts the moves to what the board may hold: the Survival maximum, or none on a Calm Sea.
    pub(crate) fn hold_endless_moves(&mut self) {
        if self.endless.is_some() {
            self.moves_left = self.moves_left.min(self.survival_max_moves().unwrap_or(0));
        }
    }

    /// Gives back the moves earned by a turn that reached `combo`, held to the Survival
    /// maximum. Returns the moves kept and whether part of the gain was cut.
    pub(crate) fn settle_endless_moves(&mut self, combo: u32) -> (u32, bool) {
        let Some(run) = self.endless.filter(|run| run.mode == EndlessMode::Survival) else {
            return (0, false);
        };
        let gain = run
            .tuning
            .moves_per_cascade_step
            .saturating_mul(combo.saturating_sub(1));
        let before = self.moves_left;
        self.moves_left = before.saturating_add(gain);
        self.hold_endless_moves();
        let kept = self.moves_left.saturating_sub(before);
        (kept, kept < gain)
    }
}
