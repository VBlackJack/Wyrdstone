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

//! The Great Voyage: a campaign of nine realms of hand-shaped boards, with bosses, stars and
//! chests. Definitions are loaded from `assets/data/voyage.ron`.
//!
//! Each stage draws its board as rows of space-separated tokens: `.` is a random rune, `#` a
//! blocked cell, `k` / `K` a crate with one or two layers and `R` a relic. A random rune takes
//! the modifiers `1` / `2` (ice layers), `c` (chain), `f` (fog) and `x` (curse), as in `.2c`.

use crate::balance::{BalanceConfig, VoyageTuning};
use crate::board::{Cell, RuneType};
use crate::boss::{BossDef, BossState};
use crate::city::{AmuletEffect, CityBonuses, ResourceBundle, ToolInventory};
use crate::level::{LevelDef, LevelSession, Objective};
use crate::patron::{PatronGod, FURY_CHARGE_MAX};
use crate::trials::parse_cell_token;
use rand::Rng;
use serde::{Deserialize, Serialize};

/// Building identifier carried by every voyage board.
pub const VOYAGE_BUILDING_ID: &str = "voyage";
/// Realm identifiers in sailing order.
pub const VOYAGE_REALM_IDS: [&str; 9] = [
    "midgard",
    "alfheim",
    "nidavellir",
    "jotunheim",
    "vanaheim",
    "niflheim",
    "muspelheim",
    "helheim",
    "asgard",
];
/// Number of boards in each realm.
pub const VOYAGE_STAGES_PER_REALM: usize = 6;
/// Number of star chests in each realm.
pub const VOYAGE_CHESTS_PER_REALM: usize = 3;
/// Highest star total a realm can give.
pub const VOYAGE_MAX_REALM_STARS: u32 = 18;
/// Characters who can introduce a realm.
pub const VOYAGE_SPEAKERS: [&str; 3] = ["jarl", "volva", "brokk"];

/// Identifier of stage `number` (1-based) of a realm.
pub fn voyage_stage_id(realm_id: &str, number: usize) -> String {
    format!("voyage_{realm_id}_{number}")
}

/// Identifier stored once chest `index` (0-based) of a realm has been claimed.
pub fn voyage_chest_id(realm_id: &str, index: usize) -> String {
    format!("{realm_id}_chest_{}", index + 1)
}

/// One realm of the voyage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoyageRealmDef {
    pub id: String,
    pub name_key: String,
    pub epithet_key: String,
    pub intro_key: String,
    pub outro_key: String,
    pub speaker: String,
    pub mechanic_key: String,
    pub stages: Vec<VoyageStageDef>,
    pub chests: Vec<VoyageChestDef>,
}

/// Reward granted when a realm reaches a star total.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoyageChestDef {
    pub stars: u32,
    pub reward: ResourceBundle,
    pub glory: u32,
    pub tools: ToolInventory,
}

/// One hand-shaped board. Only its shape and obstacles are fixed: the runes are random.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoyageStageDef {
    pub id: String,
    pub rows: Vec<String>,
    pub moves: u32,
    #[serde(default)]
    pub time_limit_seconds: Option<u32>,
    pub rune_types_count: usize,
    pub objectives: Vec<Objective>,
    #[serde(default)]
    pub portals: Vec<((usize, usize), (usize, usize))>,
    #[serde(default)]
    pub frost_spread: bool,
    /// Boss faced on this board; its HP is the `ReachScore` target of the stage.
    #[serde(default)]
    pub boss_id: Option<String>,
    pub reward: ResourceBundle,
}

impl VoyageStageDef {
    /// Builds the playable level, or explains which token of the drawing is wrong.
    pub fn to_level_def(&self, tuning: &VoyageTuning) -> Result<LevelDef, String> {
        let cols = self
            .rows
            .first()
            .map_or(0, |row| row.split_whitespace().count());
        let mut level = LevelDef {
            id: self.id.clone(),
            building_id: VOYAGE_BUILDING_ID.to_string(),
            cols,
            rows: self.rows.len(),
            max_moves: self.moves,
            time_limit_seconds: self.time_limit_seconds,
            rune_types_count: self.rune_types_count,
            objectives: self.objectives.clone(),
            ice_cells: Vec::new(),
            chained_cells: Vec::new(),
            crate_cells: Vec::new(),
            relic_cells: Vec::new(),
            portals: self.portals.clone(),
            frost_spread: self.frost_spread,
            fog_cells: Vec::new(),
            cursed_cells: Vec::new(),
            blocked_cells: Vec::new(),
            base_reward: self.reward,
        };
        for (row, line) in self.rows.iter().enumerate() {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            if tokens.len() != cols {
                return Err(format!(
                    "stage '{}' row {row}: expected {cols} tokens, got {}",
                    self.id,
                    tokens.len()
                ));
            }
            for (col, token) in tokens.into_iter().enumerate() {
                let (cell, curse) = parse_stage_token(token).map_err(|err| {
                    format!("stage '{}' row {row} token '{token}': {err}", self.id)
                })?;
                if cell.blocked {
                    level.blocked_cells.push((col, row));
                    continue;
                }
                if cell.ice_layers > 0 {
                    level.ice_cells.push((col, row, cell.ice_layers));
                }
                if cell.chained {
                    level.chained_cells.push((col, row));
                }
                if cell.crate_layers > 0 {
                    level.crate_cells.push((col, row, cell.crate_layers));
                }
                if cell.relic {
                    level.relic_cells.push((col, row));
                }
                if cell.fog {
                    level.fog_cells.push((col, row));
                }
                if curse {
                    level.cursed_cells.push((col, row, tuning.curse_turns));
                }
            }
        }
        Ok(level)
    }
}

/// Parses one stage token into its cell and whether its rune starts cursed.
fn parse_stage_token(token: &str) -> Result<(Cell, bool), String> {
    if matches!(token, "#" | "k" | "K" | "R") {
        return parse_cell_token(token).map(|cell| (cell, false));
    }
    let Some(modifiers) = token.strip_prefix('.') else {
        return Err("unknown base symbol".to_string());
    };
    let mut cell = Cell::playable(RuneType::ALL[0]);
    let mut curse = false;
    for modifier in modifiers.chars() {
        match modifier {
            '1' => cell.ice_layers = 1,
            '2' => cell.ice_layers = 2,
            'c' => cell.chained = true,
            'f' => cell.fog = true,
            'x' => curse = true,
            other => return Err(format!("invalid modifier '{other}'")),
        }
    }
    Ok((cell, curse))
}

/// Every stage in sailing order, with its realm.
pub fn voyage_stages(
    voyage: &[VoyageRealmDef],
) -> impl Iterator<Item = (&VoyageRealmDef, &VoyageStageDef)> {
    voyage
        .iter()
        .flat_map(|realm| realm.stages.iter().map(move |stage| (realm, stage)))
}

/// Finds a stage by its identifier.
pub fn voyage_stage_by_id<'a>(
    voyage: &'a [VoyageRealmDef],
    stage_id: &str,
) -> Option<&'a VoyageStageDef> {
    voyage_stages(voyage)
        .map(|(_, stage)| stage)
        .find(|stage| stage.id == stage_id)
}

impl LevelSession {
    /// Starts a voyage board, as a boss encounter when the stage names one.
    ///
    /// The session tuning and the Fury gauge are applied here: `puzzle_fury_cost` on normal
    /// boards, `boss_fury_cost` on boss boards. Callers never call `set_fury_cost` themselves.
    /// Other loadout bonuses are the caller's, as for village boards, and must be applied to the
    /// returned session through [`LevelSession::apply_flat_fury_bonuses`]: Valhalla Flame, Patron
    /// Devotion, war draughts and Valkyrie's Aid grant flat Fury meant for the default gauge.
    /// Voyage boards never receive the Realm Ascension scaling.
    pub fn start_voyage<R: Rng>(
        stage: &VoyageStageDef,
        bosses: &[BossDef],
        balance: &BalanceConfig,
        amulet: Option<AmuletEffect>,
        city_bonuses: CityBonuses,
        patron: PatronGod,
        rng: &mut R,
    ) -> Result<Self, String> {
        let level = stage.to_level_def(&balance.voyage)?;
        let boss = match stage.boss_id.as_deref() {
            Some(id) => {
                let mut def = bosses
                    .iter()
                    .find(|boss| boss.id == id)
                    .cloned()
                    .ok_or_else(|| format!("stage '{}': unknown boss '{id}'", stage.id))?;
                def.max_moves = stage.moves;
                def.max_hp = level
                    .objectives
                    .iter()
                    .find_map(|objective| match objective {
                        Objective::ReachScore { target } => Some(*target),
                        _ => None,
                    })
                    .ok_or_else(|| format!("stage '{}': a boss needs a score target", stage.id))?;
                Some(BossState::new_with(def, &balance.boss))
            }
            None => None,
        };
        let mut session = Self::start_full(level, amulet, city_bonuses, patron, boss, rng);
        session.apply_session_tuning(&balance.session);
        session.set_fury_cost(if session.boss.is_some() {
            balance.boss_fury_cost
        } else {
            balance.puzzle_fury_cost
        });
        Ok(session)
    }

    /// Runs `bonuses` against the default Fury gauge, then restores the gauge of the session,
    /// keeping the share charged. Flat Fury grants thus weigh the same on every gauge.
    pub fn apply_flat_fury_bonuses(&mut self, bonuses: impl FnOnce(&mut Self)) {
        let cost = self.fury_max;
        self.set_fury_cost(FURY_CHARGE_MAX);
        bonuses(self);
        self.set_fury_cost(cost);
    }
}
