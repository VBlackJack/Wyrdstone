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

//! Application states and shared game context resource.

use bevy::prelude::*;
use rand::rngs::StdRng;
use rand::SeedableRng;
use std::path::PathBuf;
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};
#[cfg(not(target_arch = "wasm32"))]
use wyrdstone_core::save::{LoadOutcome, ReadOnlyResolution};
use wyrdstone_core::save::{DEFAULT_BGM_VOLUME, DEFAULT_SFX_VOLUME};
use wyrdstone_core::{
    last_stand_cost, ActiveTool, BalanceConfig, CityState, ClearPreview, ClearReport,
    DailyBlessing, DailyBountyKind, EndlessDecreeKind, EndlessMode, EndlessProgress, ExpeditionRun,
    GameDataBundle, GauntletRun, Language, LevelOutcome, LevelSession, OfflineVaultSummary,
    PlayMode, ResourceBundle, SaveData, SavedBoard, Turn, TurnStep, VoyageRealmDef, CALM_SEA_ID,
    HUB_BUILDING_ID, SKALD_XP_BOARD_WIN, SKALD_XP_BOSS_WIN, SKALD_XP_DAILY_WIN, SURVIVAL_ID,
    VICTORY_SKIP_MAX_DETONATIONS,
};

/// File name of the primary save inside the platform data directory.
#[cfg(all(not(target_arch = "wasm32"), not(feature = "dev-capture")))]
const SAVE_FILE_NAME: &str = "wyrdstone_save.json";
/// Notice shown when the primary save was unreadable and the `.bak` copy was restored.
#[cfg(not(target_arch = "wasm32"))]
const NOTICE_RECOVERED_FROM_BACKUP: &str = "save.notice.recovered_from_backup";
/// Notice shown when the save is unreadable and cannot be copied, so saving is suspended.
pub const NOTICE_SAVE_READ_ONLY: &str = "save.warning.read_only";
/// Notice shown when the save was written by a newer game version, so saving is suspended.
pub const NOTICE_SAVE_NEWER_VERSION: &str = "save.warning.newer_version";
/// Notice shown when another page changed the browser save, so saving is suspended.
pub const NOTICE_SAVE_OTHER_TAB: &str = "save.warning.other_tab";
/// Notice shown when the browser save cannot be copied, so saving is suspended.
pub const NOTICE_SAVE_NO_COPY: &str = "save.warning.no_copy";
/// Notice shown when the browser refuses to store the save.
pub const NOTICE_SAVE_WRITE_FAILED: &str = "save.warning.write_failed";
/// Notice shown when the export is refused because another page changed the browser backup.
#[cfg(any(target_arch = "wasm32", test))]
pub const NOTICE_BACKUP_OTHER_TAB: &str = "city.panel.backup.other_tab";
/// Notice shown when an unreadable save was preserved and a fresh city was started.
const NOTICE_UNREADABLE_BACKED_UP: &str = "save.notice.unreadable_backed_up";

/// Notice shown when the export is refused because no progress was loaded.
const NOTICE_BACKUP_READ_ONLY: &str = "city.panel.backup.read_only";

/// Why the save is read-only, which decides the notice shown and how it may be lifted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadOnlyCause {
    /// The save file exists but could not be read, and could not be preserved either.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Unreadable,
    /// The save file was written by a newer game version.
    NewerVersion,
    /// The browser save was changed by another page since this one last read or wrote it.
    #[cfg_attr(
        not(target_arch = "wasm32"),
        allow(
            dead_code,
            reason = "only the browser build shares its save between pages"
        )
    )]
    OtherTab,
    /// The browser save could not be used, and no copy of it could be kept.
    #[cfg_attr(
        not(target_arch = "wasm32"),
        allow(
            dead_code,
            reason = "only the browser build keeps its copies in the browser storage"
        )
    )]
    NotCopied,
}

#[cfg(any(target_arch = "wasm32", test))]
mod web_save;
#[cfg(any(target_arch = "wasm32", test))]
pub use web_save::watch_web_save;

/// Top-level scene states.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppState {
    #[default]
    Boot,
    Title,
    FjordCity,
    Voyage,
    Match3,
    LevelResult,
}

/// Exclusive active modal overlay across Fjord City and Match-3 scenes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveModal {
    #[default]
    None,
    Amulets,
    Collections,
    Shop,
    Stats,
    Settings,
    Help,
    Raids,
    Trials,
    Patrons,
    Achievements,
    ExpeditionBoons,
    LoginCalendar,
    ChapterDialogue,
    WelcomeBack,
    Bounties,
    Wonder,
    Ascension,
}

/// Illustrated Saga chapter milestone dialogue shown when rebuilding key Fjord landmarks.
#[derive(Debug, Clone)]
pub struct ChapterDialogue {
    pub speaker: String,
    pub title_key: String,
    pub line1_key: String,
    pub line2_key: String,
}

/// What the running Weekly Challenge was paid before it ended.
#[derive(Debug, Clone, Copy)]
struct WeeklyRun {
    best_before: u32,
    medal_before: u8,
    rewards: ResourceBundle,
    glory: u32,
}

/// What a recorded Weekly Challenge run earned.
#[derive(Debug, Clone, Copy)]
pub struct WeeklyReceipt {
    pub medal: u8,
    pub is_new_best: bool,
    pub rewards: ResourceBundle,
    /// Medal Glory of the whole run.
    pub glory: u32,
    /// The share of `glory` paid before the run was recorded.
    pub glory_paid_early: u32,
    /// Medal held before the run started; the tools above it were granted by the run.
    pub medal_before: u8,
}

/// What recording a finished board leaves the scene to do.
pub enum BoardRecord {
    /// No finished board.
    Nothing,
    /// The Gauntlet goes on: its next stage is running.
    NextGauntletStage {
        stage_num: usize,
        total_stages: usize,
        cols: usize,
        rows: usize,
        boss_name_key: String,
    },
    /// A won Expedition wave: its boons are offered in the city.
    ExpeditionBoons,
    /// The result screen is due.
    ResultScreen,
}

/// What leaving an endless board leaves the scene to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndlessExit {
    /// The board is kept: go back to the village.
    Village,
    /// The Survival run is over: record the finished board and show its result.
    Result,
}

/// The turn being resolved on the running board.
#[derive(Debug, Clone)]
struct RunningTurn {
    turn: Turn,
    /// Fired boosters of the announced clear, not yet counted by the Endless Decree.
    uncredited_fired: u32,
    /// True when playing the turn out wins the board.
    wins: bool,
    /// Endless boards: the boards and records as they stand once the turn ends. `None` on any
    /// other board, and when the turn ends a Survival run.
    endless_after: Option<EndlessProgress>,
}

/// Shared mutable state across all Wyrdstone scenes.
#[derive(Resource, Clone)]
pub struct GameContext {
    pub data: GameDataBundle,
    pub city: CityState,
    pub has_existing_save: bool,
    pub selected_building_id: String,
    pub selected_difficulty: u8,
    pub active_modal: ActiveModal,
    pub confirm_reset: bool,
    pub confirm_import_backup: bool,
    pub confirm_end_expedition: bool,
    pub confirm_ascension: bool,
    pub audio_muted: bool,
    pub bgm_volume: f32,
    pub sfx_volume: f32,
    pub colorblind_mode: bool,
    pub fast_animations: bool,
    pub reduced_motion: bool,
    pub tutorial_step: u8,
    pub active_session: Option<LevelSession>,
    pub active_level_id: Option<String>,
    pub active_expedition: Option<ExpeditionRun>,
    pub active_gauntlet: Option<GauntletRun>,
    pub armed_tool: Option<ActiveTool>,
    pub last_outcome: Option<LevelOutcome>,
    pub last_rewards: ResourceBundle,
    pub last_score: u32,
    pub last_stars: u8,
    pub last_daily_streak: Option<u32>,
    pub last_glory_reward: u32,
    pub last_blitz_medal: Option<wyrdstone_core::BlitzMedal>,
    pub last_blitz_new_best: bool,
    pub last_weekly_medal: Option<u8>,
    pub last_weekly_new_best: bool,
    /// Medals already paid to the running Weekly Challenge, for its end-of-run receipt.
    weekly_run: Option<WeeklyRun>,
    /// The Weekly Challenge run the last launch banked.
    banked_weekly: Option<WeeklyReceipt>,
    pub last_trial_par: Option<bool>,
    pub last_trial_first_clear: bool,
    pub last_gauntlet_stages: Option<(u32, u32)>,
    /// Index of the realm shown on the voyage screen.
    pub voyage_realm: usize,
    /// Stage whose card is open on the voyage screen.
    pub voyage_card: Option<String>,
    pub last_defeat_out_of_time: bool,
    pub open_inspector_on_city_enter: bool,
    pub open_inspector_upgrade_tab: bool,
    pub last_discovered_relic_key: Option<String>,
    pub status_notice_key: Option<String>,
    pub celebration_message: Option<String>,
    pub celebration_timer_secs: f32,
    pub pending_dialogue: Option<ChapterDialogue>,
    /// Offline vault already credited to the city, waiting for the player to read the receipt.
    pub pending_offline_vault: Option<OfflineVaultSummary>,
    /// Latest wall-clock instant the running game has seen (never serialized).
    pub wall_clock_seen_unix_secs: u64,
    /// Bounties paid automatically at a day change and not announced yet.
    pub pending_bounty_payout: ResourceBundle,
    /// Skald XP that came with `pending_bounty_payout`.
    pub pending_bounty_xp: u32,
    /// Expedition lost on the result screen, kept in memory so Last Stand can revive it.
    pub defeated_expedition: Option<ExpeditionRun>,
    /// True while `rng` runs on the fixed seed of a Trial.
    trial_seeded: bool,
    pub last_stand_pre_defeat_streak: u32,
    pub last_skald_xp_gained: u32,
    pub last_unlocked_modes: Vec<wyrdstone_core::PlayMode>,
    pub last_mastery_rank_up: Option<(String, u8, Option<ActiveTool>)>,
    pub shortage_guidance: Option<(wyrdstone_core::ResourceKind, String, u8, u32)>,
    pub energy_regen_timer: Timer,
    /// Wall-clock instant from which the next endurance point is being earned.
    pub energy_regen_anchor_unix_secs: u64,
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "the browser build has no save file")
    )]
    pub save_path: Option<PathBuf>,
    /// True while an existing save file could not be read or preserved, or once another page
    /// changed the browser save: writing is suspended so that save is never overwritten.
    pub save_read_only: bool,
    /// Why `save_read_only` is set (never serialized); `None` while saving is allowed.
    pub save_read_only_cause: Option<ReadOnlyCause>,
    /// True when the read-only session holds real progress (it started from a readable `.bak`
    /// or browser backup, or could save until then), so its state is trustworthy enough to
    /// export.
    save_read_only_has_progress: bool,
    /// True once the primary file is known to be good this session (loaded or written by us),
    /// which is the only time its content may be rotated into the `.bak` copy.
    save_file_verified: bool,
    /// True once the unreadable primary was copied aside this session, so no further
    /// `.corrupt-<unix_secs>` copy is made while resolving the read-only state.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    primary_copied_aside: bool,
    /// True once a newer-version `.bak` was preserved by `prepare_replace` this session.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    newer_backup_preserved: bool,
    /// The turn being resolved, owned here so that a snapshot can play it out.
    running_turn: Option<RunningTurn>,
    /// True from the start of a victory celebration until the board is recorded. A turn still
    /// running which wins the board is tracked by `running_turn` instead.
    won_board_unrecorded: bool,
    /// The turn of a Calm Sea beat the longest cascade. The scene takes it when the turn ends
    /// (never serialized).
    pub new_sea_record: bool,
    /// True on a copy made to settle a snapshot (a turn played out, then the board recorded),
    /// which never writes anything.
    detached: bool,
    /// What this page knows of the browser storage.
    #[cfg(any(target_arch = "wasm32", test))]
    web: web_save::WebSave,
    pub rng: StdRng,
}

impl GameContext {
    /// Initializes game data and loads any existing local save file.
    pub fn initialize() -> Self {
        let mut data = GameDataBundle::load_bundled(Language::Fr)
            .expect("Bundled Wyrdstone data must be valid");
        let mut audio_muted = false;
        let mut bgm_volume = DEFAULT_BGM_VOLUME;
        let mut sfx_volume = DEFAULT_SFX_VOLUME;
        let mut colorblind_mode = false;
        let mut fast_animations = false;
        let mut reduced_motion = false;
        let mut tutorial_step = 0u8;
        let mut active_expedition = None;

        #[cfg(not(target_arch = "wasm32"))]
        let save_path = resolve_save_path();
        #[cfg(target_arch = "wasm32")]
        let save_path: Option<PathBuf> = None;

        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut save_read_only = false;
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut save_read_only_cause = None;
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut save_read_only_has_progress = false;
        let mut save_file_verified = false;
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut primary_copied_aside = false;
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut newer_backup_preserved = false;
        let mut status_notice_key = None;
        let mut has_unreadable_save = false;

        #[cfg(not(target_arch = "wasm32"))]
        let loaded_save = match save_path.as_deref().map(SaveData::load_with_recovery) {
            Some(LoadOutcome::Loaded(saved)) => {
                save_file_verified = true;
                Some(*saved)
            }
            Some(LoadOutcome::RecoveredFromBackup(saved)) => {
                warn!("Wyrdstone save was unreadable; restored from backup copy");
                has_unreadable_save = true;
                status_notice_key = Some(NOTICE_RECOVERED_FROM_BACKUP.to_string());
                Some(*saved)
            }
            Some(LoadOutcome::FreshAfterBackup(copied)) => {
                warn!(
                    "Wyrdstone save was unreadable; preserved at {}",
                    copied.display()
                );
                has_unreadable_save = true;
                primary_copied_aside = true;
                status_notice_key = Some(NOTICE_UNREADABLE_BACKED_UP.to_string());
                // Writes resume on a fresh city, and the second write would rotate over a
                // newer-version `.bak`: keep it first, or stay read-only.
                if let Some(path) = save_path.as_deref() {
                    if SaveData::must_preserve_backup(path) {
                        match SaveData::prepare_replace(path, false) {
                            Ok(_) => newer_backup_preserved = true,
                            Err(err) => {
                                error!("Wyrdstone newer backup could not be preserved: {err}");
                                save_read_only = true;
                                save_read_only_cause = Some(ReadOnlyCause::Unreadable);
                                status_notice_key = Some(NOTICE_SAVE_READ_ONLY.to_string());
                            }
                        }
                    }
                }
                None
            }
            Some(LoadOutcome::ReadOnly { reason, backup }) => {
                warn!("Wyrdstone save is unreadable and could not be preserved: {reason}");
                has_unreadable_save = true;
                save_read_only = true;
                save_read_only_cause = Some(ReadOnlyCause::Unreadable);
                status_notice_key = Some(NOTICE_SAVE_READ_ONLY.to_string());
                // A readable `.bak` starts the session; writes stay suspended.
                save_read_only_has_progress = backup.is_some();
                backup.map(|saved| *saved)
            }
            Some(LoadOutcome::NewerVersion { found, backup }) => {
                warn!("Wyrdstone save was written by a newer version (schema {found}); read-only");
                has_unreadable_save = true;
                save_read_only = true;
                save_read_only_cause = Some(ReadOnlyCause::NewerVersion);
                status_notice_key = Some(NOTICE_SAVE_NEWER_VERSION.to_string());
                // A readable older `.bak` starts the session; writes stay suspended.
                save_read_only_has_progress = backup.is_some();
                backup.map(|saved| *saved)
            }
            Some(LoadOutcome::NotFound) | None => None,
        };

        #[cfg(any(target_arch = "wasm32", test))]
        #[cfg_attr(
            not(target_arch = "wasm32"),
            allow(unused_mut, reason = "only the browser build reads its storage here")
        )]
        let mut web = web_save::WebSave::default();
        #[cfg(target_arch = "wasm32")]
        let loaded_save = match web_save::PageStorage::open() {
            Some(storage) => {
                let load = web_save::load(&storage);
                save_file_verified = load.save_file_verified;
                save_read_only = load.save_read_only;
                save_read_only_cause = load.save_read_only_cause;
                save_read_only_has_progress = load.save_read_only_has_progress;
                status_notice_key = load.status_notice_key;
                has_unreadable_save = load.has_unreadable_save;
                web = load.web;
                load.saved
            }
            None => None,
        };

        let now = now_unix_secs();
        let today = today_day_index();
        let mut last_saved_unix_secs = 0;
        let (city, has_existing_save, regen_anchor) = match loaded_save {
            Some(mut saved) => {
                data.i18n.set_language(saved.language);
                audio_muted = saved.muted;
                bgm_volume = saved.bgm_volume.clamp(0.0, 1.0);
                sfx_volume = saved.sfx_volume.clamp(0.0, 1.0);
                colorblind_mode = saved.colorblind_mode;
                fast_animations = saved.fast_animations;
                reduced_motion = saved.reduced_motion;
                active_expedition = saved.active_expedition;
                tutorial_step = if saved.city.stats.total_victories > 0 && saved.tutorial_step == 0
                {
                    3
                } else {
                    saved.tutorial_step
                };
                let mut anchor = now;
                if saved.energy_regen_anchor_unix_secs > 0 || saved.last_saved_unix_secs > 0 {
                    anchor = if saved.energy_regen_anchor_unix_secs > 0 {
                        saved.energy_regen_anchor_unix_secs
                    } else {
                        saved.last_saved_unix_secs
                    };
                    let speed_pct = regen_speed_pct(&saved.city, &data.balance);
                    advance_energy_regen(
                        &mut saved.city,
                        &mut anchor,
                        now,
                        speed_pct,
                        &data.balance,
                    );
                } else if saved.city.energy < data.balance.energy_cost_per_level {
                    let cap = saved.city.max_energy(&data.balance);
                    saved.city.energy = cap;
                }
                last_saved_unix_secs = saved.last_saved_unix_secs;
                saved.city.sanitize_collections(&data.collections);
                let progressed = has_saved_progress(&saved.city, tutorial_step);
                (saved.city, progressed || has_unreadable_save, anchor)
            }
            None => {
                let fresh = CityState::new(&data.balance);
                (fresh, has_unreadable_save, now)
            }
        };

        let default_bldg = data
            .buildings
            .first()
            .map(|b| b.id.clone())
            .unwrap_or_else(|| HUB_BUILDING_ID.to_string());
        let regen_secs = data.balance.energy_regen_seconds as f32;

        let mut ctx = Self {
            data,
            city,
            has_existing_save,
            selected_building_id: default_bldg,
            selected_difficulty: 0,
            active_modal: ActiveModal::None,
            confirm_reset: false,
            confirm_import_backup: false,
            confirm_end_expedition: false,
            confirm_ascension: false,
            audio_muted,
            bgm_volume,
            sfx_volume,
            colorblind_mode,
            fast_animations,
            reduced_motion,
            tutorial_step,
            active_session: None,
            active_level_id: None,
            active_expedition,
            active_gauntlet: None,
            armed_tool: None,
            last_outcome: None,
            last_rewards: ResourceBundle::default(),
            last_score: 0,
            last_stars: 0,
            last_daily_streak: None,
            last_glory_reward: 0,
            last_blitz_medal: None,
            last_blitz_new_best: false,
            last_weekly_medal: None,
            last_weekly_new_best: false,
            weekly_run: None,
            banked_weekly: None,
            last_trial_par: None,
            last_trial_first_clear: false,
            last_gauntlet_stages: None,
            voyage_realm: 0,
            voyage_card: None,
            last_defeat_out_of_time: false,
            open_inspector_on_city_enter: false,
            open_inspector_upgrade_tab: false,
            last_discovered_relic_key: None,
            status_notice_key,
            celebration_message: None,
            celebration_timer_secs: 0.0,
            pending_dialogue: None,
            pending_offline_vault: None,
            wall_clock_seen_unix_secs: last_saved_unix_secs,
            pending_bounty_payout: ResourceBundle::default(),
            pending_bounty_xp: 0,
            defeated_expedition: None,
            trial_seeded: false,
            last_stand_pre_defeat_streak: 0,
            last_skald_xp_gained: 0,
            last_unlocked_modes: Vec::new(),
            last_mastery_rank_up: None,
            shortage_guidance: None,
            energy_regen_timer: Timer::from_seconds(regen_secs, TimerMode::Repeating),
            energy_regen_anchor_unix_secs: regen_anchor,
            save_path,
            save_read_only,
            save_read_only_cause,
            save_read_only_has_progress,
            save_file_verified,
            primary_copied_aside,
            newer_backup_preserved,
            running_turn: None,
            won_board_unrecorded: false,
            new_sea_record: false,
            detached: false,
            #[cfg(any(target_arch = "wasm32", test))]
            web,
            rng: StdRng::from_entropy(),
        };
        ctx.observe_wall_clock(now);
        ctx.roll_daily_bounties(today);
        ctx
    }

    /// Credits the offline vault for the time the game did not run since it was last seen
    /// (closed, suspended or asleep), saving at once so a period is never paid twice.
    pub fn observe_wall_clock(&mut self, now: u64) {
        let seen = self.wall_clock_seen_unix_secs;
        // Moved first: the save below looks at the clock again.
        self.wall_clock_seen_unix_secs = seen.max(now);
        let Some(summary) =
            self.city
                .compute_offline_vault(&self.data.buildings, seen, now, &self.data.balance)
        else {
            return;
        };
        self.city
            .claim_offline_vault(&summary, &self.data.buildings, now);
        match self.pending_offline_vault.as_mut() {
            Some(receipt) => {
                receipt.elapsed_secs += summary.elapsed_secs;
                receipt.capped_secs += summary.capped_secs;
                receipt.cycles += summary.cycles;
                receipt.rewards.add(&summary.rewards);
            }
            None => self.pending_offline_vault = Some(summary),
        }
        // A read-only session keeps the credit in memory, as it does all its progress.
        if !self.save_read_only {
            self.persist();
        }
    }

    /// Moves the daily rewards to `today`, paying bounties completed and left unclaimed.
    pub fn roll_daily_bounties(&mut self, today: u64) {
        self.city.settle_claim_days(today);
        let claimable_xp: u32 = self
            .city
            .daily_bounties
            .bounties
            .iter()
            .filter(|b| b.is_claimable())
            .map(|b| b.skald_xp)
            .sum();
        let paid = self.city.ensure_daily_bounties(today);
        if !paid.is_zero() {
            self.pending_bounty_payout.add(&paid);
            self.pending_bounty_xp = self.pending_bounty_xp.saturating_add(claimable_xp);
        }
    }

    /// Leaves a Trial's fixed seed behind.
    pub fn restore_entropy_rng(&mut self) {
        if self.trial_seeded {
            self.rng = StdRng::from_entropy();
            self.trial_seeded = false;
        }
    }

    /// Takes over a turn which has just announced its first clear. Returns true when the file
    /// must be written now with [`Self::save_move`]: playing the turn out wins the board, or
    /// the board is endless, where each move is kept as it lands. Saves nothing itself.
    #[must_use]
    pub fn begin_turn(&mut self, turn: Turn, preview: &ClearPreview) -> bool {
        // Only the turn, the board and the dice decide the outcome: nothing else is copied,
        // but for the city of a Calm Sea, whose records the turn moves.
        let (wins, endless_after) = self
            .active_session
            .as_ref()
            .map_or((false, None), |session| {
                let mut turn = turn.clone();
                let mut session = session.clone();
                let mut rng = self.rng.clone();
                let mut sea = session.is_calm_sea().then(|| self.city.clone());
                while let Some(step) = turn.advance(&mut session, &self.data.balance, &mut rng) {
                    if let (Some(city), TurnStep::Cleared(report)) = (sea.as_mut(), &step) {
                        city.record_sea_clear(report.stats);
                    }
                }
                let after = session
                    .endless
                    .filter(|_| session.outcome == LevelOutcome::InProgress)
                    .map(|run| {
                        let mut endless =
                            sea.map_or_else(|| self.city.endless.clone(), |city| city.endless);
                        *endless.slot_mut(run.mode) = SavedBoard::from_session(&session);
                        endless
                    });
                (session.outcome == LevelOutcome::Victory, after)
            });
        let keep = wins || endless_after.is_some();
        self.new_sea_record = false;
        self.running_turn = Some(RunningTurn {
            turn,
            uncredited_fired: preview.fired_boosters.len() as u32,
            wins,
            endless_after,
        });
        keep
    }

    /// Writes the file after a move which [`Self::begin_turn`] asked to keep, or after a Fury
    /// which creates no turn. A win takes the usual path. A plain move of an endless board
    /// leaves the `.bak` copy alone, and a read-only session writes nothing for it: trying
    /// again at each move would stall the board. Any other board is left unsaved.
    pub fn save_move(&mut self) {
        if self.running_turn.as_ref().is_some_and(|r| r.wins) {
            self.persist();
            return;
        }
        let endless = self
            .active_session
            .as_ref()
            .is_some_and(|s| s.endless.is_some() && s.outcome == LevelOutcome::InProgress);
        if !endless || self.detached || self.save_read_only {
            return;
        }
        self.observe_wall_clock(now_unix_secs());
        if let Err(err) = self.write_save(false) {
            warn!("Wyrdstone save write skipped or failed: {err}");
        }
    }

    /// Counts for the Endless Decree the boosters fired by the announced clear, once.
    pub fn credit_fired_boosters(&mut self) {
        let fired = self
            .running_turn
            .as_mut()
            .map_or(0, |running| std::mem::take(&mut running.uncredited_fired));
        // A Calm Sea feeds nothing.
        let calm = self
            .active_session
            .as_ref()
            .is_some_and(LevelSession::is_calm_sea);
        if fired > 0 && !calm {
            self.city.record_endless_decree_progress(
                &self.data.quests,
                EndlessDecreeKind::TriggerBoostersOrFury,
                fired,
            );
        }
    }

    /// Resolves the next step of the running turn and credits what it cleared. `None` when no
    /// turn is running, as after a retreat confirmed earlier in the same frame.
    pub fn advance_turn(&mut self) -> Option<TurnStep> {
        if self.active_session.is_none() {
            self.running_turn = None;
            return None;
        }
        self.credit_fired_boosters();
        let mut running = self.running_turn.take()?;
        let session = self.active_session.as_mut()?;
        let step = running
            .turn
            .advance(session, &self.data.balance, &mut self.rng);
        match &step {
            Some(TurnStep::Cleared(report)) => self.credit_clear(report),
            Some(TurnStep::ClearPending(preview)) => {
                running.uncredited_fired = preview.fired_boosters.len() as u32;
            }
            _ => {}
        }
        if !running.turn.is_finished() {
            self.running_turn = Some(running);
        }
        step
    }

    /// True while a turn has not reported its end.
    pub fn has_running_turn(&self) -> bool {
        self.running_turn.is_some()
    }

    /// True when the running turn is one the player spent a move on.
    pub fn turn_consumes_move(&self) -> bool {
        self.running_turn
            .as_ref()
            .is_some_and(|running| running.turn.consumes_turn())
    }

    /// Credits a committed clear to the stats, the bounties and the Endless Decree.
    fn credit_clear(&mut self, report: &ClearReport) {
        if self
            .active_session
            .as_ref()
            .is_some_and(LevelSession::is_calm_sea)
        {
            self.new_sea_record |= self.city.record_sea_clear(report.stats);
            return;
        }
        self.city.stats.record_clear(report.stats);
        let today = today_day_index();
        self.roll_daily_bounties(today);
        self.city.daily_bounties.record_progress(
            DailyBountyKind::ClearRunes,
            report.stats.runes_cleared as u32,
        );
        let obstacles = report
            .step
            .ice_broken
            .saturating_add(report.step.chains_broken)
            .saturating_add(report.step.crates_broken);
        self.city
            .daily_bounties
            .record_progress(DailyBountyKind::ClearObstacles, obstacles);
        self.city
            .daily_bounties
            .record_peak(DailyBountyKind::ReachCombo, report.combo);
        self.city
            .daily_bounties
            .record_progress(DailyBountyKind::EarnScore, report.score_awarded);
        self.city.record_endless_decree_progress(
            &self.data.quests,
            EndlessDecreeKind::ClearRunes,
            report.stats.runes_cleared as u32,
        );
        self.city.record_endless_decree_progress(
            &self.data.quests,
            EndlessDecreeKind::EarnScore,
            report.score_awarded,
        );
    }

    /// The game as it stands once a decided win has been recorded, `None` when no win is
    /// decided. The live game is left alone.
    fn settled_win(&self) -> Option<GameContext> {
        let turn_wins = self.running_turn.as_ref().is_some_and(|r| r.wins);
        if !(turn_wins || self.holds_unrecorded_win()) {
            return None;
        }
        let mut settled = self.clone();
        settled.detached = true;
        while settled.advance_turn().is_some() {}
        if settled.active_session.as_ref()?.outcome != LevelOutcome::Victory {
            return None;
        }
        settled.flush_remaining_bonus_boosters();
        settled.record_finished_board();
        Some(settled)
    }

    /// Forgets the running turn and the unrecorded win. Returns true when a win is dropped
    /// which the save file may already hold.
    fn drop_unrecorded_win(&mut self) -> bool {
        let turn_won = self.running_turn.take().is_some_and(|r| r.wins);
        let celebrating = std::mem::take(&mut self.won_board_unrecorded);
        turn_won || celebrating
    }

    /// The boards and records to keep while an endless board is under way: its live board in
    /// its slot, or what the running turn leaves. `None` on any other board, and once a
    /// Survival run is decided.
    fn endless_in_progress(&self) -> Option<EndlessProgress> {
        let session = self.active_session.as_ref()?;
        let mode = session.endless?.mode;
        if let Some(running) = &self.running_turn {
            // The live board is in the middle of the turn: it cannot be stored.
            return running.endless_after.clone();
        }
        if session.outcome != LevelOutcome::InProgress {
            return None;
        }
        let mut endless = self.city.endless.clone();
        *endless.slot_mut(mode) = SavedBoard::from_session(session);
        Some(endless)
    }

    /// Puts the endless board under way back in its slot and drops its session. Does nothing
    /// on any other board.
    fn keep_endless_board(&mut self) {
        if let Some(endless) = self.endless_in_progress() {
            self.city.endless = endless;
            self.active_session = None;
            self.active_level_id = None;
            self.running_turn = None;
            self.armed_tool = None;
        }
    }

    /// Records a Survival run whose last move has landed but which is not recorded yet: it
    /// has no board left to keep. Does nothing otherwise.
    fn settle_decided_run(&mut self) {
        if !self
            .active_session
            .as_ref()
            .is_some_and(|s| s.endless.is_some())
        {
            return;
        }
        let turn_wins = self.running_turn.as_ref().is_some_and(|r| r.wins);
        if turn_wins || self.holds_unrecorded_win() {
            self.abandon_active_session();
        }
    }

    /// Settles what the previous board left behind before another one is launched.
    fn prepare_launch(&mut self) {
        self.settle_decided_run();
        // Before anything below can save: an endless board is kept, not dropped.
        self.keep_endless_board();
        self.new_sea_record = false;
        let dropped_win = self.drop_unrecorded_win();
        self.bank_active_weekly_run();
        self.forfeit_gauntlet();
        self.defeated_expedition = None;
        self.restore_entropy_rng();
        self.weekly_run = None;
        // Not every launch saves, and the file must not keep a win the player gave up.
        if dropped_win {
            self.persist();
        }
    }

    /// Pays and saves a Weekly medal as soon as its score is reached, so that closing the game
    /// keeps it. Returns the medal newly secured.
    pub fn secure_weekly_medal(&mut self) -> Option<u8> {
        let session = self.active_session.as_ref()?;
        let week = wyrdstone_core::weekly_week_from_level_id(&session.level.id)?;
        let score = session.score;
        let stored = &self.city.weekly_challenge;
        if week != stored.week_index
            || wyrdstone_core::weekly_medal_for_score(score) <= stored.claimed_medal
        {
            return None;
        }
        let city = &mut self.city;
        let (medal, _, rewards, glory) = city.weekly_challenge.record_run(
            week,
            score,
            &mut city.resources,
            &mut city.tools,
            &mut city.glory,
        );
        if let Some(run) = self.weekly_run.as_mut() {
            run.rewards.add(&rewards);
            run.glory = run.glory.saturating_add(glory);
        }
        self.persist();
        Some(medal)
    }

    /// Records the running Weekly Challenge when it already holds a medal, as a retreat would.
    fn bank_active_weekly_run(&mut self) {
        let Some(session) = self.active_session.as_mut() else {
            return;
        };
        if !session.bank_weekly_run() {
            return;
        }
        let level_id = session.level.id.clone();
        let score = session.score;
        let rewards = session.earned_rewards(&self.data.balance);
        self.banked_weekly = Some(self.record_weekly_run(&level_id, score, &rewards));
        self.record_board_progress(
            wyrdstone_core::WEEKLY_CHALLENGE_BUILDING_ID,
            false,
            wyrdstone_core::SKALD_XP_DAILY_WIN,
        );
        self.persist();
    }

    /// Restarts the running board. Giving it up breaks the win streak, except on a Trial or a
    /// Weekly run that is banked instead. A refused restart changes nothing. Returns the run
    /// that was banked.
    pub fn restart_board(&mut self) -> Result<Option<WeeklyReceipt>, &'static str> {
        // A new run is all the launcher offers, which would drop the Expedition under way.
        if self.active_session.as_ref().is_some_and(|s| {
            s.outcome == LevelOutcome::InProgress
                && s.level.building_id == wyrdstone_core::expedition::EXPEDITION_BUILDING_ID
        }) {
            return Err("match3.hud.restart_unavailable");
        }
        self.banked_weekly = None;
        if let Some(session) = &self.active_session {
            if session.is_calm_sea() {
                return self.start_new_sea().map(|()| None);
            }
            if session.is_survival() && session.outcome == LevelOutcome::InProgress {
                return Err("match3.hud.restart_unavailable");
            }
        }
        let streak = self.city.stats.win_streak;
        if self
            .active_session
            .as_ref()
            .is_some_and(|s| !s.is_trial && s.endless.is_none() && !s.can_bank_weekly_run())
        {
            self.city.reset_win_streak();
        }
        let result = self.restart_active_level();
        if result.is_err() {
            self.city.stats.win_streak = streak;
        }
        result.map(|()| self.banked_weekly.take())
    }

    /// Records a Weekly Challenge run under the week of its board. The receipt counts the medals
    /// paid while the run was played.
    pub fn record_weekly_run(
        &mut self,
        level_id: &str,
        score: u32,
        rewards: &ResourceBundle,
    ) -> WeeklyReceipt {
        let week = wyrdstone_core::weekly_week_from_level_id(level_id)
            .unwrap_or_else(|| wyrdstone_core::weekly_challenge_week_index(today_day_index()));
        let claimed = self.city.weekly_challenge.claimed_medal;
        let (medal, is_new_best, total, glory) =
            self.city.record_weekly_challenge_run(week, score, rewards);
        let mut receipt = WeeklyReceipt {
            medal,
            is_new_best,
            rewards: total,
            glory,
            glory_paid_early: 0,
            medal_before: claimed,
        };
        if let Some(run) = self.weekly_run.take() {
            receipt.is_new_best = score > run.best_before;
            receipt.rewards.add(&run.rewards);
            receipt.glory = receipt.glory.saturating_add(run.glory);
            receipt.glory_paid_early = run.glory;
            receipt.medal_before = run.medal_before;
        }
        receipt
    }

    /// Credits what every won board feeds: relics, bounties, the Endless Decree and Skald XP.
    pub fn record_board_progress(&mut self, building_id: &str, beats_boss: bool, skald_xp: u32) {
        self.last_discovered_relic_key = self
            .city
            .discover_next_relic_for_building(building_id, &self.data.collections);
        self.roll_daily_bounties(today_day_index());
        credit_board_progress(&mut self.city, &self.data, beats_boss, skald_xp);
        self.last_skald_xp_gained = skald_xp;
    }

    /// Records a won Expedition wave and rolls the boons offered before the next one.
    pub fn record_expedition_win(&mut self, rewards: &ResourceBundle, is_boss: bool) {
        let wave = self.active_expedition.as_ref().map_or(1, |r| r.wave);
        self.city
            .record_expedition_wave(wave, rewards, &self.data.balance);
        for kind in [
            EndlessDecreeKind::CompleteExpeditionWaves,
            EndlessDecreeKind::WinRaids,
        ] {
            self.city
                .record_endless_decree_progress(&self.data.quests, kind, 1);
        }
        if is_boss {
            self.city.glory = self.city.glory.saturating_add(25);
            self.city.record_endless_decree_progress(
                &self.data.quests,
                EndlessDecreeKind::DefeatBosses,
                1,
            );
        }
        self.city.skald_pass.add_xp(if is_boss {
            wyrdstone_core::SKALD_XP_BOSS_WIN
        } else {
            wyrdstone_core::SKALD_XP_BOARD_WIN
        });
        self.roll_daily_bounties(today_day_index());
        self.city
            .daily_bounties
            .record_progress(DailyBountyKind::WinBoards, 1);
        if self
            .active_expedition
            .as_ref()
            .is_some_and(|r| r.active_oath == Some(wyrdstone_core::ExpeditionOath::IronVow))
        {
            self.city.glory = self.city.glory.saturating_add(15);
        }
        if let Some(run) = self.active_expedition.as_mut() {
            run.roll_boon_choices_v2(&self.data.balance.expedition, &mut self.rng);
        }
    }

    /// Ends a running Gauntlet, paying the stages already cleared as a defeat would. Returns
    /// the resources and Glory paid, when there were any.
    pub fn forfeit_gauntlet(&mut self) -> Option<(ResourceBundle, u32)> {
        let run = self.active_gauntlet.take()?;
        let glory = forfeit_payout(&mut self.city, &run);
        (glory > 0 || !run.total_rewards.is_zero()).then_some((run.total_rewards, glory))
    }

    /// Retreats from the running board. Returns what a forfeited Gauntlet paid.
    pub fn abandon_active_session(&mut self) -> Option<(ResourceBundle, u32)> {
        if self
            .active_session
            .as_ref()
            .is_some_and(|s| s.endless.is_some())
        {
            // An endless board is left, not given up: the win streak stays.
            if self.leave_endless_board() == EndlessExit::Result {
                self.record_finished_board();
                self.active_session = None;
                self.active_level_id = None;
            }
            return None;
        }
        self.drop_unrecorded_win();
        if let Some(session) = self.active_session.take() {
            if session.level.building_id == wyrdstone_core::EXPEDITION_BUILDING_ID {
                self.active_expedition = None;
            }
            if !session.is_trial {
                self.city.reset_win_streak();
            }
        }
        let paid = self.forfeit_gauntlet();
        self.restore_entropy_rng();
        self.armed_tool = None;
        self.persist();
        paid
    }

    /// Starts or resumes the board of an endless mode. A new Survival run costs Endurance;
    /// resuming one, and the Calm Sea, are free. Only the chosen patron applies to the board.
    pub fn start_endless(&mut self, mode: EndlessMode) -> Result<(), &'static str> {
        // Recorded before Endurance is spent, so that no save holds the cost without a board.
        self.settle_decided_run();
        // A run under way is either in its slot or on the board.
        let resumes = self.city.endless.slot(mode).is_some()
            || self
                .endless_in_progress()
                .is_some_and(|endless| endless.slot(mode).is_some());
        if mode == EndlessMode::Survival
            && !resumes
            && !self.city.try_spend_energy(&self.data.balance)
        {
            return Err("city.error.not_enough_energy");
        }
        self.prepare_launch();
        let city_bonuses = self.city.compute_bonuses(&self.data.balance);
        // Nothing may save between taking the board out of its slot and owning its session.
        let stored = self.city.endless.slot_mut(mode).take();
        let session = match stored
            .and_then(|board| board.restore(mode, city_bonuses, &self.data.balance, &mut self.rng))
        {
            Some(session) => session,
            None => LevelSession::start_endless(
                mode,
                self.city.selected_patron,
                self.city.compute_bonuses(&self.data.balance),
                &self.data.balance,
                &mut self.rng,
            ),
        };
        self.shortage_guidance = None;
        self.last_unlocked_modes.clear();
        self.last_mastery_rank_up = None;
        self.active_gauntlet = None;
        self.active_level_id = Some(mode.id().to_string());
        self.active_session = Some(session);
        self.active_modal = ActiveModal::None;
        self.armed_tool = None;
        self.status_notice_key = None;
        self.persist();
        Ok(())
    }

    /// Forgets the sea under way or stored and starts a fresh Calm Sea. The records stay.
    pub fn start_new_sea(&mut self) -> Result<(), &'static str> {
        if self
            .active_session
            .as_ref()
            .is_some_and(LevelSession::is_calm_sea)
        {
            // A turn under way has already saved what it reaches: the records must not go back.
            if let Some(endless) = self.endless_in_progress() {
                self.city.endless = endless;
            }
            self.running_turn = None;
            self.active_session = None;
            self.active_level_id = None;
        }
        self.city.endless.calm_sea = None;
        self.start_endless(EndlessMode::CalmSea)
    }

    /// Leaves the endless board under way, playing its running turn to the end first. The
    /// board is kept, unless the turn ended a Survival run: its leftover boosters are then
    /// swept and the scene records it. The win streak stays. To be called only on a board
    /// which has not been recorded; does nothing on any other board.
    pub fn leave_endless_board(&mut self) -> EndlessExit {
        if !self
            .active_session
            .as_ref()
            .is_some_and(|s| s.endless.is_some())
        {
            return EndlessExit::Village;
        }
        while self.advance_turn().is_some() {}
        if self
            .active_session
            .as_ref()
            .is_some_and(|s| s.outcome == LevelOutcome::Victory)
        {
            self.flush_remaining_bonus_boosters();
            // A save made before the run is recorded must hold it.
            self.won_board_unrecorded = true;
            return EndlessExit::Result;
        }
        self.keep_endless_board();
        self.persist();
        EndlessExit::Village
    }

    /// Ends the Expedition after a lost wave. The run leaves the save immediately.
    pub fn fail_expedition(&mut self) {
        self.defeated_expedition = self.active_expedition.take();
    }

    /// True when the defeat screen may sell Last Stand for the current board.
    pub fn can_offer_last_stand(&self) -> bool {
        self.active_session.as_ref().is_some_and(|session| {
            session.can_use_last_stand()
                && (session.level.building_id != wyrdstone_core::EXPEDITION_BUILDING_ID
                    || self.defeated_expedition.is_some())
        })
    }

    /// Toggles an exclusive modal overlay and clears transient confirmation flags.
    pub fn toggle_modal(&mut self, modal: ActiveModal) {
        self.active_modal = if self.active_modal == modal {
            ActiveModal::None
        } else {
            modal
        };
        self.confirm_import_backup = false;
        self.confirm_end_expedition = false;
        self.confirm_ascension = false;
        self.status_notice_key = None;
    }

    /// Scales enemy Boss HP, score targets, and rewards for Ascension Realms (`realm_era >= 1`).
    fn apply_realm_era_scaling(&self, session: &mut LevelSession) {
        if self.city.realm_era == 0 {
            return;
        }
        let era = self
            .city
            .realm_era
            .min(wyrdstone_core::REALM_ENEMY_SCALING_MAX_ERA);
        let hp_mult = 100u32
            .saturating_add(era.saturating_mul(wyrdstone_core::REALM_ENEMY_BOSS_HP_PCT_PER_ERA));
        if let Some(boss) = session.boss.as_mut() {
            boss.def.max_hp = boss.def.max_hp.saturating_mul(hp_mult).div_ceil(100);
            boss.hp = boss.def.max_hp;
        }
        let score_mult = 100u32
            .saturating_add(era.saturating_mul(wyrdstone_core::REALM_SCORE_TARGET_PCT_PER_ERA));
        for obj in &mut session.objectives {
            if let wyrdstone_core::Objective::ReachScore { target } = &mut obj.objective {
                let scaled = target.saturating_mul(score_mult).div_ceil(100);
                *target = scaled;
                obj.target = scaled;
            }
        }
        let reward_mult =
            100u32.saturating_add(era.saturating_mul(wyrdstone_core::REALM_REWARD_PCT_PER_ERA));
        session.level.base_reward = ResourceBundle {
            wood: session.level.base_reward.wood.saturating_mul(reward_mult) / 100,
            stone: session.level.base_reward.stone.saturating_mul(reward_mult) / 100,
            gold: session.level.base_reward.gold.saturating_mul(reward_mult) / 100,
            mead: session.level.base_reward.mead.saturating_mul(reward_mult) / 100,
        };
    }

    /// Notice key describing why saving is suspended, `None` when saving is allowed.
    pub fn save_read_only_notice(&self) -> Option<&'static str> {
        if !self.save_read_only {
            return None;
        }
        Some(read_only_notice(self.save_read_only_cause))
    }

    /// Persists current progression and audio settings to disk atomically.
    ///
    /// While the existing save is unreadable (`save_read_only`), nothing is written until the
    /// unreadable file has been copied aside. In the browser, nothing is written either once
    /// another page has changed the save, or while a save it could not use has no copy.
    pub fn persist(&mut self) {
        // Checked first: on the web, a write does not depend on `save_path`.
        if self.detached {
            return;
        }
        self.observe_wall_clock(now_unix_secs());
        if let Err(err) = self.persist_checked() {
            warn!("Wyrdstone save write skipped or failed: {err}");
        }
    }

    fn persist_checked(&mut self) -> Result<(), String> {
        self.write_save(true)
    }

    /// Writes the save. `rotate_backup` keeps the previous good file as the `.bak` copy, which
    /// the web build does not have.
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    fn write_save(&mut self, rotate_backup: bool) -> Result<(), String> {
        #[cfg(any(target_arch = "wasm32", test))]
        if let Some(storage) = self.page_storage() {
            return self.write_web_save(&storage);
        }
        #[cfg(target_arch = "wasm32")]
        {
            if self.save_read_only {
                self.status_notice_key = self.save_read_only_notice().map(str::to_string);
                return Err("web save is read-only".to_string());
            }
            Ok(())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(path) = self.save_path.clone() else {
                return Ok(());
            };
            if self.save_read_only {
                if self.save_read_only_cause == Some(ReadOnlyCause::NewerVersion) {
                    self.status_notice_key = self.save_read_only_notice().map(str::to_string);
                    return Err("newer-version save is read-only".to_string());
                }
                // A newer-version `.bak` must be copied aside before anything can replace it. Do it
                // before resolving: resolving copies an unreadable primary aside, and a failure after
                // that would repeat the copy on every later persist.
                if !self.newer_backup_preserved {
                    if let Err(err) = SaveData::prepare_replace(&path, false) {
                        error!("Wyrdstone newer backup could not be preserved: {err}");
                        self.status_notice_key = self.save_read_only_notice().map(str::to_string);
                        return Err(err);
                    }
                    self.newer_backup_preserved = true;
                }
                // Re-check the primary file first: a transient lock may have ended, in which case
                // the readable save must not be overwritten by this session's progress. An
                // unreadable primary already copied aside is not examined (and copied) again.
                let (resolution, copied_aside) = if self.primary_copied_aside {
                    (ReadOnlyResolution::Lift, true)
                } else {
                    SaveData::resolve_read_only_detailed(&path)
                };
                match resolution {
                    ReadOnlyResolution::KeepReadOnly => {
                        warn!(
                            "Wyrdstone save is readable again; session stays read-only until restart"
                        );
                        self.status_notice_key = self.save_read_only_notice().map(str::to_string);
                        return Err("save is read-only".to_string());
                    }
                    ReadOnlyResolution::StillBlocked => {
                        warn!("Wyrdstone save write skipped, unreadable save not preserved");
                        return Err("unreadable save still blocked".to_string());
                    }
                    ReadOnlyResolution::Lift => {
                        info!("Wyrdstone unreadable save resolved, resuming writes");
                        if copied_aside {
                            self.status_notice_key = Some(NOTICE_UNREADABLE_BACKED_UP.to_string());
                        } else if matches!(
                            self.status_notice_key.as_deref(),
                            Some(NOTICE_SAVE_READ_ONLY | NOTICE_SAVE_NEWER_VERSION)
                        ) {
                            // The file vanished: only the read-only notice is obsolete.
                            self.status_notice_key = None;
                        }
                        self.save_read_only = false;
                        self.save_read_only_cause = None;
                        self.save_read_only_has_progress = false;
                    }
                }
            }
            let snapshot = self.build_save_snapshot();
            match snapshot.save_with_options(&path, rotate_backup && self.save_file_verified) {
                Ok(report) => {
                    self.save_file_verified = true;
                    if has_saved_progress(&self.city, self.tutorial_step) {
                        self.has_existing_save = true;
                    }
                    if let Some(err) = report.backup_rotation_error {
                        warn!("Wyrdstone save backup rotation error: {err}");
                    }
                    Ok(())
                }
                Err(err) => {
                    warn!("Wyrdstone save write error: {err}");
                    Err(err)
                }
            }
        }
    }

    /// Ends the read-only state after an explicit player action that replaces the save.
    ///
    /// Every newer-version file the replacement would destroy (the primary, and a `.bak` that
    /// the next rotation would overwrite) is first copied aside by
    /// [`SaveData::prepare_replace`]; when a copy fails the read-only state is kept (the notice
    /// is returned as the error) so nothing is overwritten. An unreadable primary is copied
    /// aside on a best-effort basis: an explicit player reset or import proceeds even if that
    /// copy fails (the failure is logged).
    ///
    /// In the browser, the replacement is refused, read-only or not, once another page has
    /// changed the save, when the save cannot be read, and when a save this page neither loaded
    /// nor wrote cannot be copied.
    fn lift_save_read_only(&mut self) -> Result<(), &'static str> {
        #[cfg(any(target_arch = "wasm32", test))]
        if let Some(storage) = self.page_storage() {
            self.check_web_replace(&storage)?;
        }
        if !self.save_read_only {
            return Ok(());
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = &self.save_path {
            let primary_is_newer = self.save_read_only_cause == Some(ReadOnlyCause::NewerVersion);
            match SaveData::prepare_replace(path, primary_is_newer) {
                Ok(copies) => {
                    for copy in &copies {
                        info!(
                            "Wyrdstone newer-version save preserved at {}",
                            copy.display()
                        );
                    }
                }
                Err(err) => {
                    error!("Wyrdstone newer-version save could not be preserved: {err}");
                    self.status_notice_key = Some(NOTICE_SAVE_NEWER_VERSION.to_string());
                    return Err(NOTICE_SAVE_NEWER_VERSION);
                }
            }
            if !primary_is_newer {
                if let Err(err) = SaveData::backup_unreadable(path) {
                    error!(
                        "Wyrdstone unreadable save could not be preserved before replacing it: {err}"
                    );
                }
            }
        }
        self.save_read_only = false;
        self.save_read_only_cause = None;
        self.save_read_only_has_progress = false;
        Ok(())
    }

    fn build_save_snapshot(&self) -> SaveData {
        // An endless board is saved in its slot of the city, as it stands or as the running
        // turn leaves it. Neither a Gauntlet run nor any other board is saved: the file holds
        // the settled result while the live board goes on, and the next save replaces it, so nothing is paid twice. A
        // board whose win is decided, by the running turn or in its victory celebration, is
        // saved as recorded. A Gauntlet or Weekly run is saved with what a retreat would pay,
        // keeping the win streak: closing is not a retreat.
        if let Some(settled) = self.settled_win() {
            return settled.build_save_snapshot();
        }
        let mut city = self.city.clone();
        if let Some(run) = &self.active_gauntlet {
            forfeit_payout(&mut city, run);
        }
        if let Some(session) = &self.active_session {
            settle_medalled_weekly(&mut city, &self.data, session);
        }
        if let Some(endless) = self.endless_in_progress() {
            city.endless = endless;
        }
        SaveData {
            schema_version: wyrdstone_core::save::SAVE_SCHEMA_VERSION,
            language: self.data.i18n.language(),
            last_saved_unix_secs: now_unix_secs(),
            energy_regen_anchor_unix_secs: self.energy_regen_anchor_unix_secs,
            muted: self.audio_muted,
            bgm_volume: self.bgm_volume,
            sfx_volume: self.sfx_volume,
            colorblind_mode: self.colorblind_mode,
            fast_animations: self.fast_animations,
            reduced_motion: self.reduced_motion,
            tutorial_step: self.tutorial_step,
            active_expedition: self.active_expedition.clone(),
            city,
        }
    }

    /// Exports an atomic JSON backup (`wyrdstone_backup.json` on desktop/Android or browser
    /// `localStorage` on WASM32) and returns the destination identifier string.
    pub fn export_backup(&mut self) -> Result<String, &'static str> {
        if self.save_read_only && !self.save_read_only_has_progress {
            // Read-only without a readable `.bak`: no saved progress was loaded, so there is
            // nothing trustworthy to export. A session started from a `.bak` may export it.
            return Err(NOTICE_BACKUP_READ_ONLY);
        }
        #[cfg(any(target_arch = "wasm32", test))]
        if let Some(storage) = self.page_storage() {
            return self.export_web_backup(&storage);
        }
        #[cfg(target_arch = "wasm32")]
        {
            warn!("Wyrdstone backup export unavailable: localStorage inaccessible");
            Err("city.panel.backup.error")
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(backup_path) = resolve_backup_path(self.save_path.as_deref()) else {
                warn!("Wyrdstone backup export unavailable: no accessible backup directory");
                return Err("city.panel.backup.error");
            };
            let snapshot = self.build_save_snapshot();
            snapshot.save_to_path(&backup_path).map_err(|e| {
                warn!("Wyrdstone backup export failed: {e}");
                "city.panel.backup.error"
            })?;
            Ok(backup_path.display().to_string())
        }
    }

    /// Imports `wyrdstone_backup.json` (or `localStorage` backup on Web), restoring full player
    /// state and persisting to primary save.
    pub fn import_backup(&mut self) -> Result<(), &'static str> {
        #[cfg(any(target_arch = "wasm32", test))]
        if let Some(storage) = self.page_storage() {
            return self.import_web_backup(&storage);
        }
        #[cfg(target_arch = "wasm32")]
        {
            warn!("Wyrdstone backup import unavailable: localStorage inaccessible");
            Err("city.panel.backup.error")
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let saved = load_backup_snapshot(self.save_path.as_deref())?;
            self.apply_imported_save(saved)
        }
    }

    fn apply_imported_save(&mut self, saved: SaveData) -> Result<(), &'static str> {
        self.lift_save_read_only()?;
        self.drop_unrecorded_win();
        self.data.i18n.set_language(saved.language);
        self.audio_muted = saved.muted;
        self.bgm_volume = if saved.bgm_volume.is_finite() {
            saved.bgm_volume.clamp(0.0, 1.0)
        } else {
            DEFAULT_BGM_VOLUME
        };
        self.sfx_volume = if saved.sfx_volume.is_finite() {
            saved.sfx_volume.clamp(0.0, 1.0)
        } else {
            DEFAULT_SFX_VOLUME
        };
        self.colorblind_mode = saved.colorblind_mode;
        self.fast_animations = saved.fast_animations;
        self.reduced_motion = saved.reduced_motion;
        self.tutorial_step = saved.tutorial_step;
        self.active_expedition = saved.active_expedition;
        self.city = saved.city;
        self.selected_building_id = self
            .data
            .buildings
            .first()
            .map(|b| b.id.clone())
            .unwrap_or_else(|| HUB_BUILDING_ID.to_string());
        self.selected_difficulty = 0;
        self.confirm_reset = false;
        self.active_session = None;
        self.active_level_id = None;
        self.active_gauntlet = None;
        self.armed_tool = None;
        self.last_outcome = None;
        self.last_glory_reward = 0;
        self.last_blitz_medal = None;
        self.last_blitz_new_best = false;
        self.last_weekly_medal = None;
        self.last_weekly_new_best = false;
        self.weekly_run = None;
        self.banked_weekly = None;
        self.last_trial_par = None;
        self.last_trial_first_clear = false;
        self.last_gauntlet_stages = None;
        self.voyage_card = None;
        self.last_defeat_out_of_time = false;
        self.open_inspector_on_city_enter = false;
        self.open_inspector_upgrade_tab = false;
        self.pending_dialogue = None;
        self.pending_offline_vault = None;
        self.wall_clock_seen_unix_secs = now_unix_secs();
        self.pending_bounty_payout = ResourceBundle::default();
        self.pending_bounty_xp = 0;
        self.defeated_expedition = None;
        self.restore_entropy_rng();
        self.last_stand_pre_defeat_streak = 0;
        self.last_unlocked_modes.clear();
        self.last_mastery_rank_up = None;
        self.shortage_guidance = None;
        self.city.sanitize_collections(&self.data.collections);
        self.roll_daily_bounties(today_day_index());
        self.energy_regen_anchor_unix_secs = now_unix_secs();
        self.has_existing_save = true;
        self.persist_checked().map_err(|e| {
            warn!("Wyrdstone backup import persist failed: {e}");
            "city.panel.backup.error"
        })?;
        Ok(())
    }

    /// Scales animation durations by 1.5x when Fast Animation Mode is enabled.
    pub fn anim_duration(&self, base_secs: f32) -> f32 {
        if self.fast_animations {
            base_secs / 1.5
        } else {
            base_secs
        }
    }

    /// Returns today's deterministic UTC Daily Fjord Blessing.
    pub fn today_blessing(&self) -> DailyBlessing {
        DailyBlessing::for_day(today_day_index())
    }

    /// Resets player progression to a brand-new Saga and persists immediately.
    ///
    /// Returns `false` (nothing changed, notice set) when a newer-version save could not be
    /// preserved first, or, in the browser, when another page changed the save, it cannot be
    /// read, or it cannot be copied.
    pub fn reset_saga(&mut self) -> bool {
        if self.lift_save_read_only().is_err() {
            return false;
        }
        self.drop_unrecorded_win();
        self.city = CityState::new(&self.data.balance);
        self.selected_building_id = self
            .data
            .buildings
            .first()
            .map(|b| b.id.clone())
            .unwrap_or_else(|| HUB_BUILDING_ID.to_string());
        self.selected_difficulty = 0;
        self.active_modal = ActiveModal::None;
        self.confirm_reset = false;
        self.tutorial_step = 0;
        self.active_session = None;
        self.active_level_id = None;
        self.active_expedition = None;
        self.active_gauntlet = None;
        self.last_outcome = None;
        self.last_stars = 0;
        self.last_daily_streak = None;
        self.last_glory_reward = 0;
        self.last_blitz_medal = None;
        self.last_blitz_new_best = false;
        self.last_weekly_medal = None;
        self.last_weekly_new_best = false;
        self.weekly_run = None;
        self.banked_weekly = None;
        self.last_trial_par = None;
        self.last_trial_first_clear = false;
        self.last_gauntlet_stages = None;
        self.voyage_card = None;
        self.last_defeat_out_of_time = false;
        self.open_inspector_on_city_enter = false;
        self.open_inspector_upgrade_tab = false;
        self.last_discovered_relic_key = None;
        self.status_notice_key = None;
        self.celebration_message = None;
        self.celebration_timer_secs = 0.0;
        self.pending_dialogue = None;
        self.pending_offline_vault = None;
        self.wall_clock_seen_unix_secs = now_unix_secs();
        self.pending_bounty_payout = ResourceBundle::default();
        self.pending_bounty_xp = 0;
        self.defeated_expedition = None;
        self.restore_entropy_rng();
        self.last_stand_pre_defeat_streak = 0;
        self.last_unlocked_modes.clear();
        self.last_mastery_rank_up = None;
        self.shortage_guidance = None;
        self.city.sanitize_collections(&self.data.collections);
        self.roll_daily_bounties(today_day_index());
        self.energy_regen_anchor_unix_secs = now_unix_secs();
        self.has_existing_save = true;
        self.persist();
        self.announce_kept_copy();
        true
    }

    /// Tells the player that the save just replaced was copied. Only the browser build does:
    /// Windows and Android say nothing, as before.
    pub fn announce_kept_copy(&mut self) {
        #[cfg(any(target_arch = "wasm32", test))]
        self.announce_kept_web_copy();
    }

    fn apply_loadout_extras(&mut self, session: &mut LevelSession) -> bool {
        self.shortage_guidance = None;
        self.last_unlocked_modes.clear();
        self.last_mastery_rank_up = None;
        let flame = self.city.valhalla_flame_tier();
        session.apply_valhalla_flame(flame, &mut self.rng);
        let devotion_tier = self.city.patron_devotion_tier(session.patron);
        session.apply_patron_devotion(devotion_tier);
        let legend_pct = self.city.legend_spoils_bonus_pct(&self.data.balance);
        session.apply_legend_bonus(legend_pct);
        if let Some(extra) = self.city.secondary_amulet_effect(&self.data.amulets) {
            session.apply_extra_amulet_effect(extra, &mut self.rng);
        }
        let synergies = self.city.active_synergies();
        if !synergies.is_empty() {
            session.apply_synergies(&synergies, &mut self.rng);
        }
        if let Some(draught) = self.city.active_war_draught.take() {
            session.apply_war_draught(draught, &mut self.rng);
            return true;
        }
        false
    }

    /// Invokes Last Stand once on defeat to grant extra moves/time and keep the win streak alive.
    pub fn try_use_last_stand(&mut self) -> Result<(), &'static str> {
        let Some(session) = self.active_session.as_ref() else {
            return Err("city.error.level_not_found");
        };
        if !self.can_offer_last_stand() {
            return Err("city.error.level_not_found");
        }
        let is_expedition = session.level.building_id == wyrdstone_core::EXPEDITION_BUILDING_ID;
        let cost = last_stand_cost();
        if !self.city.resources.can_afford(&cost) {
            return Err("city.error.not_enough_resources");
        }
        self.city.resources.subtract(&cost);
        if is_expedition {
            self.active_expedition = self.defeated_expedition.take();
        }
        self.city.stats.win_streak = self.last_stand_pre_defeat_streak;
        self.city.stats.best_win_streak = self
            .city
            .stats
            .best_win_streak
            .max(self.city.stats.win_streak);
        let out_of_time = self.last_defeat_out_of_time;
        if let Some(session) = self.active_session.as_mut() {
            session.apply_last_stand(out_of_time);
        }
        self.last_outcome = None;
        self.last_defeat_out_of_time = false;
        self.persist();
        Ok(())
    }

    /// Launches today's deterministic Daily Trial board (free of Endurance cost once per day).
    pub fn start_daily_trial(&mut self) -> Result<(), &'static str> {
        let day_idx = today_day_index();
        let level_def =
            wyrdstone_core::LevelDef::daily_challenge_with(day_idx, &self.data.balance.daily);
        self.prepare_launch();
        let amulet = self.city.active_amulet_effect(&self.data.amulets);
        let city_bonuses = self.city.compute_bonuses(&self.data.balance);
        let mut session = LevelSession::start_full(
            level_def,
            amulet,
            city_bonuses,
            self.city.selected_patron,
            None,
            &mut self.rng,
        );
        session.apply_session_tuning(&self.data.balance.session);
        session
            .apply_daily_blessing_with(DailyBlessing::for_day(day_idx), &self.data.balance.session);
        let consumed_draught = self.apply_loadout_extras(&mut session);
        self.active_gauntlet = None;
        self.active_level_id = Some(format!("daily_{day_idx}"));
        self.active_session = Some(session);
        self.active_modal = ActiveModal::None;
        self.armed_tool = None;
        self.status_notice_key = None;
        if consumed_draught {
            self.persist();
        }
        Ok(())
    }

    /// Launches the 75-second Valhalla Blitz arcade score-attack mode.
    pub fn start_valhalla_blitz(&mut self) -> Result<(), &'static str> {
        if !self.city.try_spend_energy(&self.data.balance) {
            return Err("city.error.not_enough_energy");
        }
        self.prepare_launch();
        let amulet = self.city.active_amulet_effect(&self.data.amulets);
        let city_bonuses = self.city.compute_bonuses(&self.data.balance);
        let mut session = LevelSession::start_valhalla_blitz_with(
            amulet,
            city_bonuses,
            self.city.selected_patron,
            &self.data.balance,
            &mut self.rng,
        );
        session.apply_daily_blessing_with(self.today_blessing(), &self.data.balance.session);
        self.apply_loadout_extras(&mut session);
        self.active_gauntlet = None;
        self.active_level_id = Some(wyrdstone_core::BLITZ_BUILDING_ID.to_string());
        self.active_session = Some(session);
        self.active_modal = ActiveModal::None;
        self.armed_tool = None;
        self.status_notice_key = None;
        self.persist();
        Ok(())
    }

    /// Launches this week's deterministic Weekly Seeded Challenge 8x8 board.
    pub fn start_weekly_challenge(&mut self) -> Result<(), &'static str> {
        if !self.city.try_spend_energy(&self.data.balance) {
            return Err("city.error.not_enough_energy");
        }
        // Before the week can roll over: the run being left belongs to the stored week.
        self.prepare_launch();
        let day_idx = today_day_index();
        self.city
            .weekly_challenge
            .ensure_for_week(wyrdstone_core::weekly_challenge_week_index(day_idx));
        // A clock set slightly back keeps playing the stored week, so the run can be recorded.
        let week_idx = self.city.weekly_challenge.week_index;
        let level_def = wyrdstone_core::LevelDef::weekly_challenge(week_idx);
        let amulet = self.city.active_amulet_effect(&self.data.amulets);
        let city_bonuses = self.city.compute_bonuses(&self.data.balance);
        let mut session = LevelSession::start_full(
            level_def,
            amulet,
            city_bonuses,
            self.city.selected_patron,
            None,
            &mut self.rng,
        );
        session.apply_session_tuning(&self.data.balance.session);
        session
            .apply_daily_blessing_with(DailyBlessing::for_day(day_idx), &self.data.balance.session);
        self.apply_loadout_extras(&mut session);
        self.active_gauntlet = None;
        self.active_level_id = Some(format!("weekly_{week_idx}"));
        self.active_session = Some(session);
        self.weekly_run = Some(WeeklyRun {
            best_before: self.city.weekly_challenge.best_score,
            medal_before: self.city.weekly_challenge.claimed_medal,
            rewards: ResourceBundle::default(),
            glory: 0,
        });
        self.active_modal = ActiveModal::None;
        self.armed_tool = None;
        self.status_notice_key = None;
        self.persist();
        Ok(())
    }

    /// Launches a Match-3 level by ID, verifying existence before spending endurance.
    pub fn start_level(&mut self, level_id: &str) -> Result<(), &'static str> {
        let Some(level_def) = self.data.level_by_id(level_id).cloned() else {
            return Err("city.error.level_not_found");
        };
        if !self.city.try_spend_energy(&self.data.balance) {
            return Err("city.error.not_enough_energy");
        }
        self.prepare_launch();
        let amulet = self.city.active_amulet_effect(&self.data.amulets);
        let city_bonuses = self.city.compute_bonuses(&self.data.balance);
        let mut session = LevelSession::start_full(
            level_def,
            amulet,
            city_bonuses,
            self.city.selected_patron,
            None,
            &mut self.rng,
        );
        session.apply_session_tuning(&self.data.balance.session);
        session.apply_daily_blessing_with(self.today_blessing(), &self.data.balance.session);
        self.apply_loadout_extras(&mut session);
        let mastery_pct = self
            .city
            .building_mastery_spoils_pct(&session.level.building_id);
        session.apply_building_mastery_bonus(mastery_pct);
        self.apply_realm_era_scaling(&mut session);
        let aid = self.city.valkyrie_aid_for_level(level_id);
        session.apply_valkyrie_aid(aid, &mut self.rng);
        session.set_fury_cost(self.data.balance.puzzle_fury_cost);
        self.active_gauntlet = None;
        self.active_level_id = Some(level_id.to_string());
        self.active_session = Some(session);
        self.active_modal = ActiveModal::None;
        self.armed_tool = None;
        self.status_notice_key = None;
        self.shortage_guidance = None;
        self.last_unlocked_modes.clear();
        self.persist();
        Ok(())
    }

    /// Shows the realm of the next stage to sail, or the last realm once all are cleared.
    /// Returns false, changing nothing, while the voyage is locked.
    pub fn open_voyage(&mut self) -> bool {
        if !self.city.is_mode_unlocked(PlayMode::Voyage) {
            return false;
        }
        let next = self.city.voyage_next_stage(&self.data.voyage);
        self.voyage_realm = next
            .and_then(|stage| self.voyage_realm_of(&stage.id))
            .unwrap_or_else(|| self.data.voyage.len().saturating_sub(1));
        self.voyage_card = None;
        true
    }

    fn voyage_realm_of(&self, stage_id: &str) -> Option<usize> {
        self.data
            .voyage
            .iter()
            .position(|realm| realm.stages.iter().any(|stage| stage.id == stage_id))
    }

    /// Realm of the voyage board last launched, `None` after any other board.
    pub fn voyage_result_realm(&self) -> Option<&VoyageRealmDef> {
        let index = self.voyage_realm_of(self.active_level_id.as_deref()?)?;
        self.data.voyage.get(index)
    }

    /// Stage that follows the voyage board just won, within its realm. `None` after the last
    /// stage of a realm, which leads back to the voyage screen for the outro.
    pub fn voyage_following_stage(&self) -> Option<String> {
        let current = self.active_level_id.as_deref()?;
        let stages = &self.voyage_result_realm()?.stages;
        let index = stages.iter().position(|stage| stage.id == current)?;
        let next = &stages.get(index + 1)?.id;
        self.city
            .is_voyage_stage_unlocked(&self.data.voyage, next)
            .then(|| next.clone())
    }

    /// Launches a voyage board, costing Endurance like a village level. Voyage boards never
    /// receive the Realm Ascension scaling.
    pub fn start_voyage_stage(&mut self, stage_id: &str) -> Result<(), &'static str> {
        let stage = wyrdstone_core::voyage_stage_by_id(&self.data.voyage, stage_id)
            .filter(|stage| {
                self.city
                    .is_voyage_stage_unlocked(&self.data.voyage, &stage.id)
            })
            .cloned()
            .ok_or("city.error.level_not_found")?;
        if self.city.energy < self.data.balance.energy_cost_per_level {
            return Err("city.error.not_enough_energy");
        }
        let amulet = self.city.active_amulet_effect(&self.data.amulets);
        let city_bonuses = self.city.compute_bonuses(&self.data.balance);
        let mut session = LevelSession::start_voyage(
            &stage,
            &self.data.bosses,
            &self.data.balance,
            amulet,
            city_bonuses,
            self.city.selected_patron,
            &mut self.rng,
        )
        .map_err(|err| {
            error!("Voyage board could not start: {err}");
            "city.error.level_not_found"
        })?;
        if !self.city.try_spend_energy(&self.data.balance) {
            return Err("city.error.not_enough_energy");
        }
        self.prepare_launch();
        session.apply_daily_blessing_with(self.today_blessing(), &self.data.balance.session);
        let aid = self.city.valkyrie_aid_for_level(stage_id);
        // The stage already has its gauge; flat Fury is worded for the default one.
        session.apply_flat_fury_bonuses(|session| {
            self.apply_loadout_extras(session);
            session.apply_valkyrie_aid(aid, &mut self.rng);
        });
        self.voyage_realm = self.voyage_realm_of(stage_id).unwrap_or(0);
        self.voyage_card = None;
        self.active_gauntlet = None;
        self.active_level_id = Some(stage_id.to_string());
        self.active_session = Some(session);
        self.active_modal = ActiveModal::None;
        self.armed_tool = None;
        self.status_notice_key = None;
        self.shortage_guidance = None;
        self.last_unlocked_modes.clear();
        self.persist();
        Ok(())
    }

    /// Records the victory of a voyage board and keeps what it granted for the result screen.
    pub fn record_voyage_win(&mut self, stage_id: &str, stars: u8, rewards: &ResourceBundle) {
        let victory = self.city.record_voyage_victory(
            &self.data.voyage,
            stage_id,
            stars,
            rewards,
            &self.data.balance,
        );
        if let Some(victory) = victory {
            self.last_rewards = victory.rewards;
        }
    }

    /// Launches a Mythological Boss Raid encounter by boss ID.
    pub fn start_boss_raid(&mut self, boss_id: &str) -> Result<(), &'static str> {
        let Some(boss_def) = self.data.boss_by_id(boss_id).cloned() else {
            return Err("city.error.level_not_found");
        };
        if self.city.glory < boss_def.required_glory {
            return Err("city.panel.raids.locked_notice");
        }
        if !self.city.try_spend_energy(&self.data.balance) {
            return Err("city.error.not_enough_energy");
        }
        self.prepare_launch();
        let amulet = self.city.active_amulet_effect(&self.data.amulets);
        let city_bonuses = self.city.compute_bonuses(&self.data.balance);
        let mut session = LevelSession::start_boss_with(
            boss_def,
            amulet,
            city_bonuses,
            self.city.selected_patron,
            &self.data.balance,
            &mut self.rng,
        );
        session.apply_session_tuning(&self.data.balance.session);
        session.apply_daily_blessing_with(self.today_blessing(), &self.data.balance.session);
        self.apply_loadout_extras(&mut session);
        self.apply_realm_era_scaling(&mut session);
        let aid = self.city.valkyrie_aid_for_level(boss_id);
        session.apply_valkyrie_aid(aid, &mut self.rng);
        session.set_fury_cost(self.data.balance.boss_fury_cost);
        self.active_gauntlet = None;
        self.active_level_id = Some(boss_id.to_string());
        self.active_session = Some(session);
        self.active_modal = ActiveModal::None;
        self.armed_tool = None;
        self.status_notice_key = None;
        self.persist();
        Ok(())
    }

    /// Starts a fresh Endless Drakkar Expedition from Wave 1, or resumes a saved run without extra energy.
    pub fn start_or_resume_expedition(&mut self) -> Result<bool, &'static str> {
        if let Some(run) = self.active_expedition.clone() {
            if !run.pending_boons.is_empty() {
                self.active_modal = ActiveModal::ExpeditionBoons;
                return Ok(false);
            }
            self.prepare_launch();
            let amulet = self.city.active_amulet_effect(&self.data.amulets);
            let city_bonuses = self.city.compute_bonuses(&self.data.balance);
            let mut session = LevelSession::start_expedition_wave_full(
                &run,
                &self.data.balance,
                &self.data.bosses,
                amulet,
                city_bonuses,
                self.city.selected_patron,
                &mut self.rng,
            );
            session.apply_daily_blessing_with(self.today_blessing(), &self.data.balance.session);
            let consumed_draught = self.apply_loadout_extras(&mut session);
            self.apply_realm_era_scaling(&mut session);
            self.active_gauntlet = None;
            self.active_level_id = Some(session.level.id.clone());
            self.active_session = Some(session);
            self.active_modal = ActiveModal::None;
            self.armed_tool = None;
            self.status_notice_key = None;
            if consumed_draught {
                self.persist();
            }
            return Ok(true);
        }
        self.start_expedition().map(|()| true)
    }

    /// Starts a fresh Endless Drakkar Expedition from Wave 1.
    pub fn start_expedition(&mut self) -> Result<(), &'static str> {
        if !self.city.try_spend_energy(&self.data.balance) {
            return Err("city.error.not_enough_energy");
        }
        self.prepare_launch();
        let run = ExpeditionRun::new();
        let amulet = self.city.active_amulet_effect(&self.data.amulets);
        let city_bonuses = self.city.compute_bonuses(&self.data.balance);
        let mut session = LevelSession::start_expedition_wave_full(
            &run,
            &self.data.balance,
            &self.data.bosses,
            amulet,
            city_bonuses,
            self.city.selected_patron,
            &mut self.rng,
        );
        session.apply_daily_blessing_with(self.today_blessing(), &self.data.balance.session);
        self.apply_loadout_extras(&mut session);
        self.apply_realm_era_scaling(&mut session);
        self.active_gauntlet = None;
        self.active_level_id = Some(session.level.id.clone());
        self.active_expedition = Some(run);
        self.active_session = Some(session);
        self.active_modal = ActiveModal::None;
        self.armed_tool = None;
        self.status_notice_key = None;
        self.persist();
        Ok(())
    }

    /// Applies the chosen roguelite boon and launches the next Expedition wave (no extra endurance).
    pub fn continue_expedition_with_boon(&mut self, boon_idx: usize) -> Result<(), &'static str> {
        let Some(mut run) = self.active_expedition.take() else {
            return Err("city.error.level_not_found");
        };
        let Some(&boon) = run.pending_boons.get(boon_idx) else {
            self.active_expedition = Some(run);
            return Err("city.error.level_not_found");
        };
        run.apply_boon(boon, &mut self.city);
        self.prepare_launch();
        let amulet = self.city.active_amulet_effect(&self.data.amulets);
        let city_bonuses = self.city.compute_bonuses(&self.data.balance);
        let mut session = LevelSession::start_expedition_wave_full(
            &run,
            &self.data.balance,
            &self.data.bosses,
            amulet,
            city_bonuses,
            self.city.selected_patron,
            &mut self.rng,
        );
        session.apply_daily_blessing_with(self.today_blessing(), &self.data.balance.session);
        self.apply_loadout_extras(&mut session);
        self.apply_realm_era_scaling(&mut session);
        self.active_gauntlet = None;
        self.active_level_id = Some(session.level.id.clone());
        self.active_expedition = Some(run);
        self.active_session = Some(session);
        self.active_modal = ActiveModal::None;
        self.armed_tool = None;
        self.status_notice_key = None;
        self.persist();
        Ok(())
    }

    /// Launches a deterministic zero-RNG Yggdrasil Trial puzzle (0 Endurance, deterministic refills).
    pub fn start_trial(&mut self, trial_id: &str) -> Result<(), &'static str> {
        let Some(trial) = self.data.trial_by_id(trial_id).cloned() else {
            return Err("city.error.level_not_found");
        };
        let Ok(session) = LevelSession::start_trial(&trial, &self.data.balance) else {
            return Err("city.error.level_not_found");
        };
        self.prepare_launch();
        self.rng = StdRng::seed_from_u64(trial.seed);
        self.trial_seeded = true;
        self.active_level_id = Some(trial.id);
        self.active_session = Some(session);
        self.active_modal = ActiveModal::None;
        self.armed_tool = None;
        self.status_notice_key = None;
        self.shortage_guidance = None;
        self.last_unlocked_modes.clear();
        self.last_mastery_rank_up = None;
        Ok(())
    }

    /// Restarts or replays `active_level_id` by dispatching to the corresponding mode launcher.
    pub fn restart_active_level(&mut self) -> Result<(), &'static str> {
        let Some(level_id) = self.active_level_id.clone() else {
            return Err("city.error.level_not_found");
        };
        if level_id.starts_with("daily_") {
            if self.city.is_daily_available(today_day_index()) {
                self.start_daily_trial()
            } else {
                Err("city.panel.daily.done")
            }
        } else if level_id.starts_with("weekly_") {
            self.start_weekly_challenge()
        } else if level_id.starts_with(wyrdstone_core::VOYAGE_BUILDING_ID) {
            self.start_voyage_stage(&level_id)
        } else if level_id.starts_with("trial_") {
            self.start_trial(&level_id)
        } else if level_id.starts_with("gauntlet_") {
            self.start_gauntlet()
        } else if level_id.starts_with("boss_") {
            self.start_boss_raid(&level_id)
        } else if level_id.starts_with("expedition_") {
            self.start_expedition()
        } else if level_id == CALM_SEA_ID {
            self.start_new_sea()
        } else if level_id == SURVIVAL_ID {
            self.start_endless(EndlessMode::Survival)
        } else if level_id == wyrdstone_core::BLITZ_BUILDING_ID {
            self.start_valhalla_blitz()
        } else {
            self.start_level(&level_id)
        }
    }

    /// Launches the 4-boss Ragnarok Gauntlet rush, consuming 1 Endurance.
    pub fn start_gauntlet(&mut self) -> Result<(), &'static str> {
        if self.city.glory < wyrdstone_core::GAUNTLET_UNLOCK_GLORY
            && self.city.defeated_bosses.is_empty()
        {
            return Err("city.panel.raids.gauntlet_locked");
        }
        if !self.city.try_spend_energy(&self.data.balance) {
            return Err("city.error.not_enough_energy");
        }
        let run = GauntletRun::new(&self.data.bosses);
        let Some(boss_id) = run.current_boss_id() else {
            return Err("city.error.level_not_found");
        };
        let Some(boss_def) = self.data.boss_by_id(boss_id).cloned() else {
            return Err("city.error.level_not_found");
        };
        self.prepare_launch();
        let amulet = self.city.active_amulet_effect(&self.data.amulets);
        let city_bonuses = self.city.compute_bonuses(&self.data.balance);
        let mut session = LevelSession::start_gauntlet_stage(
            &run,
            &boss_def,
            &self.data.balance,
            amulet,
            city_bonuses,
            self.city.selected_patron,
            &mut self.rng,
        );
        session.apply_daily_blessing_with(self.today_blessing(), &self.data.balance.session);
        self.apply_loadout_extras(&mut session);
        self.apply_realm_era_scaling(&mut session);
        session.set_fury_cost(self.data.balance.boss_fury_cost);
        self.active_level_id = Some(session.level.id.clone());
        self.active_gauntlet = Some(run);
        self.active_session = Some(session);
        self.active_modal = ActiveModal::None;
        self.armed_tool = None;
        self.status_notice_key = None;
        self.persist();
        Ok(())
    }

    /// Marks the start of a victory celebration and saves, so that the win survives a game that
    /// ends before the board is recorded.
    pub fn save_won_board(&mut self) {
        self.won_board_unrecorded = true;
        self.persist();
    }

    fn holds_unrecorded_win(&self) -> bool {
        self.won_board_unrecorded
            && self
                .active_session
                .as_ref()
                .is_some_and(|s| s.outcome == LevelOutcome::Victory)
    }

    /// Detonates the boosters a victory celebration has not reached yet.
    pub fn flush_remaining_bonus_boosters(&mut self) {
        let Some(session) = self.active_session.as_mut() else {
            return;
        };
        let blasts = session.detonate_bonus_boosters_detailed(
            &self.data.balance,
            &mut self.rng,
            VICTORY_SKIP_MAX_DETONATIONS,
        );
        for blast in blasts {
            self.city.stats.record_clear(blast.stats);
        }
    }

    /// Records the finished board on the city and saves. Touches neither the scene nor the
    /// sound: the returned value says what is left for the caller to do.
    pub fn record_finished_board(&mut self) -> BoardRecord {
        // First, even with nothing to record: a save made below must see the live state.
        self.drop_unrecorded_win();
        let finished = self.active_session.as_ref().and_then(|s| match s.outcome {
            LevelOutcome::InProgress => None,
            outcome => Some((
                outcome,
                s.level.id.clone(),
                s.level.building_id.clone(),
                s.earned_rewards(&self.data.balance),
                s.score,
                s.earned_stars_with(&self.data.balance.session),
                s.boss.as_ref().map(|b| b.def.clone()),
                s.time_left_secs == Some(0.0),
                s.moves_left,
                s.fury,
                s.overdrive_turns_left,
                s.trial_moves_used(),
                s.last_stand_used,
            )),
        });

        if let Some((
            outcome,
            level_id,
            building_id,
            rewards,
            score,
            stars,
            boss_def,
            timed_out,
            moves_left,
            fury,
            overdrive_turns,
            trial_moves_used,
            last_stand_used,
        )) = finished
        {
            let aid_eligible = building_id == wyrdstone_core::BOSS_RAID_BUILDING_ID
                || building_id == wyrdstone_core::VOYAGE_BUILDING_ID
                || self.data.level_by_id(&level_id).is_some();
            self.last_outcome = Some(outcome);
            self.last_rewards = rewards;
            self.last_score = score;
            self.last_stars = stars;
            self.last_daily_streak = None;
            self.last_glory_reward = 0;
            self.last_blitz_medal = None;
            self.last_blitz_new_best = false;
            self.last_weekly_medal = None;
            self.last_weekly_new_best = false;
            self.last_trial_par = None;
            self.last_trial_first_clear = false;
            self.last_gauntlet_stages = None;
            self.last_defeat_out_of_time = outcome == LevelOutcome::Defeat && timed_out;
            self.city.stats.best_score = self.city.stats.best_score.max(score);
            self.last_unlocked_modes.clear();
            self.last_mastery_rank_up = None;
            if outcome == LevelOutcome::Victory {
                let before_modes_mask = self.city.unlocked_modes_mask();
                let mut glory_before = self.city.glory;
                // A solved Trial replayed for nothing new, or a Survival run below Bronze,
                // earns no progression.
                let mut no_progress = false;
                let tutorial_before = self.tutorial_step;
                if self.tutorial_step == 1 {
                    self.tutorial_step = 2;
                }
                if building_id == wyrdstone_core::GAUNTLET_BUILDING_ID {
                    let has_next = self.active_gauntlet.as_mut().is_some_and(|run| {
                        run.advance_after_stage(moves_left, fury, overdrive_turns, score, rewards)
                    });
                    if has_next {
                        self.city.record_endless_decree_progress(
                            &self.data.quests,
                            EndlessDecreeKind::DefeatBosses,
                            1,
                        );
                        if let Ok(next_boss_key) = self.advance_gauntlet_stage() {
                            return BoardRecord::NextGauntletStage {
                                stage_num: self
                                    .active_gauntlet
                                    .as_ref()
                                    .map_or(1, |r| r.stage_index + 1),
                                total_stages: self
                                    .active_gauntlet
                                    .as_ref()
                                    .map_or(4, |r| r.total_stages),
                                cols: self.active_session.as_ref().map_or(8, |s| s.board.cols()),
                                rows: self.active_session.as_ref().map_or(8, |s| s.board.rows()),
                                boss_name_key: next_boss_key,
                            };
                        }
                    }
                    if let Some(run) = self.active_gauntlet.take() {
                        let total = run.total_stages as u32;
                        let glory =
                            self.city
                                .record_gauntlet_result(total, true, &run.total_rewards);
                        self.last_rewards = run.total_rewards;
                        self.last_score = run.cumulative_score;
                        self.last_glory_reward = glory;
                        self.last_gauntlet_stages = Some((total, total));
                    }
                } else if building_id == wyrdstone_core::TRIAL_BUILDING_ID {
                    if let Some(trial) = self.data.trial_by_id(&level_id).cloned() {
                        let s = &mut *self;
                        let victory =
                            s.city
                                .record_trial_victory(&trial, trial_moves_used, &s.data.balance);
                        no_progress = !victory.first_clear && !victory.first_par;
                        self.last_rewards = victory.resources;
                        self.last_trial_par = Some(victory.hit_par);
                        self.last_trial_first_clear = victory.first_clear;
                        self.last_stars = if victory.hit_par { 3 } else { 2 };
                    }
                } else if building_id == wyrdstone_core::expedition::EXPEDITION_BUILDING_ID {
                    self.record_expedition_win(&rewards, boss_def.is_some());
                    self.last_unlocked_modes = wyrdstone_core::newly_unlocked_modes(
                        before_modes_mask,
                        self.city.unlocked_modes_mask(),
                    );
                    self.active_modal = ActiveModal::ExpeditionBoons;
                    self.persist();
                    return BoardRecord::ExpeditionBoons;
                } else if building_id == wyrdstone_core::VOYAGE_BUILDING_ID {
                    // Ahead of the boss branch: a voyage boss never pays raid rewards.
                    self.record_voyage_win(&level_id, stars, &rewards);
                } else if let Some(ref boss) = boss_def {
                    self.city.record_boss_victory_with_rewards(boss, &rewards);
                    self.last_rewards = rewards;
                } else if building_id == wyrdstone_core::BLITZ_BUILDING_ID {
                    let (medal, _, is_new_best) =
                        self.city
                            .record_blitz_run(score, &rewards, &self.data.balance);
                    self.last_blitz_medal = Some(medal);
                    self.last_blitz_new_best = is_new_best;
                } else if building_id == SURVIVAL_ID {
                    let receipt =
                        self.city
                            .record_survival_run(score, &rewards, &self.data.balance);
                    self.last_blitz_medal = Some(receipt.medal);
                    self.last_blitz_new_best = receipt.is_new_best;
                    if !receipt.counts_as_win {
                        no_progress = true;
                        self.tutorial_step = tutorial_before;
                    }
                } else if building_id == wyrdstone_core::WEEKLY_CHALLENGE_BUILDING_ID {
                    let receipt = self.record_weekly_run(&level_id, score, &rewards);
                    self.last_weekly_medal = Some(receipt.medal);
                    self.last_weekly_new_best = receipt.is_new_best;
                    self.last_rewards = receipt.rewards;
                    // Count the medal Glory already paid as earned by this board.
                    glory_before = glory_before.saturating_sub(receipt.glory_paid_early);
                } else if building_id == wyrdstone_core::level::DAILY_TRIAL_BUILDING_ID {
                    let day = wyrdstone_core::daily_day_from_level_id(&level_id)
                        .unwrap_or_else(today_day_index);
                    let streak = self
                        .city
                        .record_daily_victory(day, &rewards, &self.data.balance);
                    self.last_rewards = wyrdstone_core::CityState::scale_daily_rewards_with(
                        &rewards,
                        streak,
                        &self.data.balance,
                    );
                    self.last_daily_streak = Some(streak);
                } else {
                    let prev_stars = self.city.building_mastery_stars(&building_id);
                    self.city.record_level_victory(
                        &building_id,
                        &level_id,
                        stars,
                        &rewards,
                        &self.data.balance,
                    );
                    let new_stars = self.city.building_mastery_stars(&building_id);
                    if new_stars > prev_stars {
                        let ladder = &self.data.balance.mastery_star_tools;
                        let rung = usize::from(new_stars).saturating_sub(1);
                        let tool = ladder.get(rung).or_else(|| ladder.last()).copied();
                        self.last_mastery_rank_up = Some((building_id.clone(), new_stars, tool));
                    }
                }
                self.last_discovered_relic_key = None;
                self.last_skald_xp_gained = 0;
                if !no_progress {
                    let beats_boss =
                        boss_def.is_some() || building_id == wyrdstone_core::GAUNTLET_BUILDING_ID;
                    let skald_xp = if building_id == wyrdstone_core::GAUNTLET_BUILDING_ID
                        || building_id == wyrdstone_core::BOSS_RAID_BUILDING_ID
                    {
                        SKALD_XP_BOSS_WIN
                    } else if building_id == wyrdstone_core::level::DAILY_TRIAL_BUILDING_ID
                        || building_id == wyrdstone_core::WEEKLY_CHALLENGE_BUILDING_ID
                    {
                        SKALD_XP_DAILY_WIN
                    } else {
                        SKALD_XP_BOARD_WIN
                    };
                    self.record_board_progress(&building_id, beats_boss, skald_xp);
                }
                self.last_glory_reward = self.city.glory.saturating_sub(glory_before);
                self.last_unlocked_modes = wyrdstone_core::newly_unlocked_modes(
                    before_modes_mask,
                    self.city.unlocked_modes_mask(),
                );
                if aid_eligible {
                    self.city.clear_level_fail_streak(&level_id);
                }
            } else {
                self.last_skald_xp_gained = 0;
                if aid_eligible && !last_stand_used {
                    self.city.record_level_defeat(&level_id);
                }
                if building_id == wyrdstone_core::expedition::EXPEDITION_BUILDING_ID {
                    self.fail_expedition();
                }
                if building_id == wyrdstone_core::GAUNTLET_BUILDING_ID {
                    if let Some(run) = self.active_gauntlet.take() {
                        let cleared = run.stages_cleared();
                        let total = run.total_stages as u32;
                        let glory =
                            self.city
                                .record_gauntlet_result(cleared, false, &run.total_rewards);
                        self.last_rewards = run.total_rewards;
                        self.last_score = run.cumulative_score;
                        self.last_glory_reward = glory;
                        self.last_gauntlet_stages = Some((cleared, total));
                    }
                }
                self.last_stand_pre_defeat_streak = self.city.stats.win_streak;
                if building_id != wyrdstone_core::TRIAL_BUILDING_ID {
                    self.city.reset_win_streak();
                }
                self.last_discovered_relic_key = None;
            }
            self.restore_entropy_rng();
            self.active_modal = ActiveModal::None;
            self.persist();
            return BoardRecord::ResultScreen;
        }
        BoardRecord::Nothing
    }

    /// Launches the next boss stage of an active Ragnarok Gauntlet without leaving Match-3.
    pub fn advance_gauntlet_stage(&mut self) -> Result<String, &'static str> {
        let Some(run) = self.active_gauntlet.as_ref() else {
            return Err("city.error.level_not_found");
        };
        let Some(boss_id) = run.current_boss_id() else {
            return Err("city.error.level_not_found");
        };
        let Some(boss_def) = self.data.boss_by_id(boss_id).cloned() else {
            return Err("city.error.level_not_found");
        };
        let amulet = self.city.active_amulet_effect(&self.data.amulets);
        let city_bonuses = self.city.compute_bonuses(&self.data.balance);
        let mut session = LevelSession::start_gauntlet_stage(
            run,
            &boss_def,
            &self.data.balance,
            amulet,
            city_bonuses,
            self.city.selected_patron,
            &mut self.rng,
        );
        session.apply_daily_blessing_with(self.today_blessing(), &self.data.balance.session);
        // The move pool and Fury are carried over the run: the loadout adds neither again.
        let (moves, fury) = (session.moves_left, session.fury);
        if let Some(draught) = self
            .active_session
            .as_ref()
            .and_then(|previous| previous.active_war_draught)
        {
            session.apply_war_draught(draught, &mut self.rng);
        }
        self.apply_loadout_extras(&mut session);
        session.initial_moves = moves;
        session.moves_left = moves;
        session.fury = fury;
        self.apply_realm_era_scaling(&mut session);
        self.active_level_id = Some(session.level.id.clone());
        self.active_session = Some(session);
        self.armed_tool = None;
        self.persist();
        Ok(boss_def.name_key)
    }
}

/// Pays the cleared stages of a Gauntlet given up, as a defeat would. Returns the Glory paid.
fn forfeit_payout(city: &mut CityState, run: &GauntletRun) -> u32 {
    city.record_gauntlet_result(run.stages_cleared(), false, &run.total_rewards)
}

/// The bounty, Decree and Skald progress of a won board.
fn credit_board_progress(
    city: &mut CityState,
    data: &GameDataBundle,
    beats_boss: bool,
    skald_xp: u32,
) {
    city.daily_bounties
        .record_progress(DailyBountyKind::WinBoards, 1);
    city.record_endless_decree_progress(&data.quests, EndlessDecreeKind::WinRaids, 1);
    if beats_boss {
        city.record_endless_decree_progress(&data.quests, EndlessDecreeKind::DefeatBosses, 1);
    }
    city.skald_pass.add_xp(skald_xp);
}

/// Records on `city` what retreating from a medalled Weekly board would bank, without breaking or
/// extending the win streak. Any other board leaves `city` as it is.
fn settle_medalled_weekly(city: &mut CityState, data: &GameDataBundle, session: &LevelSession) {
    if !session.can_bank_weekly_run() {
        return;
    }
    let mut board = session.clone();
    board.bank_weekly_run();
    let today = today_day_index();
    let week = wyrdstone_core::weekly_week_from_level_id(&board.level.id)
        .unwrap_or_else(|| wyrdstone_core::weekly_challenge_week_index(today));
    let streaks = (city.stats.win_streak, city.stats.best_win_streak);
    city.record_weekly_challenge_run(week, board.score, &board.earned_rewards(&data.balance));
    city.discover_next_relic_for_building(
        wyrdstone_core::WEEKLY_CHALLENGE_BUILDING_ID,
        &data.collections,
    );
    city.settle_claim_days(today);
    city.ensure_daily_bounties(today);
    credit_board_progress(city, data, false, wyrdstone_core::SKALD_XP_DAILY_WIN);
    (city.stats.win_streak, city.stats.best_win_streak) = streaks;
}

#[cfg(not(target_arch = "wasm32"))]
fn load_backup_snapshot(save_path: Option<&std::path::Path>) -> Result<SaveData, &'static str> {
    let Some(backup_path) = resolve_backup_path(save_path) else {
        warn!("Wyrdstone backup import unavailable: no accessible backup directory");
        return Err("city.panel.backup.error");
    };
    if !backup_path.exists() {
        return Err("city.panel.backup.missing");
    }
    match SaveData::load_from_path(&backup_path) {
        Ok(Some(s)) => Ok(s),
        Ok(None) => Err("city.panel.backup.missing"),
        Err(e) => {
            warn!("Wyrdstone backup import failed: {e}");
            Err("city.panel.backup.error")
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_backup_path(save_path: Option<&std::path::Path>) -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        save_path.map(|p| p.with_file_name("wyrdstone_backup.json"))
    }
    #[cfg(target_os = "android")]
    {
        let _ = save_path;
        bevy::window::ANDROID_APP
            .get()
            .and_then(|app| app.external_data_path())
            .map(|dir| dir.join("wyrdstone_backup.json"))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_save_path() -> Option<PathBuf> {
    // The visual review tool must never read nor write the player's save.
    #[cfg(feature = "dev-capture")]
    {
        None
    }
    #[cfg(all(not(feature = "dev-capture"), not(target_os = "android")))]
    {
        directories::ProjectDirs::from("com", "julienbombled", "Wyrdstone")
            .map(|dirs| dirs.data_local_dir().join(SAVE_FILE_NAME))
    }
    #[cfg(all(not(feature = "dev-capture"), target_os = "android"))]
    {
        bevy::window::ANDROID_APP
            .get()
            .and_then(|app| app.internal_data_path())
            .map(|dir| dir.join(SAVE_FILE_NAME))
    }
}

pub fn now_unix_secs() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0).max(0.0) as u64
    }
}

/// Returns the current UTC day number for Daily Trial tracking.
pub fn today_day_index() -> u64 {
    now_unix_secs() / 86_400
}

/// Maps a read-only cause to its notice key (unknown cause falls back to the unreadable one).
fn read_only_notice(cause: Option<ReadOnlyCause>) -> &'static str {
    match cause {
        Some(ReadOnlyCause::NewerVersion) => NOTICE_SAVE_NEWER_VERSION,
        Some(ReadOnlyCause::OtherTab) => NOTICE_SAVE_OTHER_TAB,
        Some(ReadOnlyCause::NotCopied) => NOTICE_SAVE_NO_COPY,
        Some(ReadOnlyCause::Unreadable) | None => NOTICE_SAVE_READ_ONLY,
    }
}

/// True when a loaded save holds real progress, so the title offers Continue instead of Play.
fn has_saved_progress(city: &CityState, tutorial_step: u8) -> bool {
    tutorial_step > 0
        || city.stats.total_victories > 0
        || !city.building_tiers.is_empty()
        || !city.completed_levels.is_empty()
        || city.wonder_stage > 0
        || city.realm_era > 0
}

/// Catches a wake-up (sleep, suspended app) before anything records a new save time.
pub fn watch_wall_clock(mut ctx: ResMut<GameContext>) {
    let now = now_unix_secs();
    let seen = ctx.wall_clock_seen_unix_secs;
    if now <= seen {
        return;
    }
    if seen > 0 && now - seen >= ctx.data.balance.offline_vault.min_absence_secs {
        ctx.observe_wall_clock(now);
    } else {
        ctx.bypass_change_detection().wall_clock_seen_unix_secs = now;
    }
}

/// Regeneration speed as a percentage (100 = base rate), raised by the Mead Hall tier.
fn regen_speed_pct(city: &CityState, balance: &BalanceConfig) -> u64 {
    100 + u64::from(city.compute_bonuses(balance).energy_regen_speed_pct)
}

/// Credits endurance earned between `anchor` and `now` (wall clock, so time spent in the
/// background counts) and moves the anchor forward by the time actually consumed, keeping the
/// remainder of a partial point. Returns the endurance gained.
fn advance_energy_regen(
    city: &mut CityState,
    anchor: &mut u64,
    now: u64,
    speed_pct: u64,
    balance: &BalanceConfig,
) -> u32 {
    let regen_secs = balance.energy_regen_seconds;
    let cap = city.max_energy(balance);
    if city.energy >= cap || now < *anchor || regen_secs == 0 {
        *anchor = now;
        return 0;
    }
    let gained = (now - *anchor) * speed_pct / 100 / regen_secs;
    if gained == 0 {
        return 0;
    }
    let before = city.energy;
    city.regenerate_energy(u32::try_from(gained).unwrap_or(u32::MAX), balance);
    if city.energy >= cap {
        *anchor = now;
    } else {
        *anchor += (gained * regen_secs * 100).div_ceil(speed_pct);
    }
    city.energy - before
}

/// Regenerates endurance from the wall clock, sped up by the Mead Hall tier.
///
/// The countdown timer shown by the city header is kept in sync in scaled units (its duration
/// is one regeneration period at base speed; the header divides the remainder by the speed).
pub fn tick_energy_regen(mut ctx: ResMut<GameContext>) {
    let now = now_unix_secs();
    let max_energy = ctx.city.max_energy(&ctx.data.balance);
    if ctx.city.energy >= max_energy {
        if ctx.energy_regen_anchor_unix_secs != now || !ctx.energy_regen_timer.elapsed().is_zero() {
            let unflagged = ctx.bypass_change_detection();
            unflagged.energy_regen_anchor_unix_secs = now;
            unflagged.energy_regen_timer.reset();
        }
        return;
    }
    let regen_secs = ctx.data.balance.energy_regen_seconds;
    if now < ctx.energy_regen_anchor_unix_secs || regen_secs == 0 {
        if ctx.energy_regen_anchor_unix_secs != now || !ctx.energy_regen_timer.elapsed().is_zero() {
            let unflagged = ctx.bypass_change_detection();
            unflagged.energy_regen_anchor_unix_secs = now;
            unflagged.energy_regen_timer.reset();
        }
        return;
    }
    let speed_pct = regen_speed_pct(&ctx.city, &ctx.data.balance);
    let would_gain = (now - ctx.energy_regen_anchor_unix_secs) * speed_pct / 100 / regen_secs > 0;
    if !would_gain {
        let duration = ctx.energy_regen_timer.duration();
        let elapsed_real = now.saturating_sub(ctx.energy_regen_anchor_unix_secs) as f32;
        let elapsed_scaled = elapsed_real * speed_pct as f32 / 100.0;
        let target_elapsed = Duration::from_secs_f32(elapsed_scaled).min(duration);
        if (ctx.energy_regen_timer.elapsed_secs() - target_elapsed.as_secs_f32()).abs() > 0.01 {
            ctx.bypass_change_detection()
                .energy_regen_timer
                .set_elapsed(target_elapsed);
        }
        return;
    }

    let ctx = &mut *ctx;
    let gained = advance_energy_regen(
        &mut ctx.city,
        &mut ctx.energy_regen_anchor_unix_secs,
        now,
        speed_pct,
        &ctx.data.balance,
    );
    let duration = ctx.energy_regen_timer.duration();
    if ctx.city.energy >= ctx.city.max_energy(&ctx.data.balance) {
        ctx.energy_regen_timer.reset();
    } else {
        let elapsed_real = now.saturating_sub(ctx.energy_regen_anchor_unix_secs) as f32;
        let elapsed_scaled = elapsed_real * speed_pct as f32 / 100.0;
        ctx.energy_regen_timer
            .set_elapsed(Duration::from_secs_f32(elapsed_scaled).min(duration));
    }
    if gained > 0 {
        ctx.persist();
    }
}

#[cfg(test)]
impl GameContext {
    /// A fresh in-memory context that never touches a save file.
    pub(crate) fn for_tests() -> Self {
        let data = GameDataBundle::load_bundled(Language::En).expect("bundled data loads");
        let city = CityState::new(&data.balance);
        Self {
            data,
            city,
            has_existing_save: false,
            selected_building_id: HUB_BUILDING_ID.to_string(),
            selected_difficulty: 0,
            active_modal: ActiveModal::None,
            confirm_reset: false,
            confirm_import_backup: false,
            confirm_end_expedition: false,
            confirm_ascension: false,
            audio_muted: false,
            bgm_volume: DEFAULT_BGM_VOLUME,
            sfx_volume: DEFAULT_SFX_VOLUME,
            colorblind_mode: false,
            fast_animations: false,
            reduced_motion: false,
            tutorial_step: 0,
            active_session: None,
            active_level_id: None,
            active_expedition: None,
            active_gauntlet: None,
            armed_tool: None,
            last_outcome: None,
            last_rewards: ResourceBundle::default(),
            last_score: 0,
            last_stars: 0,
            last_daily_streak: None,
            last_glory_reward: 0,
            last_blitz_medal: None,
            last_blitz_new_best: false,
            last_weekly_medal: None,
            last_weekly_new_best: false,
            weekly_run: None,
            banked_weekly: None,
            last_trial_par: None,
            last_trial_first_clear: false,
            last_gauntlet_stages: None,
            voyage_realm: 0,
            voyage_card: None,
            last_defeat_out_of_time: false,
            open_inspector_on_city_enter: false,
            open_inspector_upgrade_tab: false,
            last_discovered_relic_key: None,
            status_notice_key: None,
            celebration_message: None,
            celebration_timer_secs: 0.0,
            pending_dialogue: None,
            pending_offline_vault: None,
            wall_clock_seen_unix_secs: now_unix_secs(),
            pending_bounty_payout: ResourceBundle::default(),
            pending_bounty_xp: 0,
            defeated_expedition: None,
            trial_seeded: false,
            last_stand_pre_defeat_streak: 0,
            last_skald_xp_gained: 0,
            last_unlocked_modes: Vec::new(),
            last_mastery_rank_up: None,
            shortage_guidance: None,
            energy_regen_timer: Timer::from_seconds(60.0, TimerMode::Repeating),
            energy_regen_anchor_unix_secs: 0,
            save_path: None,
            save_read_only: false,
            save_read_only_cause: None,
            save_read_only_has_progress: false,
            save_file_verified: false,
            primary_copied_aside: false,
            newer_backup_preserved: false,
            running_turn: None,
            won_board_unrecorded: false,
            new_sea_record: false,
            detached: false,
            web: web_save::WebSave::default(),
            rng: StdRng::seed_from_u64(42),
        }
    }
}

#[cfg(test)]
mod voyage_state_tests {
    use super::*;

    use wyrdstone_core::WarDraught;

    const TEST_ENERGY: u32 = 20;

    fn open_voyage() -> GameContext {
        let mut ctx = GameContext::for_tests();
        let hub = ctx.data.buildings[0].id.clone();
        ctx.city.building_tiers.insert(hub, 1);
        ctx.city.energy = TEST_ENERGY;
        ctx
    }

    fn clear_midgard_up_to(ctx: &mut GameContext, last: usize) {
        for number in 1..=last {
            ctx.city
                .completed_levels
                .insert(wyrdstone_core::voyage_stage_id("midgard", number));
        }
    }

    #[test]
    fn a_voyage_win_records_the_stage_and_chains_to_the_next_one() {
        let mut ctx = open_voyage();
        ctx.start_voyage_stage("voyage_midgard_1")
            .expect("the first stage starts");
        assert_eq!(
            ctx.city.energy,
            TEST_ENERGY - ctx.data.balance.energy_cost_per_level
        );
        ctx.record_voyage_win("voyage_midgard_1", 2, &ResourceBundle::default());
        assert!(ctx.city.completed_levels.contains("voyage_midgard_1"));
        assert_eq!(
            ctx.voyage_following_stage().as_deref(),
            Some("voyage_midgard_2")
        );
        ctx.restart_active_level().expect("replay starts");
        assert_eq!(ctx.active_level_id.as_deref(), Some("voyage_midgard_1"));
    }

    #[test]
    fn a_locked_stage_costs_nothing() {
        let mut ctx = open_voyage();
        assert!(ctx.start_voyage_stage("voyage_midgard_3").is_err());
        assert_eq!(ctx.city.energy, TEST_ENERGY);
    }

    #[test]
    fn the_last_stage_of_a_realm_leads_back_to_the_voyage() {
        let mut ctx = open_voyage();
        clear_midgard_up_to(&mut ctx, 5);
        ctx.start_voyage_stage("voyage_midgard_6")
            .expect("the last stage starts");
        ctx.record_voyage_win("voyage_midgard_6", 3, &ResourceBundle::default());
        assert_eq!(ctx.voyage_following_stage(), None);
        ctx.open_voyage();
        assert_eq!(ctx.voyage_realm, 1);
    }

    #[test]
    fn flat_fury_bonuses_fill_the_same_share_of_every_voyage_gauge() {
        /// Flame, Devotion, Valkyrie's Aid and, when asked, a full-gauge War Draught.
        fn arm(ctx: &mut GameContext, board_id: &str, draught: Option<WarDraught>) {
            ctx.city.stats.win_streak = 10;
            ctx.city.patron_devotion.insert(ctx.city.selected_patron, 3);
            ctx.city.active_war_draught = draught;
            for _ in 0..5 {
                ctx.city.record_level_defeat(board_id);
            }
        }
        fn share(ctx: &GameContext) -> u32 {
            let session = ctx.active_session.as_ref().expect("session");
            session.fury * 100 / session.fury_max
        }

        for draught in [None, Some(WarDraught::MeadOfPoetry)] {
            // A village level applies its bonuses on the default gauge before resizing it.
            let mut ctx = open_voyage();
            let level = ctx.data.levels[0].id.clone();
            arm(&mut ctx, &level, draught);
            ctx.start_level(&level).expect("village level starts");
            let reference = share(&ctx);
            assert!(reference >= 40, "the bonuses must weigh: {reference}");

            let boss = wyrdstone_core::voyage_stages(&ctx.data.voyage)
                .find(|(_, stage)| stage.boss_id.is_some())
                .map(|(_, stage)| stage.id.clone())
                .expect("a boss stage");
            for stage in ["voyage_midgard_1".to_string(), boss] {
                let mut ctx = open_voyage();
                let before: Vec<String> = wyrdstone_core::voyage_stages(&ctx.data.voyage)
                    .map(|(_, other)| other.id.clone())
                    .take_while(|id| *id != stage)
                    .collect();
                ctx.city.completed_levels.extend(before);
                arm(&mut ctx, &stage, draught);
                ctx.start_voyage_stage(&stage).expect("stage starts");
                assert!(share(&ctx).abs_diff(reference) <= 1, "{stage}");
            }
        }
    }

    #[test]
    fn a_locked_voyage_does_not_open() {
        let mut ctx = GameContext::for_tests();
        ctx.voyage_realm = 3;
        assert!(!ctx.open_voyage());
        assert_eq!(ctx.voyage_realm, 3);
    }

    #[test]
    fn closing_during_a_voyage_stage_pays_nothing_and_keeps_what_the_voyage_recorded() {
        let mut ctx = open_voyage();
        ctx.city.stats.win_streak = 4;
        ctx.city.seen_fury_tip = true;
        ctx.city
            .completed_levels
            .insert("voyage_midgard_1".to_string());
        ctx.start_voyage_stage("voyage_midgard_2")
            .expect("stage starts");
        let saved = ctx.build_save_snapshot().city;
        assert_eq!(saved.resources, ctx.city.resources);
        assert_eq!(saved.glory, ctx.city.glory);
        assert_eq!(saved.stats.win_streak, 4);
        assert!(saved.seen_fury_tip);
        assert!(saved.completed_levels.contains("voyage_midgard_1"));
        assert!(!saved.completed_levels.contains("voyage_midgard_2"));
    }

    #[test]
    fn voyage_puzzles_and_bosses_use_their_own_fury_gauge() {
        let mut ctx = open_voyage();
        ctx.start_voyage_stage("voyage_midgard_1")
            .expect("puzzle stage starts");
        let session = ctx.active_session.as_ref().expect("session");
        assert_eq!(session.fury_max, ctx.data.balance.puzzle_fury_cost);

        let boss = ctx
            .data
            .voyage
            .iter()
            .flat_map(|realm| &realm.stages)
            .find(|stage| stage.boss_id.is_some())
            .map(|stage| stage.id.clone())
            .expect("a boss stage");
        let before: Vec<String> = wyrdstone_core::voyage_stages(&ctx.data.voyage)
            .map(|(_, stage)| stage.id.clone())
            .take_while(|id| *id != boss)
            .collect();
        ctx.city.completed_levels.extend(before);
        ctx.city.energy = TEST_ENERGY;
        ctx.start_voyage_stage(&boss).expect("boss stage starts");
        let session = ctx.active_session.as_ref().expect("session");
        assert!(session.boss.is_some());
        assert_eq!(session.fury_max, ctx.data.balance.boss_fury_cost);
    }
}

#[cfg(test)]
mod defect_tests {
    use super::read_only_notice_tests::TempSaveDir;
    use super::*;
    use rand::Rng;

    fn start_and_lose_expedition(ctx: &mut GameContext) {
        ctx.start_expedition().expect("expedition starts");
        ctx.active_session.as_mut().expect("session").outcome = LevelOutcome::Defeat;
        ctx.fail_expedition();
    }

    fn rich(ctx: &mut GameContext) {
        ctx.city.resources = ResourceBundle {
            wood: 10_000,
            stone: 10_000,
            gold: 10_000,
            mead: 10_000,
        };
    }

    #[test]
    fn a_trial_keeps_the_expedition_and_its_seed_ends_with_it() {
        let mut ctx = GameContext::for_tests();
        ctx.start_expedition().expect("expedition starts");
        let trial = ctx.data.trials[0].clone();

        ctx.start_trial(&trial.id).expect("trial starts");
        assert!(ctx.active_expedition.is_some());
        ctx.abandon_active_session();

        assert!(ctx.active_expedition.is_some());
        let mut seeded = StdRng::seed_from_u64(trial.seed);
        assert_ne!(ctx.rng.gen::<u64>(), seeded.gen::<u64>());
    }

    #[test]
    fn last_stand_revives_a_lost_expedition_that_left_the_save() {
        let mut ctx = GameContext::for_tests();
        rich(&mut ctx);
        start_and_lose_expedition(&mut ctx);
        assert!(ctx.build_save_snapshot().active_expedition.is_none());

        assert!(ctx.can_offer_last_stand());
        ctx.try_use_last_stand().expect("last stand");

        assert_eq!(ctx.active_expedition.as_ref().map(|r| r.wave), Some(1));
        assert!(ctx.defeated_expedition.is_none());
    }

    #[test]
    fn a_lost_expedition_is_not_revived_after_another_board() {
        let mut ctx = GameContext::for_tests();
        start_and_lose_expedition(&mut ctx);
        let trial_id = ctx.data.trials[0].id.clone();
        ctx.start_trial(&trial_id).expect("trial starts");
        assert!(ctx.defeated_expedition.is_none());
    }

    fn start_gauntlet_one_stage_in(ctx: &mut GameContext) {
        ctx.city.glory = wyrdstone_core::GAUNTLET_UNLOCK_GLORY;
        ctx.start_gauntlet().expect("gauntlet starts");
        let rewards = ResourceBundle {
            gold: 70,
            ..Default::default()
        };
        ctx.active_gauntlet
            .as_mut()
            .expect("run")
            .advance_after_stage(12, 0, 0, 100, rewards);
    }

    #[test]
    fn retreating_from_a_gauntlet_reports_what_it_paid() {
        let mut ctx = GameContext::for_tests();
        start_gauntlet_one_stage_in(&mut ctx);
        let (rewards, glory) = ctx.abandon_active_session().expect("a cleared stage pays");
        assert_eq!(rewards.gold, 70);
        assert_eq!(glory, wyrdstone_core::GAUNTLET_STAGE_PARTIAL_GLORY);
        assert_eq!(ctx.abandon_active_session(), None);
    }

    fn fury_max(ctx: &GameContext) -> u32 {
        ctx.active_session.as_ref().expect("session").fury_max
    }

    #[test]
    fn village_boards_and_boss_fights_use_their_own_fury_gauge() {
        let mut ctx = GameContext::for_tests();
        let level_id = ctx.data.levels[0].id.clone();
        ctx.start_level(&level_id).expect("level starts");
        assert_eq!(fury_max(&ctx), ctx.data.balance.puzzle_fury_cost);

        ctx.start_daily_trial().expect("daily starts");
        assert_eq!(fury_max(&ctx), wyrdstone_core::FURY_CHARGE_MAX);
        ctx.start_valhalla_blitz().expect("blitz starts");
        assert_eq!(fury_max(&ctx), wyrdstone_core::FURY_CHARGE_MAX);
        ctx.start_weekly_challenge().expect("weekly starts");
        assert_eq!(fury_max(&ctx), wyrdstone_core::FURY_CHARGE_MAX);
        ctx.city.glory = 1_000_000;
        let boss_id = ctx.data.bosses[0].id.clone();
        ctx.start_boss_raid(&boss_id).expect("boss starts");
        assert_eq!(fury_max(&ctx), ctx.data.balance.boss_fury_cost);
        ctx.start_gauntlet().expect("gauntlet starts");
        assert_eq!(fury_max(&ctx), ctx.data.balance.boss_fury_cost);
        ctx.start_expedition().expect("expedition starts");
        assert_eq!(fury_max(&ctx), wyrdstone_core::FURY_CHARGE_MAX);
    }

    #[test]
    fn the_carried_fury_keeps_its_share_of_the_boss_gauge() {
        let mut ctx = GameContext::for_tests();
        ctx.city.glory = 1_000_000;
        ctx.start_gauntlet().expect("gauntlet starts");
        let carried = ctx.data.balance.boss_fury_cost - 1;
        ctx.active_gauntlet
            .as_mut()
            .expect("run")
            .advance_after_stage(12, carried, 0, 100, ResourceBundle::default());

        ctx.advance_gauntlet_stage().expect("stage 2");

        let session = ctx.active_session.as_ref().expect("stage 2");
        assert_eq!(session.fury, carried);
        assert_eq!(session.fury_max, ctx.data.balance.boss_fury_cost);
    }

    #[test]
    fn retreating_from_the_gauntlet_pays_like_a_defeat() {
        let mut ctx = GameContext::for_tests();
        start_gauntlet_one_stage_in(&mut ctx);
        let (gold, glory) = (ctx.city.resources.gold, ctx.city.glory);

        ctx.abandon_active_session();

        assert_eq!(ctx.city.resources.gold, gold + 70);
        assert_eq!(
            ctx.city.glory,
            glory + wyrdstone_core::GAUNTLET_STAGE_PARTIAL_GLORY
        );
        assert!(ctx.active_gauntlet.is_none());
    }

    #[test]
    fn later_gauntlet_stages_keep_the_loadout_bonuses() {
        let mut ctx = GameContext::for_tests();
        ctx.city.glory = 1_000_000;
        ctx.city.patron_devotion.insert(ctx.city.selected_patron, 5);
        ctx.start_gauntlet().expect("gauntlet starts");
        let first = ctx.active_session.clone().expect("stage 1");
        ctx.active_gauntlet
            .as_mut()
            .expect("run")
            .advance_after_stage(12, 3, 0, 100, ResourceBundle::default());

        ctx.advance_gauntlet_stage().expect("stage 2");

        let second = ctx.active_session.as_ref().expect("stage 2");
        assert_eq!(second.score_bonus_pct, first.score_bonus_pct);
        assert_eq!(second.resource_bonus_pct, first.resource_bonus_pct);
        assert_eq!(second.boss_damage_bonus_pct, first.boss_damage_bonus_pct);
        assert_eq!(second.fury, 3, "starting fury is a stage 1 bonus");
        let blessing_moves = match ctx.today_blessing() {
            DailyBlessing::IdunnGrace => ctx.data.balance.session.blessing_idunn_extra_moves,
            _ => 0,
        };
        assert_eq!(
            second.moves_left,
            12 + wyrdstone_core::GAUNTLET_STAGE_BONUS_MOVES + blessing_moves
        );
    }

    /// Starts a Gauntlet that saves to `dir` and clears `stages` of its bosses.
    fn gauntlet_saved_after(dir: &TempSaveDir, stages: u32) -> GameContext {
        let mut ctx = GameContext::for_tests();
        ctx.save_path = Some(dir.path.join("save.json"));
        ctx.city.glory = wyrdstone_core::GAUNTLET_UNLOCK_GLORY;
        ctx.city.stats.win_streak = 4;
        ctx.start_gauntlet().expect("gauntlet starts");
        for _ in 0..stages {
            let rewards = ResourceBundle {
                gold: 70,
                ..Default::default()
            };
            let run = ctx.active_gauntlet.as_mut().expect("run");
            assert!(run.advance_after_stage(12, 0, 0, 100, rewards));
            ctx.advance_gauntlet_stage().expect("next boss");
        }
        ctx
    }

    fn read_save(dir: &TempSaveDir) -> SaveData {
        let json = std::fs::read_to_string(dir.path.join("save.json")).expect("saved");
        SaveData::from_json(&json).expect("readable")
    }

    fn assert_same_pay(saved: &CityState, live: &CityState) {
        assert_eq!(saved.resources, live.resources);
        assert_eq!(saved.glory, live.glory);
        assert_eq!(format!("{:?}", saved.stats), format!("{:?}", live.stats));
    }

    #[test]
    fn closing_during_a_gauntlet_keeps_the_pay_of_the_cleared_stages() {
        let dir = TempSaveDir::new("gauntlet_close");
        let ctx = gauntlet_saved_after(&dir, 3);
        let (resources, glory) = (ctx.city.resources, ctx.city.glory);

        // The game closes here: only the file is left.
        let mut reloaded = GameContext::for_tests();
        reloaded
            .apply_imported_save(read_save(&dir))
            .expect("loads");

        assert!(reloaded.active_gauntlet.is_none());
        assert_eq!(reloaded.city.resources.gold, resources.gold + 210);
        assert_eq!(
            reloaded.city.glory,
            glory + 3 * wyrdstone_core::GAUNTLET_STAGE_PARTIAL_GLORY
        );
        assert_eq!(reloaded.city.stats.best_gauntlet_stage, 3);
        assert_eq!(reloaded.city.stats.win_streak, 4);
    }

    #[test]
    fn a_gauntlet_saved_then_ended_is_paid_once() {
        for ending in ["retreat", "clear"] {
            let dir = TempSaveDir::new(ending);
            let mut ctx = gauntlet_saved_after(&dir, 3);
            let gold = ctx.city.resources.gold;
            if ending == "retreat" {
                ctx.abandon_active_session().expect("paid");
            } else {
                let run = ctx.active_gauntlet.take().expect("run");
                ctx.city.record_gauntlet_result(4, true, &run.total_rewards);
                ctx.persist();
            }
            let saved = read_save(&dir);
            assert_eq!(saved.city.resources.gold, gold + 210, "{ending}");
            assert_same_pay(&saved.city, &ctx.city);
        }
    }

    #[test]
    fn suspending_and_resuming_leaves_the_live_gauntlet_alone() {
        let dir = TempSaveDir::new("gauntlet_suspend");
        let ctx = gauntlet_saved_after(&dir, 2);
        let city = ctx.city.clone();
        let mut app = bevy::app::App::new();
        app.add_event::<bevy::window::AppLifecycle>()
            .insert_resource(ctx)
            .add_systems(bevy::app::Update, crate::audio::handle_app_lifecycle);
        app.world_mut()
            .send_event(bevy::window::AppLifecycle::WillSuspend);
        app.update();
        app.world_mut()
            .send_event(bevy::window::AppLifecycle::WillResume);
        app.update();

        let ctx = app.world().resource::<GameContext>();
        let run = ctx.active_gauntlet.as_ref().expect("run goes on");
        assert_eq!((run.stage_index, run.total_rewards.gold), (2, 140));
        assert!(ctx.active_session.is_some());
        assert_same_pay(&ctx.city, &city);
        assert_eq!(
            read_save(&dir).city.resources.gold,
            city.resources.gold + 140
        );
    }

    #[test]
    fn closing_before_the_first_stage_is_won_pays_nothing() {
        let dir = TempSaveDir::new("gauntlet_empty");
        let mut ctx = gauntlet_saved_after(&dir, 0);
        let (resources, glory) = (ctx.city.resources, ctx.city.glory);
        let saved = read_save(&dir);
        assert_eq!((saved.city.resources, saved.city.glory), (resources, glory));
        assert_eq!(saved.city.stats.win_streak, 4, "closing is not a retreat");
        assert_eq!(ctx.abandon_active_session(), None);
        assert_eq!(ctx.city.stats.win_streak, 0, "retreating still breaks it");
        ctx.city.stats.win_streak = saved.city.stats.win_streak;
        assert_same_pay(&saved.city, &ctx.city);
    }

    fn weekly_at_bronze(ctx: &mut GameContext) {
        ctx.start_weekly_challenge().expect("weekly starts");
        ctx.active_session.as_mut().expect("session").score =
            wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[0];
    }

    /// A Weekly board holding Bronze, saved to `dir` when the medal was reached.
    fn weekly_saved_at_bronze(dir: &TempSaveDir) -> GameContext {
        let mut ctx = GameContext::for_tests();
        ctx.save_path = Some(dir.path.join("save.json"));
        ctx.city.stats.win_streak = 4;
        ctx.city.stats.best_win_streak = 4;
        weekly_at_bronze(&mut ctx);
        assert_eq!(ctx.secure_weekly_medal(), Some(1));
        ctx
    }

    /// Everything a banked board changes, the win streak aside.
    fn assert_same_banking(saved: &CityState, live: &CityState) {
        let mut stats = live.stats;
        stats.win_streak = saved.stats.win_streak;
        stats.best_win_streak = saved.stats.best_win_streak;
        assert_eq!(saved.stats, stats);
        assert_eq!(saved.resources, live.resources);
        assert_eq!(saved.glory, live.glory);
        for (a, b) in [
            (
                format!("{:?}", saved.weekly_challenge),
                format!("{:?}", live.weekly_challenge),
            ),
            (
                format!("{:?}", saved.daily_bounties),
                format!("{:?}", live.daily_bounties),
            ),
            (
                format!("{:?}", saved.skald_pass),
                format!("{:?}", live.skald_pass),
            ),
            (
                format!("{:?}", saved.endless_decree),
                format!("{:?}", live.endless_decree),
            ),
        ] {
            assert_eq!(a, b);
        }
        assert_eq!(saved.found_relics, live.found_relics);
    }

    #[test]
    fn closing_a_medalled_weekly_run_keeps_what_a_retreat_would_bank() {
        let dir = TempSaveDir::new("weekly_close");
        let mut ctx = weekly_saved_at_bronze(&dir);
        let (resources, victories) = (ctx.city.resources, ctx.city.stats.total_victories);
        let saved = read_save(&dir).city;

        assert!(saved.resources.gold > resources.gold, "board rewards");
        assert_eq!(saved.stats.total_victories, victories + 1);
        assert_eq!(
            (saved.stats.win_streak, saved.stats.best_win_streak),
            (4, 4)
        );
        // The live run is untouched and goes on.
        assert_eq!(ctx.city.stats.total_victories, victories);
        assert!(ctx
            .active_session
            .as_ref()
            .is_some_and(|s| s.can_bank_weekly_run()));

        ctx.bank_active_weekly_run();
        assert_same_banking(&saved, &ctx.city);
    }

    #[test]
    fn a_weekly_run_saved_then_finished_is_paid_once() {
        let dir = TempSaveDir::new("weekly_finish");
        let mut ctx = weekly_saved_at_bronze(&dir);
        ctx.active_session.as_mut().expect("session").score =
            wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[1];
        assert_eq!(ctx.secure_weekly_medal(), Some(2));
        ctx.persist();

        ctx.bank_active_weekly_run();
        let saved = read_save(&dir).city;
        assert_same_banking(&saved, &ctx.city);
        assert_eq!(saved.stats.win_streak, ctx.city.stats.win_streak);
    }

    #[test]
    fn closing_a_weekly_run_without_a_medal_pays_nothing() {
        let dir = TempSaveDir::new("weekly_no_medal");
        let mut ctx = GameContext::for_tests();
        ctx.save_path = Some(dir.path.join("save.json"));
        ctx.start_weekly_challenge().expect("weekly starts");
        ctx.active_session.as_mut().expect("session").score =
            wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[0] - 1;
        ctx.persist();
        assert_same_banking(&read_save(&dir).city, &ctx.city);
    }

    fn medal_rewards(medals: std::ops::RangeInclusive<u8>) -> (ResourceBundle, u32) {
        medals.fold((ResourceBundle::default(), 0), |(mut res, glory), medal| {
            let (reward, _, gained) = wyrdstone_core::weekly_medal_reward(medal);
            res.add(&reward);
            (res, glory + gained)
        })
    }

    #[test]
    fn a_weekly_medal_is_saved_the_moment_it_is_reached() {
        let dir = TempSaveDir::new("weekly_medal");
        let mut ctx = GameContext::for_tests();
        ctx.save_path = Some(dir.path.join("save.json"));
        ctx.start_weekly_challenge().expect("weekly starts");
        let (resources, glory) = (ctx.city.resources, ctx.city.glory);
        ctx.active_session.as_mut().expect("session").score =
            wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[1];

        assert_eq!(ctx.secure_weekly_medal(), Some(2));
        assert_eq!(ctx.secure_weekly_medal(), None);

        // The game closes here: only the file is left.
        let json = std::fs::read_to_string(dir.path.join("save.json")).expect("saved");
        let saved: SaveData = SaveData::from_json(&json).expect("readable");
        let (medals, medal_glory) = medal_rewards(1..=2);
        let mut expected = resources;
        expected.add(&medals);
        // The file also holds what a retreat would bank for the board itself.
        let mut banked = ctx.active_session.clone().expect("session");
        assert!(banked.bank_weekly_run());
        expected.add(&banked.earned_rewards(&ctx.data.balance));
        assert_eq!(saved.city.weekly_challenge.claimed_medal, 2);
        assert_eq!(saved.city.resources, expected);
        assert_eq!(saved.city.glory, glory + medal_glory);
        assert_eq!(saved.city.stats.total_victories, 1);
        assert_eq!(ctx.city.stats.total_victories, 0, "the run is not over");
    }

    #[test]
    fn a_secured_medal_is_paid_once_and_kept_on_the_receipt() {
        for ending in ["end", "restart", "launch"] {
            let mut ctx = GameContext::for_tests();
            weekly_at_bronze(&mut ctx);
            let level_id = ctx.active_level_id.clone().expect("level");
            let before = ctx.city.resources;
            assert_eq!(ctx.secure_weekly_medal(), Some(1));
            let session = ctx.active_session.clone().expect("session");
            let mut banked = session.clone();
            assert!(banked.bank_weekly_run());
            let base = banked.earned_rewards(&ctx.data.balance);
            let (medals, medal_glory) = medal_rewards(1..=1);
            let mut expected = before;
            expected.add(&medals);
            expected.add(&base);

            match ending {
                "end" => {
                    let receipt = ctx.record_weekly_run(&level_id, session.score, &base);
                    let mut total = base;
                    total.add(&medals);
                    assert!(receipt.is_new_best);
                    assert_eq!(receipt.rewards, total);
                    assert_eq!(receipt.glory, medal_glory);
                    assert_eq!(receipt.glory_paid_early, medal_glory);
                }
                "restart" => {
                    let receipt = ctx.restart_board().expect("restart").expect("banked");
                    let mut total = base;
                    total.add(&medals);
                    assert_eq!((receipt.medal, receipt.rewards), (1, total));
                }
                _ => {
                    let trial_id = ctx.data.trials[0].id.clone();
                    ctx.start_trial(&trial_id).expect("trial starts");
                }
            }
            assert_eq!(ctx.city.resources, expected, "{ending}");
            assert_eq!(ctx.city.stats.total_victories, 1, "{ending}");
        }
    }

    #[test]
    fn restarting_an_expedition_wave_is_refused() {
        let mut ctx = GameContext::for_tests();
        ctx.start_expedition().expect("expedition starts");
        let energy = ctx.city.energy;

        assert!(ctx.restart_board().is_err());

        assert_eq!(ctx.city.energy, energy);
        assert!(ctx.active_expedition.is_some());
    }

    #[test]
    fn restarting_a_medalled_weekly_run_banks_it_first() {
        let mut ctx = GameContext::for_tests();
        weekly_at_bronze(&mut ctx);
        ctx.city.stats.win_streak = 2;

        ctx.restart_board().expect("restart");

        let weekly = &ctx.city.weekly_challenge;
        assert_eq!(
            weekly.best_score,
            wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[0]
        );
        assert_eq!(weekly.claimed_medal, 1);
        assert_eq!(ctx.city.stats.win_streak, 3);
        assert_eq!(ctx.city.stats.total_victories, 1);
        assert_eq!(ctx.active_session.as_ref().expect("new run").score, 0);
    }

    #[test]
    fn another_launch_banks_a_medalled_weekly_run_without_a_move_bonus() {
        let mut ctx = GameContext::for_tests();
        weekly_at_bronze(&mut ctx);
        let session = ctx.active_session.clone().expect("session");
        let mut banked = session.clone();
        assert!(banked.bank_weekly_run());
        let (medal_reward, _, _) = wyrdstone_core::weekly_medal_reward(1);
        let mut expected = ctx.city.resources;
        expected.add(&banked.earned_rewards(&ctx.data.balance));
        expected.add(&medal_reward);
        let trial_id = ctx.data.trials[0].id.clone();

        ctx.start_trial(&trial_id).expect("trial starts");

        assert_eq!(ctx.city.resources, expected);
        assert_eq!(ctx.city.weekly_challenge.claimed_medal, 1);
    }

    #[test]
    fn a_refused_launch_leaves_the_weekly_run_alone() {
        let mut ctx = GameContext::for_tests();
        weekly_at_bronze(&mut ctx);
        ctx.city.energy = 0;
        ctx.city.stats.win_streak = 2;

        assert!(ctx.restart_board().is_err());

        assert_eq!(ctx.city.weekly_challenge.best_score, 0);
        assert_eq!(ctx.city.stats.win_streak, 2);
        assert_eq!(
            ctx.active_session.as_ref().map(|s| s.outcome),
            Some(LevelOutcome::InProgress)
        );
    }

    #[test]
    fn a_trial_left_midway_does_not_seed_the_next_boards() {
        let mut ctx = GameContext::for_tests();
        let trial_id = ctx.data.trials[0].id.clone();
        let level_id = ctx.data.levels[0].id.clone();
        let mut boards = Vec::new();
        for _ in 0..2 {
            ctx.start_trial(&trial_id).expect("trial starts");
            ctx.start_level(&level_id).expect("level starts");
            let session = ctx.active_session.as_ref().expect("session");
            boards.push(format!("{:?}", session.board));
        }
        assert_ne!(boards[0], boards[1]);
    }

    #[test]
    fn expedition_waves_count_for_the_win_boards_bounty() {
        let mut ctx = GameContext::for_tests();
        ctx.start_expedition().expect("expedition starts");
        ctx.roll_daily_bounties(today_day_index());
        let bounty = &mut ctx.city.daily_bounties.bounties[0];
        bounty.kind = DailyBountyKind::WinBoards;
        bounty.progress = 0;
        bounty.claimed = false;

        ctx.record_expedition_win(&ResourceBundle::default(), false);

        assert_eq!(ctx.city.daily_bounties.bounties[0].progress, 1);
    }

    fn city_with_a_harvesting_building(ctx: &mut GameContext) {
        ctx.city
            .building_tiers
            .insert(HUB_BUILDING_ID.to_string(), 1);
    }

    #[test]
    fn an_absence_is_credited_at_once_and_only_once() {
        let mut ctx = GameContext::for_tests();
        city_with_a_harvesting_building(&mut ctx);
        let now = now_unix_secs();
        ctx.wall_clock_seen_unix_secs = now - 4 * ctx.data.balance.offline_vault.min_absence_secs;
        let before = ctx.city.resources;

        ctx.observe_wall_clock(now);

        let receipt = ctx.pending_offline_vault.clone().expect("receipt");
        assert!(!receipt.rewards.is_zero());
        let mut expected = before;
        expected.add(&receipt.rewards);
        assert_eq!(ctx.city.resources, expected);

        ctx.observe_wall_clock(now);
        ctx.persist();
        ctx.observe_wall_clock(now - 100);
        ctx.observe_wall_clock(now);
        assert_eq!(ctx.city.resources, expected);
    }

    #[test]
    fn saving_after_a_wake_up_credits_the_sleep_first() {
        let mut ctx = GameContext::for_tests();
        city_with_a_harvesting_building(&mut ctx);
        ctx.wall_clock_seen_unix_secs =
            now_unix_secs() - 4 * ctx.data.balance.offline_vault.min_absence_secs;

        ctx.persist();

        assert!(ctx.pending_offline_vault.is_some());
    }
}

#[cfg(test)]
mod won_board_tests {
    use super::read_only_notice_tests::TempSaveDir;
    use super::*;

    /// A village board just won, in a context that saves under `dir`.
    fn won_village_board(dir: &TempSaveDir) -> GameContext {
        let mut ctx = saving_context(dir);
        let level_id = ctx.data.levels[0].id.clone();
        ctx.start_level(&level_id).expect("level starts");
        win(&mut ctx);
        ctx
    }

    fn saving_context(dir: &TempSaveDir) -> GameContext {
        let mut ctx = GameContext::for_tests();
        ctx.save_path = Some(dir.path.join("save.json"));
        let hub = ctx.data.buildings[0].id.clone();
        ctx.city.building_tiers.insert(hub, 1);
        ctx.city.energy = 40;
        ctx
    }

    fn win(ctx: &mut GameContext) {
        let session = ctx.active_session.as_mut().expect("a board");
        session.outcome = LevelOutcome::Victory;
    }

    fn save_file(dir: &TempSaveDir) -> PathBuf {
        dir.path.join("save.json")
    }

    fn read_save(dir: &TempSaveDir) -> SaveData {
        let json = std::fs::read_to_string(save_file(dir)).expect("saved");
        SaveData::from_json(&json).expect("readable")
    }

    fn assert_same_pay(saved: &CityState, live: &CityState) {
        assert_eq!(saved.resources, live.resources);
        assert_eq!(saved.glory, live.glory);
        assert_eq!(saved.energy, live.energy);
        assert_eq!(saved.stats.total_victories, live.stats.total_victories);
        assert_eq!(saved.completed_levels, live.completed_levels);
        assert_eq!(saved.building_wins, live.building_wins);
    }

    #[test]
    fn recording_after_the_entry_save_counts_the_win_once() {
        let dir = TempSaveDir::new("won_once");
        let mut ctx = won_village_board(&dir);
        ctx.save_won_board();
        assert_eq!(read_save(&dir).city.stats.total_victories, 1);
        assert_eq!(ctx.city.stats.total_victories, 0, "recorded too early");

        ctx.record_finished_board();
        ctx.persist();
        assert_eq!(ctx.city.stats.total_victories, 1);
        assert_same_pay(&read_save(&dir).city, &ctx.city);
    }

    #[test]
    fn a_medal_secured_during_the_celebration_keeps_the_board_reward_in_the_file() {
        let dir = TempSaveDir::new("won_gold");
        let mut ctx = saving_context(&dir);
        ctx.start_weekly_challenge().expect("weekly starts");
        ctx.active_session.as_mut().expect("a board").score =
            wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[2];
        win(&mut ctx);
        let mut recorded = ctx.clone();
        recorded.save_path = None;
        recorded.record_finished_board();

        ctx.save_won_board();
        assert_eq!(ctx.secure_weekly_medal(), Some(3));
        let saved = read_save(&dir).city;
        assert_eq!(saved.resources, recorded.city.resources);
        assert_eq!(saved.glory, recorded.city.glory);
        assert_eq!(saved.stats.total_victories, 1);
    }

    #[test]
    fn a_snapshot_of_a_middle_gauntlet_stage_writes_no_file() {
        let dir = TempSaveDir::new("won_gauntlet");
        let mut ctx = saving_context(&dir);
        ctx.city.glory = wyrdstone_core::GAUNTLET_UNLOCK_GLORY;
        ctx.start_gauntlet().expect("gauntlet starts");
        win(&mut ctx);
        ctx.save_won_board();
        std::fs::remove_file(save_file(&dir)).expect("delete the save");

        let snapshot = ctx.build_save_snapshot();
        assert!(!save_file(&dir).exists(), "the copy wrote the save");
        assert!(snapshot.city.glory > ctx.city.glory, "nothing was settled");
        assert_eq!(ctx.active_gauntlet.as_ref().map(|r| r.stage_index), Some(0));
    }

    #[test]
    fn a_snapshot_leaves_the_running_game_alone() {
        let dir = TempSaveDir::new("won_live");
        let mut ctx = saving_context(&dir);
        ctx.start_weekly_challenge().expect("weekly starts");
        ctx.active_session.as_mut().expect("a board").score =
            wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[2];
        assert_eq!(ctx.secure_weekly_medal(), Some(3));
        win(&mut ctx);
        ctx.save_won_board();
        let rng = ctx.rng.clone();
        let glory = ctx.city.glory;
        let resources = ctx.city.resources;

        let snapshot = ctx.build_save_snapshot();
        assert_eq!(snapshot.city.stats.total_victories, 1);
        assert_eq!(ctx.rng, rng);
        assert_eq!(ctx.city.glory, glory);
        assert_eq!(ctx.city.resources, resources);
        assert_eq!(ctx.city.stats.total_victories, 0);
        assert_eq!(
            ctx.active_session.as_ref().map(|s| s.score),
            Some(wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[2])
        );
        assert!(ctx.weekly_run.is_some(), "the receipt was consumed");
        assert!(ctx.banked_weekly.is_none());
        assert_eq!(ctx.last_outcome, None);
        assert!(ctx.holds_unrecorded_win());
    }

    #[test]
    fn muting_during_the_celebration_saves_both_the_mute_and_the_win() {
        let dir = TempSaveDir::new("won_mute");
        let mut ctx = won_village_board(&dir);
        ctx.save_won_board();
        ctx.audio_muted = true;
        ctx.persist();
        let saved = read_save(&dir);
        assert!(saved.muted);
        assert_eq!(saved.city.stats.total_victories, 1);
    }

    #[test]
    fn a_dropped_celebration_is_not_paid_by_a_later_save() {
        type Drop = fn(&mut GameContext);
        let drops: [(&str, Drop); 4] = [
            ("abandon", |ctx| {
                ctx.abandon_active_session();
            }),
            ("import", |ctx| {
                ctx.import_backup().expect("import");
            }),
            ("reset", |ctx| assert!(ctx.reset_saga())),
            ("launch", |ctx| {
                let level_id = ctx.data.levels[0].id.clone();
                ctx.start_level(&level_id).expect("level starts");
            }),
        ];
        for (name, drop_board) in drops {
            let dir = TempSaveDir::new(name);
            let mut ctx = won_village_board(&dir);
            ctx.export_backup().expect("a backup from before the win");
            ctx.save_won_board();
            let board = ctx.active_session.clone();

            drop_board(&mut ctx);
            // A board that turns out won without a celebration, as a banked run does.
            if ctx.active_session.is_none() {
                ctx.active_session = board;
            }
            win(&mut ctx);
            ctx.persist();
            assert_eq!(read_save(&dir).city.stats.total_victories, 0, "{name}");
        }
    }

    /// A village board one move from victory.
    fn one_move_from_victory(dir: &TempSaveDir) -> GameContext {
        let mut ctx = saving_context(dir);
        let level_id = ctx.data.levels[0].id.clone();
        ctx.start_level(&level_id).expect("level starts");
        let session = ctx.active_session.as_mut().expect("a board");
        let goal = wyrdstone_core::Objective::ReachScore { target: 1 };
        session.level.objectives = vec![goal.clone()];
        session.objectives = vec![wyrdstone_core::ObjectiveProgress {
            objective: goal,
            done: 0,
            target: 1,
        }];
        ctx
    }

    /// Starts the move which wins the board.
    fn start_winning_move(ctx: &mut GameContext) {
        let session = ctx.active_session.as_mut().expect("a board");
        let (a, b) = session.board.find_hint_move().expect("a move");
        let Ok((turn, TurnStep::ClearPending(preview))) = session.begin_swap(a, b) else {
            panic!("the move starts");
        };
        assert!(ctx.begin_turn(turn, &preview), "the turn wins");
    }

    fn winning_turn(dir: &TempSaveDir) -> GameContext {
        let mut ctx = one_move_from_victory(dir);
        start_winning_move(&mut ctx);
        ctx
    }

    #[test]
    fn a_snapshot_during_a_winning_turn_leaves_the_running_game_alone() {
        let dir = TempSaveDir::new("turn_live");
        let ctx = winning_turn(&dir);
        let rng = ctx.rng.clone();
        let session = format!("{:?}", ctx.active_session);
        let city = format!("{:?}", ctx.city);
        let running = format!("{:?}", ctx.running_turn);

        let snapshot = ctx.build_save_snapshot();

        assert_eq!(snapshot.city.stats.total_victories, 1);
        assert_eq!(ctx.rng, rng);
        assert_eq!(format!("{:?}", ctx.active_session), session);
        assert_eq!(format!("{:?}", ctx.city), city);
        assert_eq!(format!("{:?}", ctx.running_turn), running);
    }

    #[test]
    fn a_newer_version_save_is_untouched_by_a_winning_turn() {
        let dir = TempSaveDir::new("turn_newer");
        let mut ctx = winning_turn(&dir);
        std::fs::write(save_file(&dir), "from a newer version").expect("write");
        ctx.save_read_only = true;
        ctx.save_read_only_cause = Some(ReadOnlyCause::NewerVersion);
        ctx.persist();
        let kept = std::fs::read_to_string(save_file(&dir)).expect("read");
        assert_eq!(kept, "from a newer version");
    }

    #[test]
    fn a_dropped_winning_turn_is_not_paid_by_a_later_save() {
        type Drop = fn(&mut GameContext);
        let drops: [(&str, Drop); 5] = [
            ("turn_abandon", |ctx| {
                ctx.abandon_active_session();
            }),
            ("turn_import", |ctx| {
                ctx.import_backup().expect("import");
            }),
            ("turn_reset", |ctx| assert!(ctx.reset_saga())),
            ("turn_launch", |ctx| {
                let level_id = ctx.data.levels[0].id.clone();
                ctx.start_level(&level_id).expect("level starts");
            }),
            ("turn_record", |ctx| {
                ctx.record_finished_board();
            }),
        ];
        for (name, drop_turn) in drops {
            let dir = TempSaveDir::new(name);
            let mut ctx = one_move_from_victory(&dir);
            ctx.export_backup().expect("a backup from before the win");
            start_winning_move(&mut ctx);
            ctx.persist();
            assert_eq!(read_save(&dir).city.stats.total_victories, 1, "{name}");

            drop_turn(&mut ctx);

            assert!(!ctx.has_running_turn(), "{name}");
            ctx.persist();
            assert_eq!(read_save(&dir).city.stats.total_victories, 0, "{name}");
        }
    }

    #[test]
    fn a_newer_version_save_is_untouched_by_a_won_board() {
        let dir = TempSaveDir::new("won_newer");
        let mut ctx = won_village_board(&dir);
        std::fs::write(save_file(&dir), "from a newer version").expect("write");
        ctx.save_read_only = true;
        ctx.save_read_only_cause = Some(ReadOnlyCause::NewerVersion);
        ctx.save_won_board();
        let kept = std::fs::read_to_string(save_file(&dir)).expect("read");
        assert_eq!(kept, "from a newer version");
    }
}

#[cfg(test)]
mod progress_tests {
    use super::*;

    fn fresh_city() -> CityState {
        let balance = BalanceConfig::from_ron_str(include_str!("../../../assets/data/balance.ron"))
            .expect("bundled balance parses");
        CityState::new(&balance)
    }

    #[test]
    fn fresh_city_has_no_progress() {
        assert!(!has_saved_progress(&fresh_city(), 0));
    }

    #[test]
    fn tutorial_step_counts_as_progress() {
        assert!(has_saved_progress(&fresh_city(), 1));
    }

    #[test]
    fn victories_count_as_progress() {
        let mut city = fresh_city();
        city.stats.total_victories = 1;
        assert!(has_saved_progress(&city, 0));
    }

    #[test]
    fn built_tiers_count_as_progress() {
        let mut city = fresh_city();
        city.building_tiers.insert(HUB_BUILDING_ID.to_string(), 1);
        assert!(has_saved_progress(&city, 0));
    }

    #[test]
    fn completed_levels_count_as_progress() {
        let mut city = fresh_city();
        city.completed_levels.insert("lvl_1".to_string());
        assert!(has_saved_progress(&city, 0));
    }
}

#[cfg(test)]
mod read_only_notice_tests {
    use super::*;

    #[test]
    fn each_cause_maps_to_its_notice() {
        assert_eq!(
            read_only_notice(Some(ReadOnlyCause::NewerVersion)),
            NOTICE_SAVE_NEWER_VERSION
        );
        assert_eq!(
            read_only_notice(Some(ReadOnlyCause::Unreadable)),
            NOTICE_SAVE_READ_ONLY
        );
        assert_eq!(read_only_notice(None), NOTICE_SAVE_READ_ONLY);
    }

    #[test]
    fn a_save_changed_by_another_tab_maps_to_its_notice() {
        assert_eq!(
            read_only_notice(Some(ReadOnlyCause::OtherTab)),
            NOTICE_SAVE_OTHER_TAB
        );
    }

    #[test]
    fn a_save_which_could_not_be_copied_maps_to_its_notice() {
        assert_eq!(
            read_only_notice(Some(ReadOnlyCause::NotCopied)),
            NOTICE_SAVE_NO_COPY
        );
    }

    pub(super) struct TempSaveDir {
        pub(super) path: PathBuf,
    }

    impl TempSaveDir {
        pub(super) fn new(tag: &str) -> Self {
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "wyrdstone_state_test_{}_{}_{}",
                tag,
                std::process::id(),
                unique
            ));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TempSaveDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn persist_checked_refuses_newer_version_without_touching_disk() {
        let dir = TempSaveDir::new("newer_version");
        let save_file = dir.path.join("save.json");
        let original = r#"{"version":9999}"#;
        std::fs::write(&save_file, original).expect("write newer save");

        let data = GameDataBundle::load_bundled(Language::En).expect("bundled data loads");
        let city = CityState::new(&data.balance);
        let mut ctx = GameContext {
            data,
            city,
            has_existing_save: true,
            selected_building_id: HUB_BUILDING_ID.to_string(),
            selected_difficulty: 0,
            active_modal: ActiveModal::None,
            confirm_reset: false,
            confirm_import_backup: false,
            confirm_end_expedition: false,
            confirm_ascension: false,
            audio_muted: false,
            bgm_volume: DEFAULT_BGM_VOLUME,
            sfx_volume: DEFAULT_SFX_VOLUME,
            colorblind_mode: false,
            fast_animations: false,
            reduced_motion: false,
            tutorial_step: 0,
            active_session: None,
            active_level_id: None,
            active_expedition: None,
            active_gauntlet: None,
            armed_tool: None,
            last_outcome: None,
            last_rewards: ResourceBundle::default(),
            last_score: 0,
            last_stars: 0,
            last_daily_streak: None,
            last_glory_reward: 0,
            last_blitz_medal: None,
            last_blitz_new_best: false,
            last_weekly_medal: None,
            last_weekly_new_best: false,
            weekly_run: None,
            banked_weekly: None,
            last_trial_par: None,
            last_trial_first_clear: false,
            last_gauntlet_stages: None,
            voyage_realm: 0,
            voyage_card: None,
            last_defeat_out_of_time: false,
            open_inspector_on_city_enter: false,
            open_inspector_upgrade_tab: false,
            last_discovered_relic_key: None,
            status_notice_key: None,
            celebration_message: None,
            celebration_timer_secs: 0.0,
            pending_dialogue: None,
            pending_offline_vault: None,
            wall_clock_seen_unix_secs: 0,
            pending_bounty_payout: ResourceBundle::default(),
            pending_bounty_xp: 0,
            defeated_expedition: None,
            trial_seeded: false,
            last_stand_pre_defeat_streak: 0,
            last_skald_xp_gained: 0,
            last_unlocked_modes: Vec::new(),
            last_mastery_rank_up: None,
            shortage_guidance: None,
            energy_regen_timer: Timer::from_seconds(60.0, TimerMode::Repeating),
            energy_regen_anchor_unix_secs: 0,
            save_path: Some(save_file.clone()),
            save_read_only: true,
            save_read_only_cause: Some(ReadOnlyCause::NewerVersion),
            save_read_only_has_progress: false,
            save_file_verified: false,
            primary_copied_aside: false,
            newer_backup_preserved: false,
            running_turn: None,
            won_board_unrecorded: false,
            new_sea_record: false,
            detached: false,
            web: web_save::WebSave::default(),
            rng: StdRng::seed_from_u64(42),
        };

        let err = ctx
            .persist_checked()
            .expect_err("newer-version save must refuse persistence");
        assert!(err.contains("newer-version"));
        assert_eq!(
            ctx.status_notice_key.as_deref(),
            Some(NOTICE_SAVE_NEWER_VERSION)
        );
        assert_eq!(
            std::fs::read_to_string(&save_file).expect("read save"),
            original
        );
    }
}

#[cfg(test)]
mod energy_regen_tests {
    use super::*;

    fn test_balance() -> BalanceConfig {
        BalanceConfig::from_ron_str(include_str!("../../../assets/data/balance.ron"))
            .expect("bundled balance parses")
    }

    #[test]
    fn wall_clock_regen_preserves_partial_tick_and_respects_cap() {
        let balance = test_balance();
        let mut city = CityState::new(&balance);
        city.energy = 10;
        let cap = city.max_energy(&balance);
        let regen_secs = balance.energy_regen_seconds;

        let mut anchor = 1_000;
        // Elapsed = 2.5 ticks at 100% speed -> gains 2 points and advances anchor by 2 ticks.
        let gained = advance_energy_regen(
            &mut city,
            &mut anchor,
            1_000 + regen_secs * 2 + regen_secs / 2,
            100,
            &balance,
        );
        assert_eq!(gained, 2);
        assert_eq!(city.energy, 12);
        assert_eq!(anchor, 1_000 + regen_secs * 2);

        // Filling past cap snaps anchor to `now`.
        let now = anchor + regen_secs * 1_000;
        let gained_to_cap = advance_energy_regen(&mut city, &mut anchor, now, 200, &balance);
        assert_eq!(gained_to_cap, cap - 12);
        assert_eq!(city.energy, cap);
        assert_eq!(anchor, now);
    }
}

#[cfg(test)]
mod endless_state_tests {
    use super::read_only_notice_tests::TempSaveDir;
    use super::*;
    use wyrdstone_core::{Booster, CellPos, PatronGod};

    const MODES: [EndlessMode; 2] = [EndlessMode::CalmSea, EndlessMode::Survival];
    /// Endurance held by the test context.
    const ENERGY: u32 = 40;

    fn context(dir: &TempSaveDir) -> GameContext {
        let mut ctx = GameContext::for_tests();
        ctx.save_path = Some(dir.path.join("save.json"));
        let hub = ctx.data.buildings[0].id.clone();
        ctx.city.building_tiers.insert(hub, 1);
        ctx.city.energy = ENERGY;
        ctx.persist();
        ctx
    }

    fn started(dir: &TempSaveDir, mode: EndlessMode) -> GameContext {
        let mut ctx = context(dir);
        ctx.start_endless(mode).expect("the board starts");
        ctx
    }

    fn save_file(dir: &TempSaveDir) -> PathBuf {
        dir.path.join("save.json")
    }

    fn read(path: &std::path::Path) -> SaveData {
        let json = std::fs::read_to_string(path).expect("saved");
        SaveData::from_json(&json).expect("readable")
    }

    fn saved(dir: &TempSaveDir) -> CityState {
        read(&save_file(dir)).city
    }

    fn session(ctx: &GameContext) -> &LevelSession {
        ctx.active_session.as_ref().expect("a board")
    }

    fn session_mut(ctx: &mut GameContext) -> &mut LevelSession {
        ctx.active_session.as_mut().expect("a board")
    }

    fn live_board(ctx: &GameContext) -> Option<SavedBoard> {
        SavedBoard::from_session(session(ctx))
    }

    fn hint(ctx: &GameContext) -> (CellPos, CellPos) {
        session(ctx).board.find_hint_move().expect("a move")
    }

    /// Starts a move as the scene does. True when the file must be written.
    fn start_swap(ctx: &mut GameContext, (a, b): (CellPos, CellPos)) -> bool {
        let Ok((turn, TurnStep::ClearPending(preview))) = session_mut(ctx).begin_swap(a, b) else {
            panic!("the move starts");
        };
        ctx.begin_turn(turn, &preview)
    }

    /// Starts a move and writes it, as the scene does.
    fn land(ctx: &mut GameContext, swap: (CellPos, CellPos)) {
        assert!(start_swap(ctx, swap), "the move is kept");
        ctx.save_move();
    }

    fn finish(ctx: &mut GameContext) {
        while ctx.advance_turn().is_some() {}
    }

    fn play(ctx: &mut GameContext) {
        let swap = hint(ctx);
        land(ctx, swap);
        finish(ctx);
    }

    fn set_booster(ctx: &mut GameContext, pos: CellPos, booster: Booster) {
        let cell = session_mut(ctx).board.get_mut(pos).expect("a cell");
        cell.booster = booster;
    }

    /// Two boosters side by side, whose swap fuses them.
    fn super_combo(ctx: &mut GameContext) -> (CellPos, CellPos) {
        let (a, b) = (CellPos::new(3, 3), CellPos::new(4, 3));
        set_booster(ctx, a, Booster::Bomb);
        set_booster(ctx, b, Booster::LineHorizontal);
        (a, b)
    }

    /// Leaves a Survival run one swap from its end, with boosters left to sweep.
    fn on_the_last_move(ctx: &mut GameContext, score: u32) {
        set_booster(ctx, CellPos::new(0, 0), Booster::Bomb);
        set_booster(ctx, CellPos::new(7, 0), Booster::Bomb);
        let bound = ctx.data.balance.survival.swap_bound();
        let session = session_mut(ctx);
        session.moves_left = 1;
        session.score = score;
        session.endless.as_mut().expect("endless").moves_played = bound - 1;
    }

    fn json(city: &CityState) -> String {
        serde_json::to_string(city).expect("serializes")
    }

    /// The fired-booster Decree of a late cycle, as in the board tests.
    const DECREE_BOOSTERS_INDEX: u32 = 38;

    /// Opens the Endless Decrees on the one which counts fired boosters.
    fn open_booster_decree(ctx: &mut GameContext) {
        let quests: Vec<String> = ctx.data.quests.iter().map(|q| q.id.clone()).collect();
        ctx.city.claimed_quests.extend(quests);
        ctx.city.endless_decree.index = DECREE_BOOSTERS_INDEX;
        ctx.city.endless_decree.progress = 0;
        assert!(ctx.city.is_endless_decree_active(&ctx.data.quests));
    }

    #[test]
    fn a_calm_sea_turn_feeds_only_its_records() {
        let dir = TempSaveDir::new("calm_nothing");
        let mut ctx = started(&dir, EndlessMode::CalmSea);
        ctx.city.stats.win_streak = 4;
        ctx.roll_daily_bounties(today_day_index());
        open_booster_decree(&mut ctx);
        let before = ctx.city.clone();
        let swap = super_combo(&mut ctx);
        land(&mut ctx, swap);
        finish(&mut ctx);
        for _ in 0..30 {
            play(&mut ctx);
        }

        let mut expected = before;
        expected.endless = ctx.city.endless.clone();
        assert_eq!(json(&ctx.city), json(&expected));
        assert!(ctx.city.endless.sea_runes_cleared > 0);
        assert!(ctx.city.endless.best_sea_cascade > 1);
        assert_eq!(ctx.city.endless.best_survival_score, 0);
    }

    #[test]
    fn a_beaten_cascade_is_flagged_by_the_turn_which_beats_it() {
        let dir = TempSaveDir::new("calm_flag");
        let mut ctx = started(&dir, EndlessMode::CalmSea);
        let mut flagged = 0;
        for _ in 0..60 {
            let before = ctx.city.endless.best_sea_cascade;
            play(&mut ctx);
            let beaten = ctx.city.endless.best_sea_cascade > before;
            assert_eq!(std::mem::take(&mut ctx.new_sea_record), beaten);
            flagged += u32::from(beaten);
        }
        assert!(flagged > 0, "no cascade in sixty moves");
    }

    #[test]
    fn every_snapshot_of_a_turn_holds_the_board_the_turn_reaches() {
        for mode in MODES {
            for fused in [false, true] {
                let dir = TempSaveDir::new(&format!("steps_{}_{fused}", mode.id()));
                let mut ctx = started(&dir, mode);
                for _ in 0..if fused { 1 } else { 8 } {
                    let swap = if fused {
                        super_combo(&mut ctx)
                    } else {
                        hint(&ctx)
                    };
                    assert!(start_swap(&mut ctx, swap));
                    let mut snapshots = vec![ctx.build_save_snapshot().city.endless];
                    while ctx.advance_turn().is_some() {
                        snapshots.push(ctx.build_save_snapshot().city.endless);
                    }
                    let mut reached = ctx.city.endless.clone();
                    *reached.slot_mut(mode) = live_board(&ctx);
                    assert!(reached.slot(mode).is_some());
                    for (step, snapshot) in snapshots.iter().enumerate() {
                        assert_eq!(*snapshot, reached, "{mode:?} step {step}");
                    }
                }
            }
        }
    }

    #[test]
    fn closing_during_a_move_reloads_the_board_after_it() {
        for mode in MODES {
            let dir = TempSaveDir::new(&format!("reload_{}", mode.id()));
            let mut ctx = started(&dir, mode);
            let swap = hint(&ctx);
            land(&mut ctx, swap);
            let file = saved(&dir);
            finish(&mut ctx);
            assert_eq!(
                file.endless.slot(mode).cloned(),
                live_board(&ctx),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn an_energy_point_earned_during_a_turn_saves_the_board_after_it() {
        let dir = TempSaveDir::new("regen_turn");
        let mut ctx = started(&dir, EndlessMode::Survival);
        let swap = hint(&ctx);
        assert!(start_swap(&mut ctx, swap));
        let energy = ctx.city.energy;
        ctx.energy_regen_anchor_unix_secs =
            now_unix_secs() - 2 * ctx.data.balance.energy_regen_seconds;
        let mut app = App::new();
        app.insert_resource(ctx);
        app.add_systems(Update, tick_energy_regen);
        app.update();

        let mut ctx = app.world().resource::<GameContext>().clone();
        assert!(ctx.city.energy > energy, "no point was earned");
        let file = saved(&dir);
        assert_eq!(file.energy, ctx.city.energy);
        finish(&mut ctx);
        assert_eq!(file.endless.survival, live_board(&ctx));
    }

    /// Plays the last move of a run and ends it as `how` says. Returns the saved city.
    fn end_the_run(how: &str, score: u32) -> CityState {
        let dir = TempSaveDir::new(&format!("end_{how}_{score}"));
        let mut ctx = started(&dir, EndlessMode::Survival);
        on_the_last_move(&mut ctx, score);
        let swap = hint(&ctx);
        land(&mut ctx, swap);
        match how {
            "close" => {}
            "leave" => {
                assert_eq!(ctx.leave_endless_board(), EndlessExit::Result);
                // A save made before the result screen holds the run too.
                ctx.persist();
                assert_eq!(saved(&dir).endless.survival, None);
                assert!(matches!(
                    ctx.record_finished_board(),
                    BoardRecord::ResultScreen
                ));
            }
            _ => {
                finish(&mut ctx);
                assert_eq!(session(&ctx).outcome, LevelOutcome::Victory);
                ctx.save_won_board();
                let mut swept = 0;
                while let Some(blast) = {
                    let ctx = &mut ctx;
                    let session = ctx.active_session.as_mut().expect("a board");
                    session.detonate_next_bonus_booster(&ctx.data.balance, &mut ctx.rng)
                } {
                    ctx.city.stats.record_clear(blast.stats);
                    swept += 1;
                }
                assert!(swept > 0, "nothing left to sweep");
                ctx.record_finished_board();
            }
        }
        let city = saved(&dir);
        if how != "close" {
            assert_eq!(city.endless.best_survival_score, ctx.last_score);
            // Nothing more is paid by a later save.
            ctx.persist();
            assert_eq!(saved(&dir).resources, city.resources);
            assert_eq!(saved(&dir).glory, city.glory);
        }
        city
    }

    #[test]
    fn the_last_move_is_recorded_once_and_alike_however_the_run_is_left() {
        let bronze = GameContext::for_tests().data.balance.survival.bronze_score;
        let closed = end_the_run("close", bronze);
        assert_eq!(closed.endless.survival, None);
        assert!(closed.endless.best_survival_score > bronze);
        assert_eq!(closed.stats.total_victories, 1);
        for how in ["leave", "celebrate"] {
            let other = end_the_run(how, bronze);
            assert_eq!(other.endless, closed.endless, "{how}");
            assert_eq!(other.resources, closed.resources, "{how}");
            assert_eq!(other.glory, closed.glory, "{how}");
            assert_eq!(other.stats.total_victories, 1, "{how}");
            assert_eq!(other.skald_pass.xp, closed.skald_pass.xp, "{how}");
        }
    }

    #[test]
    fn a_run_below_bronze_keeps_the_streak_and_feeds_no_won_board() {
        let dir = TempSaveDir::new("below_bronze");
        let mut ctx = started(&dir, EndlessMode::Survival);
        ctx.city.stats.win_streak = 3;
        ctx.tutorial_step = 1;
        let xp = ctx.city.skald_pass.xp;
        on_the_last_move(&mut ctx, 0);
        let swap = hint(&ctx);
        land(&mut ctx, swap);
        finish(&mut ctx);
        ctx.flush_remaining_bonus_boosters();
        ctx.record_finished_board();

        assert_eq!(ctx.last_blitz_medal, Some(wyrdstone_core::BlitzMedal::None));
        assert!(ctx.last_blitz_new_best);
        assert_eq!(ctx.city.endless.best_survival_score, ctx.last_score);
        assert_eq!(ctx.city.stats.win_streak, 3);
        assert_eq!(ctx.city.stats.total_victories, 0);
        assert_eq!(ctx.city.skald_pass.xp, xp);
        assert_eq!(ctx.last_skald_xp_gained, 0);
        assert_eq!(ctx.tutorial_step, 1);
    }

    #[test]
    fn leaving_an_endless_board_keeps_it_and_the_streak() {
        type Leave = fn(&mut GameContext);
        let ways: [(&str, Leave); 2] = [
            ("leave", |ctx| {
                assert_eq!(ctx.leave_endless_board(), EndlessExit::Village);
            }),
            ("abandon", |ctx| {
                ctx.abandon_active_session();
            }),
        ];
        for mode in MODES {
            for (how, leave) in ways {
                for mid_turn in [false, true] {
                    let name = format!("{how}_{}_{mid_turn}", mode.id());
                    let dir = TempSaveDir::new(&name);
                    let mut ctx = started(&dir, mode);
                    ctx.city.stats.win_streak = 5;
                    let swap = hint(&ctx);
                    land(&mut ctx, swap);
                    if !mid_turn {
                        finish(&mut ctx);
                    }
                    let mut expected = ctx.clone();
                    expected.save_path = None;
                    finish(&mut expected);

                    leave(&mut ctx);

                    assert!(ctx.active_session.is_none(), "{name}");
                    assert!(ctx.active_level_id.is_none(), "{name}");
                    assert!(!ctx.has_running_turn(), "{name}");
                    assert_eq!(ctx.city.stats.win_streak, 5, "{name}");
                    assert_eq!(
                        ctx.city.endless.slot(mode).cloned(),
                        live_board(&expected),
                        "{name}"
                    );
                    assert_eq!(saved(&dir).endless, ctx.city.endless, "{name}");
                }
            }
        }
    }

    #[test]
    fn survival_costs_endurance_once_and_resumes_for_free() {
        let dir = TempSaveDir::new("survival_cost");
        let mut ctx = context(&dir);
        let cost = ctx.data.balance.energy_cost_per_level;
        ctx.city.energy = cost - 1;
        assert_eq!(
            ctx.start_endless(EndlessMode::Survival),
            Err("city.error.not_enough_energy")
        );
        assert!(ctx.active_session.is_none());
        assert_eq!(ctx.city.energy, cost - 1);

        ctx.city.energy = cost;
        ctx.start_endless(EndlessMode::Survival).expect("starts");
        assert_eq!(saved(&dir).energy, 0);
        play(&mut ctx);
        let board = live_board(&ctx);
        // Asked again while the board is under way, then from the village.
        ctx.start_endless(EndlessMode::Survival).expect("resumes");
        assert_eq!(live_board(&ctx), board);
        ctx.leave_endless_board();
        ctx.start_endless(EndlessMode::Survival).expect("resumes");
        assert_eq!(live_board(&ctx), board);
        assert_eq!(ctx.city.energy, 0);
        assert_eq!(saved(&dir).energy, 0);
        assert_eq!(saved(&dir).endless.survival, board);
        assert_eq!(ctx.active_level_id.as_deref(), Some(SURVIVAL_ID));
    }

    #[test]
    fn a_save_made_while_an_endless_board_starts_loses_nothing() {
        type Before = fn(&mut GameContext);
        // Both make the launch write the file before the board is taken.
        let befores: [(&str, Before); 2] = [
            ("weekly", |ctx| {
                ctx.start_weekly_challenge().expect("weekly starts");
                ctx.active_session.as_mut().expect("a board").score =
                    wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[0];
            }),
            ("won", |ctx| {
                let level_id = ctx.data.levels[0].id.clone();
                ctx.start_level(&level_id).expect("level starts");
                ctx.active_session.as_mut().expect("a board").outcome = LevelOutcome::Victory;
                ctx.save_won_board();
            }),
        ];
        for mode in MODES {
            for (name, before) in befores {
                let dir = TempSaveDir::new(&format!("kill_{name}_{}", mode.id()));
                let mut ctx = started(&dir, mode);
                play(&mut ctx);
                let board = live_board(&ctx);
                ctx.leave_endless_board();
                before(&mut ctx);
                let energy = ctx.city.energy;

                ctx.start_endless(mode).expect("resumes");

                // The rotated copy is the file as the launch left it midway.
                let midway = read(&SaveData::backup_path(&save_file(&dir))).city;
                assert_eq!(midway.endless.slot(mode).cloned(), board, "{name}");
                assert_eq!(midway.energy, energy, "{name}");
                assert_eq!(saved(&dir).endless.slot(mode).cloned(), board, "{name}");
                assert_eq!(saved(&dir).energy, energy, "{name}");
            }
        }
    }

    #[test]
    fn another_launch_keeps_the_endless_board() {
        for mode in MODES {
            for mid_turn in [false, true] {
                let dir = TempSaveDir::new(&format!("launch_{}_{mid_turn}", mode.id()));
                let mut ctx = started(&dir, mode);
                let swap = hint(&ctx);
                land(&mut ctx, swap);
                if !mid_turn {
                    finish(&mut ctx);
                }
                let mut expected = ctx.clone();
                expected.save_path = None;
                finish(&mut expected);
                let level_id = ctx.data.levels[0].id.clone();

                ctx.start_level(&level_id).expect("level starts");

                assert_eq!(ctx.city.endless.slot(mode).cloned(), live_board(&expected));
                assert_eq!(saved(&dir).endless, ctx.city.endless);
            }
        }
    }

    #[test]
    fn a_fury_without_a_turn_is_saved_at_once() {
        for patron in [PatronGod::Loki, PatronGod::Odin] {
            for mode in MODES {
                let dir = TempSaveDir::new(&format!("fury_{patron:?}_{}", mode.id()));
                let mut ctx = context(&dir);
                ctx.city.selected_patron = patron;
                ctx.start_endless(mode).expect("starts");
                let tuning = ctx.data.balance.session;
                let session = session_mut(&mut ctx);
                session.fury = session.fury_max;
                let ctx_ref = &mut ctx;
                let outcome = ctx_ref
                    .active_session
                    .as_mut()
                    .and_then(|s| s.trigger_fury(&tuning, &mut ctx_ref.rng))
                    .expect("the Fury fires");
                assert!(outcome.turn.is_none());

                ctx.save_move();

                let slot = saved(&dir).endless.slot(mode).cloned();
                assert_eq!(slot, live_board(&ctx), "{patron:?} {mode:?}");
                assert_eq!(slot.map(|board| board.fury), Some(0));
            }
        }
    }

    #[test]
    fn a_new_sea_replaces_the_old_one_and_keeps_the_records() {
        type Again = fn(&mut GameContext);
        let ways: [(&str, Again); 4] = [
            ("new_sea", |ctx| ctx.start_new_sea().expect("starts")),
            ("restart_board", |ctx| {
                assert!(ctx.restart_board().expect("restarts").is_none());
            }),
            ("restart_level", |ctx| {
                ctx.restart_active_level().expect("restarts");
            }),
            ("stored", |ctx| {
                ctx.leave_endless_board();
                ctx.start_new_sea().expect("starts");
            }),
        ];
        for (name, again) in ways {
            let dir = TempSaveDir::new(name);
            let mut ctx = started(&dir, EndlessMode::CalmSea);
            ctx.city.stats.win_streak = 2;
            play(&mut ctx);
            let old = live_board(&ctx);
            let runes = ctx.city.endless.sea_runes_cleared;
            let energy = ctx.city.energy;

            again(&mut ctx);

            assert_ne!(live_board(&ctx), old, "{name}");
            assert_eq!(session(&ctx).score, 0, "{name}");
            assert_eq!(ctx.city.endless.sea_runes_cleared, runes, "{name}");
            assert_eq!(ctx.city.stats.win_streak, 2, "{name}");
            assert_eq!(ctx.city.energy, energy, "{name}");
            assert_eq!(saved(&dir).endless.calm_sea, live_board(&ctx), "{name}");
        }
    }

    #[test]
    fn a_new_sea_in_mid_cascade_keeps_what_the_move_saved() {
        let dir = TempSaveDir::new("new_sea_mid_turn");
        let mut ctx = started(&dir, EndlessMode::CalmSea);
        let swap = super_combo(&mut ctx);
        land(&mut ctx, swap);
        let landed = saved(&dir).endless;
        assert!(landed.sea_runes_cleared > ctx.city.endless.sea_runes_cleared);

        ctx.start_new_sea().expect("starts");

        for endless in [ctx.city.endless.clone(), saved(&dir).endless] {
            assert_eq!(endless.sea_runes_cleared, landed.sea_runes_cleared);
            assert_eq!(endless.best_sea_cascade, landed.best_sea_cascade);
        }
    }

    #[test]
    fn another_launch_records_a_run_decided_by_its_last_move() {
        type Launch = fn(&mut GameContext);
        // What each launch spends.
        let launches: [(&str, Launch); 3] = [
            ("village", |ctx| {
                let level_id = ctx.data.levels[0].id.clone();
                ctx.start_level(&level_id).expect("level starts");
            }),
            ("sea", |ctx| {
                ctx.start_endless(EndlessMode::CalmSea).expect("starts")
            }),
            ("run", |ctx| {
                ctx.start_endless(EndlessMode::Survival).expect("starts")
            }),
        ];
        let score = GameContext::for_tests().data.balance.survival.bronze_score;
        for (name, launch) in launches {
            for celebrating in [false, true] {
                let dir = TempSaveDir::new(&format!("decided_{name}_{celebrating}"));
                let mut ctx = started(&dir, EndlessMode::Survival);
                on_the_last_move(&mut ctx, score);
                let swap = hint(&ctx);
                land(&mut ctx, swap);
                if celebrating {
                    finish(&mut ctx);
                    ctx.save_won_board();
                }
                let energy = ctx.city.energy;
                let cost = ctx.data.balance.energy_cost_per_level;

                launch(&mut ctx);

                let spent = if name == "sea" { 0 } else { cost };
                for city in [ctx.city.clone(), saved(&dir)] {
                    assert!(city.endless.best_survival_score > score, "{name}");
                    assert_eq!(city.stats.total_victories, 1, "{name}");
                    assert_eq!(city.energy, energy - spent, "{name}");
                }
                if name == "run" {
                    assert_eq!(session(&ctx).score, 0);
                    assert_eq!(saved(&dir).endless.survival, live_board(&ctx));
                } else {
                    assert_eq!(saved(&dir).endless.survival, None, "{name}");
                }
            }
        }
    }

    #[test]
    fn an_endless_board_takes_nothing_from_the_loadout_but_its_patron() {
        for mode in MODES {
            let dir = TempSaveDir::new(&format!("loadout_{}", mode.id()));
            let mut ctx = context(&dir);
            let amulet = ctx.data.amulets[0].id.clone();
            ctx.city.crafted_amulets.insert(amulet.clone());
            ctx.city.equipped_amulet = Some(amulet);
            ctx.city.stats.win_streak = 20;
            ctx.city.selected_patron = PatronGod::Thor;
            ctx.city.patron_devotion.insert(PatronGod::Thor, 3);
            ctx.city.active_war_draught = Some(wyrdstone_core::WarDraught::MeadOfPoetry);
            assert!(ctx.city.active_amulet_effect(&ctx.data.amulets).is_some());
            let mut dice = ctx.rng.clone();
            let plain = LevelSession::start_endless(
                mode,
                PatronGod::Thor,
                ctx.city.compute_bonuses(&ctx.data.balance),
                &ctx.data.balance,
                &mut dice,
            );

            ctx.start_endless(mode).expect("starts");

            assert_eq!(format!("{:?}", session(&ctx)), format!("{plain:?}"));
            assert!(ctx.city.active_war_draught.is_some(), "{mode:?}");

            let board = live_board(&ctx);
            ctx.leave_endless_board();
            ctx.city.selected_patron = PatronGod::Loki;
            ctx.start_endless(mode).expect("resumes");
            assert_eq!(session(&ctx).patron, PatronGod::Thor, "{mode:?}");
            assert_eq!(live_board(&ctx), board, "{mode:?}");
            assert!(ctx.city.active_war_draught.is_some(), "{mode:?}");
        }
    }

    #[test]
    fn a_survival_run_under_way_cannot_be_restarted_and_a_finished_one_can() {
        let dir = TempSaveDir::new("survival_restart");
        let mut ctx = started(&dir, EndlessMode::Survival);
        ctx.city.stats.win_streak = 2;
        let board = live_board(&ctx);
        assert_eq!(
            ctx.restart_board().map(|_| ()),
            Err("match3.hud.restart_unavailable")
        );
        assert_eq!(live_board(&ctx), board);

        on_the_last_move(&mut ctx, 0);
        let swap = hint(&ctx);
        land(&mut ctx, swap);
        finish(&mut ctx);
        ctx.record_finished_board();
        let energy = ctx.city.energy;
        ctx.restart_board().expect("a new run");
        assert_eq!(session(&ctx).outcome, LevelOutcome::InProgress);
        assert_eq!(session(&ctx).score, 0);
        assert_eq!(
            ctx.city.energy,
            energy - ctx.data.balance.energy_cost_per_level
        );
        assert_eq!(ctx.city.stats.win_streak, 2);
    }

    #[test]
    fn new_saga_erases_the_boards_and_an_import_brings_its_own() {
        let dir = TempSaveDir::new("saga_import");
        let mut ctx = started(&dir, EndlessMode::CalmSea);
        play(&mut ctx);
        ctx.start_endless(EndlessMode::Survival).expect("starts");
        let backup = ctx.build_save_snapshot().city.endless;
        assert!(backup.calm_sea.is_some() && backup.survival.is_some());
        ctx.export_backup().expect("export");

        let swap = hint(&ctx);
        land(&mut ctx, swap);
        ctx.import_backup().expect("import");
        assert!(ctx.active_session.is_none() && !ctx.has_running_turn());
        assert_eq!(ctx.city.endless, backup);
        assert_eq!(saved(&dir).endless, backup);

        ctx.city.energy = ENERGY;
        ctx.start_endless(EndlessMode::Survival).expect("resumes");
        let swap = hint(&ctx);
        land(&mut ctx, swap);
        assert!(ctx.reset_saga());
        assert_eq!(ctx.city.endless, EndlessProgress::default());
        assert_eq!(saved(&dir).endless, EndlessProgress::default());
    }

    #[test]
    fn a_read_only_session_writes_nothing_at_a_move() {
        let dir = TempSaveDir::new("endless_read_only");
        let mut ctx = started(&dir, EndlessMode::CalmSea);
        std::fs::write(save_file(&dir), "from a newer version").expect("write");
        ctx.save_read_only = true;
        ctx.save_read_only_cause = Some(ReadOnlyCause::NewerVersion);
        play(&mut ctx);
        let kept = std::fs::read_to_string(save_file(&dir)).expect("read");
        assert_eq!(kept, "from a newer version");
        assert_eq!(ctx.status_notice_key, None);
    }

    #[test]
    fn a_move_leaves_the_backup_copy_and_the_end_of_a_run_rotates_it() {
        let dir = TempSaveDir::new("endless_bak");
        let mut ctx = started(&dir, EndlessMode::Survival);
        let backup = SaveData::backup_path(&save_file(&dir));
        std::fs::write(&backup, "untouched").expect("write");
        play(&mut ctx);
        assert_eq!(std::fs::read_to_string(&backup).expect("read"), "untouched");
        assert!(saved(&dir).endless.survival.is_some());

        on_the_last_move(&mut ctx, 0);
        let swap = hint(&ctx);
        land(&mut ctx, swap);
        assert_ne!(std::fs::read_to_string(&backup).expect("read"), "untouched");
    }

    #[test]
    fn other_boards_are_saved_as_before() {
        type Launch = fn(&mut GameContext);
        let launches: [(&str, Launch); 3] = [
            ("village", |ctx| {
                let level_id = ctx.data.levels[0].id.clone();
                ctx.start_level(&level_id).expect("level starts");
            }),
            ("blitz", |ctx| ctx.start_valhalla_blitz().expect("starts")),
            ("daily", |ctx| ctx.start_daily_trial().expect("starts")),
        ];
        for (name, launch) in launches {
            let dir = TempSaveDir::new(name);
            let mut ctx = started(&dir, EndlessMode::CalmSea);
            ctx.leave_endless_board();
            launch(&mut ctx);
            let unchanged = |ctx: &GameContext| {
                assert_eq!(
                    json(&ctx.build_save_snapshot().city),
                    json(&ctx.city),
                    "{name}"
                );
            };
            unchanged(&ctx);
            std::fs::remove_file(save_file(&dir)).expect("delete the save");
            ctx.save_move();
            let swap = hint(&ctx);
            assert!(!start_swap(&mut ctx, swap), "{name}");
            unchanged(&ctx);
            ctx.save_move();
            assert!(!save_file(&dir).exists(), "{name}");
        }
    }
}
