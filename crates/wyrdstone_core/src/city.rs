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

//! Fjord city-builder progression: resources, buildings, passive harvests, mastery, amulets, quests, and tools.

use crate::achievements::{is_achievement_unlocked, AchievementDef, ClanRank};
use crate::balance::{
    default_login_tribute_rewards, BalanceConfig, BuildingBonusKind, LoginTributeDay,
    DEFAULT_DAILY_STREAK_BONUS_PCT_PER_DAY,
};
use crate::board::ActiveTool;
use crate::boss::{BossDef, GAUNTLET_CLEAR_GLORY, GAUNTLET_STAGE_PARTIAL_GLORY};
use crate::endless::EndlessProgress;
use crate::level::{BlitzMedal, LevelDef};
use crate::patron::PatronGod;
use crate::retention::{
    patron_devotion_upgrade_cost, realm_ascension_glory_reward, wonder_boss_damage_bonus_pct,
    wonder_extra_max_energy, wonder_glory_reward, wonder_harvest_bonus_pct, wonder_milestone_tool,
    wonder_spoils_bonus_pct, wonder_starting_fury, wonder_upgrade_cost, DailyBountyBoard,
    EndlessDecreeKind, EndlessDecreeState, OfflineVaultSummary, PaidDays, PlayMode, RealmTheme,
    SkaldPassState, ValhallaFlameTier, ValkyrieAidTier, WeeklyChallengeState, CLOCK_TOLERANCE_DAYS,
    LEGEND_RANK_GLORY_STEP, LEGEND_SPOILS_MAX_BONUS_PCT, LEGEND_SPOILS_PCT_PER_LEVEL,
    MAX_PATRON_DEVOTION_TIER, MAX_VALKYRIE_FAIL_STREAK, REALM_ASCENSION_KEEP_RESOURCE_PCT,
    REALM_BOSS_DMG_PCT_PER_ERA, REALM_BUILDING_COST_PCT_PER_ERA, REALM_MAX_SCALING_ERA,
    REALM_SCORE_PCT_PER_ERA, REALM_SPOILS_PCT_PER_ERA, WONDER_MAX_STAGE,
};
use crate::trials::{TrialDef, TRIAL_PAR_BONUS_GLORY};
use crate::turn::ClearStatsDelta;
use crate::voyage::{
    voyage_chest_id, voyage_stages, VoyageChestDef, VoyageRealmDef, VoyageStageDef,
    VOYAGE_BUILDING_ID,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};

/// What one Yggdrasil Trial victory earned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrialVictory {
    pub first_clear: bool,
    pub hit_par: bool,
    pub first_par: bool,
    pub glory: u32,
    pub resources: ResourceBundle,
}

/// What one voyage victory earned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoyageVictory {
    pub first_clear: bool,
    /// Stars of this run.
    pub stars: u8,
    /// Best stars of the stage, this run included.
    pub best_stars: u8,
    pub rewards: ResourceBundle,
    pub glory: u32,
    /// True when this run cleared the last uncleared stage of its realm.
    pub realm_completed: bool,
}

/// Minimum Glory that unlocks Boss Raids early alongside Hall progression.
pub const BOSS_RAIDS_UNLOCK_GLORY: u32 = 50;

/// Maximum mastery star rank per building location.
pub const MAX_MASTERY_STARS: u8 = 5;
/// Permanent spoils bonus percentage granted per building mastery star (`+5%`..=`+25%`).
pub const MASTERY_SPOILS_PCT_PER_STAR: u32 = 5;
/// Passive building harvest bonus percentage unlocked at 4 mastery stars.
pub const MASTERY_HARVEST_PCT_AT_4_STARS: u32 = 10;
/// Passive building harvest bonus percentage unlocked at 5 mastery stars.
pub const MASTERY_HARVEST_PCT_AT_5_STARS: u32 = 20;
/// Reward percentage applied to repeatable collection chest re-charges (`50%` after first claim).
pub const COLLECTION_RECHARGE_REWARD_PCT: u32 = 50;
/// Maximum daily trial streak tier for bonus rewards.
pub const MAX_DAILY_STREAK_CYCLE: u32 = 7;
/// Maximum upgrade tier for Nordic Amulets.
pub const MAX_AMULET_TIER: u8 = 3;
/// Maximum star rating awarded for a level.
pub const MAX_LEVEL_STARS: u8 = 3;
/// Number of days in the Fjord Login Tribute cycle.
pub const LOGIN_TRIBUTE_DAYS: u8 = 7;
/// Identifier of the hub building whose tier gates every other building.
pub const HUB_BUILDING_ID: &str = "great_hall";
/// Fallback amulet tier step (percent) for resource bonus effects without an explicit `tier_step`.
pub const DEFAULT_AMULET_RESOURCE_PER_TIER: u32 = 12;
/// Fallback amulet tier step for extra moves effects without an explicit `tier_step`.
pub const DEFAULT_AMULET_MOVES_PER_TIER: u32 = 1;
/// Fallback amulet tier step (percent) for score bonus effects without an explicit `tier_step`.
pub const DEFAULT_AMULET_SCORE_PER_TIER: u32 = 15;
/// Fallback amulet tier step (percent) for extra time effects without an explicit `tier_step`.
pub const DEFAULT_AMULET_TIME_PER_TIER: u32 = 15;
/// Fallback amulet tier step for starting boosters effects without an explicit `tier_step`.
pub const DEFAULT_AMULET_BOOSTERS_PER_TIER: u32 = 1;

/// Bundle of village resources used for costs and rewards.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceBundle {
    pub wood: u32,
    pub stone: u32,
    pub gold: u32,
    pub mead: u32,
}

impl ResourceBundle {
    pub fn can_afford(&self, cost: &ResourceBundle) -> bool {
        self.wood >= cost.wood
            && self.stone >= cost.stone
            && self.gold >= cost.gold
            && self.mead >= cost.mead
    }

    pub fn add(&mut self, other: &ResourceBundle) {
        self.wood = self.wood.saturating_add(other.wood);
        self.stone = self.stone.saturating_add(other.stone);
        self.gold = self.gold.saturating_add(other.gold);
        self.mead = self.mead.saturating_add(other.mead);
    }

    pub fn subtract(&mut self, cost: &ResourceBundle) {
        self.wood = self.wood.saturating_sub(cost.wood);
        self.stone = self.stone.saturating_sub(cost.stone);
        self.gold = self.gold.saturating_sub(cost.gold);
        self.mead = self.mead.saturating_sub(cost.mead);
    }

    pub fn is_zero(&self) -> bool {
        self.wood == 0 && self.stone == 0 && self.gold == 0 && self.mead == 0
    }
}

/// Identifies one of the four village resource types for shortage guidance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceKind {
    Wood,
    Stone,
    Gold,
    Mead,
}

impl ResourceKind {
    /// Returns the quantity of this resource inside `bundle`.
    pub const fn amount_in(self, bundle: ResourceBundle) -> u32 {
        match self {
            Self::Wood => bundle.wood,
            Self::Stone => bundle.stone,
            Self::Gold => bundle.gold,
            Self::Mead => bundle.mead,
        }
    }

    /// Returns the localization key for this resource's display name.
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Wood => "resources.label.wood",
            Self::Stone => "resources.label.stone",
            Self::Gold => "resources.label.gold",
            Self::Mead => "resources.label.mead",
        }
    }
}

/// Passive buff granted by an equipped Nordic Amulet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AmuletEffect {
    ResourceBonusPct(u32),
    ExtraMoves(u32),
    ScoreBonusPct(u32),
    StartingBoosters(u32),
    ExtraTimePct(u32),
}

/// Static Nordic Amulet definition loaded from `assets/data/amulets.ron`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmuletDef {
    pub id: String,
    pub name_key: String,
    pub cost: ResourceBundle,
    pub effect: AmuletEffect,
    /// Effect gained per extra tier; `None` uses the named per-effect default.
    #[serde(default)]
    pub tier_step: Option<u32>,
}

/// Aggregate passive bonuses granted by all rebuilt village buildings, Clan Rank, and Yggdrasil Wonder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CityBonuses {
    pub extra_max_energy: u32,
    pub score_bonus_pct: u32,
    pub resource_bonus_pct: u32,
    pub extra_moves: u32,
    pub energy_regen_speed_pct: u32,
    pub fury_charge_bonus_pct: u32,
    pub starting_fury: u32,
    pub starting_boosters: u32,
    pub boss_damage_bonus_pct: u32,
    pub harvest_bonus_pct: u32,
}

/// Patron + Amulet or Dual-Amulet resonance bonus unlocked by equipping matching gear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DivineSynergy {
    Thunderforge,
    GoldenHarvest,
    TricksterTempo,
    AllfatherSight,
    TwinRunes,
}

impl DivineSynergy {
    pub const fn name_key(self) -> &'static str {
        match self {
            Self::Thunderforge => "synergy.thunderforge.name",
            Self::GoldenHarvest => "synergy.golden_harvest.name",
            Self::TricksterTempo => "synergy.trickster_tempo.name",
            Self::AllfatherSight => "synergy.allfather_sight.name",
            Self::TwinRunes => "synergy.twin_runes.name",
        }
    }

    pub const fn desc_key(self) -> &'static str {
        match self {
            Self::Thunderforge => "synergy.thunderforge.desc",
            Self::GoldenHarvest => "synergy.golden_harvest.desc",
            Self::TricksterTempo => "synergy.trickster_tempo.desc",
            Self::AllfatherSight => "synergy.allfather_sight.desc",
            Self::TwinRunes => "synergy.twin_runes.desc",
        }
    }
}

/// Consumable Runeforge War Draught active for the next single raid (endgame resource sink).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WarDraught {
    MeadOfPoetry,
    ValkyrieElixir,
    SurtrBrew,
}

impl WarDraught {
    pub const ALL: [Self; 3] = [Self::MeadOfPoetry, Self::ValkyrieElixir, Self::SurtrBrew];

    pub const fn name_key(self) -> &'static str {
        match self {
            Self::MeadOfPoetry => "draught.poetry.name",
            Self::ValkyrieElixir => "draught.valkyrie.name",
            Self::SurtrBrew => "draught.surtr.name",
        }
    }

    pub const fn desc_key(self) -> &'static str {
        match self {
            Self::MeadOfPoetry => "draught.poetry.desc",
            Self::ValkyrieElixir => "draught.valkyrie.desc",
            Self::SurtrBrew => "draught.surtr.desc",
        }
    }

    pub const fn cost(self) -> ResourceBundle {
        match self {
            Self::MeadOfPoetry => ResourceBundle {
                wood: 120,
                stone: 120,
                gold: 180,
                mead: 40,
            },
            Self::ValkyrieElixir => ResourceBundle {
                wood: 150,
                stone: 150,
                gold: 220,
                mead: 50,
            },
            Self::SurtrBrew => ResourceBundle {
                wood: 180,
                stone: 180,
                gold: 260,
                mead: 60,
            },
        }
    }
}

/// Concrete perk granted each time a building is upgraded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpgradePerk {
    /// Grants one charge of the given Runic Tool.
    GrantTool(ActiveTool),
    /// Raises current endurance by the per-tier max endurance bonus (may exceed the cap).
    GainMaxEnergyBonus,
    /// Refills endurance up to the effective cap.
    RefillEnergy,
}

/// Static building definition loaded from `assets/data/buildings.ron`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildingDef {
    pub id: String,
    pub name_key: String,
    pub desc_key: String,
    pub bonus_key: String,
    pub max_tier: u32,
    pub requires_great_hall_tier: u32,
    pub level_id: String,
    #[serde(default)]
    pub mastery_level_id: Option<String>,
    #[serde(default)]
    pub legendary_level_id: Option<String>,
    pub map_x_pct: f32,
    pub map_y_pct: f32,
    /// Optional explicit pin left edge (percent of map width) in portrait layout.
    /// When absent the landscape position is projected and clamped.
    #[serde(default)]
    pub portrait_left_pct: Option<f32>,
    /// Optional explicit pin top edge (percent of map height) in portrait layout.
    #[serde(default)]
    pub portrait_top_pct: Option<f32>,
    pub upgrade_costs: Vec<ResourceBundle>,
    pub glory_per_tier: u32,
    #[serde(default)]
    pub harvest_per_tier: ResourceBundle,
    /// Perks applied on every upgrade, in order.
    #[serde(default)]
    pub upgrade_perks: Vec<UpgradePerk>,
}

/// Completion requirement for a Saga quest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuestCondition {
    WinBuildingLevel { building_id: String, wins: u32 },
    WinSpecificLevel { level_id: String },
    ReachBuildingTier { building_id: String, tier: u32 },
    CraftAnyAmulet,
    ClaimAnyCollection,
    CompleteDailyTrials { count: u32 },
    DefeatBosses { count: u32 },
    ReachExpeditionWave { wave: u32 },
}

/// Static Saga quest loaded from `assets/data/quests.ron`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestDef {
    pub id: String,
    #[serde(default = "default_speaker")]
    pub speaker: String,
    pub title_key: String,
    pub desc_key: String,
    pub condition: QuestCondition,
    pub reward: ResourceBundle,
}

fn default_speaker() -> String {
    "jarl".to_string()
}

/// Static Nine Realms relic collection set loaded from `assets/data/collections.ron`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionDef {
    pub id: String,
    pub name_key: String,
    pub relic_ids: Vec<String>,
    pub relic_name_keys: Vec<String>,
    #[serde(default)]
    pub source_building_ids: Vec<String>,
    pub reward_resources: ResourceBundle,
    pub reward_tools: ToolInventory,
}

/// Static crafting recipe for forging active tools in the Fjord.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolRecipeDef {
    pub tool: ActiveTool,
    pub name_key: String,
    pub desc_key: String,
    pub cost: ResourceBundle,
}

/// Player inventory of the six active Match-3 tools.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolInventory {
    pub mjolnir: u32,
    pub surtr_ember: u32,
    pub loki_shuffle: u32,
    #[serde(default)]
    pub thor_bolt: u32,
    #[serde(default)]
    pub bifrost_prism: u32,
    #[serde(default)]
    pub drakkar_charge: u32,
}

impl ToolInventory {
    pub fn count(&self, tool: ActiveTool) -> u32 {
        match tool {
            ActiveTool::Mjolnir => self.mjolnir,
            ActiveTool::SurtrEmber => self.surtr_ember,
            ActiveTool::LokiShuffle => self.loki_shuffle,
            ActiveTool::ThorBolt => self.thor_bolt,
            ActiveTool::BifrostPrism => self.bifrost_prism,
            ActiveTool::DrakkarCharge => self.drakkar_charge,
        }
    }

    pub fn add(&mut self, other: &ToolInventory) {
        self.mjolnir = self.mjolnir.saturating_add(other.mjolnir);
        self.surtr_ember = self.surtr_ember.saturating_add(other.surtr_ember);
        self.loki_shuffle = self.loki_shuffle.saturating_add(other.loki_shuffle);
        self.thor_bolt = self.thor_bolt.saturating_add(other.thor_bolt);
        self.bifrost_prism = self.bifrost_prism.saturating_add(other.bifrost_prism);
        self.drakkar_charge = self.drakkar_charge.saturating_add(other.drakkar_charge);
    }

    pub fn grant_one(&mut self, tool: ActiveTool) {
        match tool {
            ActiveTool::Mjolnir => self.mjolnir = self.mjolnir.saturating_add(1),
            ActiveTool::SurtrEmber => self.surtr_ember = self.surtr_ember.saturating_add(1),
            ActiveTool::LokiShuffle => self.loki_shuffle = self.loki_shuffle.saturating_add(1),
            ActiveTool::ThorBolt => self.thor_bolt = self.thor_bolt.saturating_add(1),
            ActiveTool::BifrostPrism => self.bifrost_prism = self.bifrost_prism.saturating_add(1),
            ActiveTool::DrakkarCharge => {
                self.drakkar_charge = self.drakkar_charge.saturating_add(1)
            }
        }
    }

    pub fn consume(&mut self, tool: ActiveTool) -> bool {
        let slot = match tool {
            ActiveTool::Mjolnir => &mut self.mjolnir,
            ActiveTool::SurtrEmber => &mut self.surtr_ember,
            ActiveTool::LokiShuffle => &mut self.loki_shuffle,
            ActiveTool::ThorBolt => &mut self.thor_bolt,
            ActiveTool::BifrostPrism => &mut self.bifrost_prism,
            ActiveTool::DrakkarCharge => &mut self.drakkar_charge,
        };
        if *slot > 0 {
            *slot -= 1;
            true
        } else {
            false
        }
    }
}

/// Persistent lifetime statistics for the Clan Chronicles screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClanStats {
    pub total_victories: u32,
    pub total_runes_cleared: u64,
    pub best_combo: u32,
    pub best_score: u32,
    pub last_daily_day_index: u64,
    #[serde(default)]
    pub daily_streak: u32,
    #[serde(default)]
    pub best_daily_streak: u32,
    #[serde(default)]
    pub daily_completions: u32,
    #[serde(default)]
    pub bosses_defeated: u32,
    #[serde(default)]
    pub best_expedition_wave: u32,
    #[serde(default)]
    pub win_streak: u32,
    #[serde(default)]
    pub best_win_streak: u32,
    #[serde(default)]
    pub best_blitz_score: u32,
    #[serde(default)]
    pub blitz_runs_completed: u32,
    #[serde(default)]
    pub best_gauntlet_stage: u32,
    #[serde(default)]
    pub gauntlets_cleared: u32,
}

impl ClanStats {
    /// Applies the lifetime statistics earned by one committed clear step.
    pub fn record_clear(&mut self, delta: ClearStatsDelta) {
        self.total_runes_cleared = self.total_runes_cleared.saturating_add(delta.runes_cleared);
        self.best_combo = self.best_combo.max(delta.combo);
    }
}

/// Result of recording a finished Survival run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurvivalReceipt {
    pub medal: BlitzMedal,
    pub glory: u32,
    pub is_new_best: bool,
    /// Bronze or better: the run also feeds what every won board gives (Skald XP, the won
    /// boards bounty, the raid Decree and the building relic).
    pub counts_as_win: bool,
}

/// Mutable player progression in the Wyrdstone Fjord.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CityState {
    pub resources: ResourceBundle,
    pub energy: u32,
    pub glory: u32,
    pub tools: ToolInventory,
    pub building_tiers: HashMap<String, u32>,
    pub building_wins: HashMap<String, u32>,
    pub claimed_quests: HashSet<String>,
    #[serde(default)]
    pub crafted_amulets: HashSet<String>,
    #[serde(default)]
    pub amulet_tiers: HashMap<String, u8>,
    #[serde(default)]
    pub equipped_amulet: Option<String>,
    #[serde(default)]
    pub equipped_amulet_secondary: Option<String>,
    #[serde(default)]
    pub active_war_draught: Option<WarDraught>,
    #[serde(default)]
    pub found_relics: HashSet<String>,
    #[serde(default)]
    pub claimed_collections: HashSet<String>,
    #[serde(default)]
    pub collection_charges: HashMap<String, u32>,
    #[serde(default)]
    pub stats: ClanStats,
    #[serde(default)]
    pub completed_levels: HashSet<String>,
    #[serde(default)]
    pub level_best_stars: HashMap<String, u8>,
    #[serde(default)]
    pub last_harvest_unix_secs: HashMap<String, u64>,
    #[serde(default)]
    pub selected_patron: PatronGod,
    #[serde(default)]
    pub defeated_bosses: HashSet<String>,
    #[serde(default)]
    pub claimed_achievements: HashSet<String>,
    #[serde(default)]
    pub login_streak_day: u8,
    #[serde(default)]
    pub last_login_claim_day: Option<u64>,
    #[serde(default)]
    pub tribute_paid_days: PaidDays,
    #[serde(default)]
    pub daily_trial_paid_days: PaidDays,
    #[serde(default)]
    pub seen_chapters: HashSet<String>,
    #[serde(default)]
    pub completed_trials: HashSet<String>,
    #[serde(default)]
    pub par_trials: HashSet<String>,
    #[serde(default)]
    pub daily_bounties: DailyBountyBoard,
    #[serde(default)]
    pub skald_pass: SkaldPassState,
    #[serde(default)]
    pub patron_devotion: HashMap<PatronGod, u8>,
    #[serde(default)]
    pub weekly_challenge: WeeklyChallengeState,
    #[serde(default)]
    pub level_fail_streaks: HashMap<String, u8>,
    #[serde(default)]
    pub endless_decree: EndlessDecreeState,
    #[serde(default)]
    pub wonder_stage: u8,
    #[serde(default)]
    pub realm_era: u32,
    /// Voyage star chests already opened, as `voyage_chest_id` values.
    #[serde(default)]
    pub claimed_voyage_chests: BTreeSet<String>,
    /// The Fury button tip was shown, or Fury was cast before it could be.
    #[serde(default)]
    pub seen_fury_tip: bool,
    /// Stored boards and records of Calm Sea and Survival.
    #[serde(default)]
    pub endless: EndlessProgress,
}

impl CityState {
    /// Initializes a brand-new village from balance defaults.
    pub fn new(balance: &BalanceConfig) -> Self {
        Self {
            resources: ResourceBundle {
                wood: balance.starting_wood,
                stone: balance.starting_stone,
                gold: balance.starting_gold,
                mead: balance.starting_mead,
            },
            energy: balance.max_energy,
            glory: 0,
            tools: ToolInventory {
                mjolnir: balance.starting_mjolnir,
                surtr_ember: balance.starting_surtr_ember,
                loki_shuffle: balance.starting_loki_shuffle,
                thor_bolt: balance.starting_thor_bolt,
                bifrost_prism: balance.starting_bifrost_prism,
                drakkar_charge: balance.starting_drakkar_charge,
            },
            building_tiers: HashMap::new(),
            building_wins: HashMap::new(),
            claimed_quests: HashSet::new(),
            crafted_amulets: HashSet::new(),
            amulet_tiers: HashMap::new(),
            equipped_amulet: None,
            equipped_amulet_secondary: None,
            active_war_draught: None,
            found_relics: HashSet::new(),
            claimed_collections: HashSet::new(),
            collection_charges: HashMap::new(),
            stats: ClanStats::default(),
            completed_levels: HashSet::new(),
            level_best_stars: HashMap::new(),
            last_harvest_unix_secs: HashMap::new(),
            selected_patron: PatronGod::default(),
            defeated_bosses: HashSet::new(),
            claimed_achievements: HashSet::new(),
            login_streak_day: 0,
            last_login_claim_day: None,
            tribute_paid_days: PaidDays::default(),
            daily_trial_paid_days: PaidDays::default(),
            seen_chapters: HashSet::new(),
            completed_trials: HashSet::new(),
            par_trials: HashSet::new(),
            daily_bounties: DailyBountyBoard::default(),
            skald_pass: SkaldPassState::default(),
            patron_devotion: HashMap::new(),
            weekly_challenge: WeeklyChallengeState::default(),
            level_fail_streaks: HashMap::new(),
            endless_decree: EndlessDecreeState::default(),
            wonder_stage: 0,
            realm_era: 0,
            claimed_voyage_chests: BTreeSet::new(),
            seen_fury_tip: false,
            endless: EndlessProgress::default(),
        }
    }

    /// Clamps values that a tampered or corrupted save could push outside their legal range:
    /// building tiers, amulet ownership/tiers, star ratings, streak counters and endurance.
    pub fn sanitize(&mut self, buildings: &[BuildingDef], balance: &BalanceConfig) {
        for def in buildings {
            if let Some(tier) = self.building_tiers.get_mut(&def.id) {
                *tier = (*tier).min(def.max_tier);
            }
        }
        self.amulet_tiers
            .retain(|id, tier| *tier > 0 || self.crafted_amulets.contains(id));
        for tier in self.amulet_tiers.values_mut() {
            *tier = (*tier).clamp(1, MAX_AMULET_TIER);
        }
        for id in &self.crafted_amulets {
            self.amulet_tiers.entry(id.clone()).or_insert(1);
        }
        for id in self.amulet_tiers.keys() {
            self.crafted_amulets.insert(id.clone());
        }
        if self
            .equipped_amulet
            .as_deref()
            .is_some_and(|id| !self.crafted_amulets.contains(id))
        {
            self.equipped_amulet = None;
        }
        if !self.is_secondary_amulet_unlocked()
            || self.equipped_amulet_secondary.as_deref().is_some_and(|id| {
                !self.crafted_amulets.contains(id) || self.equipped_amulet.as_deref() == Some(id)
            })
        {
            self.equipped_amulet_secondary = None;
        }
        for stars in self.level_best_stars.values_mut() {
            *stars = (*stars).min(MAX_LEVEL_STARS);
        }
        self.login_streak_day = self.login_streak_day.min(LOGIN_TRIBUTE_DAYS);
        self.stats.daily_streak = self.stats.daily_streak.min(MAX_DAILY_STREAK_CYCLE);
        self.stats.best_daily_streak = self.stats.best_daily_streak.max(self.stats.daily_streak);
        self.energy = self.energy.min(self.max_energy(balance));
        self.daily_bounties.sanitize();
        self.skald_pass.sanitize();
        for tier in self.patron_devotion.values_mut() {
            *tier = (*tier).min(MAX_PATRON_DEVOTION_TIER);
        }
        self.weekly_challenge.sanitize();
        self.endless_decree.sanitize();
        self.wonder_stage = self.wonder_stage.min(WONDER_MAX_STAGE);
        for fails in self.level_fail_streaks.values_mut() {
            *fails = (*fails).min(MAX_VALKYRIE_FAIL_STREAK);
        }
        self.level_fail_streaks.retain(|_, v| *v > 0);
        self.endless.sanitize(balance);
    }

    /// Brings a stored claim day that only a clock running ahead can explain back to `today`,
    /// so the next day can be claimed again. The day it held stays paid.
    pub fn settle_claim_days(&mut self, today: u64) {
        let latest = today.saturating_add(CLOCK_TOLERANCE_DAYS);
        if let Some(last) = self.last_login_claim_day.filter(|&last| last > latest) {
            self.tribute_paid_days.insert(last);
            self.last_login_claim_day = Some(today);
        }
        let last = self.stats.last_daily_day_index;
        if last > latest {
            self.daily_trial_paid_days.insert(last);
            self.stats.last_daily_day_index = today;
        }
    }

    /// Returns true if the 7-day Fjord Login Tribute has not yet been claimed today.
    pub fn is_login_tribute_available(&self, today_day_index: u64) -> bool {
        self.last_login_claim_day
            .is_none_or(|last| today_day_index > last)
            && !self.tribute_paid_days.contains(today_day_index)
    }

    /// Returns which day (1..=7) of the 7-day Fjord Login Tribute is next to claim.
    pub fn next_login_tribute_day(&self, today_day_index: u64) -> u8 {
        let paid = |day| self.tribute_paid_days.contains(day);
        let last = self.last_login_claim_day;
        if last == Some(today_day_index) || paid(today_day_index) {
            return self.login_streak_day.clamp(1, LOGIN_TRIBUTE_DAYS);
        }
        // The history keeps a streak going when the last claim day was moved by a wrong clock.
        let yesterday = today_day_index.checked_sub(1);
        if yesterday.is_some_and(|day| last == Some(day) || paid(day)) {
            (self.login_streak_day % LOGIN_TRIBUTE_DAYS) + 1
        } else {
            1
        }
    }

    /// Returns the escalating reward bundle and optional Runic Tool for a given login day (1..=7).
    pub fn login_tribute_reward(day: u8) -> (ResourceBundle, Option<ActiveTool>) {
        Self::tribute_from(day, &default_login_tribute_rewards())
    }

    /// Returns the login tribute reward of a day (1..=7) from the balance table; days outside the
    /// table use its last entry.
    pub fn login_tribute_reward_with(
        day: u8,
        balance: &BalanceConfig,
    ) -> (ResourceBundle, Option<ActiveTool>) {
        Self::tribute_from(day, &balance.login_tribute_rewards)
    }

    /// Picks the table entry of a day (1..=7); days outside the table use its last entry.
    fn tribute_from(day: u8, table: &[LoginTributeDay]) -> (ResourceBundle, Option<ActiveTool>) {
        let entry = usize::from(day)
            .checked_sub(1)
            .and_then(|idx| table.get(idx))
            .or_else(|| table.last());
        entry.map_or((ResourceBundle::default(), None), |e| (e.resources, e.tool))
    }

    /// Claims today's 7-day Fjord Login Tribute if available, granting resources and optional tool.
    pub fn try_claim_login_tribute(
        &mut self,
        today_day_index: u64,
    ) -> Option<(u8, ResourceBundle, Option<ActiveTool>)> {
        self.claim_login_tribute_from(today_day_index, &default_login_tribute_rewards())
    }

    /// Claims today's Fjord Login Tribute using the balance reward table.
    pub fn try_claim_login_tribute_with(
        &mut self,
        today_day_index: u64,
        balance: &BalanceConfig,
    ) -> Option<(u8, ResourceBundle, Option<ActiveTool>)> {
        self.claim_login_tribute_from(today_day_index, &balance.login_tribute_rewards)
    }

    /// Claims today's Fjord Login Tribute from an explicit reward table.
    fn claim_login_tribute_from(
        &mut self,
        today_day_index: u64,
        table: &[LoginTributeDay],
    ) -> Option<(u8, ResourceBundle, Option<ActiveTool>)> {
        if !self.is_login_tribute_available(today_day_index) {
            return None;
        }
        let day = self.next_login_tribute_day(today_day_index);
        let (res, tool) = Self::tribute_from(day, table);
        self.resources.add(&res);
        if let Some(t) = tool {
            self.tools.grant_one(t);
        }
        self.login_streak_day = day;
        self.last_login_claim_day = Some(today_day_index);
        self.tribute_paid_days.insert(today_day_index);
        Some((day, res, tool))
    }

    /// Returns the player's current Viking Clan Rank based on total Glory.
    pub fn clan_rank(&self) -> ClanRank {
        ClanRank::from_glory(self.glory)
    }

    /// Returns the player's current Viking Clan Rank using externalized balance thresholds.
    pub fn clan_rank_with_balance(&self, balance: &BalanceConfig) -> ClanRank {
        ClanRank::from_glory_with_balance(self.glory, balance)
    }

    pub fn building_tier(&self, building_id: &str) -> u32 {
        self.building_tiers.get(building_id).copied().unwrap_or(0)
    }

    pub fn building_wins(&self, building_id: &str) -> u32 {
        self.building_wins.get(building_id).copied().unwrap_or(0)
    }

    pub fn building_mastery_stars(&self, building_id: &str) -> u8 {
        self.building_wins(building_id)
            .min(MAX_MASTERY_STARS as u32) as u8
    }

    /// Returns permanent spoils bonus percentage (`0..=25%`) for boards of `building_id`.
    pub fn building_mastery_spoils_pct(&self, building_id: &str) -> u32 {
        u32::from(self.building_mastery_stars(building_id))
            .saturating_mul(MASTERY_SPOILS_PCT_PER_STAR)
    }

    /// Returns permanent passive tribute bonus percentage (`0`, `10`, or `20`) for `building_id`.
    pub fn building_mastery_harvest_pct(&self, building_id: &str) -> u32 {
        match self.building_mastery_stars(building_id) {
            5.. => MASTERY_HARVEST_PCT_AT_5_STARS,
            4 => MASTERY_HARVEST_PCT_AT_4_STARS,
            _ => 0,
        }
    }

    /// Returns the localization key for building mastery rank `0..=5`.
    pub const fn mastery_rank_name_key(stars: u8) -> &'static str {
        match stars {
            1 => "mastery.rank.1",
            2 => "mastery.rank.2",
            3 => "mastery.rank.3",
            4 => "mastery.rank.4",
            5.. => "mastery.rank.5",
            0 => "mastery.rank.0",
        }
    }

    pub fn level_stars(&self, level_id: &str) -> u8 {
        self.level_best_stars.get(level_id).copied().unwrap_or(0)
    }

    /// Returns true if a building is unlocked based on Great Hall tier.
    pub fn is_building_unlocked(&self, def: &BuildingDef) -> bool {
        self.building_tier(HUB_BUILDING_ID) >= def.requires_great_hall_tier
    }

    /// Returns the cost of the next upgrade tier, if not yet maxed.
    /// Returns the cost of the next tier upgrade for `def`, scaled by active `realm_era`, or `None` if already maxed.
    pub fn next_upgrade_cost(&self, def: &BuildingDef) -> Option<ResourceBundle> {
        let current = self.building_tier(&def.id) as usize;
        if current >= def.max_tier as usize {
            return None;
        }
        let base = def.upgrade_costs.get(current)?;
        if self.realm_era == 0 {
            return Some(*base);
        }
        let mult = 100u32.saturating_add(
            self.realm_era
                .min(REALM_MAX_SCALING_ERA)
                .saturating_mul(REALM_BUILDING_COST_PCT_PER_ERA),
        );
        Some(ResourceBundle {
            wood: base.wood.saturating_mul(mult) / 100,
            stone: base.stone.saturating_mul(mult) / 100,
            gold: base.gold.saturating_mul(mult) / 100,
            mead: base.mead.saturating_mul(mult) / 100,
        })
    }

    /// Computes aggregate passive bonuses granted by all rebuilt buildings and Clan Rank.
    pub fn compute_bonuses(&self, balance: &BalanceConfig) -> CityBonuses {
        let rank = self.clan_rank_with_balance(balance);
        let mut bonuses = CityBonuses {
            starting_fury: rank.starting_fury_with(balance),
            starting_boosters: if self.stats.win_streak >= balance.win_streak_booster_threshold {
                balance.win_streak_starting_boosters
            } else {
                0
            },
            ..CityBonuses::default()
        };
        for binding in &balance.building_bonuses {
            let tier = self.building_tier(&binding.building_id);
            let (slot, per_tier) = match binding.kind {
                BuildingBonusKind::ExtraMaxEnergy => (
                    &mut bonuses.extra_max_energy,
                    balance.great_hall_energy_per_tier,
                ),
                BuildingBonusKind::ScoreBonusPct => (
                    &mut bonuses.score_bonus_pct,
                    balance.forge_score_pct_per_tier,
                ),
                BuildingBonusKind::ResourceBonusPct => (
                    &mut bonuses.resource_bonus_pct,
                    balance.dock_resource_pct_per_tier,
                ),
                BuildingBonusKind::ExtraMoves => {
                    (&mut bonuses.extra_moves, balance.shrine_moves_per_tier)
                }
                BuildingBonusKind::EnergyRegenSpeedPct => (
                    &mut bonuses.energy_regen_speed_pct,
                    balance.meadery_regen_pct_per_tier,
                ),
                BuildingBonusKind::FuryChargeBonusPct => (
                    &mut bonuses.fury_charge_bonus_pct,
                    balance.watchtower_fury_pct_per_tier,
                ),
            };
            *slot = slot.saturating_add(tier.saturating_mul(per_tier));
        }
        bonuses.resource_bonus_pct = bonuses
            .resource_bonus_pct
            .saturating_add(rank.resource_bonus_pct_with(balance));
        if self.wonder_stage > 0 {
            bonuses.extra_max_energy = bonuses
                .extra_max_energy
                .saturating_add(wonder_extra_max_energy(self.wonder_stage));
            bonuses.resource_bonus_pct = bonuses
                .resource_bonus_pct
                .saturating_add(wonder_spoils_bonus_pct(self.wonder_stage));
            bonuses.boss_damage_bonus_pct = bonuses
                .boss_damage_bonus_pct
                .saturating_add(wonder_boss_damage_bonus_pct(self.wonder_stage));
            bonuses.harvest_bonus_pct = bonuses
                .harvest_bonus_pct
                .saturating_add(wonder_harvest_bonus_pct(self.wonder_stage));
            bonuses.starting_fury = bonuses
                .starting_fury
                .saturating_add(wonder_starting_fury(self.wonder_stage));
        }
        if self.realm_era > 0 {
            let era = self.realm_era.min(REALM_MAX_SCALING_ERA);
            bonuses.resource_bonus_pct = bonuses
                .resource_bonus_pct
                .saturating_add(era.saturating_mul(REALM_SPOILS_PCT_PER_ERA));
            bonuses.score_bonus_pct = bonuses
                .score_bonus_pct
                .saturating_add(era.saturating_mul(REALM_SCORE_PCT_PER_ERA));
            bonuses.boss_damage_bonus_pct = bonuses
                .boss_damage_bonus_pct
                .saturating_add(era.saturating_mul(REALM_BOSS_DMG_PCT_PER_ERA));
        }
        bonuses
    }

    /// Increments the active win streak and updates the lifetime best streak.
    fn bump_win_streak(&mut self) {
        self.stats.win_streak = self.stats.win_streak.saturating_add(1);
        self.stats.best_win_streak = self.stats.best_win_streak.max(self.stats.win_streak);
    }

    /// Resets the active win streak on defeat or retreat.
    pub fn reset_win_streak(&mut self) {
        self.stats.win_streak = 0;
    }

    /// Records a non-Last-Stand defeat on `level_id` for anti-frustration Valkyrie's Aid.
    pub fn record_level_defeat(&mut self, level_id: &str) {
        let entry = self
            .level_fail_streaks
            .entry(level_id.to_string())
            .or_insert(0);
        *entry = entry.saturating_add(1).min(MAX_VALKYRIE_FAIL_STREAK);
    }

    /// Clears the consecutive defeat streak for `level_id` upon victory.
    pub fn clear_level_fail_streak(&mut self, level_id: &str) {
        self.level_fail_streaks.remove(level_id);
    }

    /// Returns the consecutive defeat streak recorded for `level_id`.
    pub fn level_fail_streak(&self, level_id: &str) -> u8 {
        self.level_fail_streaks.get(level_id).copied().unwrap_or(0)
    }

    /// Returns the active Valkyrie's Aid tier unlocked for `level_id`.
    pub fn valkyrie_aid_for_level(&self, level_id: &str) -> ValkyrieAidTier {
        ValkyrieAidTier::from_fails(self.level_fail_streak(level_id))
    }

    /// Returns the active Valhalla Flame win-streak tier.
    pub fn valhalla_flame_tier(&self) -> ValhallaFlameTier {
        ValhallaFlameTier::from_streak(self.stats.win_streak)
    }

    /// Returns true once the player reaches the milestone for the given secondary play mode.
    pub fn is_mode_unlocked(&self, mode: PlayMode) -> bool {
        if self.realm_era >= 1 {
            return true;
        }
        let hall_tier = self.building_tier(HUB_BUILDING_ID);
        match mode {
            PlayMode::DailyTrial => {
                self.stats.total_victories >= 1
                    || hall_tier >= 1
                    || self.stats.daily_completions > 0
            }
            PlayMode::YggdrasilTrials => {
                self.stats.total_victories >= 2
                    || hall_tier >= 1
                    || !self.completed_trials.is_empty()
            }
            PlayMode::ValhallaBlitz => {
                hall_tier >= 1
                    || self.stats.total_victories >= 3
                    || self.stats.blitz_runs_completed > 0
            }
            PlayMode::WeeklyChallenge => {
                hall_tier >= 1
                    || self.stats.total_victories >= 3
                    || self.weekly_challenge.best_score > 0
            }
            PlayMode::BossRaids => {
                (hall_tier >= 1 && self.stats.total_victories >= 3)
                    || self.glory >= BOSS_RAIDS_UNLOCK_GLORY
                    || !self.defeated_bosses.is_empty()
            }
            PlayMode::Expedition => {
                hall_tier >= 2
                    || self.stats.total_victories >= 5
                    || self.stats.best_expedition_wave > 0
            }
            PlayMode::Voyage => {
                self.building_tiers.values().any(|&tier| tier > 0)
                    || self
                        .completed_levels
                        .iter()
                        .any(|id| id.starts_with(VOYAGE_BUILDING_ID))
            }
        }
    }

    /// Counts how many secondary play modes are currently unlocked.
    pub fn unlocked_mode_count(&self) -> usize {
        PlayMode::ALL
            .iter()
            .filter(|&&m| self.is_mode_unlocked(m))
            .count()
    }

    /// Returns a bit mask of unlocked secondary play modes indexed by `PlayMode::ALL`.
    pub fn unlocked_modes_mask(&self) -> u8 {
        let mut mask = 0u8;
        for (idx, &mode) in PlayMode::ALL.iter().enumerate() {
            if self.is_mode_unlocked(mode) {
                mask |= 1u8 << idx;
            }
        }
        mask
    }

    /// Returns the next locked secondary play mode in `PlayMode::ALL` order, if any.
    pub fn next_locked_mode(&self) -> Option<PlayMode> {
        PlayMode::ALL
            .iter()
            .copied()
            .find(|&m| !self.is_mode_unlocked(m))
    }

    /// Finds the best unlocked `(building, level, difficulty)` source yielding the most `kind`.
    ///
    /// Difficulty tiers mirror inspector eligibility (`0` standard, `1` mastery at >=1 star,
    /// `2` legendary at >=3 stars). Ties prefer `preferred_building_id`, lower difficulty,
    /// and earlier building definition order.
    pub fn best_source_for_resource<'a>(
        &self,
        kind: ResourceKind,
        buildings: &'a [BuildingDef],
        levels: &'a [LevelDef],
        preferred_building_id: Option<&str>,
    ) -> Option<(&'a BuildingDef, &'a LevelDef, u8)> {
        let mut best: Option<(&'a BuildingDef, &'a LevelDef, u8, u32, usize)> = None;
        for (b_idx, b) in buildings.iter().enumerate() {
            if !self.is_building_unlocked(b) {
                continue;
            }
            let stars = self.building_mastery_stars(&b.id);
            let candidates = [
                (0u8, Some(b.level_id.as_str())),
                (
                    1u8,
                    if stars >= 1 {
                        b.mastery_level_id.as_deref()
                    } else {
                        None
                    },
                ),
                (
                    2u8,
                    if stars >= 3 {
                        b.legendary_level_id.as_deref()
                    } else {
                        None
                    },
                ),
            ];
            for (diff, opt_id) in candidates {
                let Some(lvl_id) = opt_id else {
                    continue;
                };
                let Some(lvl) = levels.iter().find(|l| l.id == lvl_id) else {
                    continue;
                };
                let amount = kind.amount_in(lvl.base_reward);
                if amount == 0 {
                    continue;
                }
                let is_better = match best {
                    None => true,
                    Some((best_b, _, best_diff, best_amt, best_idx)) => {
                        let pref_cur = preferred_building_id == Some(b.id.as_str());
                        let pref_best = preferred_building_id == Some(best_b.id.as_str());
                        amount > best_amt
                            || (amount == best_amt
                                && ((pref_cur && !pref_best)
                                    || (pref_cur == pref_best
                                        && (diff < best_diff
                                            || (diff == best_diff && b_idx < best_idx)))))
                    }
                };
                if is_better {
                    best = Some((b, lvl, diff, amount, b_idx));
                }
            }
        }
        best.map(|(b, lvl, diff, _, _)| (b, lvl, diff))
    }

    /// Returns the Devotion Altar tier (`0..=5`) unlocked for a Patron God.
    pub fn patron_devotion_tier(&self, god: PatronGod) -> u8 {
        self.patron_devotion
            .get(&god)
            .copied()
            .unwrap_or(0)
            .min(MAX_PATRON_DEVOTION_TIER)
    }

    /// Upgrades a Patron God's Devotion Altar by one tier using Glory prerequisite and resources.
    pub fn try_upgrade_patron_devotion(&mut self, god: PatronGod) -> Result<u8, &'static str> {
        let cur = self.patron_devotion_tier(god);
        if cur >= MAX_PATRON_DEVOTION_TIER {
            return Err("patron.devotion.maxed");
        }
        let next = cur + 1;
        let (cost, req_glory) = patron_devotion_upgrade_cost(next);
        if self.glory < req_glory {
            return Err("patron.devotion.need_glory");
        }
        if !self.resources.can_afford(&cost) {
            return Err("city.error.not_enough_resources");
        }
        self.resources.subtract(&cost);
        self.patron_devotion.insert(god, next);
        Ok(next)
    }

    /// Records a Weekly Seeded Challenge victory and grants first-time weekly medal rewards.
    pub fn record_weekly_challenge_run(
        &mut self,
        week_index: u64,
        score: u32,
        base_rewards: &ResourceBundle,
    ) -> (u8, bool, ResourceBundle, u32) {
        self.resources.add(base_rewards);
        let (medal, is_new_best, bonus_res, bonus_glory) = self.weekly_challenge.record_run(
            week_index,
            score,
            &mut self.resources,
            &mut self.tools,
            &mut self.glory,
        );
        self.stats.best_score = self.stats.best_score.max(score);
        self.stats.total_victories = self.stats.total_victories.saturating_add(1);
        self.bump_win_streak();
        let mut total_res = *base_rewards;
        total_res.add(&bonus_res);
        (medal, is_new_best, total_res, bonus_glory)
    }

    /// Returns prestige Legend Rank level earned beyond High King (`250` Glory per level).
    pub fn legend_level(&self, balance: &BalanceConfig) -> u32 {
        self.glory.saturating_sub(balance.clan_rank_high_king_glory) / LEGEND_RANK_GLORY_STEP
    }

    /// Returns bonus spoils percentage (`+2%` per Legend level, capped at `+40%`).
    pub fn legend_spoils_bonus_pct(&self, balance: &BalanceConfig) -> u32 {
        self.legend_level(balance)
            .saturating_mul(LEGEND_SPOILS_PCT_PER_LEVEL)
            .min(LEGEND_SPOILS_MAX_BONUS_PCT)
    }

    /// Returns total Clan Glory threshold required for the next Legend Rank level.
    pub fn glory_for_next_legend(&self, balance: &BalanceConfig) -> u32 {
        balance.clan_rank_high_king_glory.saturating_add(
            self.legend_level(balance)
                .saturating_add(1)
                .saturating_mul(LEGEND_RANK_GLORY_STEP),
        )
    }

    /// Returns the Offline Harvest Vault cap in hours, raised by each Great Hall tier.
    pub fn offline_vault_max_hours(&self, balance: &BalanceConfig) -> u64 {
        let vault = &balance.offline_vault;
        vault.base_max_hours.saturating_add(
            u64::from(self.building_tier(HUB_BUILDING_ID))
                .saturating_mul(vault.extra_hours_per_hall_tier),
        )
    }

    /// Computes accumulated passive harvests earned while offline (`None` if the absence is too
    /// short or no building is rebuilt).
    pub fn compute_offline_vault(
        &self,
        buildings: &[BuildingDef],
        last_saved_unix_secs: u64,
        now_secs: u64,
        balance: &BalanceConfig,
    ) -> Option<OfflineVaultSummary> {
        if last_saved_unix_secs == 0 || now_secs <= last_saved_unix_secs {
            return None;
        }
        let elapsed_secs = now_secs.saturating_sub(last_saved_unix_secs);
        if elapsed_secs < balance.offline_vault.min_absence_secs {
            return None;
        }
        let max_hours = self.offline_vault_max_hours(balance);
        let capped_secs = elapsed_secs.min(max_hours.saturating_mul(3_600));
        let cycles = capped_secs
            .checked_div(balance.offline_vault.cycle_secs)
            .map_or(0, |cycles| u32::try_from(cycles).unwrap_or(u32::MAX));
        if cycles == 0 {
            return None;
        }
        let mut per_cycle = ResourceBundle::default();
        for def in buildings {
            per_cycle.add(&self.harvest_reward(def));
        }
        let rewards = ResourceBundle {
            wood: per_cycle.wood.saturating_mul(cycles),
            stone: per_cycle.stone.saturating_mul(cycles),
            gold: per_cycle.gold.saturating_mul(cycles),
            mead: per_cycle.mead.saturating_mul(cycles),
        };
        if rewards.is_zero() {
            return None;
        }
        Some(OfflineVaultSummary {
            elapsed_secs,
            capped_secs,
            max_hours,
            cycles,
            rewards,
        })
    }

    /// Grants the offline vault spoils and resets active harvest timers to `now_secs`.
    pub fn claim_offline_vault(
        &mut self,
        summary: &OfflineVaultSummary,
        buildings: &[BuildingDef],
        now_secs: u64,
    ) {
        self.resources.add(&summary.rewards);
        for def in buildings {
            if self.building_tier(&def.id) > 0 {
                self.last_harvest_unix_secs.insert(def.id.clone(), now_secs);
            }
        }
    }

    /// Claims one completed daily bounty, granting its resources and Skald XP.
    pub fn try_claim_bounty(&mut self, idx: usize) -> Option<(ResourceBundle, u32)> {
        let bounty = self.daily_bounties.bounties.get_mut(idx)?;
        if !bounty.is_claimable() {
            return None;
        }
        bounty.claimed = true;
        let reward = bounty.reward;
        let xp = bounty.skald_xp;
        self.resources.add(&reward);
        self.skald_pass.add_xp(xp);
        Some((reward, xp))
    }

    /// Rolls the bounty board over to `day_index`, first paying every completed bounty that was
    /// left unclaimed. Returns what was paid (zero when nothing was).
    pub fn ensure_daily_bounties(&mut self, day_index: u64) -> ResourceBundle {
        let mut paid = ResourceBundle::default();
        if self.daily_bounties.is_replaced_by(day_index) {
            for idx in 0..self.daily_bounties.bounties.len() {
                if let Some((reward, _)) = self.try_claim_bounty(idx) {
                    paid.add(&reward);
                }
            }
        }
        self.daily_bounties.ensure_for_day(day_index);
        paid
    }

    /// Claims one unlocked tier (`1..=10`) on the free Skald's Path reward track.
    pub fn try_claim_skald_tier(
        &mut self,
        tier: u8,
    ) -> Option<(ResourceBundle, Option<ActiveTool>, u32)> {
        self.skald_pass
            .try_claim_tier(tier, &mut self.resources, &mut self.tools, &mut self.glory)
    }

    /// Claims every currently unlocked and unclaimed Skald's Path tier, returning
    /// `(claimed_count, total_resources, granted_tools, total_glory)`.
    pub fn try_claim_all_skald_tiers(&mut self) -> (usize, ResourceBundle, Vec<ActiveTool>, u32) {
        let mut count = 0usize;
        let mut total_res = ResourceBundle::default();
        let mut tools = Vec::new();
        let mut total_glory = 0u32;
        for tier in 1..=crate::retention::SKALD_PASS_TIERS {
            if let Some((res, tool_opt, glory)) = self.try_claim_skald_tier(tier) {
                count += 1;
                total_res.add(&res);
                if let Some(tool) = tool_opt {
                    tools.push(tool);
                }
                total_glory = total_glory.saturating_add(glory);
            }
        }
        (count, total_res, tools, total_glory)
    }

    /// Advances the free Skald's Path to the next prestige cycle once all 10 tiers are claimed.
    pub fn try_advance_skald_cycle(&mut self) -> bool {
        self.skald_pass.try_advance_cycle()
    }

    /// True once every scripted Saga quest has been claimed and Endless Jarl's Decrees take over.
    pub fn is_endless_decree_active(&self, quests: &[QuestDef]) -> bool {
        self.active_quest(quests).is_none()
    }

    /// True when Endless Jarl's Decrees are active and the current decree target has been met.
    pub fn is_endless_decree_ready(&self, quests: &[QuestDef]) -> bool {
        self.is_endless_decree_active(quests) && self.endless_decree.is_ready()
    }

    /// Records progress toward the current Endless Jarl's Decree when scripted Saga quests are done.
    pub fn record_endless_decree_progress(
        &mut self,
        quests: &[QuestDef],
        kind: EndlessDecreeKind,
        amount: u32,
    ) {
        if self.is_endless_decree_active(quests) {
            self.endless_decree.record(kind, amount);
        }
    }

    /// Claims the completed Endless Jarl's Decree and rolls the next one.
    pub fn try_claim_endless_decree(
        &mut self,
        quests: &[QuestDef],
    ) -> Option<(ResourceBundle, Option<ActiveTool>, u32)> {
        if !self.is_endless_decree_active(quests) {
            return None;
        }
        self.endless_decree
            .try_claim(&mut self.resources, &mut self.tools, &mut self.glory)
    }

    /// Total claimable Daily Bounties, Skald's Path tiers, and Skald cycle rollover action.
    pub fn claimable_bounties_and_pass_count(&self) -> usize {
        self.daily_bounties
            .claimable_count()
            .saturating_add(self.skald_pass.claimable_count())
            .saturating_add(usize::from(self.skald_pass.can_advance_cycle()))
    }

    /// Returns effective max endurance including Great Hall bonus.
    pub fn max_energy(&self, balance: &BalanceConfig) -> u32 {
        balance
            .max_energy
            .saturating_add(self.compute_bonuses(balance).extra_max_energy)
    }

    /// Returns passive harvest output for a rebuilt building based on its RON `harvest_per_tier`,
    /// building tier, 4/5-star Building Mastery harvest perks, and Yggdrasil Wonder bonus.
    pub fn harvest_reward(&self, def: &BuildingDef) -> ResourceBundle {
        let tier = self.building_tier(&def.id);
        if tier == 0 {
            return ResourceBundle::default();
        }
        let bonus_pct = self
            .building_mastery_harvest_pct(&def.id)
            .saturating_add(wonder_harvest_bonus_pct(self.wonder_stage));
        let scale = |base: u32| -> u32 {
            let v = base.saturating_mul(tier);
            if v == 0 || bonus_pct == 0 {
                v
            } else {
                v.saturating_add((v.saturating_mul(bonus_pct)).div_ceil(100))
            }
        };
        ResourceBundle {
            wood: scale(def.harvest_per_tier.wood),
            stone: scale(def.harvest_per_tier.stone),
            gold: scale(def.harvest_per_tier.gold),
            mead: scale(def.harvest_per_tier.mead),
        }
    }

    /// Returns remaining seconds until a rebuilt building's next passive harvest (`Some(0)` when ready, `None` if ruined).
    pub fn harvest_remaining_secs(
        &self,
        building_id: &str,
        now_secs: u64,
        balance: &BalanceConfig,
    ) -> Option<u64> {
        if self.building_tier(building_id) == 0 || balance.harvest_interval_seconds == 0 {
            return None;
        }
        let last = self
            .last_harvest_unix_secs
            .get(building_id)
            .copied()
            .unwrap_or(0);
        let elapsed = now_secs.saturating_sub(last);
        Some(balance.harvest_interval_seconds.saturating_sub(elapsed))
    }

    /// Returns true when a rebuilt building has a passive resource harvest ready to collect.
    pub fn is_harvest_ready(
        &self,
        building_id: &str,
        now_secs: u64,
        balance: &BalanceConfig,
    ) -> bool {
        self.harvest_remaining_secs(building_id, now_secs, balance) == Some(0)
    }

    /// Collects a building's ready passive resource harvest and resets its timer.
    pub fn try_collect_harvest(
        &mut self,
        def: &BuildingDef,
        now_secs: u64,
        balance: &BalanceConfig,
    ) -> Option<ResourceBundle> {
        if !self.is_harvest_ready(&def.id, now_secs, balance) {
            return None;
        }
        let reward = self.harvest_reward(def);
        if reward.is_zero() {
            return None;
        }
        self.resources.add(&reward);
        self.last_harvest_unix_secs.insert(def.id.clone(), now_secs);
        Some(reward)
    }

    /// Attempts to upgrade a building, deducting resources and granting clan glory and concrete perks.
    pub fn try_upgrade_building(
        &mut self,
        def: &BuildingDef,
        balance: &BalanceConfig,
    ) -> Result<u32, &'static str> {
        if !self.is_building_unlocked(def) {
            return Err("city.panel.building.locked");
        }
        let Some(cost) = self.next_upgrade_cost(def) else {
            return Err("city.button.max_level");
        };
        if !self.resources.can_afford(&cost) {
            return Err("city.error.not_enough_resources");
        }
        self.resources.subtract(&cost);
        let new_tier = self.building_tier(&def.id).saturating_add(1);
        self.building_tiers.insert(def.id.clone(), new_tier);
        self.glory = self.glory.saturating_add(def.glory_per_tier);
        for perk in &def.upgrade_perks {
            match *perk {
                UpgradePerk::GrantTool(tool) => self.tools.grant_one(tool),
                UpgradePerk::GainMaxEnergyBonus => {
                    self.energy = self
                        .energy
                        .saturating_add(balance.great_hall_energy_per_tier);
                }
                UpgradePerk::RefillEnergy => {
                    let cap = self.max_energy(balance);
                    self.energy = self.energy.max(cap);
                }
            }
        }
        Ok(new_tier)
    }

    /// True once every Fjord building has been restored to at least Tier 1 (or Wonder/Ascension progress exists).
    pub fn is_wonder_unlocked(&self, buildings: &[BuildingDef]) -> bool {
        self.realm_era > 0
            || self.wonder_stage > 0
            || (!buildings.is_empty() && buildings.iter().all(|b| self.building_tier(&b.id) >= 1))
    }

    /// Current thematic Realm determined by `realm_era`.
    pub const fn realm_theme(&self) -> RealmTheme {
        RealmTheme::for_era(self.realm_era)
    }

    /// True once every building in the current Realm has reached its max tier.
    pub fn can_ascend_realm(&self, buildings: &[BuildingDef]) -> bool {
        !buildings.is_empty()
            && buildings
                .iter()
                .all(|b| self.building_tier(&b.id) >= b.max_tier)
    }

    /// Sails to the next Realm Era, preserving permanent progression and resetting Fjord building tiers.
    pub fn try_ascend_realm(
        &mut self,
        buildings: &[BuildingDef],
        balance: &BalanceConfig,
    ) -> Result<(u32, u32), &'static str> {
        if !self.can_ascend_realm(buildings) {
            return Err("city.ascension.locked");
        }
        self.realm_era = self.realm_era.saturating_add(1);
        let glory_awarded = realm_ascension_glory_reward(self.realm_era);
        self.glory = self.glory.saturating_add(glory_awarded);
        let keep = REALM_ASCENSION_KEEP_RESOURCE_PCT;
        self.resources = ResourceBundle {
            wood: (self.resources.wood.saturating_mul(keep) / 100).max(balance.starting_wood),
            stone: (self.resources.stone.saturating_mul(keep) / 100).max(balance.starting_stone),
            gold: (self.resources.gold.saturating_mul(keep) / 100).max(balance.starting_gold),
            mead: (self.resources.mead.saturating_mul(keep) / 100).max(balance.starting_mead),
        };
        self.building_tiers.clear();
        self.last_harvest_unix_secs.clear();
        self.energy = self.max_energy(balance);
        Ok((self.realm_era, glory_awarded))
    }

    /// Returns the resource cost to infuse Yggdrasil Wonder to its next stage, or `None` when maxed.
    pub fn next_wonder_cost(&self) -> Option<ResourceBundle> {
        if self.wonder_stage >= WONDER_MAX_STAGE {
            None
        } else {
            Some(wonder_upgrade_cost(self.wonder_stage.saturating_add(1)))
        }
    }

    /// Infuses the Yggdrasil World-Tree Wonder to the next stage, returning `(new_stage, glory, tool)`.
    pub fn try_upgrade_wonder(
        &mut self,
        buildings: &[BuildingDef],
    ) -> Result<(u8, u32, Option<ActiveTool>), &'static str> {
        if !self.is_wonder_unlocked(buildings) {
            return Err("city.wonder.locked");
        }
        let Some(cost) = self.next_wonder_cost() else {
            return Err("city.button.max_level");
        };
        if !self.resources.can_afford(&cost) {
            return Err("city.error.not_enough_resources");
        }
        self.resources.subtract(&cost);
        let prev_energy_bonus = wonder_extra_max_energy(self.wonder_stage);
        let new_stage = self.wonder_stage.saturating_add(1);
        self.wonder_stage = new_stage;
        let energy_gain = wonder_extra_max_energy(new_stage).saturating_sub(prev_energy_bonus);
        self.energy = self.energy.saturating_add(energy_gain);
        let glory = wonder_glory_reward(new_stage);
        self.glory = self.glory.saturating_add(glory);
        let tool = wonder_milestone_tool(new_stage);
        if let Some(t) = tool {
            self.tools.grant_one(t);
        }
        Ok((new_stage, glory, tool))
    }

    /// Crafts one charge of an active tool using village resources.
    pub fn try_craft_tool(&mut self, recipe: &ToolRecipeDef) -> Result<u32, &'static str> {
        if !self.resources.can_afford(&recipe.cost) {
            return Err("city.error.not_enough_resources");
        }
        self.resources.subtract(&recipe.cost);
        self.tools.grant_one(recipe.tool);
        Ok(self.tools.count(recipe.tool))
    }

    /// Returns the current tier (0 = uncrafted, 1..=3 = crafted/upgraded) of an amulet.
    pub fn amulet_tier(&self, amulet_id: &str) -> u8 {
        if let Some(&t) = self.amulet_tiers.get(amulet_id) {
            return t.min(MAX_AMULET_TIER);
        }
        if self.crafted_amulets.contains(amulet_id) {
            1
        } else {
            0
        }
    }

    /// Returns the resource cost to craft (tier 0->1) or upgrade (tier 1->2, 2->3) an amulet.
    pub fn amulet_next_cost(&self, amulet: &AmuletDef) -> Option<ResourceBundle> {
        let tier = self.amulet_tier(&amulet.id);
        if tier >= MAX_AMULET_TIER {
            return None;
        }
        let mult = (tier as u32) + 1;
        Some(ResourceBundle {
            wood: amulet.cost.wood * mult,
            stone: amulet.cost.stone * mult,
            gold: amulet.cost.gold * mult,
            mead: amulet.cost.mead * mult,
        })
    }

    /// Crafts a Nordic Amulet (tier 1) or equips it if already crafted.
    pub fn try_craft_amulet(
        &mut self,
        amulet: &AmuletDef,
        balance: &BalanceConfig,
    ) -> Result<(), &'static str> {
        if self.crafted_amulets.contains(&amulet.id) {
            self.equip_primary_amulet(&amulet.id);
            return Ok(());
        }
        if !self.resources.can_afford(&amulet.cost) {
            return Err("city.error.not_enough_resources");
        }
        self.resources.subtract(&amulet.cost);
        self.crafted_amulets.insert(amulet.id.clone());
        self.amulet_tiers.insert(amulet.id.clone(), 1);
        self.equipped_amulet = Some(amulet.id.clone());
        self.glory = self.glory.saturating_add(balance.amulet_glory);
        Ok(())
    }

    /// Upgrades an already crafted amulet to the next tier (up to `MAX_AMULET_TIER`).
    pub fn try_upgrade_amulet(
        &mut self,
        amulet: &AmuletDef,
        balance: &BalanceConfig,
    ) -> Result<u8, &'static str> {
        let current = self.amulet_tier(&amulet.id);
        if current == 0 {
            self.try_craft_amulet(amulet, balance)?;
            return Ok(1);
        }
        let Some(cost) = self.amulet_next_cost(amulet) else {
            return Err("city.button.max_level");
        };
        if !self.resources.can_afford(&cost) {
            return Err("city.error.not_enough_resources");
        }
        self.resources.subtract(&cost);
        let next = (current + 1).min(MAX_AMULET_TIER);
        self.amulet_tiers.insert(amulet.id.clone(), next);
        self.glory = self.glory.saturating_add(balance.amulet_glory);
        Ok(next)
    }

    /// Puts an amulet in the primary slot; taking it from the second slot swaps the two.
    fn equip_primary_amulet(&mut self, amulet_id: &str) {
        let previous = self.equipped_amulet.replace(amulet_id.to_string());
        if self.equipped_amulet_secondary.as_deref() == Some(amulet_id) {
            self.equipped_amulet_secondary = previous;
        }
    }

    /// Moves the primary slot to the next crafted amulet that the second slot does not hold.
    pub fn cycle_primary_amulet(&mut self, amulets: &[AmuletDef]) {
        let choices: Vec<&str> = amulets
            .iter()
            .map(|a| a.id.as_str())
            .filter(|id| {
                self.amulet_tier(id) > 0 && self.equipped_amulet_secondary.as_deref() != Some(*id)
            })
            .collect();
        if choices.is_empty() {
            return;
        }
        let next = self
            .equipped_amulet
            .as_deref()
            .and_then(|current| choices.iter().position(|id| *id == current))
            .map_or(0, |i| (i + 1) % choices.len());
        self.equipped_amulet = Some(choices[next].to_string());
    }

    /// Scales an amulet's base effect to an explicit tier (`1..=3`).
    pub fn scaled_amulet_effect_for_tier(def: &AmuletDef, tier: u8) -> AmuletEffect {
        let extra_tiers = tier.max(1).saturating_sub(1) as u32;
        let step = |default: u32| def.tier_step.unwrap_or(default);
        match def.effect {
            AmuletEffect::ResourceBonusPct(base) => AmuletEffect::ResourceBonusPct(
                base + extra_tiers * step(DEFAULT_AMULET_RESOURCE_PER_TIER),
            ),
            AmuletEffect::ExtraMoves(base) => {
                AmuletEffect::ExtraMoves(base + extra_tiers * step(DEFAULT_AMULET_MOVES_PER_TIER))
            }
            AmuletEffect::ScoreBonusPct(base) => AmuletEffect::ScoreBonusPct(
                base + extra_tiers * step(DEFAULT_AMULET_SCORE_PER_TIER),
            ),
            AmuletEffect::ExtraTimePct(base) => {
                AmuletEffect::ExtraTimePct(base + extra_tiers * step(DEFAULT_AMULET_TIME_PER_TIER))
            }
            AmuletEffect::StartingBoosters(base) => AmuletEffect::StartingBoosters(
                base + extra_tiers * step(DEFAULT_AMULET_BOOSTERS_PER_TIER),
            ),
        }
    }

    /// Scales an amulet's base effect by its current tier (`1..=3`).
    pub fn scaled_amulet_effect(&self, def: &AmuletDef) -> AmuletEffect {
        Self::scaled_amulet_effect_for_tier(def, self.amulet_tier(&def.id).max(1))
    }

    /// Returns the passive effect of the currently equipped amulet, scaled by its tier (1..=3).
    pub fn active_amulet_effect(&self, amulets: &[AmuletDef]) -> Option<AmuletEffect> {
        let id = self.equipped_amulet.as_deref()?;
        if self.amulet_tier(id) == 0 {
            return None;
        }
        let def = amulets.iter().find(|a| a.id == id)?;
        Some(self.scaled_amulet_effect(def))
    }

    /// True once the Great Hall reaches Tier 2 (or after Ascending once), unlocking the second Amulet Band slot.
    pub fn is_secondary_amulet_unlocked(&self) -> bool {
        self.building_tier(HUB_BUILDING_ID) >= 2 || self.realm_era >= 1
    }

    /// Equips or unequips a crafted amulet in the secondary Runic Band slot.
    pub fn try_equip_secondary_amulet(&mut self, amulet_id: &str) -> Result<(), &'static str> {
        if !self.is_secondary_amulet_unlocked() {
            return Err("city.panel.amulets.slot2_locked");
        }
        if !self.crafted_amulets.contains(amulet_id) {
            return Err("city.error.not_enough_resources");
        }
        if self.equipped_amulet_secondary.as_deref() == Some(amulet_id) {
            self.equipped_amulet_secondary = None;
            return Ok(());
        }
        if self.equipped_amulet.as_deref() == Some(amulet_id) {
            self.equipped_amulet = self.equipped_amulet_secondary.take();
        }
        self.equipped_amulet_secondary = Some(amulet_id.to_string());
        Ok(())
    }

    /// Returns the passive effect of the secondary equipped amulet when unlocked and distinct.
    pub fn secondary_amulet_effect(&self, amulets: &[AmuletDef]) -> Option<AmuletEffect> {
        if !self.is_secondary_amulet_unlocked() {
            return None;
        }
        let id = self.equipped_amulet_secondary.as_deref()?;
        if self.equipped_amulet.as_deref() == Some(id) || self.amulet_tier(id) == 0 {
            return None;
        }
        let def = amulets.iter().find(|a| a.id == id)?;
        Some(self.scaled_amulet_effect(def))
    }

    /// Computes active Patron + Amulet and Dual Tier-3 Amulet Divine Synergies.
    pub fn active_synergies(&self) -> Vec<DivineSynergy> {
        let mut equipped = Vec::new();
        if let Some(id) = self.equipped_amulet.as_deref() {
            equipped.push(id);
        }
        if self.is_secondary_amulet_unlocked() {
            if let Some(id) = self.equipped_amulet_secondary.as_deref() {
                if !equipped.contains(&id) {
                    equipped.push(id);
                }
            }
        }
        let has = |target: &str| equipped.contains(&target);
        let mut out = Vec::new();
        match self.selected_patron {
            PatronGod::Thor if has("amulet_thor") || has("amulet_odin") => {
                out.push(DivineSynergy::Thunderforge);
            }
            PatronGod::Freya if has("amulet_freya") => {
                out.push(DivineSynergy::GoldenHarvest);
            }
            PatronGod::Loki if has("amulet_vidar") || has("amulet_heimdall") => {
                out.push(DivineSynergy::TricksterTempo);
            }
            PatronGod::Odin if has("amulet_odin") || has("amulet_heimdall") => {
                out.push(DivineSynergy::AllfatherSight);
            }
            _ => {}
        }
        if equipped.len() >= 2
            && equipped
                .iter()
                .all(|id| self.amulet_tier(id) >= MAX_AMULET_TIER)
        {
            out.push(DivineSynergy::TwinRunes);
        }
        out
    }

    /// Brews a single-raid Runeforge War Draught for the next expedition/raid.
    pub fn try_brew_war_draught(&mut self, draught: WarDraught) -> Result<(), &'static str> {
        match self.active_war_draught {
            Some(active) if active == draught => return Err("city.panel.shop.draught_active"),
            Some(_) => return Err("city.panel.shop.draught_busy"),
            None => {}
        }
        let cost = draught.cost();
        if !self.resources.can_afford(&cost) {
            return Err("city.error.not_enough_resources");
        }
        self.resources.subtract(&cost);
        self.active_war_draught = Some(draught);
        Ok(())
    }

    /// Consumes endurance to launch a Match-3 level.
    pub fn try_spend_energy(&mut self, balance: &BalanceConfig) -> bool {
        if self.energy >= balance.energy_cost_per_level {
            self.energy -= balance.energy_cost_per_level;
            true
        } else {
            false
        }
    }

    /// Restores endurance up to the effective cap (including Great Hall bonus).
    pub fn regenerate_energy(&mut self, amount: u32, balance: &BalanceConfig) {
        let cap = self.max_energy(balance);
        self.energy = self.energy.saturating_add(amount).min(cap);
    }

    /// Drinks Mead to immediately restore Endurance so players are never soft-locked.
    pub fn try_drink_mead(&mut self, balance: &BalanceConfig) -> Result<u32, &'static str> {
        let cap = self.max_energy(balance);
        if self.energy >= cap {
            return Ok(self.energy);
        }
        if self.resources.mead < balance.mead_refill_cost {
            return Err("city.error.not_enough_resources");
        }
        self.resources.mead -= balance.mead_refill_cost;
        self.energy = self
            .energy
            .saturating_add(balance.mead_refill_energy)
            .min(cap);
        Ok(self.energy)
    }

    /// Applies offline endurance regeneration based on elapsed seconds since last save.
    pub fn apply_offline_energy_regen(&mut self, elapsed_secs: u64, balance: &BalanceConfig) {
        if balance.energy_regen_seconds == 0 || elapsed_secs == 0 {
            return;
        }
        let speed_pct = 100 + self.compute_bonuses(balance).energy_regen_speed_pct as u64;
        let effective_secs = elapsed_secs.saturating_mul(speed_pct) / 100;
        let gained =
            u32::try_from(effective_secs / balance.energy_regen_seconds).unwrap_or(u32::MAX);
        if gained > 0 {
            self.regenerate_energy(gained, balance);
        }
    }

    /// Records a Match-3 victory, granting earned rewards, mastery progress, stars, and a free tool per new star.
    pub fn record_level_victory(
        &mut self,
        building_id: &str,
        level_id: &str,
        stars: u8,
        rewards: &ResourceBundle,
        balance: &BalanceConfig,
    ) {
        self.resources.add(rewards);
        self.completed_levels.insert(level_id.to_string());
        let entry = self
            .level_best_stars
            .entry(level_id.to_string())
            .or_insert(0);
        *entry = (*entry).max(stars.clamp(1, MAX_LEVEL_STARS));

        let prev_stars = self.building_mastery_stars(building_id);
        let wins = self
            .building_wins
            .entry(building_id.to_string())
            .or_insert(0);
        *wins = wins.saturating_add(1);
        let new_stars = self.building_mastery_stars(building_id);
        if new_stars > prev_stars {
            let ladder = &balance.mastery_star_tools;
            let rung = usize::from(new_stars).saturating_sub(1);
            if let Some(&tool) = ladder.get(rung).or_else(|| ladder.last()) {
                self.tools.grant_one(tool);
            }
        }
        self.glory = self.glory.saturating_add(balance.victory_glory);
        self.stats.total_victories = self.stats.total_victories.saturating_add(1);
        self.bump_win_streak();
    }

    /// True when the stage can be played: the voyage is open and every earlier stage is
    /// cleared. A cleared stage stays open.
    pub fn is_voyage_stage_unlocked(&self, voyage: &[VoyageRealmDef], stage_id: &str) -> bool {
        if !self.is_mode_unlocked(PlayMode::Voyage) {
            return false;
        }
        let mut previous_cleared = true;
        for (_, stage) in voyage_stages(voyage) {
            let cleared = self.completed_levels.contains(&stage.id);
            if stage.id == stage_id {
                return cleared || previous_cleared;
            }
            previous_cleared = cleared;
        }
        false
    }

    /// First unlocked stage not yet cleared, `None` when the voyage is locked or finished.
    pub fn voyage_next_stage<'a>(
        &self,
        voyage: &'a [VoyageRealmDef],
    ) -> Option<&'a VoyageStageDef> {
        voyage_stages(voyage)
            .map(|(_, stage)| stage)
            .find(|stage| !self.completed_levels.contains(&stage.id))
            .filter(|stage| self.is_voyage_stage_unlocked(voyage, &stage.id))
    }

    /// Best stars held across the stages of a realm.
    pub fn voyage_realm_stars(&self, realm: &VoyageRealmDef) -> u32 {
        realm
            .stages
            .iter()
            .map(|stage| u32::from(self.level_stars(&stage.id)))
            .sum()
    }

    /// Best stars held across the whole voyage.
    pub fn voyage_total_stars(&self, voyage: &[VoyageRealmDef]) -> u32 {
        voyage
            .iter()
            .map(|realm| self.voyage_realm_stars(realm))
            .sum()
    }

    fn is_voyage_realm_cleared(&self, realm: &VoyageRealmDef) -> bool {
        realm
            .stages
            .iter()
            .all(|stage| self.completed_levels.contains(&stage.id))
    }

    /// Records a voyage victory: the whole reward on a first clear, a share of it on a replay,
    /// plus a bonus for each newly earned star. Boss stages pay no raid reward.
    ///
    /// `rewards` is what the session earned. Returns `None` for an unknown stage. Board
    /// progress shared by every mode (bounties, Skald XP) stays with the caller, as for
    /// village levels.
    pub fn record_voyage_victory(
        &mut self,
        voyage: &[VoyageRealmDef],
        stage_id: &str,
        stars: u8,
        rewards: &ResourceBundle,
        balance: &BalanceConfig,
    ) -> Option<VoyageVictory> {
        let (realm, _) = voyage_stages(voyage).find(|(_, stage)| stage.id == stage_id)?;
        let tuning = &balance.voyage;
        let was_realm_cleared = self.is_voyage_realm_cleared(realm);
        let first_clear = self.completed_levels.insert(stage_id.to_string());
        let stars = stars.clamp(1, MAX_LEVEL_STARS);
        let previous_stars = self.level_stars(stage_id);
        let best_stars = previous_stars.max(stars);
        self.level_best_stars
            .insert(stage_id.to_string(), best_stars);

        let share_pct = if first_clear {
            100
        } else {
            tuning.replay_reward_pct
        };
        let share = |amount: u32| -> u32 {
            u32::try_from(u64::from(amount) * u64::from(share_pct) / 100).unwrap_or(u32::MAX)
        };
        let mut granted = ResourceBundle {
            wood: share(rewards.wood),
            stone: share(rewards.stone),
            gold: share(rewards.gold),
            mead: share(rewards.mead),
        };
        let mut glory = share(balance.victory_glory);
        for _ in previous_stars..best_stars {
            granted.add(&tuning.new_star_reward);
            glory = glory.saturating_add(tuning.new_star_glory);
        }

        self.resources.add(&granted);
        self.glory = self.glory.saturating_add(glory);
        self.stats.total_victories = self.stats.total_victories.saturating_add(1);
        self.bump_win_streak();
        self.clear_level_fail_streak(stage_id);
        Some(VoyageVictory {
            first_clear,
            stars,
            best_stars,
            rewards: granted,
            glory,
            realm_completed: !was_realm_cleared && self.is_voyage_realm_cleared(realm),
        })
    }

    /// Chests whose star total is reached and that are still closed, as `(chest id, chest)`.
    pub fn claimable_voyage_chests<'a>(
        &self,
        voyage: &'a [VoyageRealmDef],
    ) -> Vec<(String, &'a VoyageChestDef)> {
        let mut claimable = Vec::new();
        for realm in voyage {
            let stars = self.voyage_realm_stars(realm);
            for (index, chest) in realm.chests.iter().enumerate() {
                let id = voyage_chest_id(&realm.id, index);
                if stars >= chest.stars && !self.claimed_voyage_chests.contains(&id) {
                    claimable.push((id, chest));
                }
            }
        }
        claimable
    }

    /// Opens a claimable chest and grants its content.
    pub fn try_claim_voyage_chest<'a>(
        &mut self,
        voyage: &'a [VoyageRealmDef],
        chest_id: &str,
    ) -> Option<&'a VoyageChestDef> {
        let chest = self
            .claimable_voyage_chests(voyage)
            .into_iter()
            .find(|(id, _)| id == chest_id)
            .map(|(_, chest)| chest)?;
        self.claimed_voyage_chests.insert(chest_id.to_string());
        self.resources.add(&chest.reward);
        self.tools.add(&chest.tools);
        self.glory = self.glory.saturating_add(chest.glory);
        Some(chest)
    }

    /// Returns true when today's Daily Trial has not yet been completed.
    pub fn is_daily_available(&self, day_index: u64) -> bool {
        self.stats.last_daily_day_index < day_index
            && !self.daily_trial_paid_days.contains(day_index)
    }

    /// Applies the default Daily Trial streak multiplier (`+10%` per consecutive day beyond day 1).
    pub fn scale_daily_rewards(rewards: &ResourceBundle, streak: u32) -> ResourceBundle {
        Self::scale_by_pct(rewards, streak, DEFAULT_DAILY_STREAK_BONUS_PCT_PER_DAY)
    }

    /// Applies the Daily Trial streak multiplier using the balance percent per extra streak day.
    pub fn scale_daily_rewards_with(
        rewards: &ResourceBundle,
        streak: u32,
        balance: &BalanceConfig,
    ) -> ResourceBundle {
        Self::scale_by_pct(rewards, streak, balance.daily_streak_bonus_pct_per_day)
    }

    /// Scales a reward bundle by `pct_per_day` percent for each streak day beyond the first.
    fn scale_by_pct(rewards: &ResourceBundle, streak: u32, pct_per_day: u32) -> ResourceBundle {
        let streak_bonus_pct = u128::from(streak.saturating_sub(1)) * u128::from(pct_per_day);
        let scale = |base: u32| -> u32 {
            let bonus = u128::from(base) * streak_bonus_pct / 100;
            u32::try_from(u128::from(base) + bonus).unwrap_or(u32::MAX)
        };
        ResourceBundle {
            wood: scale(rewards.wood),
            stone: scale(rewards.stone),
            gold: scale(rewards.gold),
            mead: scale(rewards.mead),
        }
    }

    /// Marks today's Daily Trial as completed, updating streak and granting escalating rewards.
    pub fn record_daily_victory(
        &mut self,
        day_index: u64,
        rewards: &ResourceBundle,
        balance: &BalanceConfig,
    ) -> u32 {
        let new_streak = if self.stats.last_daily_day_index >= day_index {
            // An older day never breaks the streak.
            self.stats.daily_streak.max(1)
        } else if day_index.checked_sub(1).is_some_and(|yesterday| {
            (self.stats.last_daily_day_index == yesterday && yesterday > 0)
                || self.daily_trial_paid_days.contains(yesterday)
        }) {
            (self.stats.daily_streak % MAX_DAILY_STREAK_CYCLE).saturating_add(1)
        } else {
            1
        };
        let scaled_rewards = Self::scale_daily_rewards_with(rewards, new_streak, balance);
        self.resources.add(&scaled_rewards);
        self.stats.last_daily_day_index = self.stats.last_daily_day_index.max(day_index);
        self.daily_trial_paid_days.insert(day_index);
        self.stats.daily_streak = new_streak;
        self.stats.best_daily_streak = self.stats.best_daily_streak.max(new_streak);
        self.stats.daily_completions = self.stats.daily_completions.saturating_add(1);
        self.stats.total_victories = self.stats.total_victories.saturating_add(1);
        for reward in &balance.daily_streak_tool_rewards {
            if new_streak >= reward.min_streak {
                self.tools.grant_one(reward.tool);
            }
        }
        self.glory = self.glory.saturating_add(balance.daily_glory);
        self.bump_win_streak();
        new_streak
    }

    /// Evaluates whether a quest condition is currently satisfied.
    pub fn is_quest_ready(&self, quest: &QuestDef) -> bool {
        if self.claimed_quests.contains(&quest.id) {
            return false;
        }
        match &quest.condition {
            QuestCondition::WinBuildingLevel { building_id, wins } => {
                self.building_wins(building_id) >= *wins
            }
            QuestCondition::WinSpecificLevel { level_id } => {
                self.completed_levels.contains(level_id)
            }
            QuestCondition::ReachBuildingTier { building_id, tier } => {
                self.building_tier(building_id) >= *tier
            }
            QuestCondition::CraftAnyAmulet => !self.crafted_amulets.is_empty(),
            QuestCondition::ClaimAnyCollection => !self.claimed_collections.is_empty(),
            QuestCondition::CompleteDailyTrials { count } => self.stats.daily_completions >= *count,
            QuestCondition::DefeatBosses { count } => {
                self.stats.bosses_defeated >= *count || self.defeated_bosses.len() as u32 >= *count
            }
            QuestCondition::ReachExpeditionWave { wave } => {
                self.stats.best_expedition_wave >= *wave
            }
        }
    }

    /// Returns the first unclaimed Saga quest.
    pub fn active_quest<'a>(&self, quests: &'a [QuestDef]) -> Option<&'a QuestDef> {
        quests.iter().find(|q| !self.claimed_quests.contains(&q.id))
    }

    /// Returns `(current, target)` progress for `quest`, matching `is_quest_ready` semantics.
    pub fn quest_progress(&self, quest: &QuestDef) -> (u32, u32) {
        let (cur, target) = match &quest.condition {
            QuestCondition::WinBuildingLevel { building_id, wins } => {
                (self.building_wins(building_id), (*wins).max(1))
            }
            QuestCondition::WinSpecificLevel { level_id } => {
                (u32::from(self.completed_levels.contains(level_id)), 1)
            }
            QuestCondition::ReachBuildingTier { building_id, tier } => {
                (self.building_tier(building_id), (*tier).max(1))
            }
            QuestCondition::CraftAnyAmulet => (u32::from(!self.crafted_amulets.is_empty()), 1),
            QuestCondition::ClaimAnyCollection => {
                (u32::from(!self.claimed_collections.is_empty()), 1)
            }
            QuestCondition::CompleteDailyTrials { count } => {
                (self.stats.daily_completions, (*count).max(1))
            }
            QuestCondition::DefeatBosses { count } => (
                self.stats
                    .bosses_defeated
                    .max(self.defeated_bosses.len() as u32),
                (*count).max(1),
            ),
            QuestCondition::ReachExpeditionWave { wave } => {
                (self.stats.best_expedition_wave, (*wave).max(1))
            }
        };
        (cur.min(target), target)
    }

    /// Claims a completed quest's reward.
    pub fn try_claim_quest(&mut self, quest: &QuestDef, balance: &BalanceConfig) -> bool {
        if !self.is_quest_ready(quest) {
            return false;
        }
        self.claimed_quests.insert(quest.id.clone());
        self.resources.add(&quest.reward);
        self.glory = self.glory.saturating_add(balance.quest_glory);
        true
    }

    /// Discovers the next undiscovered relic preferring collections tied to `building_id`,
    /// falling back to any undiscovered relic so progress never stalls.
    pub fn discover_next_relic_for_building(
        &mut self,
        building_id: &str,
        collections: &[CollectionDef],
    ) -> Option<String> {
        for col in collections {
            let matches_building = col.source_building_ids.is_empty()
                || col.source_building_ids.iter().any(|b| b == building_id);
            if !matches_building {
                continue;
            }
            for (idx, rid) in col.relic_ids.iter().enumerate() {
                if !self.found_relics.contains(rid) {
                    self.found_relics.insert(rid.clone());
                    return col.relic_name_keys.get(idx).cloned();
                }
            }
        }
        self.discover_next_relic(collections)
    }

    /// Discovers the next undiscovered relic across all collections, returning its i18n name key.
    pub fn discover_next_relic(&mut self, collections: &[CollectionDef]) -> Option<String> {
        for col in collections {
            for (idx, rid) in col.relic_ids.iter().enumerate() {
                if !self.found_relics.contains(rid) {
                    self.found_relics.insert(rid.clone());
                    return col.relic_name_keys.get(idx).cloned();
                }
            }
        }
        None
    }

    /// Counts how many relics in a collection have been discovered.
    pub fn collection_found_count(&self, col: &CollectionDef) -> usize {
        col.relic_ids
            .iter()
            .filter(|rid| self.found_relics.contains(*rid))
            .count()
    }

    /// Returns how many times `col_id` has been charged and claimed.
    pub fn collection_charge_count(&self, col_id: &str) -> u32 {
        self.collection_charges.get(col_id).copied().unwrap_or(0)
    }

    /// Returns `(resources, tools, glory)` awarded on claiming `col` (full payout first time,
    /// scaled `COLLECTION_RECHARGE_REWARD_PCT` + 1 tool on repeat re-charges).
    pub fn collection_claim_reward(
        &self,
        col: &CollectionDef,
        balance: &BalanceConfig,
    ) -> (ResourceBundle, ToolInventory, u32) {
        if self.collection_charge_count(&col.id) == 0 {
            return (
                col.reward_resources,
                col.reward_tools,
                balance.collection_glory,
            );
        }
        let scale_res = |v: u32| -> u32 {
            if v == 0 {
                0
            } else {
                v.saturating_mul(COLLECTION_RECHARGE_REWARD_PCT)
                    .div_ceil(100)
            }
        };
        let res = ResourceBundle {
            wood: scale_res(col.reward_resources.wood),
            stone: scale_res(col.reward_resources.stone),
            gold: scale_res(col.reward_resources.gold),
            mead: scale_res(col.reward_resources.mead),
        };
        let mut tools = ToolInventory::default();
        let first_tool = [
            (col.reward_tools.mjolnir, ActiveTool::Mjolnir),
            (col.reward_tools.surtr_ember, ActiveTool::SurtrEmber),
            (col.reward_tools.loki_shuffle, ActiveTool::LokiShuffle),
            (col.reward_tools.thor_bolt, ActiveTool::ThorBolt),
            (col.reward_tools.bifrost_prism, ActiveTool::BifrostPrism),
            (col.reward_tools.drakkar_charge, ActiveTool::DrakkarCharge),
        ]
        .into_iter()
        .find(|(qty, _)| *qty > 0)
        .map(|(_, t)| t);
        if let Some(t) = first_tool {
            tools.grant_one(t);
        }
        let glory = balance
            .collection_glory
            .saturating_mul(COLLECTION_RECHARGE_REWARD_PCT)
            .div_ceil(100);
        (res, tools, glory)
    }

    /// Returns true if every relic in a collection is currently discovered and ready to claim.
    pub fn is_collection_ready(&self, col: &CollectionDef) -> bool {
        !col.relic_ids.is_empty() && self.collection_found_count(col) == col.relic_ids.len()
    }

    /// Returns the number of collection chests ready to claim.
    pub fn claimable_collection_count(&self, collections: &[CollectionDef]) -> usize {
        collections
            .iter()
            .filter(|c| self.is_collection_ready(c))
            .count()
    }

    /// Claims a completed Nine Realms collection chest and resets its relics for repeat charging.
    pub fn try_claim_collection(&mut self, col: &CollectionDef, balance: &BalanceConfig) -> bool {
        if !self.is_collection_ready(col) {
            return false;
        }
        let (res, tools, glory) = self.collection_claim_reward(col, balance);
        self.claimed_collections.insert(col.id.clone());
        let charges = self.collection_charges.entry(col.id.clone()).or_insert(0);
        *charges = charges.saturating_add(1);
        for rid in &col.relic_ids {
            self.found_relics.remove(rid);
        }
        self.resources.add(&res);
        self.tools.add(&tools);
        self.glory = self.glory.saturating_add(glory);
        true
    }

    /// Migrates legacy v5 saves where claimed collections lacked `collection_charges` entries.
    pub fn sanitize_collections(&mut self, collections: &[CollectionDef]) {
        for col in collections {
            if self.claimed_collections.contains(&col.id)
                && self.collection_charge_count(&col.id) == 0
            {
                self.collection_charges.insert(col.id.clone(), 1);
                for rid in &col.relic_ids {
                    self.found_relics.remove(rid);
                }
            }
        }
    }

    /// Returns lifetime relics collected across active charges and completed collection chests.
    pub fn total_relics_collected(&self, collections: &[CollectionDef]) -> usize {
        let charged: usize = collections
            .iter()
            .map(|c| self.collection_charge_count(&c.id) as usize * c.relic_ids.len())
            .sum();
        self.found_relics.len().saturating_add(charged)
    }

    /// Returns the first collection linked to `building_id`, if any.
    pub fn collection_for_building<'a>(
        &self,
        building_id: &str,
        collections: &'a [CollectionDef],
    ) -> Option<&'a CollectionDef> {
        collections
            .iter()
            .find(|c| c.source_building_ids.iter().any(|b| b == building_id))
    }

    /// Returns the collection containing `relic_key`, if any.
    pub fn collection_for_relic_key<'a>(
        relic_key: &str,
        collections: &'a [CollectionDef],
    ) -> Option<&'a CollectionDef> {
        collections
            .iter()
            .find(|c| c.relic_name_keys.iter().any(|k| k == relic_key))
    }

    /// Collects all ready passive building tributes at once.
    pub fn collect_all_harvests(
        &mut self,
        buildings: &[BuildingDef],
        now_secs: u64,
        balance: &BalanceConfig,
    ) -> (usize, ResourceBundle) {
        let mut count = 0usize;
        let mut total = ResourceBundle::default();
        for b in buildings {
            if let Some(r) = self.try_collect_harvest(b, now_secs, balance) {
                count += 1;
                total.add(&r);
            }
        }
        (count, total)
    }

    /// Records a Mythological Boss Raid victory using the boss's base reward bundle.
    pub fn record_boss_victory(&mut self, boss: &BossDef) {
        self.record_boss_victory_with_rewards(boss, &boss.reward_resources);
    }

    /// Records a Mythological Boss Raid victory with scaled spoils (Freya Fury, Amulets, Dock, Rank).
    pub fn record_boss_victory_with_rewards(&mut self, boss: &BossDef, rewards: &ResourceBundle) {
        self.resources.add(rewards);
        self.tools.add(&boss.reward_tools);
        self.glory = self.glory.saturating_add(boss.glory_reward);
        self.defeated_bosses.insert(boss.id.clone());
        self.stats.bosses_defeated = self.stats.bosses_defeated.saturating_add(1);
        self.stats.total_victories = self.stats.total_victories.saturating_add(1);
        self.bump_win_streak();
    }

    /// Records an Endless Drakkar Expedition wave victory and updates best wave record.
    pub fn record_expedition_wave(
        &mut self,
        wave: u32,
        rewards: &ResourceBundle,
        balance: &BalanceConfig,
    ) {
        self.resources.add(rewards);
        self.stats.best_expedition_wave = self.stats.best_expedition_wave.max(wave);
        self.stats.total_victories = self.stats.total_victories.saturating_add(1);
        self.bump_win_streak();
        self.glory = self.glory.saturating_add(
            balance
                .victory_glory
                .saturating_add(wave.saturating_mul(balance.expedition_glory_per_wave)),
        );
    }

    /// Records a completed Valhalla Blitz run, returning `(medal, glory_reward, is_new_best)`.
    pub fn record_blitz_run(
        &mut self,
        score: u32,
        rewards: &ResourceBundle,
        balance: &BalanceConfig,
    ) -> (crate::level::BlitzMedal, u32, bool) {
        let medal = crate::level::BlitzMedal::from_score(score, &balance.blitz);
        let glory = medal.glory_reward(&balance.blitz);
        self.resources.add(rewards);
        self.glory = self.glory.saturating_add(glory);
        let is_new_best = score > self.stats.best_blitz_score;
        if is_new_best {
            self.stats.best_blitz_score = score;
        }
        self.stats.blitz_runs_completed = self.stats.blitz_runs_completed.saturating_add(1);
        self.stats.total_victories = self.stats.total_victories.saturating_add(1);
        self.bump_win_streak();
        (medal, glory, is_new_best)
    }

    /// Records a finished Survival run; `rewards` is the pay of its session. The win streak is
    /// neither raised nor broken. Below Bronze the run is not a won board.
    pub fn record_survival_run(
        &mut self,
        score: u32,
        rewards: &ResourceBundle,
        balance: &BalanceConfig,
    ) -> SurvivalReceipt {
        let tuning = balance.survival.medal_tuning();
        let medal = BlitzMedal::from_score(score, &tuning);
        let glory = medal.glory_reward(&tuning);
        self.resources.add(rewards);
        self.glory = self.glory.saturating_add(glory);
        let is_new_best = score > self.endless.best_survival_score;
        if is_new_best {
            self.endless.best_survival_score = score;
        }
        let counts_as_win = medal != BlitzMedal::None;
        if counts_as_win {
            self.stats.total_victories = self.stats.total_victories.saturating_add(1);
        }
        SurvivalReceipt {
            medal,
            glory,
            is_new_best,
            counts_as_win,
        }
    }

    /// Records one committed clear of a Calm Sea, which feeds nothing else. Returns true when a
    /// cascade (a combo of 2 or more) beat the longest one.
    pub fn record_sea_clear(&mut self, delta: ClearStatsDelta) -> bool {
        let endless = &mut self.endless;
        endless.sea_runes_cleared = endless
            .sea_runes_cleared
            .saturating_add(delta.runes_cleared);
        let is_record = delta.combo > 1 && delta.combo > endless.best_sea_cascade;
        if is_record {
            endless.best_sea_cascade = delta.combo;
        }
        is_record
    }

    /// Records a Yggdrasil Trial puzzle victory. Full spoils on the first clear and the Par
    /// bonus on the first Par; a replay that earns neither gets a small consolation.
    pub fn record_trial_victory(
        &mut self,
        trial: &TrialDef,
        moves_used: u32,
        balance: &BalanceConfig,
    ) -> TrialVictory {
        let first_clear = self.completed_trials.insert(trial.id.clone());
        let hit_par = moves_used <= trial.par_moves;
        let first_par = hit_par && self.par_trials.insert(trial.id.clone());
        let mut glory = 0u32;
        let mut resources = ResourceBundle::default();
        if first_clear {
            resources.add(&trial.first_clear_rewards);
            glory = glory.saturating_add(trial.first_clear_glory);
        }
        if first_par {
            glory = glory.saturating_add(TRIAL_PAR_BONUS_GLORY);
        }
        if !first_clear && !first_par {
            resources.add(&balance.trial_replay_reward);
        }
        self.resources.add(&resources);
        self.glory = self.glory.saturating_add(glory);
        self.stats.total_victories = self.stats.total_victories.saturating_add(1);
        TrialVictory {
            first_clear,
            hit_par,
            first_par,
            glory,
            resources,
        }
    }

    /// Records the outcome of a Ragnarok Gauntlet boss-rush attempt and returns total Glory awarded.
    pub fn record_gauntlet_result(
        &mut self,
        stages_cleared: u32,
        full_clear: bool,
        rewards: &ResourceBundle,
    ) -> u32 {
        self.stats.best_gauntlet_stage = self.stats.best_gauntlet_stage.max(stages_cleared);
        self.resources.add(rewards);
        let glory = if full_clear {
            self.stats.gauntlets_cleared = self.stats.gauntlets_cleared.saturating_add(1);
            self.stats.total_victories = self.stats.total_victories.saturating_add(1);
            self.bump_win_streak();
            GAUNTLET_CLEAR_GLORY
        } else {
            stages_cleared.saturating_mul(GAUNTLET_STAGE_PARTIAL_GLORY)
        };
        self.glory = self.glory.saturating_add(glory);
        glory
    }

    /// Returns the number of unlocked Skalds' Feats ready to claim.
    pub fn claimable_achievement_count(
        &self,
        achievements: &[AchievementDef],
        buildings: &[BuildingDef],
        total_bosses: usize,
    ) -> usize {
        achievements
            .iter()
            .filter(|ach| {
                !self.claimed_achievements.contains(&ach.id)
                    && is_achievement_unlocked(ach, self, buildings, total_bosses)
            })
            .count()
    }

    /// Returns true if at least one Skald's Feat is unlocked and ready to claim.
    pub fn has_any_claimable_achievement(
        &self,
        achievements: &[AchievementDef],
        buildings: &[BuildingDef],
        total_bosses: usize,
    ) -> bool {
        self.claimable_achievement_count(achievements, buildings, total_bosses) > 0
    }

    /// Claims a completed Skald's Feat reward.
    pub fn try_claim_achievement(
        &mut self,
        ach_id: &str,
        achievements: &[AchievementDef],
        buildings: &[BuildingDef],
        total_bosses: usize,
    ) -> bool {
        if self.claimed_achievements.contains(ach_id) {
            return false;
        }
        let Some(ach) = achievements.iter().find(|a| a.id == ach_id) else {
            return false;
        };
        if !is_achievement_unlocked(ach, self, buildings, total_bosses) {
            return false;
        }
        self.claimed_achievements.insert(ach_id.to_string());
        self.resources.add(&ach.reward);
        self.glory = self.glory.saturating_add(ach.glory);
        true
    }
}

/// Checks structural invariants of the village content definitions and returns every problem found.
pub fn validate_city_content(
    buildings: &[BuildingDef],
    amulets: &[AmuletDef],
    achievements: &[AchievementDef],
) -> Vec<String> {
    let mut problems = Vec::new();
    if !buildings.iter().any(|b| b.id == HUB_BUILDING_ID) {
        problems.push(format!(
            "buildings: hub building '{HUB_BUILDING_ID}' is missing"
        ));
    }
    for amulet in amulets {
        if amulet.tier_step == Some(0) {
            problems.push(format!("amulets: '{}' has a zero tier_step", amulet.id));
        }
    }
    for ach in achievements {
        match ach.condition {
            None => problems.push(format!("achievements: '{}' has no condition", ach.id)),
            Some(condition) => {
                if condition.threshold() == Some(0) {
                    problems.push(format!(
                        "achievements: '{}' has a threshold below 1",
                        ach.id
                    ));
                }
            }
        }
    }
    problems
}
