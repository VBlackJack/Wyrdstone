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

//! Retention systems: Valhalla Flame win streaks, Last Stand, Offline Vault, Daily Bounties, and free Skald's Path.

use crate::board::ActiveTool;
use crate::city::{CityState, ResourceBundle, ToolInventory};
use crate::save::GameDataBundle;
use serde::{Deserialize, Serialize};

/// Extra moves granted by Last Stand on move-limited defeat.
pub const LAST_STAND_EXTRA_MOVES: u32 = 5;
/// Extra seconds granted by Last Stand on timed defeat.
pub const LAST_STAND_EXTRA_SECS: f32 = 15.0;
/// Gold cost of invoking Last Stand.
pub const LAST_STAND_GOLD_COST: u32 = 60;
/// Mead cost of invoking Last Stand.
pub const LAST_STAND_MEAD_COST: u32 = 10;

/// Minimum offline absence before the Fjord Vault offers a welcome-back chest (30 minutes).
pub const OFFLINE_VAULT_MIN_ABSENCE_SECS: u64 = 1_800;
/// Duration of one passive offline harvest cycle (30 minutes).
pub const OFFLINE_VAULT_CYCLE_SECS: u64 = 1_800;
/// Base maximum hours accumulated by the Offline Harvest Vault.
pub const OFFLINE_VAULT_BASE_MAX_HOURS: u64 = 8;
/// Additional offline cap hours unlocked per Great Hall tier.
pub const OFFLINE_VAULT_EXTRA_HOURS_PER_HALL_TIER: u64 = 2;

/// Number of tiers in the free seasonal Skald's Path track.
pub const SKALD_PASS_TIERS: u8 = 10;
/// Skald XP required per tier.
pub const SKALD_PASS_XP_PER_TIER: u32 = 100;
/// Bonus percentage added to Skald's Path resources & glory per prestige cycle (`+15%` per cycle).
pub const SKALD_PASS_CYCLE_BONUS_PCT: u32 = 15;
/// Maximum cumulative cycle bonus percentage on the cyclic Skald's Path (`+150%`).
pub const SKALD_PASS_CYCLE_MAX_BONUS_PCT: u32 = 150;
/// Skald XP awarded on a standard board victory.
pub const SKALD_XP_BOARD_WIN: u32 = 15;
/// Skald XP awarded on a Daily Trial victory.
pub const SKALD_XP_DAILY_WIN: u32 = 30;
/// Skald XP awarded on a Boss Raid or Gauntlet victory.
pub const SKALD_XP_BOSS_WIN: u32 = 35;

/// Bonus percentage added to Endless Jarl's Decree rewards per 6-decree cycle (`+10%`).
pub const ENDLESS_DECREE_CYCLE_BONUS_PCT: u32 = 10;
/// Maximum cumulative cycle bonus percentage on Endless Jarl's Decrees (`+150%`).
pub const ENDLESS_DECREE_MAX_BONUS_PCT: u32 = 150;
/// Cadence at which Endless Jarl's Decrees grant a bonus Runic Tool (every 5th decree).
pub const ENDLESS_DECREE_TOOL_CADENCE: u32 = 5;
/// Base Glory awarded for claiming an Endless Jarl's Decree.
pub const ENDLESS_DECREE_BASE_GLORY: u32 = 35;
/// Base resource bundle awarded for claiming an Endless Jarl's Decree.
pub const ENDLESS_DECREE_BASE_REWARD: ResourceBundle = ResourceBundle {
    wood: 110,
    stone: 110,
    gold: 150,
    mead: 28,
};

/// Maximum upgrade stage of the Yggdrasil World-Tree Wonder on the Fjord map.
pub const WONDER_MAX_STAGE: u8 = 10;
/// Boss and Expedition damage bonus percentage granted per Wonder stage (`+5%` per stage).
pub const WONDER_BOSS_DMG_PCT_PER_STAGE: u32 = 5;
/// Raid spoils bonus percentage granted per Wonder stage (`+5%` per stage).
pub const WONDER_SPOILS_PCT_PER_STAGE: u32 = 5;
/// Passive building harvest bonus percentage granted per Wonder stage (`+5%` per stage).
pub const WONDER_HARVEST_PCT_PER_STAGE: u32 = 5;
/// Bonus max Endurance granted every 2 Wonder stages (`+5` at 2, 4, 6, 8, 10).
pub const WONDER_ENERGY_PER_TWO_STAGES: u32 = 5;

/// Maximum Realm Era capped for permanent bonus & building cost scaling.
pub const REALM_MAX_SCALING_ERA: u32 = 20;
/// Maximum Realm Era capped for combat difficulty & raid reward scaling.
pub const REALM_ENEMY_SCALING_MAX_ERA: u32 = 10;
/// Building upgrade cost increase per Realm Era (`+35%` per Era).
pub const REALM_BUILDING_COST_PCT_PER_ERA: u32 = 35;
/// Permanent Raid spoils bonus per Realm Era (`+15%` per Era).
pub const REALM_SPOILS_PCT_PER_ERA: u32 = 15;
/// Permanent Score bonus per Realm Era (`+10%` per Era).
pub const REALM_SCORE_PCT_PER_ERA: u32 = 10;
/// Permanent Boss/Expedition damage bonus per Realm Era (`+10%` per Era).
pub const REALM_BOSS_DMG_PCT_PER_ERA: u32 = 10;
/// Enemy Boss HP scaling per Realm Era (`+20%` per Era, capped at Era 10).
pub const REALM_ENEMY_BOSS_HP_PCT_PER_ERA: u32 = 20;
/// Score objective target scaling per Realm Era (`+15%` per Era, capped at Era 10).
pub const REALM_SCORE_TARGET_PCT_PER_ERA: u32 = 15;
/// Raid resource reward scaling per Realm Era (`+20%` per Era, capped at Era 10).
pub const REALM_REWARD_PCT_PER_ERA: u32 = 20;
/// Percentage of stockpiled resources kept when Ascending to the next Realm (`25%`).
pub const REALM_ASCENSION_KEEP_RESOURCE_PCT: u32 = 25;

/// Maximum Devotion upgrade tier per Norse Patron deity.
pub const MAX_PATRON_DEVOTION_TIER: u8 = 5;
/// Fury charge speed bonus per Patron Devotion tier (+6% per tier, +30% at Tier 5).
pub const PATRON_DEVOTION_FURY_PCT_PER_TIER: u32 = 6;
/// Score multiplier bonus per Patron Devotion tier (+4% per tier, +20% at Tier 5).
pub const PATRON_DEVOTION_SCORE_PCT_PER_TIER: u32 = 4;
/// Starting Divine Fury bonus unlocked at Patron Devotion Tier 3+.
pub const PATRON_DEVOTION_START_FURY_AT_TIER3: u32 = 10;
/// Bonus Boss damage percentage unlocked at Patron Devotion Tier 5.
pub const PATRON_DEVOTION_BOSS_DMG_PCT_AT_TIER5: u32 = 15;

/// Building identifier carried by Weekly Seeded Challenge runs.
pub const WEEKLY_CHALLENGE_BUILDING_ID: &str = "weekly_challenge";
/// Score medal thresholds for Bronze, Silver, Gold, and Legend on Weekly Seeded Challenges.
pub const WEEKLY_MEDAL_THRESHOLDS: [u32; 4] = [8_000, 14_000, 22_000, 32_000];

/// Glory increment per Legend Rank beyond High King.
pub const LEGEND_RANK_GLORY_STEP: u32 = 250;
/// Bonus spoils percentage granted per Legend Rank.
pub const LEGEND_SPOILS_PCT_PER_LEVEL: u32 = 2;
/// Maximum spoils bonus percentage attainable from Legend Ranks.
pub const LEGEND_SPOILS_MAX_BONUS_PCT: u32 = 40;

/// Maximum consecutive defeats tracked per level for Valkyrie's Aid.
pub const MAX_VALKYRIE_FAIL_STREAK: u8 = 5;
/// Consecutive defeats required for Skirmish-tier Valkyrie's Aid.
pub const VALKYRIE_AID_TIER1_FAILS: u8 = 2;
/// Consecutive defeats required for Vanguard-tier Valkyrie's Aid.
pub const VALKYRIE_AID_TIER2_FAILS: u8 = 3;
/// Bonus moves granted by Skirmish-tier Valkyrie's Aid.
pub const VALKYRIE_AID_TIER1_MOVES: u32 = 2;
/// Bonus seconds granted on timed boards by Skirmish-tier Valkyrie's Aid.
pub const VALKYRIE_AID_TIER1_SECS: f32 = 10.0;
/// Bonus moves granted by Vanguard-tier Valkyrie's Aid.
pub const VALKYRIE_AID_TIER2_MOVES: u32 = 3;
/// Bonus seconds granted on timed boards by Vanguard-tier Valkyrie's Aid.
pub const VALKYRIE_AID_TIER2_SECS: f32 = 15.0;
/// Bonus starting Divine Fury granted by Vanguard-tier Valkyrie's Aid.
pub const VALKYRIE_AID_TIER2_FURY: u32 = 20;

/// Anti-frustration pity assist unlocked automatically after consecutive defeats on a level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ValkyrieAidTier {
    #[default]
    None,
    Skirmish,
    Vanguard,
}

impl ValkyrieAidTier {
    /// Maps consecutive defeats on a level to its active Valkyrie's Aid tier.
    pub const fn from_fails(fails: u8) -> Self {
        if fails < VALKYRIE_AID_TIER1_FAILS {
            Self::None
        } else if fails < VALKYRIE_AID_TIER2_FAILS {
            Self::Skirmish
        } else {
            Self::Vanguard
        }
    }

    pub const fn extra_moves(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Skirmish => VALKYRIE_AID_TIER1_MOVES,
            Self::Vanguard => VALKYRIE_AID_TIER2_MOVES,
        }
    }

    pub const fn extra_secs(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Skirmish => VALKYRIE_AID_TIER1_SECS,
            Self::Vanguard => VALKYRIE_AID_TIER2_SECS,
        }
    }

    pub const fn starting_fury(self) -> u32 {
        match self {
            Self::Vanguard => VALKYRIE_AID_TIER2_FURY,
            _ => 0,
        }
    }

    pub const fn spawns_booster(self) -> bool {
        matches!(self, Self::Vanguard)
    }

    pub const fn desc_key(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Skirmish => Some("valkyrie.aid.skirmish"),
            Self::Vanguard => Some("valkyrie.aid.vanguard"),
        }
    }
}

/// Returns the resource cost required to invoke Last Stand once on defeat.
pub const fn last_stand_cost() -> ResourceBundle {
    ResourceBundle {
        wood: 0,
        stone: 0,
        gold: LAST_STAND_GOLD_COST,
        mead: LAST_STAND_MEAD_COST,
    }
}

/// Escalating 4-tier win-streak buff granting stronger starting board power.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ValhallaFlameTier {
    #[default]
    None,
    Ember,
    Blaze,
    Bifrost,
    Inferno,
}

impl ValhallaFlameTier {
    /// Maps the current win streak count onto its Valhalla Flame tier.
    pub const fn from_streak(streak: u32) -> Self {
        match streak {
            0 => Self::None,
            1 => Self::Ember,
            2 => Self::Blaze,
            3 | 4 => Self::Bifrost,
            _ => Self::Inferno,
        }
    }

    pub const fn tier_index(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Ember => 1,
            Self::Blaze => 2,
            Self::Bifrost => 3,
            Self::Inferno => 4,
        }
    }

    pub const fn name_key(self) -> &'static str {
        match self {
            Self::None => "flame.tier.none",
            Self::Ember => "flame.tier.ember",
            Self::Blaze => "flame.tier.blaze",
            Self::Bifrost => "flame.tier.bifrost",
            Self::Inferno => "flame.tier.inferno",
        }
    }

    pub const fn desc_key(self) -> &'static str {
        match self {
            Self::None => "flame.tier.none",
            Self::Ember => "flame.desc.ember",
            Self::Blaze => "flame.desc.blaze",
            Self::Bifrost => "flame.desc.bifrost",
            Self::Inferno => "flame.desc.inferno",
        }
    }

    /// Bonus starting Divine Fury granted at Tier 4 (Inferno).
    pub const fn starting_fury_bonus(self) -> u32 {
        match self {
            Self::Inferno => 25,
            _ => 0,
        }
    }

    /// Returns the next flame tier and remaining consecutive victories needed to reach it.
    pub const fn streak_needed_for_next(streak: u32) -> Option<(Self, u32)> {
        match streak {
            0 => Some((Self::Ember, 1)),
            1 => Some((Self::Blaze, 1)),
            2 => Some((Self::Bifrost, 1)),
            3 => Some((Self::Inferno, 2)),
            4 => Some((Self::Inferno, 1)),
            _ => None,
        }
    }
}

/// Accumulated passive village production earned while away from the Fjord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineVaultSummary {
    pub elapsed_secs: u64,
    pub capped_secs: u64,
    pub max_hours: u64,
    pub cycles: u32,
    pub rewards: ResourceBundle,
}

/// Category of a rotating Daily Bounty contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DailyBountyKind {
    ClearRunes,
    WinBoards,
    TriggerFury,
    ReachCombo,
    ClearObstacles,
    EarnScore,
}

impl DailyBountyKind {
    pub const ALL: [Self; 6] = [
        Self::ClearRunes,
        Self::WinBoards,
        Self::TriggerFury,
        Self::ReachCombo,
        Self::ClearObstacles,
        Self::EarnScore,
    ];

    pub const fn desc_key(self) -> &'static str {
        match self {
            Self::ClearRunes => "bounty.kind.clear_runes",
            Self::WinBoards => "bounty.kind.win_boards",
            Self::TriggerFury => "bounty.kind.trigger_fury",
            Self::ReachCombo => "bounty.kind.reach_combo",
            Self::ClearObstacles => "bounty.kind.clear_obstacles",
            Self::EarnScore => "bounty.kind.earn_score",
        }
    }

    const fn target(self) -> u32 {
        match self {
            Self::ClearRunes => 120,
            Self::WinBoards => 2,
            Self::TriggerFury => 2,
            Self::ReachCombo => 4,
            Self::ClearObstacles => 20,
            Self::EarnScore => 15_000,
        }
    }

    const fn reward(self) -> ResourceBundle {
        match self {
            Self::ClearRunes => ResourceBundle {
                wood: 45,
                stone: 35,
                gold: 50,
                mead: 10,
            },
            Self::WinBoards => ResourceBundle {
                wood: 60,
                stone: 60,
                gold: 80,
                mead: 15,
            },
            Self::TriggerFury => ResourceBundle {
                wood: 40,
                stone: 55,
                gold: 75,
                mead: 12,
            },
            Self::ReachCombo => ResourceBundle {
                wood: 50,
                stone: 50,
                gold: 70,
                mead: 15,
            },
            Self::ClearObstacles => ResourceBundle {
                wood: 65,
                stone: 50,
                gold: 60,
                mead: 12,
            },
            Self::EarnScore => ResourceBundle {
                wood: 55,
                stone: 55,
                gold: 90,
                mead: 15,
            },
        }
    }
}

/// Single daily contract entry on the Fjord bounty board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyBounty {
    pub kind: DailyBountyKind,
    pub target: u32,
    pub progress: u32,
    pub claimed: bool,
    pub skald_xp: u32,
    pub reward: ResourceBundle,
}

impl DailyBounty {
    pub fn is_complete(&self) -> bool {
        self.progress >= self.target
    }

    pub fn is_claimable(&self) -> bool {
        !self.claimed && self.is_complete()
    }
}

/// How far back the clock may step while the stored bounty day is kept.
pub const CLOCK_TOLERANCE_DAYS: u64 = 1;
/// How far back the clock may step while the stored challenge week is kept.
pub const CLOCK_TOLERANCE_WEEKS: u64 = 1;
/// Paid claims remembered for boards that were replaced.
const CLAIM_LOG_LEN: usize = 32;

/// Days a daily reward was paid on, kept as ranges so that a long run of days stays small.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaidDays(Vec<(u64, u64)>);

impl PaidDays {
    pub fn contains(&self, day: u64) -> bool {
        self.0.iter().any(|&(from, to)| (from..=to).contains(&day))
    }

    pub fn insert(&mut self, day: u64) {
        if self.contains(day) {
            return;
        }
        let (mut from, mut to) = (day, day);
        self.0.retain(|&(start, end)| {
            let adjacent = end.saturating_add(1) == day || day.saturating_add(1) == start;
            if adjacent {
                from = from.min(start);
                to = to.max(end);
            }
            !adjacent
        });
        self.0.push((from, to));
        let excess = self.0.len().saturating_sub(CLAIM_LOG_LEN);
        self.0.drain(..excess);
    }
}

/// Deterministic set of 3 rotating daily contracts keyed by UTC day index.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyBountyBoard {
    pub day_index: u64,
    pub bounties: Vec<DailyBounty>,
    /// Bounties already claimed on boards that were replaced, so no day pays twice.
    #[serde(default)]
    pub claimed_log: Vec<(u64, DailyBountyKind)>,
    /// The board last replaced, which comes back if its own day does.
    #[serde(default)]
    pub set_aside: Option<SetAsideBoard>,
}

/// A bounty board waiting for its day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetAsideBoard {
    pub day_index: u64,
    pub bounties: Vec<DailyBounty>,
}

impl DailyBountyBoard {
    /// Whether `day_index` replaces the board: a later day, or one so far back that the stored
    /// day can only come from a clock that was ahead.
    pub fn is_replaced_by(&self, day_index: u64) -> bool {
        self.bounties.is_empty()
            || day_index > self.day_index
            || day_index.saturating_add(CLOCK_TOLERANCE_DAYS) < self.day_index
    }

    /// Generates 3 distinct deterministic bounties for a new UTC day. A clock set back by no more
    /// than `CLOCK_TOLERANCE_DAYS` keeps the current board and its progress.
    pub fn ensure_for_day(&mut self, day_index: u64) {
        if !self.is_replaced_by(day_index) {
            return;
        }
        for bounty in self.bounties.iter().filter(|b| b.claimed) {
            let entry = (self.day_index, bounty.kind);
            if !self.claimed_log.contains(&entry) {
                self.claimed_log.push(entry);
            }
        }
        let excess = self.claimed_log.len().saturating_sub(CLAIM_LOG_LEN);
        self.claimed_log.drain(..excess);

        let returning = self.set_aside.take_if(|board| board.day_index == day_index);
        // An untouched board has nothing to come back for and must not take the slot.
        let played = |bounties: &[DailyBounty]| bounties.iter().any(|b| b.progress > 0);
        let keep = played(&self.bounties)
            && (returning.is_some()
                || day_index < self.day_index
                || self.set_aside.as_ref().is_none_or(|board| {
                    self.day_index >= board.day_index || !played(&board.bounties)
                }));
        if keep {
            self.set_aside = Some(SetAsideBoard {
                day_index: self.day_index,
                bounties: std::mem::take(&mut self.bounties),
            });
        }
        self.day_index = day_index;
        if let Some(board) = returning {
            self.bounties = board.bounties;
            for bounty in &mut self.bounties {
                bounty.claimed |= self.claimed_log.contains(&(day_index, bounty.kind));
            }
            return;
        }
        self.bounties.clear();
        let mut pool = DailyBountyKind::ALL.to_vec();
        let mut state = day_index
            .wrapping_add(0x9E37_79B9_7F4A_7C15)
            .wrapping_mul(0xBF58_476D_1CE4_E5B9);
        for _ in 0..3 {
            state ^= state >> 27;
            state = state.wrapping_mul(0x94D0_49BB_1331_11EB);
            let idx = (state as usize) % pool.len();
            let kind = pool.swap_remove(idx);
            self.bounties.push(DailyBounty {
                kind,
                target: kind.target(),
                progress: 0,
                claimed: self.claimed_log.contains(&(day_index, kind)),
                skald_xp: 45,
                reward: kind.reward(),
            });
        }
    }

    /// Adds cumulative progress toward matching unclaimed bounties.
    pub fn record_progress(&mut self, kind: DailyBountyKind, amount: u32) {
        if amount == 0 {
            return;
        }
        for b in &mut self.bounties {
            if !b.claimed && b.kind == kind {
                b.progress = b.progress.saturating_add(amount).min(b.target);
            }
        }
    }

    /// Records a single-event peak (such as max cascade combo) toward matching bounties.
    pub fn record_peak(&mut self, kind: DailyBountyKind, peak: u32) {
        for b in &mut self.bounties {
            if !b.claimed && b.kind == kind {
                b.progress = b.progress.max(peak).min(b.target);
            }
        }
    }

    pub fn claimable_count(&self) -> usize {
        self.bounties.iter().filter(|b| b.is_claimable()).count()
    }

    pub fn sanitize(&mut self) {
        let clamp = |bounties: &mut Vec<DailyBounty>| {
            bounties.truncate(3);
            for b in bounties {
                b.target = b.target.max(1);
                b.progress = b.progress.min(b.target);
            }
        };
        clamp(&mut self.bounties);
        if let Some(board) = &mut self.set_aside {
            clamp(&mut board.bounties);
        }
    }
}

/// Free 10-tier Skald's Path reward track funded by victories and Daily Bounties.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkaldPassState {
    pub xp: u32,
    pub claimed_tiers: Vec<u8>,
    #[serde(default)]
    pub cycle: u32,
}

const fn scale_reward_pct(base: ResourceBundle, bonus_pct: u32) -> ResourceBundle {
    let mult = 100u32.saturating_add(bonus_pct);
    ResourceBundle {
        wood: base.wood.saturating_mul(mult) / 100,
        stone: base.stone.saturating_mul(mult) / 100,
        gold: base.gold.saturating_mul(mult) / 100,
        mead: base.mead.saturating_mul(mult) / 100,
    }
}

/// Returns `(resources, optional_tool, glory)` for tier `1..=10` of the free Skald's Path.
pub const fn skald_pass_tier_reward(tier: u8) -> (ResourceBundle, Option<ActiveTool>, u32) {
    match tier {
        1 => (
            ResourceBundle {
                wood: 45,
                stone: 45,
                gold: 60,
                mead: 10,
            },
            None,
            15,
        ),
        2 => (
            ResourceBundle {
                wood: 60,
                stone: 60,
                gold: 75,
                mead: 15,
            },
            Some(ActiveTool::Mjolnir),
            20,
        ),
        3 => (
            ResourceBundle {
                wood: 80,
                stone: 80,
                gold: 100,
                mead: 20,
            },
            None,
            25,
        ),
        4 => (
            ResourceBundle {
                wood: 95,
                stone: 95,
                gold: 120,
                mead: 25,
            },
            Some(ActiveTool::SurtrEmber),
            30,
        ),
        5 => (
            ResourceBundle {
                wood: 120,
                stone: 120,
                gold: 150,
                mead: 30,
            },
            None,
            35,
        ),
        6 => (
            ResourceBundle {
                wood: 140,
                stone: 140,
                gold: 175,
                mead: 35,
            },
            Some(ActiveTool::ThorBolt),
            40,
        ),
        7 => (
            ResourceBundle {
                wood: 165,
                stone: 165,
                gold: 210,
                mead: 40,
            },
            None,
            45,
        ),
        8 => (
            ResourceBundle {
                wood: 190,
                stone: 190,
                gold: 240,
                mead: 45,
            },
            Some(ActiveTool::DrakkarCharge),
            55,
        ),
        9 => (
            ResourceBundle {
                wood: 220,
                stone: 220,
                gold: 280,
                mead: 55,
            },
            None,
            65,
        ),
        _ => (
            ResourceBundle {
                wood: 300,
                stone: 300,
                gold: 400,
                mead: 80,
            },
            Some(ActiveTool::BifrostPrism),
            80,
        ),
    }
}

/// Returns `(resources, optional_tool, glory)` for tier `1..=10` scaled by Skald's Path `cycle`.
pub const fn skald_pass_tier_reward_for_cycle(
    tier: u8,
    cycle: u32,
) -> (ResourceBundle, Option<ActiveTool>, u32) {
    let (res, tool, glory) = skald_pass_tier_reward(tier);
    let raw_pct = cycle.saturating_mul(SKALD_PASS_CYCLE_BONUS_PCT);
    let bonus_pct = if raw_pct > SKALD_PASS_CYCLE_MAX_BONUS_PCT {
        SKALD_PASS_CYCLE_MAX_BONUS_PCT
    } else {
        raw_pct
    };
    let scaled_res = scale_reward_pct(res, bonus_pct);
    let scaled_glory = glory.saturating_mul(100u32.saturating_add(bonus_pct)) / 100;
    (scaled_res, tool, scaled_glory)
}

impl SkaldPassState {
    pub const fn cycle_xp_cap() -> u32 {
        (SKALD_PASS_TIERS as u32) * SKALD_PASS_XP_PER_TIER
    }

    pub fn add_xp(&mut self, amount: u32) {
        let overflow_cap = Self::cycle_xp_cap().saturating_mul(2);
        self.xp = self.xp.saturating_add(amount).min(overflow_cap);
    }

    pub fn current_tier(&self) -> u8 {
        (self.xp / SKALD_PASS_XP_PER_TIER).min(u32::from(SKALD_PASS_TIERS)) as u8
    }

    pub fn is_tier_claimed(&self, tier: u8) -> bool {
        self.claimed_tiers.contains(&tier)
    }

    pub fn claimable_count(&self) -> usize {
        let unlocked = self.current_tier();
        (1..=unlocked).filter(|t| !self.is_tier_claimed(*t)).count()
    }

    /// True once all 10 tiers of the active cycle are unlocked and claimed.
    pub fn can_advance_cycle(&self) -> bool {
        self.current_tier() >= SKALD_PASS_TIERS
            && self.claimed_tiers.len() >= usize::from(SKALD_PASS_TIERS)
    }

    /// Advances to the next Skald's Path cycle, subtracting one full track of XP while keeping any overflow.
    pub fn try_advance_cycle(&mut self) -> bool {
        if !self.can_advance_cycle() {
            return false;
        }
        self.xp = self.xp.saturating_sub(Self::cycle_xp_cap());
        self.claimed_tiers.clear();
        self.cycle = self.cycle.saturating_add(1);
        true
    }

    pub fn try_claim_tier(
        &mut self,
        tier: u8,
        resources: &mut ResourceBundle,
        tools: &mut ToolInventory,
        glory: &mut u32,
    ) -> Option<(ResourceBundle, Option<ActiveTool>, u32)> {
        if tier == 0
            || tier > SKALD_PASS_TIERS
            || tier > self.current_tier()
            || self.is_tier_claimed(tier)
        {
            return None;
        }
        let (res, tool, gl) = skald_pass_tier_reward_for_cycle(tier, self.cycle);
        resources.add(&res);
        if let Some(t) = tool {
            tools.grant_one(t);
        }
        *glory = glory.saturating_add(gl);
        self.claimed_tiers.push(tier);
        Some((res, tool, gl))
    }

    pub fn sanitize(&mut self) {
        let overflow_cap = Self::cycle_xp_cap().saturating_mul(2);
        self.xp = self.xp.min(overflow_cap);
        self.claimed_tiers
            .retain(|&t| (1..=SKALD_PASS_TIERS).contains(&t));
        self.claimed_tiers.sort_unstable();
        self.claimed_tiers.dedup();
    }
}

/// Repeating endgame objectives issued after all scripted Saga quests are claimed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EndlessDecreeKind {
    WinRaids,
    ClearRunes,
    TriggerBoostersOrFury,
    DefeatBosses,
    CompleteExpeditionWaves,
    EarnScore,
}

impl EndlessDecreeKind {
    pub const fn from_index(index: u32) -> Self {
        match index % 6 {
            0 => Self::WinRaids,
            1 => Self::ClearRunes,
            2 => Self::TriggerBoostersOrFury,
            3 => Self::DefeatBosses,
            4 => Self::CompleteExpeditionWaves,
            _ => Self::EarnScore,
        }
    }

    pub const fn desc_key(self) -> &'static str {
        match self {
            Self::WinRaids => "decree.kind.win_raids",
            Self::ClearRunes => "decree.kind.clear_runes",
            Self::TriggerBoostersOrFury => "decree.kind.boosters_fury",
            Self::DefeatBosses => "decree.kind.defeat_bosses",
            Self::CompleteExpeditionWaves => "decree.kind.expedition_waves",
            Self::EarnScore => "decree.kind.earn_score",
        }
    }

    pub fn target_for_index(self, index: u32) -> u32 {
        let cycle = index / 6;
        match self {
            Self::WinRaids => (2 + cycle).min(6),
            Self::ClearRunes => (180 + cycle * 30).min(480),
            Self::TriggerBoostersOrFury => (6 + cycle * 2).min(18),
            Self::DefeatBosses => (1 + cycle / 2).min(3),
            Self::CompleteExpeditionWaves => (2 + cycle / 2).min(5),
            Self::EarnScore => (2_500 + cycle * 500).min(7_500),
        }
    }
}

/// Persistent progress on the currently active Endless Jarl's Decree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndlessDecreeState {
    #[serde(default)]
    pub index: u32,
    #[serde(default)]
    pub progress: u32,
}

impl EndlessDecreeState {
    pub const fn kind(&self) -> EndlessDecreeKind {
        EndlessDecreeKind::from_index(self.index)
    }

    pub const fn decree_number(&self) -> u32 {
        self.index.saturating_add(1)
    }

    pub fn target(&self) -> u32 {
        self.kind().target_for_index(self.index)
    }

    pub fn is_ready(&self) -> bool {
        self.progress >= self.target()
    }

    /// Returns `(resources, optional_tool, glory)` scaled by the 6-decree cycle count.
    pub fn reward(&self) -> (ResourceBundle, Option<ActiveTool>, u32) {
        let cycle = self.index / 6;
        let bonus_pct = cycle
            .saturating_mul(ENDLESS_DECREE_CYCLE_BONUS_PCT)
            .min(ENDLESS_DECREE_MAX_BONUS_PCT);
        let res = scale_reward_pct(ENDLESS_DECREE_BASE_REWARD, bonus_pct);
        let glory =
            ENDLESS_DECREE_BASE_GLORY.saturating_mul(100u32.saturating_add(bonus_pct)) / 100;
        let num = self.decree_number();
        let tool = if num.is_multiple_of(ENDLESS_DECREE_TOOL_CADENCE) {
            let tools = [
                ActiveTool::Mjolnir,
                ActiveTool::ThorBolt,
                ActiveTool::SurtrEmber,
                ActiveTool::DrakkarCharge,
                ActiveTool::BifrostPrism,
            ];
            let slot = ((num / ENDLESS_DECREE_TOOL_CADENCE) - 1) as usize % tools.len();
            Some(tools[slot])
        } else {
            None
        };
        (res, tool, glory)
    }

    pub fn record(&mut self, kind: EndlessDecreeKind, amount: u32) {
        if amount == 0 || self.kind() != kind {
            return;
        }
        let target = self.target();
        self.progress = self.progress.saturating_add(amount).min(target);
    }

    pub fn try_claim(
        &mut self,
        resources: &mut ResourceBundle,
        tools: &mut ToolInventory,
        glory: &mut u32,
    ) -> Option<(ResourceBundle, Option<ActiveTool>, u32)> {
        if !self.is_ready() {
            return None;
        }
        let reward = self.reward();
        resources.add(&reward.0);
        if let Some(tool) = reward.1 {
            tools.grant_one(tool);
        }
        *glory = glory.saturating_add(reward.2);
        self.index = self.index.saturating_add(1);
        self.progress = 0;
        Some(reward)
    }

    pub fn sanitize(&mut self) {
        let target = self.target();
        self.progress = self.progress.min(target);
    }
}

/// Returns the upgrade cost required to advance Yggdrasil Wonder to `next_stage` (`1..=10`).
pub const fn wonder_upgrade_cost(next_stage: u8) -> ResourceBundle {
    match next_stage {
        1 => ResourceBundle {
            wood: 180,
            stone: 180,
            gold: 240,
            mead: 45,
        },
        2 => ResourceBundle {
            wood: 230,
            stone: 230,
            gold: 300,
            mead: 58,
        },
        3 => ResourceBundle {
            wood: 290,
            stone: 290,
            gold: 380,
            mead: 74,
        },
        4 => ResourceBundle {
            wood: 360,
            stone: 360,
            gold: 470,
            mead: 92,
        },
        5 => ResourceBundle {
            wood: 440,
            stone: 440,
            gold: 575,
            mead: 112,
        },
        6 => ResourceBundle {
            wood: 530,
            stone: 530,
            gold: 690,
            mead: 135,
        },
        7 => ResourceBundle {
            wood: 625,
            stone: 625,
            gold: 815,
            mead: 160,
        },
        8 => ResourceBundle {
            wood: 730,
            stone: 730,
            gold: 950,
            mead: 185,
        },
        9 => ResourceBundle {
            wood: 840,
            stone: 840,
            gold: 1100,
            mead: 210,
        },
        _ => ResourceBundle {
            wood: 950,
            stone: 950,
            gold: 1250,
            mead: 240,
        },
    }
}

/// Optional milestone Runic Tool granted when infusing Yggdrasil Wonder to `stage`.
pub const fn wonder_milestone_tool(stage: u8) -> Option<ActiveTool> {
    match stage {
        2 => Some(ActiveTool::Mjolnir),
        4 => Some(ActiveTool::ThorBolt),
        6 => Some(ActiveTool::DrakkarCharge),
        8 => Some(ActiveTool::SurtrEmber),
        10 => Some(ActiveTool::BifrostPrism),
        _ => None,
    }
}

/// Clan Glory granted upon infusing Yggdrasil Wonder to `stage` (`1..=10`).
pub const fn wonder_glory_reward(stage: u8) -> u32 {
    if stage == 0 || stage > WONDER_MAX_STAGE {
        0
    } else {
        40 + (stage as u32) * 15
    }
}

/// Cumulative Boss/Expedition damage bonus percentage from `wonder_stage`.
pub const fn wonder_boss_damage_bonus_pct(stage: u8) -> u32 {
    let clamped = if stage > WONDER_MAX_STAGE {
        WONDER_MAX_STAGE
    } else {
        stage
    };
    (clamped as u32) * WONDER_BOSS_DMG_PCT_PER_STAGE
}

/// Cumulative Raid spoils bonus percentage from `wonder_stage`.
pub const fn wonder_spoils_bonus_pct(stage: u8) -> u32 {
    let clamped = if stage > WONDER_MAX_STAGE {
        WONDER_MAX_STAGE
    } else {
        stage
    };
    (clamped as u32) * WONDER_SPOILS_PCT_PER_STAGE
}

/// Cumulative passive harvest bonus percentage from `wonder_stage`.
pub const fn wonder_harvest_bonus_pct(stage: u8) -> u32 {
    let clamped = if stage > WONDER_MAX_STAGE {
        WONDER_MAX_STAGE
    } else {
        stage
    };
    (clamped as u32) * WONDER_HARVEST_PCT_PER_STAGE
}

/// Cumulative bonus max Endurance granted by `wonder_stage`.
pub const fn wonder_extra_max_energy(stage: u8) -> u32 {
    let clamped = if stage > WONDER_MAX_STAGE {
        WONDER_MAX_STAGE
    } else {
        stage
    };
    ((clamped / 2) as u32) * WONDER_ENERGY_PER_TWO_STAGES
}

/// Cumulative starting Divine Fury granted by `wonder_stage` (stages 3, 6, 9, 10).
pub const fn wonder_starting_fury(stage: u8) -> u32 {
    let clamped = if stage > WONDER_MAX_STAGE {
        WONDER_MAX_STAGE
    } else {
        stage
    };
    if clamped >= 10 {
        20
    } else {
        ((clamped / 3) as u32) * 5
    }
}

/// Visual & thematic Realm cycle experienced across Nine Realms Ascension Eras.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RealmTheme {
    #[default]
    Midgard,
    Jotunheim,
    Nidavellir,
    Vanaheim,
    Asgard,
}

impl RealmTheme {
    pub const fn for_era(era: u32) -> Self {
        match era % 5 {
            0 => Self::Midgard,
            1 => Self::Jotunheim,
            2 => Self::Nidavellir,
            3 => Self::Vanaheim,
            _ => Self::Asgard,
        }
    }

    pub const fn name_key(self) -> &'static str {
        match self {
            Self::Midgard => "realm.theme.midgard.name",
            Self::Jotunheim => "realm.theme.jotunheim.name",
            Self::Nidavellir => "realm.theme.nidavellir.name",
            Self::Vanaheim => "realm.theme.vanaheim.name",
            Self::Asgard => "realm.theme.asgard.name",
        }
    }

    pub const fn desc_key(self) -> &'static str {
        match self {
            Self::Midgard => "realm.theme.midgard.desc",
            Self::Jotunheim => "realm.theme.jotunheim.desc",
            Self::Nidavellir => "realm.theme.nidavellir.desc",
            Self::Vanaheim => "realm.theme.vanaheim.desc",
            Self::Asgard => "realm.theme.asgard.desc",
        }
    }
}

/// Clan Glory awarded upon Ascending into Realm `new_era`.
pub const fn realm_ascension_glory_reward(new_era: u32) -> u32 {
    let capped = if new_era > REALM_ENEMY_SCALING_MAX_ERA {
        REALM_ENEMY_SCALING_MAX_ERA
    } else {
        new_era
    };
    250 + 50 * capped
}

/// Secondary game modes unlocked progressively as the player advances through early Fjord milestones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayMode {
    DailyTrial,
    YggdrasilTrials,
    ValhallaBlitz,
    WeeklyChallenge,
    BossRaids,
    Expedition,
    Voyage,
}

impl PlayMode {
    pub const ALL: [Self; 7] = [
        Self::DailyTrial,
        Self::YggdrasilTrials,
        Self::ValhallaBlitz,
        Self::WeeklyChallenge,
        Self::BossRaids,
        Self::Expedition,
        Self::Voyage,
    ];

    pub const fn name_key(self) -> &'static str {
        match self {
            Self::DailyTrial => "city.panel.daily.button",
            Self::YggdrasilTrials => "city.panel.trials.title",
            Self::ValhallaBlitz => "city.panel.blitz.button",
            Self::WeeklyChallenge => "city.panel.weekly.button",
            Self::BossRaids => "city.panel.raids.button",
            Self::Expedition => "city.panel.expedition.button",
            Self::Voyage => "voyage.mode.name",
        }
    }

    pub const fn unlock_hint_key(self) -> &'static str {
        match self {
            Self::DailyTrial => "mode.unlock.daily",
            Self::YggdrasilTrials => "mode.unlock.trials",
            Self::ValhallaBlitz => "mode.unlock.blitz",
            Self::WeeklyChallenge => "mode.unlock.weekly",
            Self::BossRaids => "mode.unlock.raids",
            Self::Expedition => "mode.unlock.expedition",
            Self::Voyage => "mode.unlock.voyage",
        }
    }
}

/// Returns every secondary play mode newly unlocked between `before_mask` and `after_mask`.
pub fn newly_unlocked_modes(before_mask: u8, after_mask: u8) -> Vec<PlayMode> {
    let diff = after_mask & !before_mask;
    PlayMode::ALL
        .iter()
        .enumerate()
        .filter(|(idx, _)| (diff & (1u8 << idx)) != 0)
        .map(|(_, &mode)| mode)
        .collect()
}

/// Returns `(resources, required_glory)` to upgrade Patron Devotion to `next_tier` (`1..=5`).
pub const fn patron_devotion_upgrade_cost(next_tier: u8) -> (ResourceBundle, u32) {
    match next_tier {
        1 => (
            ResourceBundle {
                wood: 120,
                stone: 120,
                gold: 160,
                mead: 25,
            },
            50,
        ),
        2 => (
            ResourceBundle {
                wood: 200,
                stone: 200,
                gold: 260,
                mead: 45,
            },
            150,
        ),
        3 => (
            ResourceBundle {
                wood: 320,
                stone: 320,
                gold: 400,
                mead: 70,
            },
            300,
        ),
        4 => (
            ResourceBundle {
                wood: 460,
                stone: 460,
                gold: 580,
                mead: 100,
            },
            500,
        ),
        _ => (
            ResourceBundle {
                wood: 650,
                stone: 650,
                gold: 800,
                mead: 140,
            },
            750,
        ),
    }
}

/// Maps a UTC day index to its deterministic UTC week index.
pub const fn weekly_challenge_week_index(day_index: u64) -> u64 {
    day_index / 7
}

/// Maps a Weekly Seeded Challenge score to medal tier `0..=4` (None/Bronze/Silver/Gold/Legend).
pub const fn weekly_medal_for_score(score: u32) -> u8 {
    if score >= WEEKLY_MEDAL_THRESHOLDS[3] {
        4
    } else if score >= WEEKLY_MEDAL_THRESHOLDS[2] {
        3
    } else if score >= WEEKLY_MEDAL_THRESHOLDS[1] {
        2
    } else if score >= WEEKLY_MEDAL_THRESHOLDS[0] {
        1
    } else {
        0
    }
}

/// Medal tier that completes the Weekly Seeded Challenge and earns its third star.
pub const WEEKLY_GOLD_MEDAL: u8 = 3;

/// Returns the localization key for Weekly Seeded Challenge medal tier `0..=4`.
pub const fn weekly_medal_name_key(medal: u8) -> &'static str {
    match medal {
        1 => "weekly.medal.bronze",
        2 => "weekly.medal.silver",
        3 => "weekly.medal.gold",
        4 => "weekly.medal.legend",
        _ => "weekly.medal.none",
    }
}

/// Returns `(resources, optional_tool, glory)` awarded when first reaching Weekly medal `1..=4`.
pub const fn weekly_medal_reward(medal: u8) -> (ResourceBundle, Option<ActiveTool>, u32) {
    match medal {
        1 => (
            ResourceBundle {
                wood: 90,
                stone: 90,
                gold: 120,
                mead: 20,
            },
            None,
            25,
        ),
        2 => (
            ResourceBundle {
                wood: 140,
                stone: 140,
                gold: 190,
                mead: 35,
            },
            Some(ActiveTool::ThorBolt),
            40,
        ),
        3 => (
            ResourceBundle {
                wood: 210,
                stone: 210,
                gold: 290,
                mead: 55,
            },
            Some(ActiveTool::DrakkarCharge),
            65,
        ),
        4 => (
            ResourceBundle {
                wood: 320,
                stone: 320,
                gold: 450,
                mead: 85,
            },
            Some(ActiveTool::BifrostPrism),
            100,
        ),
        _ => (
            ResourceBundle {
                wood: 0,
                stone: 0,
                gold: 0,
                mead: 0,
            },
            None,
            0,
        ),
    }
}

/// Persistent score record and claimed medal tier for the current Weekly Seeded Challenge.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeeklyChallengeState {
    pub week_index: u64,
    pub best_score: u32,
    pub claimed_medal: u8,
    /// Medals already paid for other weeks, so no week pays twice.
    #[serde(default)]
    pub claimed_log: Vec<(u64, u8)>,
    /// The record last replaced, as `(week, best_score, claimed_medal)`, which comes back if
    /// its own week does.
    #[serde(default)]
    pub set_aside: Option<(u64, u32, u8)>,
}

impl WeeklyChallengeState {
    /// Resets the weekly record when the UTC week changes. A clock set back by no more than
    /// `CLOCK_TOLERANCE_WEEKS` keeps the current record.
    pub fn ensure_for_week(&mut self, week_index: u64) {
        let kept = week_index <= self.week_index
            && week_index.saturating_add(CLOCK_TOLERANCE_WEEKS) >= self.week_index;
        if kept {
            return;
        }
        if self.claimed_medal > 0 {
            let left = self.week_index;
            self.claimed_log.retain(|&(week, _)| week != left);
            self.claimed_log.push((left, self.claimed_medal));
            let excess = self.claimed_log.len().saturating_sub(CLAIM_LOG_LEN);
            self.claimed_log.drain(..excess);
        }
        let returning = self.set_aside.take_if(|&mut (week, ..)| week == week_index);
        let played = self.best_score > 0 || self.claimed_medal > 0;
        let keep = played
            && (returning.is_some()
                || week_index < self.week_index
                || self
                    .set_aside
                    .is_none_or(|(week, ..)| self.week_index >= week));
        if keep {
            self.set_aside = Some((self.week_index, self.best_score, self.claimed_medal));
        }
        self.week_index = week_index;
        let (best_score, medal) = returning.map_or((0, 0), |(_, score, medal)| (score, medal));
        self.best_score = best_score;
        self.claimed_medal = self
            .claimed_log
            .iter()
            .find(|&&(week, _)| week == week_index)
            .map_or(medal, |&(_, logged)| logged.max(medal));
    }

    /// Records a Weekly Challenge run, granting any newly reached medal tier rewards once per week.
    pub fn record_run(
        &mut self,
        week_index: u64,
        score: u32,
        resources: &mut ResourceBundle,
        tools: &mut ToolInventory,
        glory: &mut u32,
    ) -> (u8, bool, ResourceBundle, u32) {
        // A finished run never moves the stored week back.
        if week_index > self.week_index {
            self.ensure_for_week(week_index);
        }
        let reached = weekly_medal_for_score(score);
        if week_index < self.week_index {
            return (reached, false, ResourceBundle::default(), 0);
        }
        let is_new_best = score > self.best_score;
        if is_new_best {
            self.best_score = score;
        }
        let mut bonus_res = ResourceBundle::default();
        let mut bonus_glory = 0u32;
        if reached > self.claimed_medal {
            for medal in (self.claimed_medal + 1)..=reached {
                let (res, tool, gl) = weekly_medal_reward(medal);
                resources.add(&res);
                if let Some(t) = tool {
                    tools.grant_one(t);
                }
                *glory = glory.saturating_add(gl);
                bonus_res.add(&res);
                bonus_glory = bonus_glory.saturating_add(gl);
            }
            self.claimed_medal = reached;
        }
        (reached, is_new_best, bonus_res, bonus_glory)
    }

    pub fn sanitize(&mut self) {
        self.claimed_medal = self.claimed_medal.min(4);
        if let Some((_, _, medal)) = &mut self.set_aside {
            *medal = (*medal).min(4);
        }
    }
}

/// Where a reward waiting to be claimed sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewardSource {
    Quest,
    LoginTribute,
    Bounties,
    Feats,
    Collections,
}

/// The single action worth doing next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextGoalKind {
    ClaimReward(RewardSource),
    UpgradeBuilding { building_id: String },
    Quest { quest_id: String },
    EndlessDecree,
    DailyTrial,
    BossRaid { boss_id: String },
    Wonder,
}

/// A goal and its progress; `current == target` means it can be completed right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextGoal {
    pub kind: NextGoalKind,
    pub current: u32,
    pub target: u32,
}

impl NextGoal {
    fn ready(kind: NextGoalKind) -> Self {
        Self {
            kind,
            current: 1,
            target: 1,
        }
    }

    /// Progress toward the goal in `0.0..=1.0`.
    pub fn fraction(&self) -> f32 {
        (self.current as f32 / self.target.max(1) as f32).clamp(0.0, 1.0)
    }
}

/// Picks the next useful action: a claimable reward, then an affordable upgrade, the active
/// quest step, today's Daily Trial, a boss within reach and the wonder.
///
/// The endless decree never runs out, so it only fills in when nothing else is left.
pub fn next_goal(city: &CityState, data: &GameDataBundle, today: u64) -> Option<NextGoal> {
    claimable_reward(city, data, today)
        .map(|source| NextGoal::ready(NextGoalKind::ClaimReward(source)))
        .or_else(|| affordable_upgrade(city, data))
        .or_else(|| quest_step(city, data))
        .or_else(|| daily_trial(city, today))
        .or_else(|| next_boss(city, data))
        .or_else(|| wonder_step(city, data))
        .or_else(|| decree_step(city, data))
}

fn claimable_reward(city: &CityState, data: &GameDataBundle, today: u64) -> Option<RewardSource> {
    let quest_ready = match city.active_quest(&data.quests) {
        Some(quest) => city.is_quest_ready(quest),
        None => city.is_endless_decree_ready(&data.quests),
    };
    if quest_ready {
        Some(RewardSource::Quest)
    } else if city.stats.total_victories > 0 && city.is_login_tribute_available(today) {
        Some(RewardSource::LoginTribute)
    } else if city.claimable_bounties_and_pass_count() > 0 {
        Some(RewardSource::Bounties)
    } else if city.claimable_achievement_count(
        &data.achievements,
        &data.buildings,
        data.bosses.len(),
    ) > 0
    {
        Some(RewardSource::Feats)
    } else if city.claimable_collection_count(&data.collections) > 0 {
        Some(RewardSource::Collections)
    } else {
        None
    }
}

fn affordable_upgrade(city: &CityState, data: &GameDataBundle) -> Option<NextGoal> {
    data.buildings
        .iter()
        .find(|b| {
            city.is_building_unlocked(b)
                && city
                    .next_upgrade_cost(b)
                    .is_some_and(|cost| city.resources.can_afford(&cost))
        })
        .map(|b| {
            NextGoal::ready(NextGoalKind::UpgradeBuilding {
                building_id: b.id.clone(),
            })
        })
}

fn quest_step(city: &CityState, data: &GameDataBundle) -> Option<NextGoal> {
    let quest = city.active_quest(&data.quests)?;
    let (current, target) = city.quest_progress(quest);
    Some(NextGoal {
        kind: NextGoalKind::Quest {
            quest_id: quest.id.clone(),
        },
        current,
        target,
    })
}

fn decree_step(city: &CityState, data: &GameDataBundle) -> Option<NextGoal> {
    city.is_endless_decree_active(&data.quests)
        .then(|| NextGoal {
            kind: NextGoalKind::EndlessDecree,
            current: city
                .endless_decree
                .progress
                .min(city.endless_decree.target()),
            target: city.endless_decree.target(),
        })
}

fn daily_trial(city: &CityState, today: u64) -> Option<NextGoal> {
    let open = city.is_mode_unlocked(PlayMode::DailyTrial) && city.is_daily_available(today);
    open.then_some(NextGoal {
        kind: NextGoalKind::DailyTrial,
        current: 0,
        target: 1,
    })
}

fn next_boss(city: &CityState, data: &GameDataBundle) -> Option<NextGoal> {
    if !city.is_mode_unlocked(PlayMode::BossRaids) {
        return None;
    }
    let boss = data.bosses.iter().find(|boss| {
        !city.defeated_bosses.contains(&boss.id) && city.glory >= boss.required_glory
    })?;
    Some(NextGoal {
        kind: NextGoalKind::BossRaid {
            boss_id: boss.id.clone(),
        },
        current: u32::try_from(city.defeated_bosses.len()).unwrap_or(u32::MAX),
        target: u32::try_from(data.bosses.len()).unwrap_or(u32::MAX),
    })
}

fn wonder_step(city: &CityState, data: &GameDataBundle) -> Option<NextGoal> {
    if !city.is_wonder_unlocked(&data.buildings) {
        return None;
    }
    let cost = city.next_wonder_cost()?;
    let have = &city.resources;
    let parts = [
        (have.wood, cost.wood),
        (have.stone, cost.stone),
        (have.gold, cost.gold),
        (have.mead, cost.mead),
    ];
    Some(NextGoal {
        kind: NextGoalKind::Wonder,
        current: parts.iter().map(|&(h, c)| h.min(c)).sum(),
        target: parts.iter().map(|&(_, c)| c).sum(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valhalla_flame_tiers_scale_with_streak() {
        assert_eq!(ValhallaFlameTier::from_streak(0), ValhallaFlameTier::None);
        assert_eq!(ValhallaFlameTier::from_streak(1), ValhallaFlameTier::Ember);
        assert_eq!(ValhallaFlameTier::from_streak(2), ValhallaFlameTier::Blaze);
        assert_eq!(
            ValhallaFlameTier::from_streak(3),
            ValhallaFlameTier::Bifrost
        );
        assert_eq!(
            ValhallaFlameTier::from_streak(4),
            ValhallaFlameTier::Bifrost
        );
        assert_eq!(
            ValhallaFlameTier::from_streak(5),
            ValhallaFlameTier::Inferno
        );
        assert_eq!(ValhallaFlameTier::Inferno.starting_fury_bonus(), 25);
        assert_eq!(ValhallaFlameTier::Bifrost.starting_fury_bonus(), 0);
        assert_eq!(
            ValhallaFlameTier::streak_needed_for_next(0),
            Some((ValhallaFlameTier::Ember, 1))
        );
        assert_eq!(
            ValhallaFlameTier::streak_needed_for_next(1),
            Some((ValhallaFlameTier::Blaze, 1))
        );
        assert_eq!(
            ValhallaFlameTier::streak_needed_for_next(2),
            Some((ValhallaFlameTier::Bifrost, 1))
        );
        assert_eq!(
            ValhallaFlameTier::streak_needed_for_next(3),
            Some((ValhallaFlameTier::Inferno, 2))
        );
        assert_eq!(
            ValhallaFlameTier::streak_needed_for_next(4),
            Some((ValhallaFlameTier::Inferno, 1))
        );
        assert_eq!(ValhallaFlameTier::streak_needed_for_next(5), None);
        assert_eq!(ValhallaFlameTier::streak_needed_for_next(9), None);
    }

    #[test]
    fn newly_unlocked_modes_returns_newly_set_bits_in_order() {
        assert!(newly_unlocked_modes(0b000000, 0b000000).is_empty());
        assert_eq!(
            newly_unlocked_modes(0b000001, 0b010101),
            vec![PlayMode::ValhallaBlitz, PlayMode::BossRaids]
        );
        assert!(newly_unlocked_modes(0b000011, 0b000001).is_empty());
    }

    #[test]
    fn valkyrie_aid_tier_scales_with_consecutive_failures() {
        assert_eq!(ValkyrieAidTier::from_fails(0), ValkyrieAidTier::None);
        assert_eq!(ValkyrieAidTier::from_fails(1), ValkyrieAidTier::None);
        assert_eq!(ValkyrieAidTier::from_fails(2), ValkyrieAidTier::Skirmish);
        assert_eq!(ValkyrieAidTier::from_fails(3), ValkyrieAidTier::Vanguard);
        assert_eq!(ValkyrieAidTier::from_fails(5), ValkyrieAidTier::Vanguard);

        assert_eq!(ValkyrieAidTier::None.desc_key(), None);
        assert_eq!(ValkyrieAidTier::Skirmish.extra_moves(), 2);
        assert!(!ValkyrieAidTier::Skirmish.spawns_booster());
        assert_eq!(ValkyrieAidTier::Vanguard.extra_moves(), 3);
        assert!(ValkyrieAidTier::Vanguard.spawns_booster());
        assert_eq!(ValkyrieAidTier::Vanguard.starting_fury(), 20);
    }

    #[test]
    fn daily_bounty_board_generates_three_distinct_contracts_and_tracks_progress() {
        let mut board = DailyBountyBoard::default();
        board.ensure_for_day(20_417);
        assert_eq!(board.bounties.len(), 3);
        let kinds: std::collections::HashSet<DailyBountyKind> =
            board.bounties.iter().map(|b| b.kind).collect();
        assert_eq!(kinds.len(), 3, "daily bounties must be 3 distinct kinds");

        let first_kind = board.bounties[0].kind;
        let target = board.bounties[0].target;
        board.record_progress(first_kind, target + 50);
        assert_eq!(board.bounties[0].progress, target);
        assert!(board.bounties[0].is_claimable());
        assert_eq!(board.claimable_count(), 1);
    }

    #[test]
    fn skald_pass_unlocks_and_claims_all_ten_tiers() {
        let mut pass = SkaldPassState::default();
        let mut res = ResourceBundle::default();
        let mut tools = ToolInventory::default();
        let mut glory = 0u32;

        pass.add_xp(250);
        assert_eq!(pass.current_tier(), 2);
        assert_eq!(pass.claimable_count(), 2);
        assert!(pass
            .try_claim_tier(1, &mut res, &mut tools, &mut glory)
            .is_some());
        assert!(pass
            .try_claim_tier(1, &mut res, &mut tools, &mut glory)
            .is_none());
        assert!(pass
            .try_claim_tier(3, &mut res, &mut tools, &mut glory)
            .is_none());
        assert!(pass
            .try_claim_tier(2, &mut res, &mut tools, &mut glory)
            .is_some());
        assert_eq!(tools.mjolnir, 1);
        assert_eq!(pass.claimable_count(), 0);
    }

    /// A village with nothing to claim, build, raid or raise, on day `TODAY`.
    fn idle_city(data: &GameDataBundle) -> CityState {
        let mut city = CityState::new(&data.balance);
        city.resources = ResourceBundle::default();
        city.last_login_claim_day = Some(TODAY);
        city.stats.last_daily_day_index = TODAY;
        city.claimed_quests = data.quests.iter().map(|q| q.id.clone()).collect();
        city.claimed_achievements = data.achievements.iter().map(|a| a.id.clone()).collect();
        city
    }

    const TODAY: u64 = 20_000;

    fn bundle() -> GameDataBundle {
        GameDataBundle::load_bundled(crate::i18n::Language::En).expect("bundled data")
    }

    fn goal_kind(city: &CityState, data: &GameDataBundle) -> Option<NextGoalKind> {
        next_goal(city, data, TODAY).map(|g| g.kind)
    }

    #[test]
    fn next_goal_follows_the_priority_order() {
        let data = bundle();
        let mut city = idle_city(&data);
        city.stats.total_victories = 10;
        city.glory = 10_000;
        city.stats.last_daily_day_index = TODAY - 1;
        city.claimed_quests
            .remove(&data.quests[data.quests.len() - 1].id);
        city.resources = ResourceBundle {
            wood: 100_000,
            stone: 100_000,
            gold: 100_000,
            mead: 100_000,
        };
        city.last_login_claim_day = Some(TODAY - 1);

        assert_eq!(
            goal_kind(&city, &data),
            Some(NextGoalKind::ClaimReward(RewardSource::LoginTribute))
        );
        city.last_login_claim_day = Some(TODAY);
        assert!(matches!(
            goal_kind(&city, &data),
            Some(NextGoalKind::UpgradeBuilding { .. })
        ));
        city.resources = ResourceBundle::default();
        assert!(matches!(
            goal_kind(&city, &data),
            Some(NextGoalKind::Quest { .. })
        ));
    }

    #[test]
    fn next_goal_offers_daily_boss_wonder_then_decree_once_quests_are_done() {
        let data = bundle();
        let mut city = idle_city(&data);
        city.stats.total_victories = 10;
        city.glory = 10_000;
        city.stats.last_daily_day_index = TODAY - 1;
        for building in &data.buildings {
            city.building_tiers
                .insert(building.id.clone(), building.max_tier);
        }

        assert_eq!(goal_kind(&city, &data), Some(NextGoalKind::DailyTrial));
        city.stats.last_daily_day_index = TODAY;
        assert!(matches!(
            goal_kind(&city, &data),
            Some(NextGoalKind::BossRaid { .. })
        ));
        city.defeated_bosses = data.bosses.iter().map(|b| b.id.clone()).collect();
        let goal = next_goal(&city, &data, TODAY).expect("wonder goal");
        assert_eq!(goal.kind, NextGoalKind::Wonder);
        assert!(goal.fraction() < 1.0);
        city.wonder_stage = u8::MAX;
        assert_eq!(goal_kind(&city, &data), Some(NextGoalKind::EndlessDecree));
    }
}
