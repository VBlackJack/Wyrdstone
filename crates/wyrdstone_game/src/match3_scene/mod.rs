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

//! Match-3 2D board rendering, stepped animations, particles, HUD, and mouse + Android touch input.

mod anim;
mod fury_tip;
mod hud;

pub use fury_tip::update_fury_tip;

pub use anim::{
    animate_board_toast, animate_particles, secure_weekly_medal, settle_on_exit,
    tick_board_animation,
};

use crate::audio::{
    cycle_bgm_volume, cycle_sfx_volume, play_sfx, toggle_mute, BgmTrack, SfxKind, SoundBank,
};
use crate::fjord_art::FjordTextures;
use crate::platform::{HapticEvent, HapticKind, HudLayoutMode, SafeAreaInsets};
use crate::runes_art::RuneTextures;
use crate::scroll::UiScrollMemory;
use crate::state::{ActiveModal, AppState, GameContext, WeeklyReceipt};
use crate::theme::*;
use crate::vfx_art::{VfxTextures, BOARD_FRAME_SLICE_PX};
use crate::voyage_ui::RealmBackdrops;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
#[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
use bevy::window::{MonitorSelection, WindowMode};
use std::collections::{HashMap, HashSet};
use wyrdstone_core::{
    format_patron_desc, weekly_medal_name_key, weekly_medal_reward, ActiveTool, Booster, CellPos,
    ClearPreview, DailyBountyKind, I18nCatalog, LevelOutcome, LevelSession, ResourceBundle, Turn,
    TurnStep,
};

pub(super) const PARTICLES_PER_CLEARED_TILE: usize = 9;
pub(super) const PARTICLE_LIFETIME_SECS: f32 = 0.44;
pub(super) const PARTICLE_SPEED_PX: f32 = 170.0;
pub(super) const PARTICLE_SIZE_PX: f32 = 18.0;
pub(super) const PARTICLE_GRAVITY_PX: f32 = 220.0;
pub(super) const SANCTUARY_EMBER_COUNT: usize = 16;
/// Ember drift band half width as a fraction of the window width.
pub(super) const SANCTUARY_EMBER_HALF_W_RATIO: f32 = 0.48;
/// Ember rise band half height as a fraction of the window height.
pub(super) const SANCTUARY_EMBER_HALF_H_RATIO: f32 = 0.52;
pub(super) const HINT_IDLE_SECS: f32 = 5.0;
/// Moves left at or below which the moves counter switches to its warning style.
pub(super) const LOW_MOVES_THRESHOLD: u32 = 3;
pub(super) const FLOATING_TEXT_LIFETIME_SECS: f32 = 0.85;
pub(super) const FLOATING_TEXT_RISE_SPEED_PX: f32 = 58.0;
/// Time a short board toast stays up, and the time the longest one gets.
pub(super) const BOARD_TOAST_MIN_LIFETIME_SECS: f32 = 2.4;
pub(super) const BOARD_TOAST_MAX_LIFETIME_SECS: f32 = 5.0;
/// Message lengths, in characters, at which those two times apply.
pub(super) const BOARD_TOAST_SHORT_CHARS: usize = 40;
pub(super) const BOARD_TOAST_LONG_CHARS: usize = 120;
/// Share of the lifetime after which a board toast starts fading.
pub(super) const BOARD_TOAST_FADE_START: f32 = 0.75;
pub(super) const BOARD_TOAST_RISE_PX: f32 = 40.0;
pub(super) const BOARD_TOAST_PANEL_ALPHA: f32 = 0.85;
pub(super) const BOARD_TOAST_BORDER_PX: f32 = 1.5;
pub(super) const BOARD_TOAST_PADDING_X_PX: f32 = 14.0;
pub(super) const BOARD_TOAST_PADDING_Y_PX: f32 = 8.0;
/// On a landscape phone, a toast taller than this many lines is set in the body size.
pub(super) const BOARD_TOAST_PHONE_MAX_LINES: f32 = 2.0;
/// Line height of a text, as a multiple of its font size.
pub(super) const BOARD_TOAST_LINE_HEIGHT: f32 = 1.2;
/// Above the HUD root, so that the toast reads over the board.
pub(super) const BOARD_TOAST_Z: i32 = 1;
pub(super) const BOARD_TOAST_FONT_SIZE: f32 = 28.0;
/// Widest a board toast may be, as a share of the window width. It also stays within the board,
/// which the side panels of a landscape screen never cover.
pub(super) const BOARD_TOAST_MAX_WIDTH_RATIO: f32 = 0.86;
pub(super) const SHAKE_DURATION_SECS: f32 = 0.18;
pub(super) const SHAKE_AMPLITUDE_PX: f32 = 6.5;

/// Keeps the board and HUD readable over the brightest realm paintings.
const VOYAGE_BACKDROP_TINT: Color = Color::srgb(0.66, 0.66, 0.72);

/// Unified cleanup marker for all entities belonging to the Match-3 scene.
#[derive(Component)]
pub struct Match3Cleanup;

#[derive(Component)]
pub struct Match3Entity;

/// Static board backdrop, cell grid backgrounds, and portal rings (rebuilt only on setup/resize).
#[derive(Component)]
pub struct BoardStaticEntity;

#[derive(Component)]
pub struct Match3Backdrop;

#[derive(Component)]
pub struct Match3HudRoot;

/// Marker on the top and bottom HUD bars used to block pointer/touch clicks from reaching the board.
#[derive(Component)]
pub(super) struct Match3HudBar;

/// Marker on the non-wide top Match-3 HUD bar for dynamic height measurement.
#[derive(Component)]
pub(super) struct Match3TopHudBar;

/// Marker on the non-wide bottom Match-3 HUD bar for dynamic height measurement.
#[derive(Component)]
pub(super) struct Match3BottomHudBar;

/// Marker on the HUD countdown text so timer ticks update in-place without rebuilding the HUD.
#[derive(Component)]
pub struct Match3TimerText;

/// Marker on the HUD moves counter text so cascade steps update it in-place.
#[derive(Component)]
pub struct Match3MovesText;

/// Marker on the HUD score text so cascade steps update it in-place.
#[derive(Component)]
pub struct Match3ScoreText;

/// Marker on one objective pill text (index into the session objectives) for in-place updates.
#[derive(Component)]
pub struct Match3ObjectiveText(pub usize);

/// Marker on the HUD combo banner text so cascade steps update it in-place.
#[derive(Component)]
pub struct Match3ComboText;

/// Marker on the Patron Fury button label so fury charge updates in-place.
#[derive(Component)]
pub struct Match3FuryText;

/// Marker on the Patron Fury progress fill bar so charge width updates in-place.
#[derive(Component)]
pub struct Match3FuryFill;

/// Marker on the Boss HP / riposte / weakness text so unchanged-phase combat steps update in-place.
#[derive(Component)]
pub struct Match3BossHpText;

/// Marker on the Boss HP fill bar so combat damage updates bar width in-place.
#[derive(Component)]
pub struct Match3BossHpFill;

/// Marker on the Ragnarok Overdrive gauge / banner text for in-place updates.
#[derive(Component)]
pub struct Match3OverdriveText;

/// Marker on the bottom HUD tooltip/hint text so hovering tools/Fury updates in-place.
#[derive(Component)]
pub struct Match3TooltipText;

fn tool_count_key(tool: ActiveTool) -> &'static str {
    match tool {
        ActiveTool::Mjolnir => "match3.tool.mjolnir",
        ActiveTool::SurtrEmber => "match3.tool.surtr_ember",
        ActiveTool::LokiShuffle => "match3.tool.loki_shuffle",
        ActiveTool::ThorBolt => "match3.tool.thor_bolt",
        ActiveTool::BifrostPrism => "match3.tool.bifrost_prism",
        ActiveTool::DrakkarCharge => "match3.tool.drakkar_charge",
    }
}

/// How long the village shows what a forfeited Gauntlet paid.
const FORFEIT_NOTICE_SECS: f32 = 4.5;
const FORFEIT_ITEMS_PER_LINE: usize = 2;

/// One "+amount resource" text per non-zero resource of the bundle.
fn resource_items(i18n: &I18nCatalog, res: ResourceBundle) -> Vec<String> {
    [
        (res.wood, "resources.label.wood"),
        (res.stone, "resources.label.stone"),
        (res.gold, "resources.label.gold"),
        (res.mead, "resources.label.mead"),
    ]
    .into_iter()
    .filter(|(amount, _)| *amount > 0)
    .map(|(amount, label)| {
        i18n.t_fmt(
            "city.panel.reward.item",
            &[
                ("amount", amount.to_string()),
                ("resource", i18n.t(label).to_string()),
            ],
        )
    })
    .collect()
}

/// The village notice for a Gauntlet left by retreating.
fn forfeit_text(i18n: &I18nCatalog, rewards: ResourceBundle, glory: u32) -> String {
    let mut items = Vec::new();
    if glory > 0 {
        items.push(i18n.t_fmt("city.panel.reward.glory", &[("glory", glory.to_string())]));
    }
    items.extend(resource_items(i18n, rewards));
    // The village banner does not wrap by itself, so the list is broken into short lines.
    let comma = i18n.t("ui.separator.comma");
    let reward = items
        .chunks(FORFEIT_ITEMS_PER_LINE)
        .map(|line| line.join(comma))
        .collect::<Vec<_>>()
        .join("\n");
    i18n.t_fmt("match3.gauntlet.forfeited", &[("reward", reward)])
}

/// What restarting a medalled Weekly run banked: the medal, its Glory, resources and tools.
fn banked_toast_text(i18n: &I18nCatalog, receipt: &WeeklyReceipt) -> String {
    let medal = i18n.t(weekly_medal_name_key(receipt.medal)).to_string();
    let mut items = Vec::new();
    if receipt.glory > 0 {
        let glory = receipt.glory.to_string();
        items.push(i18n.t_fmt("city.panel.reward.glory", &[("glory", glory)]));
    }
    items.extend(resource_items(i18n, receipt.rewards));
    for tier in receipt.medal_before.saturating_add(1)..=receipt.medal {
        if let (_, Some(tool), _) = weekly_medal_reward(tier) {
            items.push(i18n.t_fmt(tool_count_key(tool), &[("count", "1".to_string())]));
        }
    }
    if items.is_empty() {
        return i18n.t_fmt("match3.weekly.banked_plain", &[("medal", medal)]);
    }
    let reward = items.join(i18n.t("ui.separator.comma"));
    i18n.t_fmt(
        "match3.weekly.banked",
        &[("medal", medal), ("reward", reward)],
    )
}

pub(super) fn tool_hint_key(tool: ActiveTool) -> &'static str {
    match tool {
        ActiveTool::Mjolnir => "match3.tool.hint.mjolnir",
        ActiveTool::SurtrEmber => "match3.tool.hint.surtr_ember",
        ActiveTool::LokiShuffle => "match3.tool.hint.loki_shuffle",
        ActiveTool::ThorBolt => "match3.tool.hint.thor_bolt",
        ActiveTool::BifrostPrism => "match3.tool.hint.bifrost_prism",
        ActiveTool::DrakkarCharge => "match3.tool.hint.drakkar_charge",
    }
}

/// Marks a movable rune/booster sprite bound to a logical grid cell.
#[derive(Component)]
pub struct BoardTileVisual {
    pub pos: CellPos,
}

#[derive(Component)]
pub struct SelectionMarker;

/// Static high-contrast hint ring marker placed on hinted cells (critical for reduced-motion mode).
#[derive(Component)]
pub struct HintRingMarker;

/// Visible focus ring for keyboard grid navigation (Arrow keys + Enter).
#[derive(Component)]
pub struct KeyboardCursorMarker;

/// Translucent highlight on the adjacent target cell while dragging a rune before release.
#[derive(Component)]
pub struct DragTargetHighlight;

/// Lightweight burst particle spawned when runes clear.
#[derive(Component)]
pub struct BurstParticle {
    pub velocity: Vec2,
    pub elapsed: f32,
    pub lifetime: f32,
    pub spin: f32,
}

/// Floating "+score" or "Combo xN!" text rising above cleared matches.
#[derive(Component)]
pub struct FloatingScore {
    pub elapsed: f32,
    pub lifetime: f32,
}

/// Drop-shadow child text attached to a `FloatingScore` popup so its alpha fades in sync.
#[derive(Component)]
pub struct FloatingScoreShadow {
    pub base_alpha: f32,
}

/// A message laid over the board. It is plain UI without `Interaction`, so taps go through.
#[derive(Component)]
pub struct BoardToast {
    pub elapsed: f32,
    pub lifetime: f32,
    /// Offset of the board centre from the screen centre, positive upwards.
    pub center_y: f32,
}

/// The dark panel behind the text of a `BoardToast`.
#[derive(Component)]
pub struct BoardToastPanel;

#[derive(Component)]
pub struct BoardToastText;

/// Expanding lightning beam, shockwave ring, or runic mandala VFX for boosters and active tools.
#[derive(Component)]
pub struct BlastBeam {
    pub elapsed: f32,
    pub lifetime: f32,
    pub rotation_speed: f32,
    pub start_scale: f32,
    pub end_scale: f32,
}

/// Flickering warm light halo aligned to the wall torches of the painted backdrop.
#[derive(Component)]
pub struct SanctuaryTorchGlow {
    pub norm_x: f32,
    pub norm_y: f32,
    pub phase: f32,
    pub base_size: f32,
}

/// Slow rising runic ember/dust mote drifting across the Match-3 sanctuary backdrop.
#[derive(Component)]
pub struct SanctuaryEmber {
    pub base_x: f32,
    pub y: f32,
    pub speed_y: f32,
    pub phase: f32,
    pub half_h: f32,
    /// Half width of the drift band used when the ember was spawned.
    pub half_w: f32,
    /// Normalized horizontal lane in `-1.0..=1.0` (side * lane), rescaled on window resize.
    pub lane: f32,
}

/// Luminous orb flying along a quadratic Bezier curve from a cleared rune to the HUD objectives or Boss.
#[derive(Component)]
pub struct FlyingOrb {
    pub start: Vec2,
    pub control: Vec2,
    pub target: Vec2,
    pub elapsed: f32,
    pub duration: f32,
    pub color: Color,
}

/// Diagonal specular sheen sweeping periodically over boosters and Bifrost Shards.
#[derive(Component)]
pub struct BoosterShimmer {
    pub phase: f32,
}

/// Marker on the Match-3 Patron Fury button when 100% charged so its golden rim pulses.
#[derive(Component)]
pub struct FuryReadyPulse;

#[derive(Component)]
pub struct LowMovesPulse;

/// Gently pulses placed board boosters so they stand out crisply.
#[derive(Component)]
pub struct BoosterPulse;

/// Translucent AoE preview tile shown when hovering a cell with an armed active tool.
#[derive(Component)]
pub struct ToolHoverOverlay;

/// Exclusive floating drawer panel inside Match-3 Portrait mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Match3Drawer {
    #[default]
    None,
    Tools,
    Actions,
}

#[derive(Component)]
pub enum Match3UiAction {
    Retreat,
    Undo,
    RequestHint,
    ToggleHelp,
    ToggleDrawer(Match3Drawer),
    CloseDrawer,
    #[cfg(not(target_os = "android"))]
    ToggleFullscreen,
    #[cfg(target_arch = "wasm32")]
    EnterFullscreen(crate::platform::FullscreenOrientation),
    SelectTool(ActiveTool),
    CancelTool,
    TriggerFury,
    ToggleAudio,
    CycleBgmVolume,
    CycleSfxVolume,
    ToggleColorblind,
    ToggleFastAnim,
    ToggleReducedMotion,
    RestartBoard,
}

/// Stepped animation phase machine so every swap, match, clear, fall, and cascade is readable.
#[derive(Default)]
pub enum BoardAnimPhase {
    #[default]
    Idle,
    Swapping {
        a: CellPos,
        b: CellPos,
        elapsed: f32,
        duration: f32,
    },
    SwapRevert {
        a: CellPos,
        b: CellPos,
        elapsed: f32,
        duration: f32,
    },
    /// The turn is carried by every resolving phase and is never dropped before it reports its end.
    SuperComboCharge {
        turn: Turn,
        preview: ClearPreview,
        elapsed: f32,
        duration: f32,
        beams_spawned: bool,
    },
    Clearing {
        turn: Turn,
        preview: ClearPreview,
        cleared_set: HashSet<CellPos>,
        elapsed: f32,
        duration: f32,
        particles_spawned: bool,
    },
    Falling {
        turn: Turn,
        moves: HashMap<CellPos, i32>,
        elapsed: f32,
        duration: f32,
    },
    VictoryCelebration {
        elapsed: f32,
        duration: f32,
        next_burst_at: f32,
        burst_index: u32,
    },
    DefeatBeat {
        elapsed: f32,
        duration: f32,
        out_of_time: bool,
    },
}

/// Tracks board layout metrics, pointer/touch gesture state, hints, shake, and animation phase.
#[derive(Resource, Default)]
pub struct Match3InputState {
    pub selected: Option<CellPos>,
    pub kbd_cursor: Option<CellPos>,
    pub last_input_was_kbd: bool,
    pub last_cursor_pos: Option<Vec2>,
    pub drag_origin_cell: Option<CellPos>,
    pub drag_origin_screen: Option<Vec2>,
    pub drag_highlight_cell: Option<CellPos>,
    pub active_touch_id: Option<u64>,
    pub tile_size: f32,
    pub cell_step: f32,
    pub board_origin: Vec2,
    pub window_width: f32,
    pub board_width: f32,
    pub board_center_y: f32,
    pub hud_mode: HudLayoutMode,
    pub side_rail_width_px: f32,
    pub active_drawer: Match3Drawer,
    pub last_fullscreen: bool,
    pub measured_top_hud_px: f32,
    pub measured_bottom_hud_px: f32,
    pub dirty_static_board: bool,
    pub dirty_board: bool,
    pub dirty_hud: bool,
    /// Cascade-step HUD refresh: texts are rewritten in place when the HUD shape is unchanged,
    /// otherwise the HUD is rebuilt. A raised `dirty_hud` always wins.
    pub dirty_hud_soft: bool,
    /// Shape of the HUD as last built or refreshed, used to decide between in-place and rebuild.
    pub hud_shape: Option<hud::HudShape>,
    pub undo_snapshot: Option<UndoSnapshot>,
    pub undo_used: bool,
    pub confirm_retreat: bool,
    pub confirm_loki_shuffle: bool,
    pub confirm_restart: bool,
    pub skip_valhalla: bool,
    /// The end-of-level move bonus popup was already shown.
    pub valhalla_bonus_shown: bool,
    pub reduced_motion: bool,
    pub idle_secs: f32,
    pub hint_pair: Option<(CellPos, CellPos)>,
    pub hint_checked: bool,
    pub hover_cell: Option<CellPos>,
    pub touch_tool_cell: Option<CellPos>,
    pub buffered_swap: Option<(CellPos, CellPos)>,
    pub drag_cancelled: bool,
    /// Raised when the board was rebuilt: the hover and drag overlay entities (not Match3Entity)
    /// may still exist for a cell that no longer matches, so the pointer handler, their only
    /// despawner, must clear and redraw them on its next idle frame, then lower the flag.
    pub overlays_stale: bool,
    pub shake_secs: f32,
    pub hit_stop_secs: f32,
    pub boss_hit_flash_secs: f32,
    pub phase: BoardAnimPhase,
}

/// Session copy taken before a swap, plus the city stats that the swap may still change.
#[derive(Clone)]
pub struct UndoSnapshot {
    pub session: LevelSession,
    pub total_runes_cleared: u64,
    pub best_combo: u32,
}

impl Match3InputState {
    /// Drops the current hint and restarts the idle countdown. When a hint was showing, the board
    /// is flagged dirty so the pulsing tiles are rebuilt with their normal scale and colour.
    pub fn clear_hint(&mut self) {
        if self.hint_pair.take().is_some() {
            self.dirty_board = true;
        }
        self.hint_checked = false;
        self.idle_secs = 0.0;
    }

    pub fn is_idle(&self) -> bool {
        matches!(self.phase, BoardAnimPhase::Idle)
    }

    #[cfg(test)]
    pub fn is_compact_hud(&self) -> bool {
        self.hud_mode.is_compact()
    }

    pub fn can_undo(&self, ctx: &GameContext) -> bool {
        self.is_idle()
            && !self.undo_used
            && self.undo_snapshot.is_some()
            && ctx.active_session.as_ref().map(|s| s.outcome) == Some(LevelOutcome::InProgress)
    }
}

/// Initializes the Match-3 scene (painted sanctuary backdrop + 2D sprites + HUD overlay).
#[allow(clippy::too_many_arguments)]
pub fn setup_match3_scene(
    mut commands: Commands,
    ctx: Res<GameContext>,
    textures: Res<RuneTextures>,
    vfx: Res<VfxTextures>,
    fjord_art: Res<FjordTextures>,
    sound_bank: Res<SoundBank>,
    mut scroll_mem: ResMut<UiScrollMemory>,
    safe_area: Res<SafeAreaInsets>,
    windows: Query<&Window, With<PrimaryWindow>>,
    (mut backdrops, mut images): (ResMut<RealmBackdrops>, ResMut<Assets<Image>>),
) {
    scroll_mem.left_rail_offset_y = 0.0;
    scroll_mem.right_rail_offset_y = 0.0;
    let mut input_state = Match3InputState {
        reduced_motion: ctx.reduced_motion,
        last_fullscreen: query_is_fullscreen(windows.get_single().ok()),
        ..default()
    };

    if let Ok(window) = windows.get_single() {
        let bg_w = window.width().max(window.height() * (16.0 / 9.0));
        let bg_h = window.height().max(window.width() * (9.0 / 16.0));
        // A voyage board is played over the painting of its realm.
        let realm_painting = ctx
            .voyage_result_realm()
            .and_then(|realm| backdrops.get(&mut images, &realm.id));
        let on_voyage = realm_painting.is_some();
        commands.spawn((
            Match3Cleanup,
            Match3Backdrop,
            Sprite {
                color: if on_voyage {
                    VOYAGE_BACKDROP_TINT
                } else {
                    Color::WHITE
                },
                image: realm_painting.unwrap_or_else(|| fjord_art.match3_bg.clone()),
                custom_size: Some(Vec2::new(bg_w, bg_h)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, Z_BOARD_BG - 2.0),
        ));

        // Flickering warm wall torch halos aligned to the sanctuary sconces.
        let torch_defs = [
            (-0.332, -0.015, 0.0_f32, 185.0_f32),
            (0.332, -0.015, 2.4_f32, 185.0_f32),
            (0.415, -0.175, 4.1_f32, 160.0_f32),
        ];
        for (nx, ny, phase, base_size) in torch_defs.into_iter().filter(|_| !on_voyage) {
            commands.spawn((
                Match3Cleanup,
                SanctuaryTorchGlow {
                    norm_x: nx,
                    norm_y: ny,
                    phase,
                    base_size,
                },
                Sprite {
                    image: vfx.soft_orb.clone(),
                    color: Color::srgba(1.0, 0.62, 0.22, 0.34),
                    custom_size: Some(Vec2::splat(base_size)),
                    ..default()
                },
                Transform::from_xyz(nx * bg_w, ny * bg_h, Z_BOARD_BG - 1.2),
            ));
        }

        // Gentle floating runic embers/motes drifting up the sanctuary arches.
        let half_w = window.width() * SANCTUARY_EMBER_HALF_W_RATIO;
        let half_h = window.height() * SANCTUARY_EMBER_HALF_H_RATIO;
        for i in 0..SANCTUARY_EMBER_COUNT {
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let lane = 0.55 + ((i * 19) % 45) as f32 / 100.0;
            let norm_lane = side * lane;
            let bx = norm_lane * half_w;
            let by = -half_h + ((i * 73) % 100) as f32 / 100.0 * (half_h * 2.0);
            let is_aurora = i % 3 == 0;
            let color = if is_aurora {
                Color::srgba(0.34, 0.94, 0.76, 0.32)
            } else {
                Color::srgba(1.0, 0.72, 0.30, 0.38)
            };
            let size = 7.0 + (i % 4) as f32 * 3.5;
            commands.spawn((
                Match3Cleanup,
                SanctuaryEmber {
                    base_x: bx,
                    y: by,
                    speed_y: 16.0 + (i % 5) as f32 * 5.5,
                    phase: i as f32 * 1.17,
                    half_h,
                    half_w,
                    lane: norm_lane,
                },
                Sprite {
                    image: vfx.soft_orb.clone(),
                    color,
                    custom_size: Some(Vec2::splat(size)),
                    ..default()
                },
                Transform::from_xyz(bx, by, Z_BOARD_BG - 0.8),
            ));
        }

        if let Some(session) = &ctx.active_session {
            compute_board_layout(
                window.width(),
                window.height(),
                session.board.cols(),
                session.board.rows(),
                *safe_area,
                &mut input_state,
            );
            spawn_board_static_sprites(&mut commands, session, &textures, &vfx, &input_state);
            spawn_board_sprites(
                &mut commands,
                session,
                &textures,
                &vfx,
                &input_state,
                None,
                ctx.colorblind_mode,
            );
            if !session.is_trial {
                let mid = [CellPos::new(
                    session.board.cols() / 2,
                    session.board.rows() / 2,
                )];
                if session.active_valkyrie_aid != wyrdstone_core::ValkyrieAidTier::None {
                    anim::spawn_floating_score(
                        &mut commands,
                        &mid,
                        ctx.data.i18n.t("match3.callout.valkyrie_aid").to_string(),
                        COLOR_ACCENT_GOLD,
                        28.0,
                        &input_state,
                    );
                }
                if let Some(draught) = session.active_war_draught {
                    let msg = ctx.data.i18n.t_fmt(
                        "match3.callout.war_draught",
                        &[("name", ctx.data.i18n.t(draught.name_key()).to_string())],
                    );
                    anim::spawn_floating_score(
                        &mut commands,
                        &[CellPos::new(
                            session.board.cols() / 2,
                            (session.board.rows() / 2).saturating_sub(1),
                        )],
                        msg,
                        COLOR_ACCENT_TEAL_TEXT,
                        24.0,
                        &input_state,
                    );
                }
            }
        }
    }

    hud::spawn_match3_hud(
        &mut commands,
        &ctx,
        &fjord_art,
        &textures,
        &vfx,
        &sound_bank,
        scroll_mem.modal_offset_y,
        scroll_mem.left_rail_offset_y,
        scroll_mem.right_rail_offset_y,
        input_state.hud_mode,
        input_state.side_rail_width_px,
        input_state.measured_bottom_hud_px,
        input_state.active_drawer,
        *safe_area,
        input_state.can_undo(&ctx),
        input_state.undo_used,
        input_state.confirm_retreat,
        input_state.confirm_loki_shuffle,
        input_state.confirm_restart,
        input_state.last_fullscreen,
        false,
    );
    commands.insert_resource(input_state);
}

fn query_is_fullscreen(window: Option<&Window>) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = window;
        crate::platform::is_web_fullscreen()
    }
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
    {
        window.is_some_and(|w| !matches!(w.mode, WindowMode::Windowed))
    }
    #[cfg(target_os = "android")]
    {
        let _ = window;
        false
    }
}

/// Cleans up all Match-3 entities and resets camera offset on exit.
pub fn cleanup_match3_scene(
    mut commands: Commands,
    cleanup_q: Query<Entity, With<Match3Cleanup>>,
    mut cameras: Query<&mut Transform, With<Camera2d>>,
) {
    for entity in &cleanup_q {
        commands.entity(entity).try_despawn_recursive();
    }
    for mut cam in &mut cameras {
        cam.translation.x = 0.0;
        cam.translation.y = 0.0;
    }
    commands.remove_resource::<Match3InputState>();
}

const BOARD_FRAME_PAD_DESKTOP_PX: f32 = 28.0;
const BOARD_FRAME_PAD_MOBILE_PX: f32 = 16.0;
const PORTRAIT_SIDE_MARGIN_PX: f32 = 4.0;
const PHONE_LANDSCAPE_VERT_MARGIN_PX: f32 = 4.0;
const PHONE_LANDSCAPE_RAIL_GAP_PX: f32 = 10.0;
const PHONE_LANDSCAPE_RAIL_MIN_PX: f32 = 122.0;
const PHONE_LANDSCAPE_RAIL_MAX_PX: f32 = 210.0;

pub(super) fn board_frame_pad_px(hud_mode: HudLayoutMode) -> f32 {
    if hud_mode.is_mobile() {
        BOARD_FRAME_PAD_MOBILE_PX
    } else {
        BOARD_FRAME_PAD_DESKTOP_PX
    }
}

pub(super) fn compute_phone_landscape_rail_width(
    win_w: f32,
    win_h: f32,
    safe: SafeAreaInsets,
) -> f32 {
    let safe_x = safe.left.max(safe.right);
    let target_board_outer =
        (win_h - PHONE_LANDSCAPE_VERT_MARGIN_PX * 2.0 - safe.top - safe.bottom).max(180.0);
    ((win_w - target_board_outer - safe_x * 2.0 - PHONE_LANDSCAPE_RAIL_GAP_PX * 2.0) * 0.5)
        .clamp(PHONE_LANDSCAPE_RAIL_MIN_PX, PHONE_LANDSCAPE_RAIL_MAX_PX)
}

pub(super) fn compute_board_layout(
    win_w: f32,
    win_h: f32,
    cols: usize,
    rows: usize,
    safe: SafeAreaInsets,
    layout: &mut Match3InputState,
) {
    let hud_mode = HudLayoutMode::from_viewport(win_w, win_h);
    layout.hud_mode = hud_mode;
    let frame_pad = board_frame_pad_px(hud_mode);
    let safe_x = safe.left.max(safe.right);
    let (avail_w, avail_h, top_reserved, bottom_reserved) = match hud_mode {
        HudLayoutMode::DesktopWide => {
            layout.side_rail_width_px = DESKTOP_SIDE_RAIL_WIDTH_PX;
            let rail_total = (DESKTOP_SIDE_RAIL_WIDTH_PX + 24.0) * 2.0 + safe_x * 2.0;
            let top_res = DESKTOP_BOARD_VERTICAL_MARGIN_PX + safe.top;
            let bot_res = DESKTOP_BOARD_VERTICAL_MARGIN_PX + safe.bottom;
            let aw = (win_w - rail_total - frame_pad).max(180.0);
            let ah = (win_h - top_res - bot_res - frame_pad).max(180.0);
            (aw, ah, top_res, bot_res)
        }
        HudLayoutMode::PhoneLandscape => {
            let rail_w = compute_phone_landscape_rail_width(win_w, win_h, safe);
            layout.side_rail_width_px = rail_w;
            let rail_total = (rail_w + PHONE_LANDSCAPE_RAIL_GAP_PX) * 2.0 + safe_x * 2.0;
            let top_res = PHONE_LANDSCAPE_VERT_MARGIN_PX + safe.top;
            let bot_res = PHONE_LANDSCAPE_VERT_MARGIN_PX + safe.bottom;
            let aw = (win_w - rail_total - frame_pad).max(160.0);
            let ah = (win_h - top_res - bot_res - frame_pad).max(160.0);
            (aw, ah, top_res, bot_res)
        }
        HudLayoutMode::Compact => {
            let top_res = (BOARD_TOP_RESERVED_PX + safe.top).max(layout.measured_top_hud_px);
            let bot_res =
                (BOARD_BOTTOM_RESERVED_PX + safe.bottom).max(layout.measured_bottom_hud_px);
            let side_margin = BOARD_SIDE_MARGIN_PX + safe_x;
            let aw = (win_w - side_margin * 2.0 - frame_pad).max(180.0);
            let ah = (win_h - top_res - bot_res - frame_pad).max(180.0);
            (aw, ah, top_res, bot_res)
        }
        HudLayoutMode::Portrait => {
            let narrow = win_w < 500.0;
            let base_top = (if narrow { 92.0 } else { 88.0 }) + safe.top;
            let base_bot = (if narrow { 70.0 } else { 68.0 }) + safe.bottom;
            let top_res = base_top.max(layout.measured_top_hud_px);
            let bot_res = base_bot.max(layout.measured_bottom_hud_px);
            let side_margin = PORTRAIT_SIDE_MARGIN_PX + safe_x;
            let aw = (win_w - side_margin * 2.0 - frame_pad).max(180.0);
            let ah = (win_h - top_res - bot_res - frame_pad).max(180.0);
            (aw, ah, top_res, bot_res)
        }
    };
    let max_fit_step = (avail_w / cols as f32).min(avail_h / rows as f32);
    let step = if max_fit_step < MIN_TILE_SIZE_PX {
        max_fit_step.max(20.0)
    } else {
        max_fit_step.min(MAX_TILE_SIZE_PX)
    };
    layout.cell_step = step;
    layout.tile_size = step * (1.0 - TILE_GAP_RATIO);

    let board_w = step * cols as f32;
    let board_h = step * rows as f32;
    let center_y_offset = (bottom_reserved - top_reserved) * 0.5;
    layout.board_center_y = center_y_offset;
    layout.window_width = win_w;
    layout.board_width = board_w;
    layout.board_origin = Vec2::new(
        -board_w * 0.5 + step * 0.5,
        board_h * 0.5 - step * 0.5 + center_y_offset,
    );
}

pub(super) fn grid_to_world_f(col: f32, row: f32, layout: &Match3InputState) -> Vec2 {
    Vec2::new(
        layout.board_origin.x + col * layout.cell_step,
        layout.board_origin.y - row * layout.cell_step,
    )
}

pub(super) fn cell_to_world(pos: CellPos, layout: &Match3InputState) -> Vec2 {
    grid_to_world_f(pos.col as f32, pos.row as f32, layout)
}

fn world_to_cell(
    world: Vec2,
    cols: usize,
    rows: usize,
    layout: &Match3InputState,
) -> Option<CellPos> {
    let col_f = ((world.x - layout.board_origin.x) / layout.cell_step).round();
    let row_f = ((layout.board_origin.y - world.y) / layout.cell_step).round();
    if col_f < 0.0 || row_f < 0.0 {
        return None;
    }
    let col = col_f as usize;
    let row = row_f as usize;
    if col >= cols || row >= rows {
        return None;
    }
    let center = cell_to_world(CellPos::new(col, row), layout);
    if (world - center).abs().max_element() <= layout.cell_step * 0.5 {
        Some(CellPos::new(col, row))
    } else {
        None
    }
}

/// Spawns the static board backdrop, playable cell grid, and portal rings (rebuilt only on setup/resize).
pub(super) fn spawn_board_static_sprites(
    commands: &mut Commands,
    session: &wyrdstone_core::LevelSession,
    textures: &RuneTextures,
    vfx: &VfxTextures,
    layout: &Match3InputState,
) {
    let cols = session.board.cols();
    let rows = session.board.rows();
    let frame_pad = board_frame_pad_px(layout.hud_mode);
    let shadow_pad = if layout.hud_mode.is_mobile() {
        10.0
    } else {
        18.0
    };
    let board_w = cols as f32 * layout.cell_step + frame_pad;
    let board_h = rows as f32 * layout.cell_step + frame_pad;
    let center_y = layout.board_center_y;

    // Soft ambient shadow behind the sculpted stone board frame.
    commands.spawn((
        Match3Cleanup,
        BoardStaticEntity,
        Sprite {
            color: Color::srgba(0.02, 0.03, 0.06, 0.58),
            custom_size: Some(Vec2::new(board_w + shadow_pad, board_h + shadow_pad)),
            ..default()
        },
        Transform::from_xyz(0.0, center_y - 5.0, Z_BOARD_BG - 0.2),
    ));

    commands.spawn((
        Match3Cleanup,
        BoardStaticEntity,
        Sprite {
            image: vfx.board_frame.clone(),
            custom_size: Some(Vec2::new(board_w, board_h)),
            image_mode: SpriteImageMode::Sliced(TextureSlicer {
                border: BorderRect::square(BOARD_FRAME_SLICE_PX),
                center_scale_mode: SliceScaleMode::Stretch,
                sides_scale_mode: SliceScaleMode::Stretch,
                ..default()
            }),
            ..default()
        },
        Transform::from_xyz(0.0, center_y, Z_BOARD_BG),
    ));

    let cell_size = Vec2::splat(layout.cell_step * 0.96);
    for row in 0..rows {
        for col in 0..cols {
            let pos = CellPos::new(col, row);
            if session.board.get(pos).map(|c| c.blocked).unwrap_or(true) {
                continue;
            }
            let world = cell_to_world(pos, layout);
            commands.spawn((
                Match3Cleanup,
                BoardStaticEntity,
                Sprite {
                    image: textures.cell_bg.clone(),
                    custom_size: Some(cell_size),
                    ..default()
                },
                Transform::from_xyz(world.x, world.y, Z_CELL_BG),
            ));
        }
    }

    for &(src, dst) in session.board.portals() {
        for p in [src, dst] {
            let w = cell_to_world(p, layout);
            commands.spawn((
                Match3Cleanup,
                BoardStaticEntity,
                Sprite {
                    image: textures.portal_ring.clone(),
                    custom_size: Some(Vec2::splat(layout.cell_step * 0.98)),
                    ..default()
                },
                Transform::from_xyz(w.x, w.y, Z_CELL_BG + 0.5),
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_board_sprites(
    commands: &mut Commands,
    session: &wyrdstone_core::LevelSession,
    textures: &RuneTextures,
    vfx: &VfxTextures,
    layout: &Match3InputState,
    fall_starts: Option<&HashMap<CellPos, i32>>,
    colorblind_mode: bool,
) {
    let cols = session.board.cols();
    let rows = session.board.rows();

    for row in 0..rows {
        for col in 0..cols {
            let pos = CellPos::new(col, row);
            let Some(cell) = session.board.get(pos) else {
                continue;
            };
            if cell.blocked {
                continue;
            }
            let world = cell_to_world(pos, layout);
            let tile_world = match fall_starts.and_then(|m| m.get(&pos)) {
                Some(&from_row) => grid_to_world_f(col as f32, from_row as f32, layout),
                None => world,
            };
            let tile_size = Vec2::splat(layout.tile_size);

            if cell.ice_layers > 0 {
                let ice_over = if cell.ice_layers >= 2 {
                    textures.ice_top_layer2.clone()
                } else {
                    textures.ice_top_layer1.clone()
                };
                commands.spawn((
                    Match3Cleanup,
                    Match3Entity,
                    Sprite {
                        image: ice_over,
                        custom_size: Some(Vec2::splat(layout.cell_step * 0.98)),
                        ..default()
                    },
                    Transform::from_xyz(world.x, world.y, Z_ICE_TOP_FROST),
                ));
            }

            if cell.fog {
                commands.spawn((
                    Match3Cleanup,
                    Match3Entity,
                    Sprite {
                        image: textures.fog_overlay.clone(),
                        custom_size: Some(Vec2::splat(layout.cell_step * 0.98)),
                        ..default()
                    },
                    Transform::from_xyz(world.x, world.y, Z_CHAIN_OVERLAY + 0.5),
                ));
                continue;
            }

            if cell.crate_layers > 0 {
                let crate_tex = if cell.crate_layers >= 2 {
                    textures.crate_layer2.clone()
                } else {
                    textures.crate_layer1.clone()
                };
                commands.spawn((
                    Match3Cleanup,
                    Match3Entity,
                    BoardTileVisual { pos },
                    Sprite {
                        image: crate_tex,
                        custom_size: Some(tile_size),
                        ..default()
                    },
                    Transform::from_xyz(world.x, world.y, Z_RUNE_SPRITE),
                ));
            } else if cell.relic {
                commands.spawn((
                    Match3Cleanup,
                    Match3Entity,
                    BoardTileVisual { pos },
                    Sprite {
                        image: textures.relic_icon.clone(),
                        custom_size: Some(tile_size),
                        ..default()
                    },
                    Transform::from_xyz(tile_world.x, tile_world.y, Z_RUNE_SPRITE),
                ));
            } else if cell.booster == Booster::BifrostShard {
                let phase = (pos.col as f32 * 0.23 + pos.row as f32 * 0.37).fract();
                commands
                    .spawn((
                        Match3Cleanup,
                        Match3Entity,
                        BoardTileVisual { pos },
                        BoosterPulse,
                        Sprite {
                            image: textures.booster_bifrost.clone(),
                            custom_size: Some(tile_size),
                            ..default()
                        },
                        Transform::from_xyz(tile_world.x, tile_world.y, Z_RUNE_SPRITE),
                    ))
                    .with_children(|parent| {
                        parent.spawn((
                            BoosterShimmer { phase },
                            Sprite {
                                image: vfx.shimmer_band.clone(),
                                color: Color::srgba(1.0, 0.96, 0.80, 0.0),
                                custom_size: Some(tile_size * 0.94),
                                ..default()
                            },
                            Transform::from_xyz(0.0, 0.0, 0.6),
                        ));
                    });
            } else if let Some(rune) = cell.rune {
                if let Some(tex) = textures.runes.get(&rune) {
                    let mut rune_cmd = commands.spawn((
                        Match3Cleanup,
                        Match3Entity,
                        BoardTileVisual { pos },
                        Sprite {
                            image: tex.clone(),
                            custom_size: Some(tile_size),
                            ..default()
                        },
                        Transform::from_xyz(tile_world.x, tile_world.y, Z_RUNE_SPRITE),
                    ));
                    if cell.curse_turns > 0 {
                        let urgent = cell.curse_turns == 1;
                        let badge_size = layout.tile_size * 0.38;
                        let badge_font = (layout.tile_size * 0.28).clamp(11.0, 18.0);
                        let badge_offset = layout.tile_size * 0.28;
                        // Render curse countdown badge at the top-right corner above Chain overlays.
                        let badge_z = Z_CHAIN_OVERLAY - Z_RUNE_SPRITE + 0.3;
                        rune_cmd.with_children(|parent| {
                            parent.spawn((
                                Sprite {
                                    color: if urgent {
                                        Color::srgba(0.92, 0.12, 0.26, 0.56)
                                    } else {
                                        Color::srgba(0.86, 0.14, 0.34, 0.34)
                                    },
                                    custom_size: Some(tile_size * 1.04),
                                    ..default()
                                },
                                Transform::from_xyz(0.0, 0.0, 0.4),
                            ));
                            let mut badge = parent.spawn((
                                Sprite {
                                    color: if urgent {
                                        Color::srgba(0.78, 0.10, 0.18, 0.96)
                                    } else {
                                        Color::srgba(0.06, 0.08, 0.12, 0.92)
                                    },
                                    custom_size: Some(Vec2::splat(badge_size)),
                                    ..default()
                                },
                                Transform::from_xyz(badge_offset, badge_offset, badge_z),
                            ));
                            if urgent {
                                badge.insert(BoosterPulse);
                            }
                            badge.with_children(|b| {
                                b.spawn((
                                    Text2d::new(cell.curse_turns.to_string()),
                                    TextFont {
                                        font_size: badge_font,
                                        ..default()
                                    },
                                    TextColor(Color::srgb(1.0, 0.94, 0.96)),
                                    Transform::from_xyz(0.0, 0.0, 0.05),
                                ));
                            });
                        });
                    }
                }
                if colorblind_mode {
                    if let Some(badge) = textures.colorblind_badges.get(&rune) {
                        commands.spawn((
                            Match3Cleanup,
                            Match3Entity,
                            BoardTileVisual { pos },
                            Sprite {
                                image: badge.clone(),
                                custom_size: Some(tile_size),
                                ..default()
                            },
                            Transform::from_xyz(tile_world.x, tile_world.y, Z_BOOSTER_BADGE + 0.2),
                        ));
                    }
                }
                if let Some(booster_tex) = textures.booster_handle(cell.booster) {
                    let phase = (pos.col as f32 * 0.29 + pos.row as f32 * 0.41).fract();
                    commands
                        .spawn((
                            Match3Cleanup,
                            Match3Entity,
                            BoardTileVisual { pos },
                            BoosterPulse,
                            Sprite {
                                image: booster_tex,
                                custom_size: Some(tile_size),
                                ..default()
                            },
                            Transform::from_xyz(tile_world.x, tile_world.y, Z_BOOSTER_BADGE),
                        ))
                        .with_children(|parent| {
                            parent.spawn((
                                BoosterShimmer { phase },
                                Sprite {
                                    image: vfx.shimmer_band.clone(),
                                    color: Color::srgba(1.0, 0.96, 0.80, 0.0),
                                    custom_size: Some(tile_size * 0.92),
                                    ..default()
                                },
                                Transform::from_xyz(0.0, 0.0, 0.15),
                            ));
                        });
                }
            }

            if cell.chained {
                commands.spawn((
                    Match3Cleanup,
                    Match3Entity,
                    Sprite {
                        image: textures.chain_overlay.clone(),
                        custom_size: Some(tile_size),
                        ..default()
                    },
                    Transform::from_xyz(world.x, world.y, Z_CHAIN_OVERLAY),
                ));
            }
        }
    }

    // Highlight adjacent booster pairs and draw connecting super-combo energy bridges.
    let pairs = session.board.find_booster_combo_pairs();
    let mut combo_cells = HashSet::new();
    for &(a, b) in &pairs {
        combo_cells.insert(a);
        combo_cells.insert(b);
        let wa = cell_to_world(a, layout);
        let wb = cell_to_world(b, layout);
        let mid = wa.lerp(wb, 0.5);
        let delta = wb - wa;
        let len = delta.length().max(1.0);
        let angle = delta.y.atan2(delta.x);
        commands.spawn((
            Match3Cleanup,
            Match3Entity,
            BoosterPulse,
            Sprite {
                color: Color::srgba(1.0, 0.92, 0.44, 0.88),
                custom_size: Some(Vec2::new(len * 0.68, (layout.tile_size * 0.12).max(5.0))),
                ..default()
            },
            Transform::from_xyz(mid.x, mid.y, Z_BOOSTER_BADGE + 0.1)
                .with_rotation(Quat::from_rotation_z(angle)),
        ));
    }
    for pos in combo_cells {
        let w = cell_to_world(pos, layout);
        commands.spawn((
            Match3Cleanup,
            Match3Entity,
            BoosterPulse,
            Sprite {
                color: Color::srgba(1.0, 0.86, 0.34, 0.36),
                custom_size: Some(Vec2::splat(layout.cell_step * 0.96)),
                ..default()
            },
            Transform::from_xyz(w.x, w.y, Z_CELL_BG + 0.7),
        ));
    }

    if let Some(sel) = layout.selected {
        let w = cell_to_world(sel, layout);
        commands.spawn((
            Match3Cleanup,
            Match3Entity,
            SelectionMarker,
            Sprite {
                image: textures.selection_ring.clone(),
                custom_size: Some(Vec2::splat(layout.cell_step)),
                ..default()
            },
            Transform::from_xyz(w.x, w.y, Z_SELECTION_RING),
        ));
    }

    if let Some(cur) = layout.kbd_cursor {
        let w = cell_to_world(cur, layout);
        commands.spawn((
            Match3Cleanup,
            Match3Entity,
            KeyboardCursorMarker,
            Sprite {
                color: Color::srgba(0.42, 0.92, 1.0, 0.28),
                custom_size: Some(Vec2::splat(layout.cell_step * 0.96)),
                ..default()
            },
            Transform::from_xyz(w.x, w.y, Z_SELECTION_RING - 0.1),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rebuild_board_now(
    commands: &mut Commands,
    session: &wyrdstone_core::LevelSession,
    textures: &RuneTextures,
    vfx: &VfxTextures,
    window: &Window,
    safe: SafeAreaInsets,
    input_state: &mut Match3InputState,
    sprites: &Query<Entity, With<Match3Entity>>,
    fall_starts: Option<&HashMap<CellPos, i32>>,
    colorblind_mode: bool,
) {
    for e in sprites {
        commands.entity(e).try_despawn_recursive();
    }
    // Hover and drag overlays are not Match3Entity (the pointer handler owns their lifecycle, so a
    // rebuild never double-despawns them): forget their cells so the handler redraws them.
    input_state.hover_cell = None;
    input_state.drag_highlight_cell = None;
    input_state.overlays_stale = true;
    compute_board_layout(
        window.width(),
        window.height(),
        session.board.cols(),
        session.board.rows(),
        safe,
        input_state,
    );
    spawn_board_sprites(
        commands,
        session,
        textures,
        vfx,
        input_state,
        fall_starts,
        colorblind_mode,
    );
}

fn spawn_invalid_cell_flash(commands: &mut Commands, pos: CellPos, layout: &Match3InputState) {
    let w = cell_to_world(pos, layout);
    commands.spawn((
        Match3Cleanup,
        BlastBeam {
            elapsed: 0.0,
            lifetime: 0.28,
            rotation_speed: 0.0,
            start_scale: 1.0,
            end_scale: 1.12,
        },
        Sprite {
            color: Color::srgba(0.95, 0.22, 0.26, 0.62),
            custom_size: Some(Vec2::splat(layout.cell_step * 0.94)),
            ..default()
        },
        Transform::from_xyz(w.x, w.y, Z_SELECTION_RING + 0.3),
    ));
}

fn update_selection_marker(
    commands: &mut Commands,
    textures: &RuneTextures,
    layout: &Match3InputState,
    markers: &Query<Entity, With<SelectionMarker>>,
) {
    for e in markers {
        commands.entity(e).try_despawn();
    }
    if let Some(sel) = layout.selected {
        let w = cell_to_world(sel, layout);
        commands.spawn((
            Match3Cleanup,
            Match3Entity,
            SelectionMarker,
            Sprite {
                image: textures.selection_ring.clone(),
                custom_size: Some(Vec2::splat(layout.cell_step)),
                ..default()
            },
            Transform::from_xyz(w.x, w.y, Z_SELECTION_RING),
        ));
    }
}

fn update_kbd_cursor_marker(
    commands: &mut Commands,
    layout: &Match3InputState,
    markers: &Query<Entity, With<KeyboardCursorMarker>>,
) {
    for e in markers {
        commands.entity(e).try_despawn();
    }
    if let Some(cur) = layout.kbd_cursor {
        let w = cell_to_world(cur, layout);
        commands.spawn((
            Match3Cleanup,
            Match3Entity,
            KeyboardCursorMarker,
            Sprite {
                color: Color::srgba(0.42, 0.92, 1.0, 0.28),
                custom_size: Some(Vec2::splat(layout.cell_step * 0.96)),
                ..default()
            },
            Transform::from_xyz(w.x, w.y, Z_SELECTION_RING - 0.1),
        ));
    }
}

/// Why a targeted tool turn did not start.
enum ToolStartError {
    /// The target is not valid for this tool: nothing was consumed.
    Invalid,
    /// The target is valid but the inventory holds no charge of the tool.
    NoStock,
}

/// Previews the tool on `cell`, consumes one charge from the inventory, then starts the turn.
fn start_tool_turn(
    ctx: &mut GameContext,
    tool: ActiveTool,
    cell: CellPos,
) -> Result<(Turn, ClearPreview), ToolStartError> {
    let valid = ctx
        .active_session
        .as_ref()
        .filter(|s| s.outcome == LevelOutcome::InProgress)
        .and_then(|s| s.board.prepare_tool_step(tool, cell))
        .is_some();
    if !valid {
        return Err(ToolStartError::Invalid);
    }
    if !ctx.city.tools.consume(tool) {
        return Err(ToolStartError::NoStock);
    }
    match ctx
        .active_session
        .as_mut()
        .map(|session| session.begin_tool(tool, cell))
    {
        Some(Ok((turn, TurnStep::ClearPending(preview)))) => Ok((turn, preview)),
        _ => Err(ToolStartError::Invalid),
    }
}

fn execute_undo(
    commands: &mut Commands,
    ctx: &mut GameContext,
    sound_bank: &SoundBank,
    input_state: &mut Match3InputState,
) {
    if !input_state.can_undo(ctx) {
        return;
    }
    if let Some(snap) = input_state.undo_snapshot.take() {
        let mut session = snap.session;
        session.time_left_secs = ctx.active_session.as_ref().and_then(|s| s.time_left_secs);
        ctx.active_session = Some(session);
        ctx.city.stats.total_runes_cleared = snap.total_runes_cleared;
        ctx.city.stats.best_combo = snap.best_combo;
        ctx.armed_tool = None;
        input_state.undo_used = true;
        input_state.selected = None;
        input_state.clear_hint();
        input_state.boss_hit_flash_secs = 0.0;
        input_state.dirty_board = true;
        input_state.dirty_hud = true;
        play_sfx(commands, sound_bank, SfxKind::Swap);
    }
}

fn execute_loki_shuffle(
    commands: &mut Commands,
    ctx: &mut GameContext,
    vfx: &VfxTextures,
    sound_bank: &SoundBank,
    input_state: &mut Match3InputState,
) {
    let can_shuffle = ctx
        .active_session
        .as_ref()
        .is_some_and(|s| s.outcome == LevelOutcome::InProgress);
    if !can_shuffle {
        return;
    }
    if ctx.city.tools.consume(ActiveTool::LokiShuffle) {
        let (cols, rows) = ctx
            .active_session
            .as_ref()
            .map(|s| (s.board.cols(), s.board.rows()))
            .unwrap_or((8, 8));
        {
            let ctx_ref = &mut *ctx;
            if let Some(session) = ctx_ref.active_session.as_mut() {
                session.loki_shuffle(&ctx_ref.data.balance, &mut ctx_ref.rng);
            }
        }
        ctx.armed_tool = None;
        ctx.persist();
        input_state.undo_snapshot = None;
        input_state.clear_hint();
        play_sfx(commands, sound_bank, SfxKind::ToolBlast);
        anim::spawn_loki_vfx(commands, vfx, cols, rows, input_state);
        input_state.shake_secs = SHAKE_DURATION_SECS * 0.7;
        input_state.dirty_board = true;
        input_state.dirty_hud = true;
    }
}

fn execute_patron_fury(
    commands: &mut Commands,
    ctx: &mut GameContext,
    vfx: &VfxTextures,
    sound_bank: &SoundBank,
    input_state: &mut Match3InputState,
) {
    let Some((can_fire, cols, rows)) = ctx
        .active_session
        .as_ref()
        .map(|s| (s.can_trigger_fury(), s.board.cols(), s.board.rows()))
    else {
        return;
    };
    if !can_fire || !input_state.is_idle() {
        if input_state.is_idle() {
            play_sfx(commands, sound_bank, SfxKind::Invalid);
        }
        return;
    }
    let ctx_ref = ctx;
    let session_tuning = ctx_ref.data.balance.session;
    let Some(outcome) = ctx_ref
        .active_session
        .as_mut()
        .and_then(|session| session.trigger_fury(&session_tuning, &mut ctx_ref.rng))
    else {
        return;
    };
    ctx_ref.roll_daily_bounties(crate::state::today_day_index());
    ctx_ref
        .city
        .daily_bounties
        .record_progress(DailyBountyKind::TriggerFury, 1);
    let s = &mut *ctx_ref;
    s.city.record_endless_decree_progress(
        &s.data.quests,
        wyrdstone_core::EndlessDecreeKind::TriggerBoostersOrFury,
        1,
    );
    // Someone who has cast Fury needs no tip about its button.
    s.city.seen_fury_tip = true;
    input_state.undo_snapshot = None;
    input_state.clear_hint();
    play_sfx(commands, sound_bank, SfxKind::FuryUnleash);
    anim::spawn_patron_fury_vfx(
        commands,
        vfx,
        outcome.patron,
        &outcome.vfx_targets,
        cols,
        rows,
        input_state,
    );
    input_state.shake_secs = SHAKE_DURATION_SECS;
    input_state.dirty_hud = true;
    if let Some((turn, TurnStep::ClearPending(preview))) = outcome.turn {
        let cleared_set: HashSet<CellPos> = preview.prepared.cells.iter().copied().collect();
        let clear_dur = ctx_ref.anim_duration(ctx_ref.data.balance.clear_anim_seconds);
        input_state.selected = None;
        input_state.phase = BoardAnimPhase::Clearing {
            turn,
            preview,
            cleared_set,
            elapsed: 0.0,
            duration: clear_dur,
            particles_spawned: false,
        };
    } else {
        // Loki (2 boosters) or Odin (+2 moves & bomb): refresh board immediately.
        if ctx_ref.active_session.as_mut().is_some_and(|s| {
            let triggered = s.just_triggered_overdrive;
            s.just_triggered_overdrive = false;
            triggered
        }) {
            anim::spawn_floating_score(
                commands,
                &[CellPos::new(cols / 2, rows / 2)],
                ctx_ref.data.i18n.t("match3.callout.overdrive").to_string(),
                COLOR_ACCENT_GOLD,
                34.0,
                input_state,
            );
        }
        input_state.dirty_board = true;
    }
}

/// Swap to suggest on the running board. Trials are puzzles, so they only get a legal swap and
/// never the one that helps most.
fn suggested_swap(ctx: &GameContext) -> Option<(CellPos, CellPos)> {
    let session = ctx.active_session.as_ref()?;
    if session.is_trial {
        session.board.find_best_hint_move()
    } else {
        session.best_hint_move(&ctx.data.balance)
    }
}

fn request_board_hint(ctx: &GameContext, input_state: &mut Match3InputState) -> bool {
    input_state.clear_hint();
    input_state.idle_secs = HINT_IDLE_SECS;
    input_state.hint_checked = true;
    input_state.hint_pair = suggested_swap(ctx);
    input_state.hint_pair.is_some()
}

/// Handles HUD button interactions and keyboard shortcuts (`1-6`, `Space`/`F`, `H`, `Backspace` Undo, Arrows+`Enter`, `Escape`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn handle_match3_hud_buttons(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut ctx: ResMut<GameContext>,
    textures: Res<RuneTextures>,
    vfx: Res<VfxTextures>,
    (mut sound_bank, mut haptics): (ResMut<SoundBank>, EventWriter<HapticEvent>),
    mut bgm_sinks: Query<&mut AudioSink, With<BgmTrack>>,
    mut scroll_mem: ResMut<UiScrollMemory>,
    mut input_state: ResMut<Match3InputState>,
    mut next_state: ResMut<NextState<AppState>>,
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))] mut windows: Query<
        &mut Window,
        With<PrimaryWindow>,
    >,
    selection_markers: Query<Entity, With<SelectionMarker>>,
    kbd_markers: Query<Entity, With<KeyboardCursorMarker>>,
    mut tooltip_q: Query<(&mut Text, &mut Node), With<Match3TooltipText>>,
    (touches, mut press_arm, mut prev_hover_tip): (
        Res<Touches>,
        Local<crate::scroll::PressArm>,
        Local<Option<String>>,
    ),
    (buttons, all_buttons): (
        Query<(Entity, &Interaction, &Match3UiAction), Changed<Interaction>>,
        Query<(&Interaction, &Match3UiAction)>,
    ),
) {
    // Allow players to fast-forward the Valhalla Bonus or Defeat beat with Space/Enter/Escape.
    if matches!(
        input_state.phase,
        BoardAnimPhase::VictoryCelebration { .. } | BoardAnimPhase::DefeatBeat { .. }
    ) {
        if keys.just_pressed(KeyCode::Space)
            || keys.just_pressed(KeyCode::Enter)
            || keys.just_pressed(KeyCode::Escape)
        {
            input_state.skip_valhalla = true;
        }
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        if ctx.active_modal == ActiveModal::Help {
            ctx.active_modal = ActiveModal::None;
            input_state.confirm_restart = false;
            scroll_mem.modal_offset_y = 0.0;
            input_state.dirty_hud = true;
            return;
        }
        if input_state.active_drawer != Match3Drawer::None {
            input_state.active_drawer = Match3Drawer::None;
            input_state.confirm_retreat = false;
            input_state.confirm_loki_shuffle = false;
            input_state.dirty_hud = true;
            return;
        }
        if ctx.armed_tool.is_some()
            || input_state.confirm_retreat
            || input_state.confirm_loki_shuffle
        {
            ctx.armed_tool = None;
            input_state.confirm_retreat = false;
            input_state.confirm_loki_shuffle = false;
            input_state.overlays_stale = true;
            input_state.dirty_hud = true;
            return;
        }
        ctx.active_modal = ActiveModal::Help;
        ctx.armed_tool = None;
        input_state.overlays_stale = true;
        scroll_mem.modal_offset_y = 0.0;
        input_state.dirty_hud = true;
        return;
    }

    if keys.just_pressed(KeyCode::Backspace)
        && input_state.is_idle()
        && ctx.active_modal != ActiveModal::Help
    {
        if input_state.confirm_retreat || input_state.confirm_loki_shuffle {
            input_state.confirm_retreat = false;
            input_state.confirm_loki_shuffle = false;
            input_state.dirty_hud = true;
        }
        execute_undo(&mut commands, &mut ctx, &sound_bank, &mut input_state);
        return;
    }

    // Keyboard grid navigation (Arrow keys + Enter) for full accessibility.
    if input_state.is_idle() && ctx.active_modal != ActiveModal::Help {
        let arrow_delta = if keys.just_pressed(KeyCode::ArrowUp) {
            Some((0i32, -1i32))
        } else if keys.just_pressed(KeyCode::ArrowDown) {
            Some((0, 1))
        } else if keys.just_pressed(KeyCode::ArrowLeft) {
            Some((-1, 0))
        } else if keys.just_pressed(KeyCode::ArrowRight) {
            Some((1, 0))
        } else {
            None
        };
        if let (Some((dc, dr)), Some(session)) = (arrow_delta, &ctx.active_session) {
            let cols = session.board.cols();
            let rows = session.board.rows();
            let start = input_state.kbd_cursor.unwrap_or_else(|| {
                let mut best = CellPos::new(cols / 2, rows / 2);
                if session.board.get(best).map(|c| c.blocked).unwrap_or(true) {
                    for r in 0..rows {
                        for c in 0..cols {
                            let p = CellPos::new(c, r);
                            if session
                                .board
                                .get(p)
                                .map(|cell| !cell.blocked)
                                .unwrap_or(false)
                            {
                                best = p;
                                break;
                            }
                        }
                    }
                }
                best
            });
            let mut nc = start.col as i32 + dc;
            let mut nr = start.row as i32 + dr;
            let mut landed = start;
            while nc >= 0 && nc < cols as i32 && nr >= 0 && nr < rows as i32 {
                let candidate = CellPos::new(nc as usize, nr as usize);
                if session.board.get(candidate).is_some_and(|c| !c.blocked) {
                    landed = candidate;
                    break;
                }
                nc += dc;
                nr += dr;
            }
            input_state.kbd_cursor = Some(landed);
            input_state.last_input_was_kbd = true;
            update_kbd_cursor_marker(&mut commands, &input_state, &kbd_markers);
            return;
        }
        if keys.just_pressed(KeyCode::Enter) {
            if let Some(cell) = input_state.kbd_cursor {
                if let Some(tool) = ctx.armed_tool {
                    match start_tool_turn(&mut ctx, tool, cell) {
                        Ok((turn, preview)) => {
                            let (cols, rows) = ctx
                                .active_session
                                .as_ref()
                                .map(|s| (s.board.cols(), s.board.rows()))
                                .unwrap_or((8, 8));
                            ctx.armed_tool = None;
                            ctx.persist();
                            input_state.undo_snapshot = None;
                            input_state.clear_hint();
                            play_sfx(&mut commands, &sound_bank, SfxKind::ToolBlast);
                            anim::spawn_tool_vfx(
                                &mut commands,
                                &vfx,
                                tool,
                                cell,
                                &preview.prepared.cells,
                                cols,
                                rows,
                                &input_state,
                            );
                            let clear_dur = ctx.anim_duration(ctx.data.balance.clear_anim_seconds);
                            let cleared_set: HashSet<CellPos> =
                                preview.prepared.cells.iter().copied().collect();
                            input_state.selected = None;
                            input_state.shake_secs = SHAKE_DURATION_SECS;
                            input_state.dirty_hud = true;
                            haptics.send(HapticEvent(HapticKind::BoosterBlast));
                            input_state.phase = BoardAnimPhase::Clearing {
                                turn,
                                preview,
                                cleared_set,
                                elapsed: 0.0,
                                duration: clear_dur,
                                particles_spawned: false,
                            };
                        }
                        Err(ToolStartError::NoStock) => {}
                        Err(ToolStartError::Invalid) => {
                            spawn_invalid_cell_flash(&mut commands, cell, &input_state);
                            play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                            haptics.send(HapticEvent(HapticKind::Error));
                        }
                    }
                    return;
                }
                if let Some(prev) = input_state.selected {
                    if prev == cell {
                        input_state.selected = None;
                        update_selection_marker(
                            &mut commands,
                            &textures,
                            &input_state,
                            &selection_markers,
                        );
                    } else if prev.is_adjacent(cell) {
                        if start_swap_animation(prev, cell, &ctx, &mut input_state) {
                            update_selection_marker(
                                &mut commands,
                                &textures,
                                &input_state,
                                &selection_markers,
                            );
                            play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                            haptics.send(HapticEvent(HapticKind::LightTap));
                        } else {
                            update_selection_marker(
                                &mut commands,
                                &textures,
                                &input_state,
                                &selection_markers,
                            );
                            spawn_invalid_cell_flash(&mut commands, prev, &input_state);
                            spawn_invalid_cell_flash(&mut commands, cell, &input_state);
                            play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                            haptics.send(HapticEvent(HapticKind::Error));
                        }
                    } else {
                        input_state.selected = Some(cell);
                        update_selection_marker(
                            &mut commands,
                            &textures,
                            &input_state,
                            &selection_markers,
                        );
                    }
                } else {
                    input_state.selected = Some(cell);
                    update_selection_marker(
                        &mut commands,
                        &textures,
                        &input_state,
                        &selection_markers,
                    );
                }
                return;
            }
        }
    }

    if keys.just_pressed(KeyCode::KeyH)
        && input_state.is_idle()
        && ctx.active_modal != ActiveModal::Help
    {
        let _ = request_board_hint(&ctx, &mut input_state);
        return;
    }

    if (keys.just_pressed(KeyCode::Space) || keys.just_pressed(KeyCode::KeyF))
        && input_state.is_idle()
        && ctx.active_modal != ActiveModal::Help
        && !ctx.active_session.as_ref().is_some_and(|s| s.is_trial)
    {
        if input_state.confirm_retreat || input_state.confirm_loki_shuffle {
            input_state.confirm_retreat = false;
            input_state.confirm_loki_shuffle = false;
            input_state.dirty_hud = true;
        }
        execute_patron_fury(&mut commands, &mut ctx, &vfx, &sound_bank, &mut input_state);
        if matches!(input_state.phase, BoardAnimPhase::Clearing { .. }) {
            haptics.send(HapticEvent(HapticKind::BoosterBlast));
        }
        return;
    }

    let key_tools = [
        (KeyCode::Digit1, ActiveTool::Mjolnir),
        (KeyCode::Digit2, ActiveTool::SurtrEmber),
        (KeyCode::Digit3, ActiveTool::ThorBolt),
        (KeyCode::Digit4, ActiveTool::BifrostPrism),
        (KeyCode::Digit5, ActiveTool::DrakkarCharge),
        (KeyCode::Digit6, ActiveTool::LokiShuffle),
    ];
    for (kc, tool) in key_tools {
        if keys.just_pressed(kc)
            && input_state.is_idle()
            && ctx.active_modal != ActiveModal::Help
            && !ctx.active_session.as_ref().is_some_and(|s| s.is_trial)
        {
            if ctx.city.tools.count(tool) > 0 {
                input_state.confirm_retreat = false;
                if tool == ActiveTool::LokiShuffle {
                    if input_state.confirm_loki_shuffle {
                        input_state.confirm_loki_shuffle = false;
                        execute_loki_shuffle(
                            &mut commands,
                            &mut ctx,
                            &vfx,
                            &sound_bank,
                            &mut input_state,
                        );
                    } else {
                        ctx.armed_tool = None;
                        input_state.confirm_loki_shuffle = true;
                        input_state.overlays_stale = true;
                        play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                        input_state.dirty_hud = true;
                    }
                } else {
                    input_state.confirm_loki_shuffle = false;
                    ctx.armed_tool = if ctx.armed_tool == Some(tool) {
                        None
                    } else {
                        Some(tool)
                    };
                    input_state.selected = None;
                    input_state.overlays_stale = true;
                    input_state.dirty_hud = true;
                }
            } else {
                play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
            }
            return;
        }
    }

    let help_open = ctx.active_modal == ActiveModal::Help;

    // Live in-place tooltip scan over full button state so moving across adjacent buttons never flickers.
    if !help_open && ctx.armed_tool.is_none() && !input_state.confirm_loki_shuffle {
        let current_hover_tip = all_buttons.iter().find_map(|(interaction, action)| {
            if *interaction != Interaction::Hovered {
                return None;
            }
            match *action {
                Match3UiAction::SelectTool(tool) => {
                    Some(ctx.data.i18n.t(tool_hint_key(tool)).to_string())
                }
                Match3UiAction::TriggerFury => ctx.active_session.as_ref().map(|s| {
                    format_patron_desc(&ctx.data.i18n, s.patron, &ctx.data.balance.session)
                }),
                _ => None,
            }
        });
        if current_hover_tip != *prev_hover_tip {
            *prev_hover_tip = current_hover_tip.clone();
            if let Some(txt) = current_hover_tip {
                for (mut t, mut node) in &mut tooltip_q {
                    t.0 = txt.clone();
                    node.display = Display::Flex;
                }
            } else if input_state.drag_highlight_cell.is_none() {
                for (mut t, mut node) in &mut tooltip_q {
                    t.0.clear();
                    node.display = Display::None;
                }
            }
        }
    } else if prev_hover_tip.is_some() {
        *prev_hover_tip = None;
    }

    // Actions fire on release so a touch that starts a scroll in Help never triggers a HUD button.
    let tapped = press_arm.completed_taps(
        buttons.iter().map(|(entity, i, _)| (entity, *i)),
        &touches,
        &scroll_mem,
    );
    for (entity, _, action) in &buttons {
        if !tapped.contains(&entity) {
            continue;
        }
        if help_open
            && matches!(
                action,
                Match3UiAction::Retreat
                    | Match3UiAction::Undo
                    | Match3UiAction::RequestHint
                    | Match3UiAction::SelectTool(_)
                    | Match3UiAction::CancelTool
                    | Match3UiAction::TriggerFury
            )
        {
            continue;
        }
        match *action {
            Match3UiAction::Retreat => {
                if matches!(input_state.phase, BoardAnimPhase::VictoryCelebration { .. }) {
                    continue;
                }
                if !input_state.confirm_retreat {
                    input_state.confirm_retreat = true;
                    input_state.confirm_loki_shuffle = false;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    input_state.dirty_hud = true;
                    continue;
                }
                if ctx
                    .active_session
                    .as_mut()
                    .is_some_and(|s| s.bank_weekly_run())
                {
                    anim::finalize_level_transition(
                        &mut commands,
                        &mut ctx,
                        &sound_bank,
                        &mut input_state,
                        &mut next_state,
                    );
                    return;
                }
                let origin = if ctx.voyage_result_realm().is_some() {
                    AppState::Voyage
                } else {
                    AppState::FjordCity
                };
                if let Some((rewards, glory)) = ctx.abandon_active_session() {
                    ctx.celebration_message = Some(forfeit_text(&ctx.data.i18n, rewards, glory));
                    ctx.celebration_timer_secs = FORFEIT_NOTICE_SECS;
                }
                ctx.active_modal = ActiveModal::None;
                scroll_mem.modal_offset_y = 0.0;
                next_state.set(origin);
                return;
            }
            Match3UiAction::Undo => {
                input_state.confirm_retreat = false;
                input_state.confirm_loki_shuffle = false;
                input_state.active_drawer = Match3Drawer::None;
                execute_undo(&mut commands, &mut ctx, &sound_bank, &mut input_state);
            }
            Match3UiAction::RequestHint => {
                if !input_state.is_idle() {
                    continue;
                }
                input_state.confirm_retreat = false;
                input_state.confirm_loki_shuffle = false;
                input_state.active_drawer = Match3Drawer::None;
                let found = request_board_hint(&ctx, &mut input_state);
                play_sfx(
                    &mut commands,
                    &sound_bank,
                    if found {
                        SfxKind::Swap
                    } else {
                        SfxKind::Invalid
                    },
                );
                if found {
                    haptics.send(HapticEvent(HapticKind::LightTap));
                }
                input_state.dirty_hud = true;
            }
            Match3UiAction::ToggleHelp => {
                input_state.confirm_retreat = false;
                input_state.confirm_loki_shuffle = false;
                input_state.confirm_restart = false;
                input_state.active_drawer = Match3Drawer::None;
                ctx.toggle_modal(ActiveModal::Help);
                if ctx.active_modal == ActiveModal::Help {
                    ctx.armed_tool = None;
                    input_state.touch_tool_cell = None;
                    input_state.overlays_stale = true;
                }
                scroll_mem.modal_offset_y = 0.0;
                input_state.dirty_hud = true;
            }
            Match3UiAction::ToggleDrawer(drawer) => {
                input_state.confirm_retreat = false;
                input_state.confirm_loki_shuffle = false;
                scroll_mem.modal_offset_y = 0.0;
                input_state.active_drawer = if input_state.active_drawer == drawer {
                    Match3Drawer::None
                } else {
                    drawer
                };
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                input_state.dirty_hud = true;
            }
            Match3UiAction::CloseDrawer => {
                if input_state.active_drawer != Match3Drawer::None {
                    input_state.active_drawer = Match3Drawer::None;
                    input_state.confirm_retreat = false;
                    input_state.confirm_loki_shuffle = false;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    input_state.dirty_hud = true;
                }
            }
            #[cfg(not(target_os = "android"))]
            Match3UiAction::ToggleFullscreen => {
                #[cfg(target_arch = "wasm32")]
                {
                    crate::platform::toggle_web_fullscreen();
                    input_state.last_fullscreen = crate::platform::is_web_fullscreen();
                }
                #[cfg(not(target_arch = "wasm32"))]
                if let Ok(mut win) = windows.get_single_mut() {
                    let next_mode = match win.mode {
                        WindowMode::Windowed => {
                            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                        }
                        _ => WindowMode::Windowed,
                    };
                    input_state.last_fullscreen = !matches!(next_mode, WindowMode::Windowed);
                    win.mode = next_mode;
                }
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                input_state.dirty_hud = true;
            }
            #[cfg(target_arch = "wasm32")]
            Match3UiAction::EnterFullscreen(ori) => {
                crate::platform::enter_web_fullscreen(ori);
                input_state.last_fullscreen = crate::platform::is_web_fullscreen();
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                input_state.dirty_hud = true;
            }
            Match3UiAction::ToggleAudio => {
                toggle_mute(&mut ctx, &mut sound_bank, &mut bgm_sinks);
                input_state.dirty_hud = true;
            }
            Match3UiAction::CycleBgmVolume => {
                cycle_bgm_volume(&mut ctx, &mut sound_bank, &mut bgm_sinks);
                input_state.dirty_hud = true;
            }
            Match3UiAction::CycleSfxVolume => {
                cycle_sfx_volume(&mut ctx, &mut sound_bank);
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                input_state.dirty_hud = true;
            }
            Match3UiAction::ToggleColorblind => {
                ctx.colorblind_mode = !ctx.colorblind_mode;
                ctx.persist();
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                input_state.dirty_board = true;
                input_state.dirty_hud = true;
            }
            Match3UiAction::ToggleFastAnim => {
                ctx.fast_animations = !ctx.fast_animations;
                ctx.persist();
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                input_state.dirty_hud = true;
            }
            Match3UiAction::ToggleReducedMotion => {
                ctx.reduced_motion = !ctx.reduced_motion;
                input_state.reduced_motion = ctx.reduced_motion;
                ctx.persist();
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                input_state.dirty_hud = true;
            }
            Match3UiAction::RestartBoard => {
                // A won board is not recorded yet during the celebration.
                if matches!(input_state.phase, BoardAnimPhase::VictoryCelebration { .. }) {
                    continue;
                }
                let is_trial_now = ctx.active_session.as_ref().is_some_and(|s| s.is_trial);
                if !is_trial_now && !input_state.confirm_restart {
                    input_state.confirm_restart = true;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    input_state.dirty_hud = true;
                    continue;
                }
                input_state.confirm_restart = false;
                if ctx.active_level_id.is_some() {
                    let res = ctx.restart_board();
                    if let Ok(Some(receipt)) = res {
                        anim::spawn_board_toast(
                            &mut commands,
                            banked_toast_text(&ctx.data.i18n, &receipt),
                            &input_state,
                        );
                    }
                    if let Err(err_key) = res {
                        // The toast is drawn on the board, under the pause menu.
                        ctx.active_modal = ActiveModal::None;
                        anim::spawn_board_toast(
                            &mut commands,
                            ctx.data.i18n.t(err_key).to_string(),
                            &input_state,
                        );
                        input_state.dirty_hud = true;
                    }
                    if res.is_ok() {
                        *input_state = Match3InputState {
                            reduced_motion: ctx.reduced_motion,
                            hud_mode: input_state.hud_mode,
                            window_width: input_state.window_width,
                            board_width: input_state.board_width,
                            side_rail_width_px: input_state.side_rail_width_px,
                            last_fullscreen: input_state.last_fullscreen,
                            measured_top_hud_px: input_state.measured_top_hud_px,
                            measured_bottom_hud_px: input_state.measured_bottom_hud_px,
                            dirty_static_board: true,
                            dirty_board: true,
                            dirty_hud: true,
                            ..default()
                        };
                        ctx.active_modal = ActiveModal::None;
                        scroll_mem.modal_offset_y = 0.0;
                        scroll_mem.left_rail_offset_y = 0.0;
                        scroll_mem.right_rail_offset_y = 0.0;
                        play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    } else {
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        haptics.send(HapticEvent(HapticKind::Error));
                        input_state.dirty_hud = true;
                    }
                }
            }
            Match3UiAction::TriggerFury => {
                input_state.confirm_retreat = false;
                input_state.confirm_loki_shuffle = false;
                input_state.active_drawer = Match3Drawer::None;
                let ready = ctx
                    .active_session
                    .as_ref()
                    .map(|s| s.can_trigger_fury())
                    .unwrap_or(false);
                if !ready {
                    if let Some(patron) = ctx.active_session.as_ref().map(|s| s.patron) {
                        let txt =
                            format_patron_desc(&ctx.data.i18n, patron, &ctx.data.balance.session);
                        for (mut t, mut node) in &mut tooltip_q {
                            t.0 = txt.clone();
                            node.display = Display::Flex;
                        }
                    }
                    haptics.send(HapticEvent(HapticKind::Error));
                }
                execute_patron_fury(&mut commands, &mut ctx, &vfx, &sound_bank, &mut input_state);
                if ready {
                    haptics.send(HapticEvent(HapticKind::BoosterBlast));
                }
            }
            Match3UiAction::SelectTool(tool) => {
                if !input_state.is_idle() {
                    continue;
                }
                if ctx.city.tools.count(tool) == 0 {
                    let txt = ctx.data.i18n.t(tool_hint_key(tool)).to_string();
                    for (mut t, mut node) in &mut tooltip_q {
                        t.0 = txt.clone();
                        node.display = Display::Flex;
                    }
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    haptics.send(HapticEvent(HapticKind::Error));
                    continue;
                }
                input_state.confirm_retreat = false;
                if tool == ActiveTool::LokiShuffle {
                    if input_state.confirm_loki_shuffle {
                        input_state.confirm_loki_shuffle = false;
                        input_state.active_drawer = Match3Drawer::None;
                        execute_loki_shuffle(
                            &mut commands,
                            &mut ctx,
                            &vfx,
                            &sound_bank,
                            &mut input_state,
                        );
                        haptics.send(HapticEvent(HapticKind::BoosterBlast));
                    } else {
                        ctx.armed_tool = None;
                        input_state.confirm_loki_shuffle = true;
                        input_state.overlays_stale = true;
                        play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                        input_state.dirty_hud = true;
                    }
                } else if ctx.armed_tool == Some(tool) {
                    input_state.confirm_loki_shuffle = false;
                    ctx.armed_tool = None;
                    input_state.active_drawer = Match3Drawer::None;
                    input_state.overlays_stale = true;
                    input_state.dirty_hud = true;
                } else {
                    input_state.confirm_loki_shuffle = false;
                    ctx.armed_tool = Some(tool);
                    input_state.active_drawer = Match3Drawer::None;
                    input_state.selected = None;
                    input_state.overlays_stale = true;
                    input_state.dirty_hud = true;
                }
            }
            Match3UiAction::CancelTool => {
                ctx.armed_tool = None;
                input_state.confirm_loki_shuffle = false;
                input_state.overlays_stale = true;
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                input_state.dirty_hud = true;
            }
        }
    }
}

type TooltipTextQuery<'w, 's> =
    Query<'w, 's, (&'static mut Text, &'static mut Node), With<Match3TooltipText>>;

type HudBlockerQueries<'w, 's> = (
    Query<'w, 's, &'static Interaction, (Changed<Interaction>, With<Button>)>,
    Query<'w, 's, &'static Interaction, (With<Match3HudBar>, Without<Button>)>,
    TooltipTextQuery<'w, 's>,
);

/// Handles both desktop mouse (click + drag) and Android touch (tap + swipe) when the board is idle.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn handle_board_pointer_input(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera_q: Query<(&Camera, &GlobalTransform)>,
    mut ctx: ResMut<GameContext>,
    textures: Res<RuneTextures>,
    vfx: Res<VfxTextures>,
    (sound_bank, mut haptics): (Res<SoundBank>, EventWriter<HapticEvent>),
    mut input_state: ResMut<Match3InputState>,
    hover_overlays: Query<Entity, With<ToolHoverOverlay>>,
    drag_highlights: Query<Entity, With<DragTargetHighlight>>,
    selection_markers: Query<Entity, With<SelectionMarker>>,
    kbd_markers: Query<Entity, With<KeyboardCursorMarker>>,
    (ui_buttons, hud_bars, mut tooltip_q): HudBlockerQueries,
) {
    if matches!(
        input_state.phase,
        BoardAnimPhase::VictoryCelebration { .. } | BoardAnimPhase::DefeatBeat { .. }
    ) {
        if (mouse.just_pressed(MouseButton::Left) || touches.iter_just_pressed().next().is_some())
            && !ui_buttons.iter().any(|i| *i == Interaction::Pressed)
            && !hud_bars.iter().any(|i| *i == Interaction::Pressed)
        {
            input_state.skip_valhalla = true;
        }
        return;
    }
    if !input_state.is_idle()
        || ctx.active_modal == ActiveModal::Help
        || input_state.active_drawer != Match3Drawer::None
    {
        for e in &hover_overlays {
            commands.entity(e).try_despawn();
        }
        for e in &drag_highlights {
            commands.entity(e).try_despawn();
        }
        input_state.hover_cell = None;
        input_state.drag_highlight_cell = None;
        input_state.overlays_stale = false;

        // Buffer an upcoming swipe during late Falling / SwapRevert frames so rapid chaining never drops input.
        if ctx.active_modal != ActiveModal::Help
            && input_state.active_drawer == Match3Drawer::None
            && ctx.armed_tool.is_none()
            && matches!(
                input_state.phase,
                BoardAnimPhase::Falling { .. } | BoardAnimPhase::SwapRevert { .. }
            )
            && !ui_buttons.iter().any(|i| *i == Interaction::Pressed)
            && !hud_bars.iter().any(|i| *i == Interaction::Pressed)
        {
            if let (Ok(window), Ok((camera, cam_transform)), Some(session)) = (
                windows.get_single(),
                camera_q.get_single(),
                &ctx.active_session,
            ) {
                let (cols, rows) = (session.board.cols(), session.board.rows());
                let swipe_threshold = ctx
                    .data
                    .balance
                    .swipe_threshold_px
                    .max(input_state.cell_step * 0.36);
                let mut buf_press: Option<Vec2> = None;
                let mut buf_curr: Option<Vec2> = None;
                let mut buf_rel = false;
                if let Some(touch) = touches.iter_just_pressed().next() {
                    input_state.active_touch_id = Some(touch.id());
                    buf_press = Some(touch.position());
                } else if let Some(tid) = input_state.active_touch_id {
                    if let Some(touch) = touches.get_pressed(tid) {
                        buf_curr = Some(touch.position());
                    } else {
                        input_state.active_touch_id = None;
                        buf_rel = true;
                    }
                }
                if buf_press.is_none() && input_state.active_touch_id.is_none() {
                    if mouse.just_pressed(MouseButton::Left) {
                        buf_press = window.cursor_position();
                    } else if mouse.pressed(MouseButton::Left) {
                        buf_curr = window.cursor_position();
                    } else if mouse.just_released(MouseButton::Left) {
                        buf_rel = true;
                    }
                }
                if let Some(sp) = buf_press {
                    if let Ok(wp) = camera.viewport_to_world_2d(cam_transform, sp) {
                        if let Some(cell) = world_to_cell(wp, cols, rows, &input_state) {
                            input_state.drag_origin_cell = Some(cell);
                            input_state.drag_origin_screen = Some(sp);
                        }
                    }
                } else if let (Some(curr), Some(origin_cell), Some(origin_screen)) = (
                    buf_curr,
                    input_state.drag_origin_cell,
                    input_state.drag_origin_screen,
                ) {
                    let delta = curr - origin_screen;
                    if delta.length() >= swipe_threshold {
                        let nb = if delta.x.abs() >= delta.y.abs() {
                            if delta.x > 0.0 && origin_cell.col + 1 < cols {
                                Some(CellPos::new(origin_cell.col + 1, origin_cell.row))
                            } else if delta.x < 0.0 && origin_cell.col > 0 {
                                Some(CellPos::new(origin_cell.col - 1, origin_cell.row))
                            } else {
                                None
                            }
                        } else if delta.y > 0.0 && origin_cell.row + 1 < rows {
                            Some(CellPos::new(origin_cell.col, origin_cell.row + 1))
                        } else if delta.y < 0.0 && origin_cell.row > 0 {
                            Some(CellPos::new(origin_cell.col, origin_cell.row - 1))
                        } else {
                            None
                        };
                        if let Some(nb) = nb {
                            input_state.buffered_swap = Some((origin_cell, nb));
                        }
                        input_state.drag_origin_cell = None;
                        input_state.drag_origin_screen = None;
                    }
                }
                if buf_rel {
                    input_state.drag_origin_cell = None;
                    input_state.drag_origin_screen = None;
                }
            }
        }
        return;
    }
    // A HUD button or HUD bar pressed this frame owns the click: never let it fall through to the board.
    if ui_buttons.iter().any(|i| *i == Interaction::Pressed)
        || hud_bars.iter().any(|i| *i == Interaction::Pressed)
    {
        return;
    }
    let Ok(window) = windows.get_single() else {
        return;
    };
    let Ok((camera, cam_transform)) = camera_q.get_single() else {
        return;
    };
    let (cols, rows) = match &ctx.active_session {
        Some(s) => (s.board.cols(), s.board.rows()),
        None => return,
    };

    // Live hover highlight: AoE preview when a tool is armed (tracks mouse or keyboard cursor
    // depending on which input was used most recently), or soft luminous rune halo when idle.
    let cursor_pos = window.cursor_position();
    if cursor_pos != input_state.last_cursor_pos {
        input_state.last_cursor_pos = cursor_pos;
        if cursor_pos.is_some() {
            input_state.last_input_was_kbd = false;
        }
    }
    let pointer_hovered = cursor_pos
        .and_then(|sp| camera.viewport_to_world_2d(cam_transform, sp).ok())
        .and_then(|wp| world_to_cell(wp, cols, rows, &input_state));
    let hovered = if ctx.armed_tool.is_some() {
        if let Some(tc) = input_state.touch_tool_cell {
            Some(tc)
        } else if input_state.last_input_was_kbd {
            input_state.kbd_cursor.or(pointer_hovered)
        } else {
            pointer_hovered.or(input_state.kbd_cursor)
        }
    } else {
        input_state.touch_tool_cell = None;
        pointer_hovered
    };
    // A board rebuild leaves overlays behind even when the hovered cell did not change (or is
    // now empty): redraw them from scratch and drop any stale drag highlight.
    let overlays_stale = std::mem::take(&mut input_state.overlays_stale);
    if overlays_stale {
        for e in &drag_highlights {
            commands.entity(e).try_despawn();
        }
    }
    if hovered != input_state.hover_cell || overlays_stale {
        input_state.hover_cell = hovered;
        for e in &hover_overlays {
            commands.entity(e).try_despawn();
        }
        if let (Some(tool), Some(cell), Some(session)) =
            (ctx.armed_tool, hovered, &ctx.active_session)
        {
            for p in session.board.tool_preview_cells(tool, cell) {
                let w = cell_to_world(p, &input_state);
                commands.spawn((
                    Match3Cleanup,
                    ToolHoverOverlay,
                    Sprite {
                        color: Color::srgba(0.98, 0.82, 0.28, 0.36),
                        custom_size: Some(Vec2::splat(input_state.cell_step * 0.94)),
                        ..default()
                    },
                    Transform::from_xyz(w.x, w.y, Z_SELECTION_RING - 0.2),
                ));
            }
        } else if let (None, Some(cell), Some(session)) =
            (ctx.armed_tool, hovered, &ctx.active_session)
        {
            let playable = session
                .board
                .get(cell)
                .map(|c| !c.blocked && !c.fog)
                .unwrap_or(false);
            if playable {
                let w = cell_to_world(cell, &input_state);
                commands.spawn((
                    Match3Cleanup,
                    ToolHoverOverlay,
                    Sprite {
                        image: vfx.soft_orb.clone(),
                        color: Color::srgba(1.0, 0.92, 0.62, 0.30),
                        custom_size: Some(Vec2::splat(input_state.cell_step * 1.18)),
                        ..default()
                    },
                    Transform::from_xyz(w.x, w.y, Z_CELL_BG + 0.8),
                ));
            }
        }
    }

    let swipe_threshold = ctx
        .data
        .balance
        .swipe_threshold_px
        .max(input_state.cell_step * 0.36);
    let mut pressed_screen: Option<Vec2> = None;
    let mut current_screen: Option<Vec2> = None;
    let mut released = false;
    let mut is_touch_event = false;

    if let Some(touch) = touches.iter_just_pressed().next() {
        input_state.active_touch_id = Some(touch.id());
        pressed_screen = Some(touch.position());
        is_touch_event = true;
    } else if let Some(tid) = input_state.active_touch_id {
        is_touch_event = true;
        if let Some(touch) = touches.get_pressed(tid) {
            current_screen = Some(touch.position());
        } else {
            input_state.active_touch_id = None;
            released = true;
        }
    }

    if pressed_screen.is_none() && input_state.active_touch_id.is_none() && !is_touch_event {
        if mouse.just_pressed(MouseButton::Left) {
            pressed_screen = window.cursor_position();
        } else if mouse.pressed(MouseButton::Left) {
            current_screen = window.cursor_position();
        } else if mouse.just_released(MouseButton::Left) {
            released = true;
        }
    }

    // Touch tool targeting: preview AoE while finger drags, strike cleanly on release (or drag off-board to cancel).
    if ctx.armed_tool.is_some() && is_touch_event {
        if let Some(sp) = pressed_screen.or(current_screen) {
            input_state.clear_hint();
            if input_state.kbd_cursor.is_some() {
                input_state.kbd_cursor = None;
                update_kbd_cursor_marker(&mut commands, &input_state, &kbd_markers);
            }
            let cell = camera
                .viewport_to_world_2d(cam_transform, sp)
                .ok()
                .and_then(|wp| world_to_cell(wp, cols, rows, &input_state));
            input_state.touch_tool_cell = cell;
        }
        if released {
            let target_cell = input_state.touch_tool_cell.take();
            if let (Some(tool), Some(cell)) = (ctx.armed_tool, target_cell) {
                if input_state.confirm_retreat
                    || input_state.confirm_loki_shuffle
                    || input_state.confirm_restart
                {
                    input_state.confirm_retreat = false;
                    input_state.confirm_loki_shuffle = false;
                    input_state.confirm_restart = false;
                    input_state.dirty_hud = true;
                }
                match start_tool_turn(&mut ctx, tool, cell) {
                    Ok((turn, preview)) => {
                        ctx.armed_tool = None;
                        ctx.persist();
                        input_state.undo_snapshot = None;
                        play_sfx(&mut commands, &sound_bank, SfxKind::ToolBlast);
                        anim::spawn_tool_vfx(
                            &mut commands,
                            &vfx,
                            tool,
                            cell,
                            &preview.prepared.cells,
                            cols,
                            rows,
                            &input_state,
                        );
                        let clear_dur = ctx.anim_duration(ctx.data.balance.clear_anim_seconds);
                        let cleared_set: HashSet<CellPos> =
                            preview.prepared.cells.iter().copied().collect();
                        input_state.selected = None;
                        input_state.shake_secs = SHAKE_DURATION_SECS;
                        input_state.dirty_hud = true;
                        haptics.send(HapticEvent(HapticKind::BoosterBlast));
                        input_state.phase = BoardAnimPhase::Clearing {
                            turn,
                            preview,
                            cleared_set,
                            elapsed: 0.0,
                            duration: clear_dur,
                            particles_spawned: false,
                        };
                    }
                    Err(ToolStartError::NoStock) => {}
                    Err(ToolStartError::Invalid) => {
                        spawn_invalid_cell_flash(&mut commands, cell, &input_state);
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        haptics.send(HapticEvent(HapticKind::Error));
                    }
                }
            }
        }
        return;
    }

    if let Some(screen_pos) = pressed_screen {
        input_state.drag_cancelled = false;
        input_state.clear_hint();
        if input_state.kbd_cursor.is_some() {
            input_state.kbd_cursor = None;
            update_kbd_cursor_marker(&mut commands, &input_state, &kbd_markers);
        }
        if let Ok(world_pos) = camera.viewport_to_world_2d(cam_transform, screen_pos) {
            if let Some(cell) = world_to_cell(world_pos, cols, rows, &input_state) {
                if input_state.confirm_retreat
                    || input_state.confirm_loki_shuffle
                    || input_state.confirm_restart
                {
                    input_state.confirm_retreat = false;
                    input_state.confirm_loki_shuffle = false;
                    input_state.confirm_restart = false;
                    input_state.dirty_hud = true;
                }
                if let Some(tool) = ctx.armed_tool {
                    match start_tool_turn(&mut ctx, tool, cell) {
                        Ok((turn, preview)) => {
                            ctx.armed_tool = None;
                            ctx.persist();
                            input_state.undo_snapshot = None;
                            play_sfx(&mut commands, &sound_bank, SfxKind::ToolBlast);
                            anim::spawn_tool_vfx(
                                &mut commands,
                                &vfx,
                                tool,
                                cell,
                                &preview.prepared.cells,
                                cols,
                                rows,
                                &input_state,
                            );
                            let clear_dur = ctx.anim_duration(ctx.data.balance.clear_anim_seconds);
                            let cleared_set: HashSet<CellPos> =
                                preview.prepared.cells.iter().copied().collect();
                            input_state.selected = None;
                            input_state.shake_secs = SHAKE_DURATION_SECS;
                            input_state.dirty_hud = true;
                            haptics.send(HapticEvent(HapticKind::BoosterBlast));
                            input_state.phase = BoardAnimPhase::Clearing {
                                turn,
                                preview,
                                cleared_set,
                                elapsed: 0.0,
                                duration: clear_dur,
                                particles_spawned: false,
                            };
                        }
                        Err(ToolStartError::NoStock) => {}
                        Err(ToolStartError::Invalid) => {
                            spawn_invalid_cell_flash(&mut commands, cell, &input_state);
                            play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                            haptics.send(HapticEvent(HapticKind::Error));
                        }
                    }
                    return;
                }

                if let Some(prev) = input_state.selected {
                    if prev == cell {
                        input_state.selected = None;
                        update_selection_marker(
                            &mut commands,
                            &textures,
                            &input_state,
                            &selection_markers,
                        );
                        return;
                    }
                    if prev.is_adjacent(cell) {
                        if start_swap_animation(prev, cell, &ctx, &mut input_state) {
                            update_selection_marker(
                                &mut commands,
                                &textures,
                                &input_state,
                                &selection_markers,
                            );
                            play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                            haptics.send(HapticEvent(HapticKind::LightTap));
                        } else {
                            update_selection_marker(
                                &mut commands,
                                &textures,
                                &input_state,
                                &selection_markers,
                            );
                            spawn_invalid_cell_flash(&mut commands, prev, &input_state);
                            spawn_invalid_cell_flash(&mut commands, cell, &input_state);
                            play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                            haptics.send(HapticEvent(HapticKind::Error));
                        }
                        return;
                    }
                }

                let cell_state = ctx.active_session.as_ref().and_then(|s| s.board.get(cell));
                let playable = cell_state.is_some_and(|c| !c.blocked && c.has_movable_piece());
                if playable {
                    input_state.selected = Some(cell);
                    input_state.drag_origin_cell = Some(cell);
                    input_state.drag_origin_screen = Some(screen_pos);
                    update_selection_marker(
                        &mut commands,
                        &textures,
                        &input_state,
                        &selection_markers,
                    );
                } else if cell_state.is_some_and(|c| !c.blocked) {
                    input_state.selected = None;
                    update_selection_marker(
                        &mut commands,
                        &textures,
                        &input_state,
                        &selection_markers,
                    );
                    spawn_invalid_cell_flash(&mut commands, cell, &input_state);
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    haptics.send(HapticEvent(HapticKind::Error));
                }
            }
        }
    }

    if let (Some(curr), Some(origin_cell), Some(origin_screen)) = (
        current_screen,
        input_state.drag_origin_cell,
        input_state.drag_origin_screen,
    ) {
        let delta = curr - origin_screen;
        if delta.length() >= swipe_threshold * 0.4 {
            input_state.drag_cancelled = true;
        }
        let candidate_target = if delta.length() >= swipe_threshold * 0.4 {
            if delta.x.abs() >= delta.y.abs() {
                if delta.x > 0.0 && origin_cell.col + 1 < cols {
                    Some(CellPos::new(origin_cell.col + 1, origin_cell.row))
                } else if delta.x < 0.0 && origin_cell.col > 0 {
                    Some(CellPos::new(origin_cell.col - 1, origin_cell.row))
                } else {
                    None
                }
            } else if delta.y > 0.0 && origin_cell.row + 1 < rows {
                Some(CellPos::new(origin_cell.col, origin_cell.row + 1))
            } else if delta.y < 0.0 && origin_cell.row > 0 {
                Some(CellPos::new(origin_cell.col, origin_cell.row - 1))
            } else {
                None
            }
        } else {
            None
        };

        if delta.length() >= swipe_threshold {
            input_state.drag_cancelled = false;
            input_state.drag_origin_cell = None;
            input_state.drag_origin_screen = None;
            input_state.drag_highlight_cell = None;
            for e in &drag_highlights {
                commands.entity(e).try_despawn();
            }
            if ctx.armed_tool.is_none() && !input_state.confirm_loki_shuffle {
                for (mut t, mut node) in &mut tooltip_q {
                    t.0.clear();
                    node.display = Display::None;
                }
            }
            if let Some(nb) = candidate_target {
                if start_swap_animation(origin_cell, nb, &ctx, &mut input_state) {
                    update_selection_marker(
                        &mut commands,
                        &textures,
                        &input_state,
                        &selection_markers,
                    );
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    haptics.send(HapticEvent(HapticKind::LightTap));
                } else {
                    update_selection_marker(
                        &mut commands,
                        &textures,
                        &input_state,
                        &selection_markers,
                    );
                    spawn_invalid_cell_flash(&mut commands, origin_cell, &input_state);
                    spawn_invalid_cell_flash(&mut commands, nb, &input_state);
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    haptics.send(HapticEvent(HapticKind::Error));
                }
            }
        } else if candidate_target != input_state.drag_highlight_cell {
            input_state.drag_highlight_cell = candidate_target;
            for e in &drag_highlights {
                commands.entity(e).try_despawn();
            }
            if let Some(hl) = candidate_target {
                let fusion = ctx
                    .active_session
                    .as_ref()
                    .and_then(|s| s.board.preview_booster_fusion(origin_cell, hl));
                if let Some((fusion_kind, cells)) = fusion {
                    for p in cells {
                        let w = cell_to_world(p, &input_state);
                        commands.spawn((
                            Match3Cleanup,
                            DragTargetHighlight,
                            Sprite {
                                color: Color::srgba(1.0, 0.84, 0.24, 0.42),
                                custom_size: Some(Vec2::splat(input_state.cell_step * 0.94)),
                                ..default()
                            },
                            Transform::from_xyz(w.x, w.y, Z_SELECTION_RING - 0.15),
                        ));
                    }
                    let tip = ctx.data.i18n.t(fusion_kind.name_key()).to_string();
                    for (mut t, mut node) in &mut tooltip_q {
                        t.0 = tip.clone();
                        node.display = Display::Flex;
                    }
                } else {
                    let w = cell_to_world(hl, &input_state);
                    commands.spawn((
                        Match3Cleanup,
                        DragTargetHighlight,
                        Sprite {
                            color: Color::srgba(0.45, 0.90, 1.0, 0.32),
                            custom_size: Some(Vec2::splat(input_state.cell_step * 0.94)),
                            ..default()
                        },
                        Transform::from_xyz(w.x, w.y, Z_SELECTION_RING - 0.15),
                    ));
                    if ctx.armed_tool.is_none() && !input_state.confirm_loki_shuffle {
                        for (mut t, mut node) in &mut tooltip_q {
                            t.0.clear();
                            node.display = Display::None;
                        }
                    }
                }
            } else if ctx.armed_tool.is_none() && !input_state.confirm_loki_shuffle {
                for (mut t, mut node) in &mut tooltip_q {
                    t.0.clear();
                    node.display = Display::None;
                }
            }
        }
    }

    if released {
        if std::mem::take(&mut input_state.drag_cancelled) {
            input_state.selected = None;
            update_selection_marker(&mut commands, &textures, &input_state, &selection_markers);
        }
        input_state.drag_origin_cell = None;
        input_state.drag_origin_screen = None;
        input_state.drag_highlight_cell = None;
        for e in &drag_highlights {
            commands.entity(e).try_despawn();
        }
        if ctx.armed_tool.is_none() && !input_state.confirm_loki_shuffle {
            for (mut t, mut node) in &mut tooltip_q {
                t.0.clear();
                node.display = Display::None;
            }
        }
    }
}

pub(super) fn start_swap_animation(
    a: CellPos,
    b: CellPos,
    ctx: &GameContext,
    input_state: &mut Match3InputState,
) -> bool {
    let can_swap = ctx
        .active_session
        .as_ref()
        .map(|s| s.board.can_initiate_swap(a, b))
        .unwrap_or(false);
    input_state.selected = None;
    input_state.drag_origin_cell = None;
    input_state.drag_origin_screen = None;
    input_state.drag_highlight_cell = None;
    if !can_swap {
        return false;
    }
    input_state.phase = BoardAnimPhase::Swapping {
        a,
        b,
        elapsed: 0.0,
        duration: ctx.anim_duration(ctx.data.balance.swap_anim_seconds),
    };
    true
}

type HudBarMeasureQueries<'w, 's> = (
    Query<'w, 's, &'static ComputedNode, With<Match3TopHudBar>>,
    Query<'w, 's, &'static ComputedNode, With<Match3BottomHudBar>>,
    Query<
        'w,
        's,
        &'static Node,
        (
            With<Match3TooltipText>,
            Without<Match3BossHpFill>,
            Without<Match3FuryFill>,
        ),
    >,
);

/// Rebuilds static/dynamic board sprites and/or HUD when dirty flags are raised.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_match3_visuals(
    mut commands: Commands,
    ctx: Res<GameContext>,
    textures: Res<RuneTextures>,
    vfx: Res<VfxTextures>,
    fjord_art: Res<FjordTextures>,
    sound_bank: Res<SoundBank>,
    (scroll_mem, safe_area): (Res<UiScrollMemory>, Res<SafeAreaInsets>),
    windows: Query<&Window, With<PrimaryWindow>>,
    mut input_state: ResMut<Match3InputState>,
    static_sprites: Query<Entity, With<BoardStaticEntity>>,
    sprites: Query<Entity, With<Match3Entity>>,
    huds: Query<Entity, With<Match3HudRoot>>,
    mut hud_texts: hud::HudTextQueries,
    hud_measure_q: HudBarMeasureQueries,
    mut was_idle: Local<Option<bool>>,
) {
    // The HUD derives Idle-dependent state (Undo, tools); refresh it on any Idle edge.
    let idle_now = input_state.is_idle();
    match *was_idle {
        None => *was_idle = Some(idle_now),
        Some(prev) if prev != idle_now => {
            *was_idle = Some(idle_now);
            input_state.dirty_hud = true;
        }
        _ => {}
    }
    // The HUD shows the mute state and volume labels; refresh when the sound bank or fullscreen changes.
    if sound_bank.is_changed() {
        input_state.dirty_hud = true;
    }
    let fs_now = query_is_fullscreen(windows.get_single().ok());
    if fs_now != input_state.last_fullscreen {
        input_state.last_fullscreen = fs_now;
        input_state.dirty_hud = true;
    }
    if input_state.dirty_static_board {
        if let (Some(session), Ok(window)) = (&ctx.active_session, windows.get_single()) {
            for e in &static_sprites {
                commands.entity(e).try_despawn_recursive();
            }
            compute_board_layout(
                window.width(),
                window.height(),
                session.board.cols(),
                session.board.rows(),
                *safe_area,
                &mut input_state,
            );
            spawn_board_static_sprites(&mut commands, session, &textures, &vfx, &input_state);
        }
        input_state.dirty_static_board = false;
    }

    if input_state.dirty_board {
        if let (Some(session), Ok(window)) = (&ctx.active_session, windows.get_single()) {
            rebuild_board_now(
                &mut commands,
                session,
                &textures,
                &vfx,
                window,
                *safe_area,
                &mut input_state,
                &sprites,
                None,
                ctx.colorblind_mode,
            );
        }
        input_state.dirty_board = false;
    }

    if input_state.dirty_hud_soft && !input_state.dirty_hud {
        input_state.dirty_hud_soft = false;
        let new_shape = ctx
            .active_session
            .as_ref()
            .map(|s| hud::hud_shape(s, &ctx.data.balance.session, ctx.city.stats.total_victories));
        match new_shape {
            Some(shape) if hud::can_update_in_place(input_state.hud_shape.as_ref(), &shape) => {
                hud_texts.refresh(&ctx, input_state.hud_mode);
            }
            _ => input_state.dirty_hud = true,
        }
    }
    input_state.dirty_hud_soft = false;

    if input_state.dirty_hud {
        input_state.hud_shape = ctx
            .active_session
            .as_ref()
            .map(|s| hud::hud_shape(s, &ctx.data.balance.session, ctx.city.stats.total_victories));
        for e in &huds {
            commands.entity(e).try_despawn_recursive();
        }
        hud::spawn_match3_hud(
            &mut commands,
            &ctx,
            &fjord_art,
            &textures,
            &vfx,
            &sound_bank,
            scroll_mem.modal_offset_y,
            scroll_mem.left_rail_offset_y,
            scroll_mem.right_rail_offset_y,
            input_state.hud_mode,
            input_state.side_rail_width_px,
            input_state.measured_bottom_hud_px,
            input_state.active_drawer,
            *safe_area,
            input_state.can_undo(&ctx),
            input_state.undo_used,
            input_state.confirm_retreat,
            input_state.confirm_loki_shuffle,
            input_state.confirm_restart,
            input_state.last_fullscreen,
            matches!(input_state.phase, BoardAnimPhase::VictoryCelebration { .. }),
        );
        input_state.dirty_hud = false;
    }

    if matches!(
        input_state.hud_mode,
        HudLayoutMode::Compact | HudLayoutMode::Portrait
    ) && input_state.is_idle()
        && ctx.active_modal != ActiveModal::Help
        && input_state.active_drawer == Match3Drawer::None
    {
        let (top_bar_q, bottom_bar_q, tooltip_vis_q) = &hud_measure_q;
        let mut needs_board_refit = false;
        let hud_outer_pad_px = if input_state.hud_mode.is_mobile() {
            4.0
        } else {
            12.0
        };
        let hud_clearance_px = if input_state.hud_mode.is_mobile() {
            4.0
        } else {
            8.0
        };
        const HUD_REFIT_EPSILON_PX: f32 = 4.0;
        if let Ok(top_c) = top_bar_q.get_single() {
            let inv = top_c.inverse_scale_factor();
            if inv.is_finite() && inv > 0.0 {
                let bar_h = top_c.size().y * inv;
                if bar_h.is_finite() && bar_h > 1.0 {
                    let needed = bar_h + hud_outer_pad_px + safe_area.top + hud_clearance_px;
                    if input_state.measured_top_hud_px == 0.0
                        || (needed - input_state.measured_top_hud_px).abs() >= HUD_REFIT_EPSILON_PX
                    {
                        input_state.measured_top_hud_px = needed;
                        needs_board_refit = true;
                    }
                }
            }
        }
        let tooltip_hidden =
            tooltip_vis_q.iter().all(|n| n.display == Display::None) || ctx.armed_tool.is_some();
        if (input_state.measured_bottom_hud_px == 0.0 || tooltip_hidden)
            && bottom_bar_q.get_single().is_ok()
        {
            if let Ok(bot_c) = bottom_bar_q.get_single() {
                let inv = bot_c.inverse_scale_factor();
                if inv.is_finite() && inv > 0.0 {
                    let bar_h = bot_c.size().y * inv;
                    if bar_h.is_finite() && bar_h > 1.0 {
                        let needed = bar_h + hud_outer_pad_px + safe_area.bottom + hud_clearance_px;
                        if input_state.measured_bottom_hud_px == 0.0
                            || (needed - input_state.measured_bottom_hud_px).abs()
                                >= HUD_REFIT_EPSILON_PX
                        {
                            input_state.measured_bottom_hud_px = needed;
                            needs_board_refit = true;
                        }
                    }
                }
            }
        }
        if needs_board_refit {
            input_state.dirty_static_board = true;
            input_state.dirty_board = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banked_and_forfeited_notices_list_the_resources_paid() {
        let i18n = wyrdstone_core::GameDataBundle::load_bundled(wyrdstone_core::Language::En)
            .expect("bundled data")
            .i18n;
        let rewards = ResourceBundle {
            wood: 40,
            gold: 70,
            ..Default::default()
        };
        let receipt = WeeklyReceipt {
            medal: 3,
            is_new_best: false,
            rewards,
            glory: 0,
            glory_paid_early: 0,
            medal_before: 3,
        };
        for text in [
            banked_toast_text(&i18n, &receipt),
            forfeit_text(&i18n, rewards, 0),
        ] {
            assert!(text.contains("+40 Timber, +70 Gold"), "{text}");
        }
    }

    #[test]
    fn clear_hint_flags_board_dirty_only_when_a_hint_was_showing() {
        let mut state = Match3InputState {
            hint_pair: Some((CellPos::new(0, 0), CellPos::new(1, 0))),
            idle_secs: 7.0,
            ..default()
        };
        state.clear_hint();
        assert!(state.hint_pair.is_none());
        assert!(state.dirty_board);
        assert_eq!(state.idle_secs, 0.0);

        state.dirty_board = false;
        state.idle_secs = 3.0;
        state.clear_hint();
        assert!(!state.dirty_board, "no hint showing: nothing to rebuild");
        assert_eq!(state.idle_secs, 0.0);
    }

    #[test]
    fn overlays_stale_flag_is_consumed_exactly_once() {
        let mut state = Match3InputState::default();
        assert!(!state.overlays_stale);
        state.overlays_stale = true;
        let hover_changed = false;
        assert!(hover_changed || std::mem::take(&mut state.overlays_stale));
        assert!(!state.overlays_stale, "flag must be lowered after use");
        assert!(!std::mem::take(&mut state.overlays_stale));
    }

    #[test]
    fn clear_hint_resets_hint_checked() {
        let mut state = Match3InputState {
            hint_checked: true,
            idle_secs: 6.0,
            ..default()
        };
        state.clear_hint();
        assert!(!state.hint_checked);
        assert_eq!(state.idle_secs, 0.0);
    }

    #[test]
    fn desktop_wide_board_fits_between_side_rails_and_uses_vertical_space() {
        let mut state = Match3InputState::default();
        let safe = SafeAreaInsets::default();
        compute_board_layout(1920.0, 1080.0, 8, 8, safe, &mut state);
        assert_eq!(state.hud_mode, HudLayoutMode::DesktopWide);
        assert!(!state.is_compact_hud());
        let board_w = state.cell_step * 8.0 + 28.0;
        let rail_clearance = 1920.0 - (DESKTOP_SIDE_RAIL_WIDTH_PX + 24.0) * 2.0;
        assert!(
            board_w <= rail_clearance + 0.5,
            "board_w ({board_w}) exceeds central band ({rail_clearance})"
        );
        assert!(
            state.cell_step >= 115.0,
            "1080p desktop board should reach near-max tile size, got {}",
            state.cell_step
        );
    }

    #[test]
    fn portrait_board_fits_phone_viewport_with_safe_area() {
        let mut state = Match3InputState::default();
        let safe = SafeAreaInsets::for_android_viewport(360.0, 780.0);
        compute_board_layout(360.0, 780.0, 8, 8, safe, &mut state);
        assert_eq!(state.hud_mode, HudLayoutMode::Portrait);
        assert!(state.is_compact_hud());
        let frame_pad = board_frame_pad_px(state.hud_mode);
        let board_w = state.cell_step * 8.0 + frame_pad;
        assert!(board_w <= 360.0 - PORTRAIT_SIDE_MARGIN_PX * 2.0 + 0.5);
        assert!(
            state.cell_step >= 42.0,
            "portrait tile step should fill maximized width, got {}",
            state.cell_step
        );
    }

    #[test]
    fn compact_board_layout_respects_measured_top_and_bottom_hud_heights() {
        let mut state = Match3InputState {
            measured_top_hud_px: 150.0,
            measured_bottom_hud_px: 170.0,
            ..default()
        };
        let safe = SafeAreaInsets::default();
        compute_board_layout(800.0, 600.0, 8, 8, safe, &mut state);
        assert_eq!(state.hud_mode, HudLayoutMode::Compact);
        assert!(state.is_compact_hud());
        let board_h = state.cell_step * 8.0;
        let top_edge_px = 600.0 * 0.5 - (state.board_center_y + board_h * 0.5);
        let bottom_edge_px = 600.0 * 0.5 + (state.board_center_y - board_h * 0.5);
        assert!(
            top_edge_px >= 150.0 - 0.5,
            "board top edge ({top_edge_px}) overlapped measured top bar (150)"
        );
        assert!(
            bottom_edge_px >= 170.0 - 0.5,
            "board bottom edge ({bottom_edge_px}) overlapped measured bottom bar (170)"
        );
    }

    #[test]
    fn portrait_match3_board_never_overlaps_hud_on_small_phone() {
        let safe = SafeAreaInsets::default();
        for &(w, h, top_hud, bot_hud) in &[
            (360.0_f32, 640.0_f32, 96.0_f32, 70.0_f32),
            (384.0, 690.0, 96.0, 70.0),
            (390.0, 844.0, 102.0, 74.0),
            (412.0, 915.0, 102.0, 74.0),
            (360.0, 560.0, 220.0, 130.0),
        ] {
            let mut state = Match3InputState {
                measured_top_hud_px: top_hud,
                measured_bottom_hud_px: bot_hud,
                ..default()
            };
            compute_board_layout(w, h, 8, 8, safe, &mut state);
            assert_eq!(state.hud_mode, HudLayoutMode::Portrait);
            let board_h = state.cell_step * 8.0 + board_frame_pad_px(state.hud_mode);
            let top_edge_px = h * 0.5 - (state.board_center_y + board_h * 0.5);
            let bottom_edge_px = h * 0.5 + (state.board_center_y - board_h * 0.5);
            assert!(
                top_edge_px >= top_hud - 0.5,
                "board top clipped at {w}x{h}: top_edge={top_edge_px} < top_hud={top_hud}"
            );
            assert!(
                bottom_edge_px >= bot_hud - 0.5,
                "board bottom clipped at {w}x{h}: bottom_edge={bottom_edge_px} < bot_hud={bot_hud}"
            );
        }
    }

    #[test]
    fn phone_landscape_match3_board_uses_side_rails_and_fits_comfortably() {
        for &(w, h, safe) in &[
            (640.0_f32, 360.0_f32, SafeAreaInsets::default()),
            (667.0, 375.0, SafeAreaInsets::default()),
            (844.0, 390.0, SafeAreaInsets::default()),
            (915.0, 412.0, SafeAreaInsets::default()),
            (1090.0, 490.0, SafeAreaInsets::default()),
            (
                640.0,
                360.0,
                SafeAreaInsets::for_android_viewport(640.0, 360.0),
            ),
            (
                844.0,
                390.0,
                SafeAreaInsets::for_android_viewport(844.0, 390.0),
            ),
        ] {
            for &dim in &[8usize, 6usize] {
                let mut state = Match3InputState::default();
                compute_board_layout(w, h, dim, dim, safe, &mut state);
                assert_eq!(state.hud_mode, HudLayoutMode::PhoneLandscape);
                assert!(
                    state.cell_step >= MIN_TILE_SIZE_PX,
                    "cell_step ({}) too small for {dim}x{dim} on {w}x{h}",
                    state.cell_step
                );
                let frame_pad = board_frame_pad_px(state.hud_mode);
                let board_w = state.cell_step * dim as f32 + frame_pad;
                let board_h = state.cell_step * dim as f32 + frame_pad;
                let safe_x = safe.left.max(safe.right);
                let rail_clearance = w
                    - (state.side_rail_width_px + PHONE_LANDSCAPE_RAIL_GAP_PX) * 2.0
                    - safe_x * 2.0;
                assert!(
                    board_w <= rail_clearance + 0.5,
                    "board_w ({board_w}) overlaps side rails (clearance={rail_clearance}) at {w}x{h}"
                );
                assert!(
                    board_h
                        <= h - PHONE_LANDSCAPE_VERT_MARGIN_PX * 2.0 - safe.top - safe.bottom + 0.5,
                    "board_h ({board_h}) clips vertically at {w}x{h}"
                );
            }
        }
    }
}
