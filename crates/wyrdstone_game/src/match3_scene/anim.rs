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

//! Match-3 animation state machine, VFX beams, burst particles, and level outcome transitions.

use super::{
    cell_to_world, grid_to_world_f, rebuild_board_now, BlastBeam, BoardAnimPhase, BoardTileVisual,
    BoardToast, BoardToastPanel, BoardToastText, BoosterPulse, BoosterShimmer, BurstParticle,
    FloatingScore, FloatingScoreShadow, FlyingOrb, FuryReadyPulse, LowMovesPulse, Match3Backdrop,
    Match3Cleanup, Match3Entity, Match3InputState, Match3TimerText, SanctuaryEmber,
    SanctuaryTorchGlow, UndoSnapshot, BOARD_TOAST_BORDER_PX, BOARD_TOAST_FADE_START,
    BOARD_TOAST_FONT_SIZE, BOARD_TOAST_LINE_HEIGHT, BOARD_TOAST_LONG_CHARS,
    BOARD_TOAST_MAX_LIFETIME_SECS, BOARD_TOAST_MAX_WIDTH_RATIO, BOARD_TOAST_MIN_LIFETIME_SECS,
    BOARD_TOAST_PADDING_X_PX, BOARD_TOAST_PADDING_Y_PX, BOARD_TOAST_PANEL_ALPHA,
    BOARD_TOAST_PHONE_MAX_LINES, BOARD_TOAST_RISE_PX, BOARD_TOAST_SHORT_CHARS, BOARD_TOAST_Z,
    FLOATING_TEXT_LIFETIME_SECS, FLOATING_TEXT_RISE_SPEED_PX, HINT_IDLE_SECS,
    PARTICLES_PER_CLEARED_TILE, PARTICLE_GRAVITY_PX, PARTICLE_LIFETIME_SECS, PARTICLE_SIZE_PX,
    PARTICLE_SPEED_PX, SANCTUARY_EMBER_HALF_H_RATIO, SANCTUARY_EMBER_HALF_W_RATIO,
    SHAKE_AMPLITUDE_PX, SHAKE_DURATION_SECS,
};
use crate::audio::{play_sfx, SfxKind, SoundBank};
use crate::platform::{HapticEvent, HapticKind, HudLayoutMode, SafeAreaInsets};
use crate::runes_art::RuneTextures;
use crate::state::{ActiveModal, AppState, BoardRecord, GameContext};
use crate::theme::*;
use crate::vfx_art::VfxTextures;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::{AppLifecycle, PrimaryWindow, WindowCloseRequested, WindowResized};
use std::collections::{HashMap, HashSet};
use wyrdstone_core::{
    weekly_medal_name_key, ActiveTool, Booster, CellPos, LevelOutcome, PatronGod, TurnStep,
};

type BackdropQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Sprite,
    (
        With<Match3Backdrop>,
        Without<BurstParticle>,
        Without<BlastBeam>,
        Without<SanctuaryTorchGlow>,
        Without<SanctuaryEmber>,
        Without<FlyingOrb>,
        Without<BoosterShimmer>,
    ),
>;
type ParticleQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut BurstParticle,
        &'static mut Transform,
        &'static mut Sprite,
    ),
    (
        Without<Camera2d>,
        Without<BlastBeam>,
        Without<SanctuaryTorchGlow>,
        Without<SanctuaryEmber>,
        Without<FlyingOrb>,
        Without<BoosterShimmer>,
    ),
>;
type BeamQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut BlastBeam,
        &'static mut Transform,
        &'static mut Sprite,
    ),
    (
        Without<Camera2d>,
        Without<BurstParticle>,
        Without<SanctuaryTorchGlow>,
        Without<SanctuaryEmber>,
        Without<FlyingOrb>,
        Without<BoosterShimmer>,
    ),
>;
type PopupQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut FloatingScore,
        &'static mut Transform,
        &'static mut TextColor,
        Option<&'static Children>,
    ),
    (
        Without<BurstParticle>,
        Without<Camera2d>,
        Without<BlastBeam>,
        Without<SanctuaryTorchGlow>,
        Without<SanctuaryEmber>,
        Without<FlyingOrb>,
        Without<BoosterShimmer>,
        Without<FloatingScoreShadow>,
    ),
>;
type PopupShadowQuery<'w, 's> =
    Query<'w, 's, (&'static FloatingScoreShadow, &'static mut TextColor), Without<FloatingScore>>;
type BoosterPulseQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Transform,
    (
        With<BoosterPulse>,
        Without<BurstParticle>,
        Without<BlastBeam>,
        Without<FloatingScore>,
        Without<Camera2d>,
        Without<SanctuaryTorchGlow>,
        Without<SanctuaryEmber>,
        Without<FlyingOrb>,
        Without<BoosterShimmer>,
    ),
>;
type TorchGlowQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static SanctuaryTorchGlow,
        &'static mut Transform,
        &'static mut Sprite,
    ),
    (
        Without<Camera2d>,
        Without<BurstParticle>,
        Without<BlastBeam>,
        Without<FloatingScore>,
        Without<SanctuaryEmber>,
        Without<Match3Backdrop>,
        Without<FlyingOrb>,
        Without<BoosterShimmer>,
    ),
>;
type SanctuaryEmberQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut SanctuaryEmber,
        &'static mut Transform,
        &'static mut Sprite,
    ),
    (
        Without<Camera2d>,
        Without<BurstParticle>,
        Without<BlastBeam>,
        Without<FloatingScore>,
        Without<SanctuaryTorchGlow>,
        Without<Match3Backdrop>,
        Without<FlyingOrb>,
        Without<BoosterShimmer>,
    ),
>;
type FlyingOrbQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut FlyingOrb,
        &'static mut Transform,
        &'static mut Sprite,
    ),
    (
        Without<Camera2d>,
        Without<BurstParticle>,
        Without<BlastBeam>,
        Without<FloatingScore>,
        Without<SanctuaryTorchGlow>,
        Without<SanctuaryEmber>,
        Without<Match3Backdrop>,
        Without<BoosterShimmer>,
    ),
>;
type ShimmerQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static BoosterShimmer,
        &'static mut Transform,
        &'static mut Sprite,
    ),
    (
        Without<Camera2d>,
        Without<BurstParticle>,
        Without<BlastBeam>,
        Without<FloatingScore>,
        Without<SanctuaryTorchGlow>,
        Without<SanctuaryEmber>,
        Without<Match3Backdrop>,
        Without<FlyingOrb>,
        Without<BoosterPulse>,
    ),
>;

const MAX_FLYING_ORBS_PER_WAVE: usize = 10;

/// Multiplier applied to the clear animation duration when boosters fire in the same clear.
const BOOSTER_CLEAR_DURATION_FACTOR: f32 = 1.85;
/// Base duration of the victory celebration, in seconds, before the per-booster bonus.
const VICTORY_BASE_SECS: f32 = 2.5;
/// Extra celebration seconds added per remaining booster converted at level end.
const VICTORY_SECS_PER_BOOSTER: f32 = 0.62;
/// Upper bound of the victory celebration duration, in seconds.
const VICTORY_MAX_SECS: f32 = 7.5;
/// Delay before the first victory burst, in seconds.
const VICTORY_FIRST_BURST_DELAY_SECS: f32 = 0.32;
/// Delay between consecutive victory bursts, in seconds.
const VICTORY_BURST_INTERVAL_SECS: f32 = 0.58;
/// Minimum combo count that earns the first combo callout.
const COMBO_TIER_2: u32 = 2;
/// Combo count of the second combo callout tier.
const COMBO_TIER_3: u32 = 3;
/// Combo count of the third combo callout tier.
const COMBO_TIER_4: u32 = 4;
/// Combo count from which the top combo callout tier applies.
const COMBO_TIER_5: u32 = 5;
/// Score popup font size without a combo.
const COMBO_POPUP_SIZE_BASE: f32 = 24.0;
/// Score popup font size at combo tier 2.
const COMBO_POPUP_SIZE_TIER_2: f32 = 28.0;
/// Score popup font size at combo tier 3.
const COMBO_POPUP_SIZE_TIER_3: f32 = 32.0;
/// Score popup font size at combo tier 4 and above.
const COMBO_POPUP_SIZE_TOP: f32 = 36.0;

/// Spawns curved Bezier energy orbs flying from cleared tiles up to the HUD objectives or Boss bar.
#[allow(clippy::too_many_arguments)]
fn spawn_flying_orbs(
    commands: &mut Commands,
    vfx: &VfxTextures,
    cells: &[CellPos],
    session: &wyrdstone_core::LevelSession,
    layout: &Match3InputState,
    win_w: f32,
    win_h: f32,
    base_duration: f32,
) {
    if cells.is_empty() {
        return;
    }
    let boss_weakness = session.boss.as_ref().map(|b| b.active_weakness());
    let has_boss = boss_weakness.is_some();
    let has_non_boss_obj = !session.objectives.is_empty();
    let step = (cells.len() / MAX_FLYING_ORBS_PER_WAVE).max(1);
    let (obj_target, boss_target) = if layout.hud_mode.uses_side_rails() {
        let rail_w = if layout.side_rail_width_px > 0.0 {
            layout.side_rail_width_px
        } else {
            DESKTOP_SIDE_RAIL_WIDTH_PX
        };
        let rail_x = -win_w * 0.5 + rail_w * 0.5 + 10.0;
        (
            Vec2::new(rail_x, win_h * 0.10),
            Vec2::new(rail_x, win_h * 0.16),
        )
    } else {
        (
            Vec2::new(-win_w * 0.14, win_h * 0.43),
            Vec2::new(win_w * 0.16, win_h * 0.43),
        )
    };

    for (idx, &pos) in cells
        .iter()
        .step_by(step)
        .take(MAX_FLYING_ORBS_PER_WAVE)
        .enumerate()
    {
        let start = cell_to_world(pos, layout);
        let rune_opt = session.board.get(pos).and_then(|c| c.rune);
        let matches_weakness = boss_weakness.is_some_and(|w| rune_opt == Some(w));
        let to_boss = has_boss && (matches_weakness || !has_non_boss_obj || idx % 2 == 1);
        let target = if to_boss { boss_target } else { obj_target };
        let color = if to_boss {
            Color::srgba(1.0, 0.56, 0.24, 0.96)
        } else {
            rune_opt
                .map(|r| {
                    let [rr, gg, bb] = rune_base_rgb(r);
                    Color::srgba(
                        (rr as f32 / 255.0 * 1.25).min(1.0),
                        (gg as f32 / 255.0 * 1.25).min(1.0),
                        (bb as f32 / 255.0 * 1.25).min(1.0),
                        0.96,
                    )
                })
                .unwrap_or(COLOR_ACCENT_GOLD)
        };
        let mid = start.lerp(target, 0.5);
        let arc_side = if idx % 2 == 0 { -1.0 } else { 1.0 };
        let control = mid + Vec2::new(arc_side * (65.0 + (idx % 3) as f32 * 28.0), 42.0);
        let duration = (base_duration * (0.88 + (idx % 4) as f32 * 0.08)).max(0.22);

        commands.spawn((
            Match3Cleanup,
            FlyingOrb {
                start,
                control,
                target,
                elapsed: 0.0,
                duration,
                color,
            },
            Sprite {
                image: vfx.spark_glow.clone(),
                color,
                custom_size: Some(Vec2::splat(26.0)),
                ..default()
            },
            Transform::from_xyz(start.x, start.y, Z_SELECTION_RING + 2.2),
        ));
    }
}

pub(super) fn spawn_clear_particles(
    commands: &mut Commands,
    vfx: &VfxTextures,
    cells: &[CellPos],
    session: &wyrdstone_core::LevelSession,
    layout: &Match3InputState,
) {
    for &pos in cells {
        let center = cell_to_world(pos, layout);
        let color = session
            .board
            .get(pos)
            .and_then(|c| c.rune)
            .map(|r| {
                let [rr, gg, bb] = rune_base_rgb(r);
                Color::srgb(
                    (rr as f32 / 255.0 * 1.18).min(1.0),
                    (gg as f32 / 255.0 * 1.18).min(1.0),
                    (bb as f32 / 255.0 * 1.18).min(1.0),
                )
            })
            .unwrap_or(COLOR_ACCENT_GOLD);

        // Bright radial impact flash on the cleared tile.
        spawn_textured_vfx(
            commands,
            vfx.soft_orb.clone(),
            center,
            Vec2::splat(layout.tile_size * 1.25),
            color.with_alpha(0.78),
            0.22,
            0.0,
            0.0,
            0.65,
            1.35,
        );

        for i in 0..PARTICLES_PER_CLEARED_TILE {
            let angle = (i as f32 / PARTICLES_PER_CLEARED_TILE as f32) * std::f32::consts::TAU
                + (pos.col as f32 * 0.43 + pos.row as f32 * 0.29);
            let speed_scale = 0.68 + ((i * 37 + pos.col * 13) % 10) as f32 * 0.065;
            let size_scale = 0.72 + ((i * 19 + pos.row * 7) % 5) as f32 * 0.14;
            let dir = Vec2::new(angle.cos(), angle.sin());
            let spin = if i % 2 == 0 { 5.2 } else { -5.2 };
            commands.spawn((
                Match3Cleanup,
                BurstParticle {
                    velocity: dir * PARTICLE_SPEED_PX * speed_scale + Vec2::new(0.0, 42.0),
                    elapsed: 0.0,
                    lifetime: PARTICLE_LIFETIME_SECS * (0.85 + (i % 3) as f32 * 0.15),
                    spin,
                },
                Sprite {
                    image: vfx.spark_glow.clone(),
                    color,
                    custom_size: Some(Vec2::splat(PARTICLE_SIZE_PX * size_scale)),
                    ..default()
                },
                Transform::from_xyz(center.x, center.y, Z_SELECTION_RING + 1.0),
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_textured_vfx(
    commands: &mut Commands,
    image: Handle<Image>,
    center: Vec2,
    size: Vec2,
    color: Color,
    lifetime: f32,
    rotation_rad: f32,
    rotation_speed: f32,
    start_scale: f32,
    end_scale: f32,
) {
    commands.spawn((
        Match3Cleanup,
        BlastBeam {
            elapsed: 0.0,
            lifetime,
            rotation_speed,
            start_scale,
            end_scale,
        },
        Sprite {
            image,
            color,
            custom_size: Some(size),
            ..default()
        },
        Transform::from_xyz(center.x, center.y, Z_SELECTION_RING + 1.5)
            .with_rotation(Quat::from_rotation_z(rotation_rad))
            .with_scale(Vec3::splat(start_scale)),
    ));
}

fn spawn_shockwave_ring(
    commands: &mut Commands,
    vfx: &VfxTextures,
    center: Vec2,
    size: Vec2,
    color: Color,
    lifetime: f32,
) {
    spawn_textured_vfx(
        commands,
        vfx.shockwave_ring.clone(),
        center,
        size,
        color,
        lifetime,
        0.0,
        0.0,
        0.42,
        1.42,
    );
}

#[allow(clippy::too_many_arguments)]
fn spawn_lightning_strike(
    commands: &mut Commands,
    vfx: &VfxTextures,
    center: Vec2,
    beam_thickness: f32,
    beam_length: f32,
    horizontal: bool,
    color: Color,
    lifetime: f32,
) {
    let rotation = if horizontal {
        std::f32::consts::FRAC_PI_2
    } else {
        0.0
    };
    spawn_textured_vfx(
        commands,
        vfx.lightning_beam.clone(),
        center,
        Vec2::new(beam_thickness, beam_length),
        color,
        lifetime,
        rotation,
        0.0,
        0.92,
        1.12,
    );
}

/// Spawns dedicated high-impact VFX for an activated charged rune (Line, Bomb, or Bifrost Shard).
#[allow(clippy::too_many_arguments)]
fn spawn_booster_vfx_for(
    commands: &mut Commands,
    vfx: &VfxTextures,
    pos: CellPos,
    booster: Booster,
    cols: usize,
    rows: usize,
    layout: &Match3InputState,
) {
    let center = cell_to_world(pos, layout);
    let board_w = cols as f32 * layout.cell_step;
    let board_h = rows as f32 * layout.cell_step;
    let center_y = layout.board_center_y;

    match booster {
        Booster::None => {}
        Booster::LineHorizontal => {
            spawn_lightning_strike(
                commands,
                vfx,
                Vec2::new(0.0, center.y),
                layout.tile_size * 1.05,
                board_w * 1.08,
                true,
                Color::srgba(0.60, 0.96, 1.0, 0.98),
                0.68,
            );
            spawn_shockwave_ring(
                commands,
                vfx,
                center,
                Vec2::splat(layout.cell_step * 2.1),
                Color::srgba(1.0, 0.90, 0.42, 0.94),
                0.56,
            );
        }
        Booster::LineVertical => {
            spawn_lightning_strike(
                commands,
                vfx,
                Vec2::new(center.x, center_y),
                layout.tile_size * 1.05,
                board_h * 1.08,
                false,
                Color::srgba(0.60, 0.96, 1.0, 0.98),
                0.68,
            );
            spawn_shockwave_ring(
                commands,
                vfx,
                center,
                Vec2::splat(layout.cell_step * 2.1),
                Color::srgba(1.0, 0.90, 0.42, 0.94),
                0.56,
            );
        }
        Booster::Bomb => {
            spawn_shockwave_ring(
                commands,
                vfx,
                center,
                Vec2::splat(layout.cell_step * 3.8),
                Color::srgba(1.0, 0.54, 0.16, 0.98),
                0.72,
            );
            spawn_shockwave_ring(
                commands,
                vfx,
                center,
                Vec2::splat(layout.cell_step * 2.4),
                Color::srgba(1.0, 0.88, 0.36, 0.95),
                0.56,
            );
            spawn_textured_vfx(
                commands,
                vfx.soft_orb.clone(),
                center,
                Vec2::splat(layout.cell_step * 3.0),
                Color::srgba(1.0, 0.72, 0.24, 0.72),
                0.52,
                0.0,
                0.0,
                0.45,
                1.45,
            );
        }
        Booster::BifrostShard => {
            spawn_textured_vfx(
                commands,
                vfx.runic_vortex.clone(),
                center,
                Vec2::splat(board_w.min(board_h) * 0.86),
                Color::srgba(0.62, 0.88, 1.0, 0.84),
                0.82,
                0.0,
                3.4,
                0.45,
                1.32,
            );
            spawn_shockwave_ring(
                commands,
                vfx,
                center,
                Vec2::splat(layout.cell_step * 3.4),
                Color::srgba(0.98, 0.72, 0.96, 0.94),
                0.68,
            );
        }
    }
}

pub(super) fn spawn_patron_fury_vfx(
    commands: &mut Commands,
    vfx: &VfxTextures,
    patron: PatronGod,
    targets: &[CellPos],
    cols: usize,
    rows: usize,
    layout: &Match3InputState,
) {
    let board_w = cols as f32 * layout.cell_step;
    let board_h = rows as f32 * layout.cell_step;
    let center_y = layout.board_center_y;
    match patron {
        PatronGod::Thor => {
            // Vertical cyan lightning bolts + impact shockwaves on every targeted cell.
            for &pos in targets {
                let w = cell_to_world(pos, layout);
                spawn_lightning_strike(
                    commands,
                    vfx,
                    Vec2::new(w.x, center_y),
                    layout.tile_size * 0.95,
                    board_h * 1.06,
                    false,
                    Color::srgba(0.55, 0.95, 1.0, 0.98),
                    0.44,
                );
                spawn_shockwave_ring(
                    commands,
                    vfx,
                    w,
                    Vec2::splat(layout.cell_step * 1.45),
                    Color::srgba(0.65, 0.95, 1.0, 0.90),
                    0.38,
                );
            }
        }
        PatronGod::Freya => {
            // Radiant golden-rose runic mandala + starburst rings across cleared tiles.
            spawn_textured_vfx(
                commands,
                vfx.runic_vortex.clone(),
                Vec2::new(0.0, center_y),
                Vec2::splat(board_w.min(board_h) * 0.98),
                Color::srgba(1.0, 0.78, 0.56, 0.62),
                0.56,
                0.0,
                -1.4,
                0.55,
                1.25,
            );
            for &pos in targets {
                let w = cell_to_world(pos, layout);
                spawn_shockwave_ring(
                    commands,
                    vfx,
                    w,
                    Vec2::splat(layout.cell_step * 1.5),
                    Color::srgba(1.0, 0.84, 0.42, 0.92),
                    0.44,
                );
            }
        }
        PatronGod::Loki => {
            // Spinning violet trickster runic vortex + emerald shockwaves on spawned boosters.
            spawn_textured_vfx(
                commands,
                vfx.runic_vortex.clone(),
                Vec2::new(0.0, center_y),
                Vec2::splat(board_w.min(board_h) * 0.96),
                Color::srgba(0.68, 0.36, 1.0, 0.72),
                0.56,
                0.0,
                4.2,
                0.55,
                1.22,
            );
            for &pos in targets {
                let w = cell_to_world(pos, layout);
                spawn_shockwave_ring(
                    commands,
                    vfx,
                    w,
                    Vec2::splat(layout.cell_step * 1.65),
                    Color::srgba(0.32, 0.96, 0.68, 0.94),
                    0.46,
                );
            }
        }
        PatronGod::Odin => {
            // Rotating golden Allfather runic aura + solar-crimson shockwave on spawned Surtr Bomb.
            spawn_textured_vfx(
                commands,
                vfx.runic_vortex.clone(),
                Vec2::new(0.0, center_y),
                Vec2::splat(board_w.min(board_h) * 0.96),
                Color::srgba(1.0, 0.86, 0.34, 0.74),
                0.58,
                0.0,
                -2.4,
                0.55,
                1.26,
            );
            for &pos in targets {
                let w = cell_to_world(pos, layout);
                spawn_shockwave_ring(
                    commands,
                    vfx,
                    w,
                    Vec2::splat(layout.cell_step * 2.1),
                    Color::srgba(1.0, 0.58, 0.22, 0.95),
                    0.48,
                );
            }
        }
    }
}

pub(super) fn spawn_loki_vfx(
    commands: &mut Commands,
    vfx: &VfxTextures,
    cols: usize,
    rows: usize,
    layout: &Match3InputState,
) {
    let board_w = cols as f32 * layout.cell_step;
    let board_h = rows as f32 * layout.cell_step;
    let center_y = layout.board_center_y;
    spawn_textured_vfx(
        commands,
        vfx.runic_vortex.clone(),
        Vec2::new(0.0, center_y),
        Vec2::splat(board_w.min(board_h) * 1.02),
        Color::srgba(0.68, 0.44, 1.0, 0.78),
        0.46,
        0.0,
        4.4,
        0.55,
        1.20,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_tool_vfx(
    commands: &mut Commands,
    vfx: &VfxTextures,
    tool: ActiveTool,
    cell: CellPos,
    affected_cells: &[CellPos],
    cols: usize,
    rows: usize,
    layout: &Match3InputState,
) {
    let center = cell_to_world(cell, layout);
    let board_w = cols as f32 * layout.cell_step;
    let board_h = rows as f32 * layout.cell_step;
    let center_y = layout.board_center_y;
    match tool {
        ActiveTool::ThorBolt => {
            spawn_lightning_strike(
                commands,
                vfx,
                Vec2::new(0.0, center.y),
                layout.tile_size * 0.95,
                board_w * 1.06,
                true,
                Color::srgba(0.50, 0.94, 1.0, 0.96),
                0.38,
            );
        }
        ActiveTool::DrakkarCharge => {
            spawn_lightning_strike(
                commands,
                vfx,
                Vec2::new(0.0, center.y),
                layout.tile_size * 0.95,
                board_w * 1.06,
                true,
                Color::srgba(1.0, 0.86, 0.34, 0.96),
                0.40,
            );
            spawn_lightning_strike(
                commands,
                vfx,
                Vec2::new(center.x, center_y),
                layout.tile_size * 0.95,
                board_h * 1.06,
                false,
                Color::srgba(1.0, 0.86, 0.34, 0.96),
                0.40,
            );
            spawn_shockwave_ring(
                commands,
                vfx,
                center,
                Vec2::splat(layout.cell_step * 2.2),
                Color::srgba(1.0, 0.92, 0.52, 0.92),
                0.38,
            );
        }
        ActiveTool::SurtrEmber => {
            spawn_shockwave_ring(
                commands,
                vfx,
                center,
                Vec2::splat(layout.cell_step * 3.4),
                Color::srgba(1.0, 0.50, 0.16, 0.95),
                0.44,
            );
            spawn_textured_vfx(
                commands,
                vfx.soft_orb.clone(),
                center,
                Vec2::splat(layout.cell_step * 2.6),
                Color::srgba(1.0, 0.70, 0.24, 0.65),
                0.32,
                0.0,
                0.0,
                0.5,
                1.35,
            );
        }
        ActiveTool::Mjolnir => {
            spawn_shockwave_ring(
                commands,
                vfx,
                center,
                Vec2::splat(layout.cell_step * 1.8),
                Color::srgba(0.68, 0.94, 1.0, 0.95),
                0.36,
            );
        }
        ActiveTool::BifrostPrism => {
            let prism_colors = [
                Color::srgba(0.98, 0.42, 0.62, 0.92),
                Color::srgba(0.42, 0.92, 1.0, 0.92),
                Color::srgba(0.98, 0.84, 0.34, 0.92),
                Color::srgba(0.68, 0.46, 1.0, 0.92),
            ];
            for (idx, &pos) in affected_cells.iter().enumerate() {
                let w = cell_to_world(pos, layout);
                spawn_shockwave_ring(
                    commands,
                    vfx,
                    w,
                    Vec2::splat(layout.cell_step * 1.45),
                    prism_colors[idx % prism_colors.len()],
                    0.38,
                );
            }
        }
        ActiveTool::LokiShuffle => {
            spawn_loki_vfx(commands, vfx, cols, rows, layout);
        }
    }
}

pub(super) fn spawn_floating_score(
    commands: &mut Commands,
    cells: &[CellPos],
    label: String,
    color: Color,
    font_size: f32,
    layout: &Match3InputState,
) {
    if cells.is_empty() {
        return;
    }
    let mut sum = Vec2::ZERO;
    for &p in cells {
        sum += cell_to_world(p, layout);
    }
    let center = sum / cells.len() as f32;
    commands
        .spawn((
            Match3Cleanup,
            FloatingScore {
                elapsed: 0.0,
                lifetime: FLOATING_TEXT_LIFETIME_SECS,
            },
            Text2d::new(label.clone()),
            TextFont {
                font_size,
                ..default()
            },
            TextColor(color),
            Transform::from_xyz(center.x, center.y + 8.0, Z_SELECTION_RING + 2.0)
                .with_scale(Vec3::splat(0.65)),
        ))
        .with_children(|p| {
            p.spawn((
                FloatingScoreShadow { base_alpha: 0.88 },
                Text2d::new(label),
                TextFont {
                    font_size,
                    ..default()
                },
                TextColor(Color::srgba(0.03, 0.04, 0.08, 0.88)),
                Transform::from_xyz(1.5, -1.5, -0.05),
            ));
        });
}

/// Text popup held over the middle of the board.
pub(super) fn spawn_board_toast(commands: &mut Commands, label: String, layout: &Match3InputState) {
    let max_width = (layout.window_width * BOARD_TOAST_MAX_WIDTH_RATIO).min(layout.board_width);
    commands
        .spawn((
            Match3Cleanup,
            BoardToast {
                elapsed: 0.0,
                lifetime: board_toast_lifetime(&label),
                center_y: layout.board_center_y,
            },
            // A line of no height through the board centre, which the panel straddles.
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(50.0),
                width: Val::Percent(100.0),
                height: Val::Px(0.0),
                margin: UiRect::top(Val::Px(-layout.board_center_y)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            ZIndex(BOARD_TOAST_Z),
            // Shown once the layout has measured the text.
            Visibility::Hidden,
        ))
        .with_children(|line| {
            line.spawn((
                BoardToastPanel,
                Node {
                    max_width: Val::Px(max_width),
                    flex_shrink: 0.0,
                    justify_content: JustifyContent::Center,
                    padding: UiRect::axes(
                        Val::Px(BOARD_TOAST_PADDING_X_PX),
                        Val::Px(BOARD_TOAST_PADDING_Y_PX),
                    ),
                    border: UiRect::all(Val::Px(BOARD_TOAST_BORDER_PX)),
                    ..default()
                },
                BackgroundColor(COLOR_PANEL_DARK.with_alpha(BOARD_TOAST_PANEL_ALPHA)),
                BorderColor(COLOR_ACCENT_GOLD),
                BorderRadius::all(Val::Px(RADIUS_SM)),
            ))
            .with_children(|panel| {
                panel.spawn((
                    BoardToastText,
                    Text::new(label),
                    TextFont {
                        font_size: BOARD_TOAST_FONT_SIZE,
                        ..default()
                    },
                    TextLayout::new_with_justify(JustifyText::Center),
                    TextColor(COLOR_ACCENT_GOLD),
                ));
            });
        });
}

/// Longer messages stay up longer.
fn board_toast_lifetime(label: &str) -> f32 {
    let span = (BOARD_TOAST_LONG_CHARS - BOARD_TOAST_SHORT_CHARS) as f32;
    let extra = label
        .chars()
        .count()
        .saturating_sub(BOARD_TOAST_SHORT_CHARS) as f32;
    let share = (extra / span).min(1.0);
    BOARD_TOAST_MIN_LIFETIME_SECS
        + share * (BOARD_TOAST_MAX_LIFETIME_SECS - BOARD_TOAST_MIN_LIFETIME_SECS)
}

/// The toast on screen, its panel and its text.
#[derive(SystemParam)]
pub struct BoardToasts<'w, 's> {
    lines: Query<
        'w,
        's,
        (
            Entity,
            &'static mut BoardToast,
            &'static mut Node,
            &'static mut Visibility,
        ),
    >,
    panels: Query<
        'w,
        's,
        (&'static mut BackgroundColor, &'static mut BorderColor),
        With<BoardToastPanel>,
    >,
    texts: Query<
        'w,
        's,
        (
            &'static mut TextColor,
            &'static mut TextFont,
            Option<&'static ComputedNode>,
        ),
        With<BoardToastText>,
    >,
}

/// Rises, fades and removes the board toast. A newer message replaces the one still up.
/// Leaving the board removes it with the rest of the scene, through `Match3Cleanup`.
pub fn animate_board_toast(
    mut commands: Commands,
    time: Res<Time>,
    ctx: Res<GameContext>,
    input_state: Res<Match3InputState>,
    mut toasts: BoardToasts,
) {
    tick_board_toasts(
        &mut commands,
        &mut toasts,
        time.delta_secs(),
        ctx.active_modal != ActiveModal::None,
        input_state.hud_mode.is_mobile(),
    );
}

fn tick_board_toasts(
    commands: &mut Commands,
    toasts: &mut BoardToasts,
    dt: f32,
    covered_by_modal: bool,
    mobile: bool,
) {
    let newest = toasts
        .lines
        .iter_mut()
        .filter_map(|(entity, toast, ..)| toast.is_added().then_some(entity))
        .last();
    // Height of the text in logical pixels, once it has been laid out.
    let mut text_height = 0.0;
    for (_, font, computed) in &toasts.texts {
        if let Some(node) = computed {
            text_height = node.size().y * node.inverse_scale_factor();
            let max_height =
                font.font_size * BOARD_TOAST_LINE_HEIGHT * (BOARD_TOAST_PHONE_MAX_LINES + 0.5);
            if mobile && font.font_size > FONT_BODY && text_height > max_height {
                for (_, mut font, _) in &mut toasts.texts {
                    font.font_size = FONT_BODY;
                }
                break;
            }
        }
    }
    let measured = text_height > 0.0;
    for (entity, mut toast, mut node, mut visibility) in &mut toasts.lines {
        // A covered message is not being read: it keeps its time for after the modal.
        if !covered_by_modal {
            toast.elapsed += dt;
        }
        if toast.elapsed >= toast.lifetime || newest.is_some_and(|keep| keep != entity) {
            commands.entity(entity).despawn_recursive();
            continue;
        }
        let progress = toast.elapsed / toast.lifetime;
        let alpha = ((1.0 - progress) / (1.0 - BOARD_TOAST_FADE_START)).clamp(0.0, 1.0);
        node.margin.top = Val::Px(-toast.center_y - BOARD_TOAST_RISE_PX * progress);
        *visibility = if measured && !covered_by_modal {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        // Only one toast is up once the older ones are gone.
        for (mut background, mut border) in &mut toasts.panels {
            background.0 = background.0.with_alpha(alpha * BOARD_TOAST_PANEL_ALPHA);
            border.0 = border.0.with_alpha(alpha);
        }
        for (mut color, ..) in &mut toasts.texts {
            color.0 = color.0.with_alpha(alpha);
        }
    }
}

/// Secures a Weekly medal the moment the score reaches it. The move that earned it can no
/// longer be undone.
pub fn secure_weekly_medal(
    mut commands: Commands,
    mut ctx: ResMut<GameContext>,
    mut input_state: ResMut<Match3InputState>,
) {
    // Bypassed so that an ordinary frame does not mark the context as changed.
    let Some(medal) = ctx.bypass_change_detection().secure_weekly_medal() else {
        return;
    };
    ctx.set_changed();
    input_state.undo_snapshot = None;
    input_state.stale_hud = true;
    let name = ctx.data.i18n.t(weekly_medal_name_key(medal)).to_string();
    spawn_board_toast(
        &mut commands,
        ctx.data
            .i18n
            .t_fmt("match3.weekly.secured", &[("medal", name)]),
        &input_state,
    );
}

/// Advances the stepped Match-3 animation state machine (swap -> clear -> fall -> cascade).
#[allow(clippy::too_many_arguments)]
pub fn tick_board_animation(
    mut commands: Commands,
    time: Res<Time>,
    mut ctx: ResMut<GameContext>,
    textures: Res<RuneTextures>,
    vfx: Res<VfxTextures>,
    (sound_bank, safe_area, mut haptics): (
        Res<SoundBank>,
        Res<SafeAreaInsets>,
        EventWriter<HapticEvent>,
    ),
    windows: Query<&Window, With<PrimaryWindow>>,
    mut input_state: ResMut<Match3InputState>,
    mut next_state: ResMut<NextState<AppState>>,
    all_sprites: Query<Entity, With<Match3Entity>>,
    hint_rings: Query<Entity, (With<super::HintRingMarker>, Without<BoardTileVisual>)>,
    mut tile_q: Query<(&BoardTileVisual, &mut Transform, &mut Sprite)>,
    mut timer_text_q: Query<(&mut Text, &mut TextColor), With<Match3TimerText>>,
) {
    let Ok(window) = windows.get_single() else {
        return;
    };
    let dt = time.delta_secs();

    // Clear boss portrait hit-flash shortly after damage lands.
    if input_state.boss_hit_flash_secs > 0.0 {
        input_state.boss_hit_flash_secs = (input_state.boss_hit_flash_secs - dt).max(0.0);
        if input_state.boss_hit_flash_secs == 0.0 {
            if let Some(session) = ctx.active_session.as_mut() {
                session.clear_boss_hit_marker();
            }
            input_state.stale_hud = true;
        }
    }

    // Tick optional level countdown timer. It only runs while the board is idle: swap, clear,
    // fall and celebration animation time no longer counts against a timed level, and the Help
    // modal pauses it too.
    let timer_paused = !input_state.is_idle() || ctx.active_modal == ActiveModal::Help;
    if !timer_paused {
        let timer_changed = ctx
            .active_session
            .as_mut()
            .map(|s| s.tick_timer(dt))
            .unwrap_or(false);
        if timer_changed {
            match ctx.active_session.as_ref().map(|s| s.outcome) {
                Some(LevelOutcome::Victory) => {
                    play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                    haptics.send(HapticEvent(HapticKind::Victory));
                    input_state.dirty_hud = true;
                    input_state.valhalla_bonus_shown = false;
                    input_state.phase = BoardAnimPhase::VictoryCelebration {
                        elapsed: 0.0,
                        duration: ctx.anim_duration(1.6),
                        next_burst_at: ctx.anim_duration(VICTORY_FIRST_BURST_DELAY_SECS),
                        burst_index: 0,
                    };
                    ctx.save_won_board();
                    return;
                }
                Some(LevelOutcome::Defeat) => {
                    enter_defeat_beat(&mut commands, &ctx, &sound_bank, &mut input_state, true);
                    return;
                }
                _ => {}
            }
            if let Some(session) = ctx.active_session.as_ref() {
                if session.is_blitz {
                    input_state.dirty_hud_soft = true;
                }
                // Update timer text in-place instead of rebuilding the entire HUD every second.
                if let Some(secs) = session.time_left_secs {
                    let whole = secs.ceil() as u32;
                    let frozen = session.is_blitz && session.blitz_freeze_secs > 0.0;
                    let formatted = if frozen {
                        ctx.data
                            .i18n
                            .t_fmt("match3.hud.timer_frozen", &[("secs", whole.to_string())])
                    } else {
                        ctx.data
                            .i18n
                            .t_fmt("match3.hud.timer", &[("secs", whole.to_string())])
                    };
                    let color = if frozen {
                        Color::srgb(0.45, 0.88, 1.0)
                    } else if whole <= 15 {
                        COLOR_ACCENT_CRIMSON_TEXT
                    } else {
                        COLOR_ACCENT_TEAL_TEXT
                    };
                    for (mut text, mut text_col) in &mut timer_text_q {
                        text.0 = formatted.clone();
                        text_col.0 = color;
                    }
                }
            }
        }
    }

    if input_state.hint_pair.is_none() && !hint_rings.is_empty() {
        for entity in &hint_rings {
            commands.entity(entity).try_despawn();
        }
    }
    if ctx.active_modal == ActiveModal::Help {
        return;
    }
    if input_state.reduced_motion {
        input_state.hit_stop_secs = 0.0;
    } else if input_state.hit_stop_secs > 0.0 {
        input_state.hit_stop_secs = (input_state.hit_stop_secs - dt).max(0.0);
        return;
    }

    let phase = std::mem::take(&mut input_state.phase);
    match phase {
        BoardAnimPhase::Idle => {
            if let Some((ba, bb)) = input_state.buffered_swap.take() {
                if ctx.active_modal != ActiveModal::Help && ctx.armed_tool.is_none() {
                    input_state.clear_hint();
                    if super::start_swap_animation(ba, bb, &ctx, &mut input_state) {
                        play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                        return;
                    }
                }
            }
            const FTUE_HINT_IDLE_SECS: f32 = 0.65;
            let ftue_fast_hint = ctx.city.stats.total_victories == 0
                && ctx.active_session.as_ref().is_some_and(|s| {
                    !s.is_trial
                        && !s.is_blitz
                        && s.endless.is_none()
                        && s.initial_moves.saturating_sub(s.moves_left) < 3
                });
            let hint_delay = if ftue_fast_hint {
                FTUE_HINT_IDLE_SECS
            } else {
                HINT_IDLE_SECS
            };
            input_state.idle_secs += dt;
            if input_state.idle_secs >= hint_delay {
                if !input_state.hint_checked {
                    input_state.hint_checked = true;
                    input_state.hint_pair = super::suggested_swap(&ctx);
                }
                if let Some((ha, hb)) = input_state.hint_pair {
                    if hint_rings.is_empty() {
                        for cell in [ha, hb] {
                            let w = cell_to_world(cell, &input_state);
                            commands.spawn((
                                Match3Cleanup,
                                Match3Entity,
                                super::HintRingMarker,
                                Sprite {
                                    image: textures.selection_ring.clone(),
                                    color: Color::srgba(0.32, 0.96, 1.0, 0.95),
                                    custom_size: Some(Vec2::splat(input_state.cell_step * 0.98)),
                                    ..default()
                                },
                                Transform::from_xyz(w.x, w.y, Z_SELECTION_RING - 0.05),
                            ));
                        }
                    }
                    let pulse = if input_state.reduced_motion {
                        1.0
                    } else {
                        1.0 + 0.11 * ((input_state.idle_secs * 5.0).sin() * 0.5 + 0.5)
                    };
                    let wa = cell_to_world(ha, &input_state);
                    let wb = cell_to_world(hb, &input_state);
                    let nudge = if input_state.reduced_motion {
                        0.0
                    } else {
                        3.5 * (input_state.idle_secs * 5.0).sin().max(0.0)
                    };
                    let glow = Color::srgb(1.0, 0.96, 0.72);
                    for (tile, mut tf, mut sprite) in &mut tile_q {
                        if tile.pos == ha || tile.pos == hb {
                            tf.scale = Vec3::splat(pulse);
                            sprite.color = glow;
                            if nudge > 0.0 {
                                let base = if tile.pos == ha { wa } else { wb };
                                let dir = if tile.pos == ha {
                                    (wb - wa).normalize_or_zero()
                                } else {
                                    (wa - wb).normalize_or_zero()
                                };
                                tf.translation.x = base.x + dir.x * nudge;
                                tf.translation.y = base.y + dir.y * nudge;
                            }
                        }
                    }
                }
            }
            input_state.phase = BoardAnimPhase::Idle;
        }
        BoardAnimPhase::Swapping {
            a,
            b,
            mut elapsed,
            duration,
        } => {
            elapsed += dt;
            let t = ease_out_quad((elapsed / duration).clamp(0.0, 1.0));
            let wa = cell_to_world(a, &input_state);
            let wb = cell_to_world(b, &input_state);
            for (tile, mut tf, _) in &mut tile_q {
                if tile.pos == a {
                    let p = wa.lerp(wb, t);
                    tf.translation.x = p.x;
                    tf.translation.y = p.y;
                    tf.translation.z = Z_RUNE_SPRITE + 0.4;
                    if !input_state.reduced_motion {
                        tf.scale = Vec3::splat(1.0 + 0.10 * (t * std::f32::consts::PI).sin());
                    }
                } else if tile.pos == b {
                    let p = wb.lerp(wa, t);
                    tf.translation.x = p.x;
                    tf.translation.y = p.y;
                    tf.translation.z = Z_RUNE_SPRITE;
                }
            }

            if elapsed >= duration {
                // An endless board offers no Undo.
                let pre_swap = ctx
                    .active_session
                    .clone()
                    .filter(|session| session.endless.is_none())
                    .map(|session| UndoSnapshot {
                        session,
                        total_runes_cleared: ctx.city.stats.total_runes_cleared,
                        best_combo: ctx.city.stats.best_combo,
                    });
                let started = ctx.active_session.as_mut().map(|s| s.begin_swap(a, b));
                if let Some(Ok((turn, TurnStep::ClearPending(preview)))) = started {
                    if !input_state.undo_used {
                        input_state.undo_snapshot = pre_swap;
                    }
                    if let Some(session) = ctx.active_session.as_ref() {
                        rebuild_board_now(
                            &mut commands,
                            session,
                            &textures,
                            &vfx,
                            window,
                            *safe_area,
                            &mut input_state,
                            &all_sprites,
                            None,
                            ctx.colorblind_mode,
                        );
                    }
                    // A win decided by this move, or a move of an endless board, must survive a
                    // game ended in the cascade.
                    if ctx.begin_turn(turn, &preview) {
                        ctx.save_move();
                    }
                    input_state.dirty_hud_soft = true;
                    if !preview.prepared.converted_boosters.is_empty()
                        || preview.fired_boosters.len() >= 2
                    {
                        spawn_floating_score(
                            &mut commands,
                            &preview.prepared.cells,
                            ctx.data.i18n.t("match3.callout.super_combo").to_string(),
                            COLOR_ACCENT_GOLD,
                            30.0,
                            &input_state,
                        );
                    }
                    if !preview.prepared.converted_boosters.is_empty() {
                        input_state.phase = BoardAnimPhase::SuperComboCharge {
                            preview,
                            elapsed: 0.0,
                            duration: ctx.anim_duration(0.64),
                            beams_spawned: false,
                        };
                    } else {
                        let base_clear = if preview.fired_boosters.is_empty() {
                            ctx.data.balance.clear_anim_seconds
                        } else {
                            ctx.data.balance.clear_anim_seconds * BOOSTER_CLEAR_DURATION_FACTOR
                        };
                        let cleared_set: HashSet<CellPos> =
                            preview.prepared.cells.iter().copied().collect();
                        input_state.phase = BoardAnimPhase::Clearing {
                            preview,
                            cleared_set,
                            elapsed: 0.0,
                            duration: ctx.anim_duration(base_clear),
                            particles_spawned: false,
                        };
                    }
                } else {
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    input_state.phase = BoardAnimPhase::SwapRevert {
                        a,
                        b,
                        elapsed: 0.0,
                        duration,
                    };
                }
            } else {
                input_state.phase = BoardAnimPhase::Swapping {
                    a,
                    b,
                    elapsed,
                    duration,
                };
            }
        }
        BoardAnimPhase::SwapRevert {
            a,
            b,
            mut elapsed,
            duration,
        } => {
            elapsed += dt;
            let t = ease_out_quad((elapsed / duration).clamp(0.0, 1.0));
            let wa = cell_to_world(a, &input_state);
            let wb = cell_to_world(b, &input_state);
            for (tile, mut tf, _) in &mut tile_q {
                if tile.pos == a {
                    let p = wb.lerp(wa, t);
                    tf.translation.x = p.x;
                    tf.translation.y = p.y;
                } else if tile.pos == b {
                    let p = wa.lerp(wb, t);
                    tf.translation.x = p.x;
                    tf.translation.y = p.y;
                }
            }

            if elapsed >= duration {
                for (tile, mut tf, _) in &mut tile_q {
                    if tile.pos == a {
                        tf.translation.x = wa.x;
                        tf.translation.y = wa.y;
                    } else if tile.pos == b {
                        tf.translation.x = wb.x;
                        tf.translation.y = wb.y;
                    }
                }
                input_state.phase = BoardAnimPhase::Idle;
            } else {
                input_state.phase = BoardAnimPhase::SwapRevert {
                    a,
                    b,
                    elapsed,
                    duration,
                };
            }
        }
        BoardAnimPhase::SuperComboCharge {
            preview,
            mut elapsed,
            duration,
            mut beams_spawned,
        } => {
            if !beams_spawned {
                play_sfx(&mut commands, &sound_bank, SfxKind::FuryUnleash);
                let colors = [
                    Color::srgba(0.98, 0.84, 0.32, 0.88),
                    Color::srgba(0.42, 0.92, 1.0, 0.88),
                    Color::srgba(0.98, 0.45, 0.68, 0.88),
                ];
                for (idx, &(pos, _)) in preview.prepared.converted_boosters.iter().enumerate() {
                    let w = cell_to_world(pos, &input_state);
                    spawn_shockwave_ring(
                        &mut commands,
                        &vfx,
                        w,
                        Vec2::splat(input_state.cell_step * 1.75),
                        colors[idx % colors.len()],
                        0.62,
                    );
                }
                input_state.shake_secs = SHAKE_DURATION_SECS;
                beams_spawned = true;
            }
            elapsed += dt;
            let pulse =
                1.0 + 0.18 * ((elapsed / duration).clamp(0.0, 1.0) * std::f32::consts::PI).sin();
            for (tile, mut tf, mut sprite) in &mut tile_q {
                if preview
                    .prepared
                    .converted_boosters
                    .iter()
                    .any(|&(p, _)| p == tile.pos)
                {
                    tf.scale = Vec3::splat(pulse);
                    sprite.color = Color::srgb(1.4, 1.28, 0.72);
                }
            }
            if elapsed >= duration {
                let cleared_set: HashSet<CellPos> =
                    preview.prepared.cells.iter().copied().collect();
                input_state.phase = BoardAnimPhase::Clearing {
                    preview,
                    cleared_set,
                    elapsed: 0.0,
                    duration: ctx.anim_duration(ctx.data.balance.clear_anim_seconds),
                    particles_spawned: false,
                };
            } else {
                input_state.phase = BoardAnimPhase::SuperComboCharge {
                    preview,
                    elapsed,
                    duration,
                    beams_spawned,
                };
            }
        }
        BoardAnimPhase::Clearing {
            preview,
            cleared_set,
            mut elapsed,
            duration,
            mut particles_spawned,
        } => {
            if !particles_spawned {
                play_sfx(
                    &mut commands,
                    &sound_bank,
                    SfxKind::MatchCombo(preview.combo),
                );
                if let Some(session) = ctx.active_session.as_ref() {
                    let cols = session.board.cols();
                    let rows = session.board.rows();
                    for &(pos, booster) in &preview.fired_boosters {
                        spawn_booster_vfx_for(
                            &mut commands,
                            &vfx,
                            pos,
                            booster,
                            cols,
                            rows,
                            &input_state,
                        );
                    }
                    if !preview.fired_boosters.is_empty() {
                        play_sfx(&mut commands, &sound_bank, SfxKind::ToolBlast);
                        input_state.shake_secs = SHAKE_DURATION_SECS * 1.25;
                    } else if !preview.prepared.spawned_boosters.is_empty() {
                        play_sfx(&mut commands, &sound_bank, SfxKind::BoosterForged);
                    }
                    spawn_clear_particles(
                        &mut commands,
                        &vfx,
                        &preview.prepared.cells,
                        session,
                        &input_state,
                    );
                    spawn_flying_orbs(
                        &mut commands,
                        &vfx,
                        &preview.prepared.cells,
                        session,
                        &input_state,
                        window.width(),
                        window.height(),
                        ctx.anim_duration(0.58),
                    );
                }
                ctx.credit_fired_boosters();
                if !input_state.reduced_motion {
                    if !preview.prepared.converted_boosters.is_empty()
                        || preview.fired_boosters.len() >= 2
                    {
                        input_state.hit_stop_secs =
                            input_state.hit_stop_secs.max(ctx.anim_duration(0.045));
                    } else if !preview.fired_boosters.is_empty() || preview.combo >= 3 {
                        input_state.hit_stop_secs =
                            input_state.hit_stop_secs.max(ctx.anim_duration(0.030));
                    }
                }
                particles_spawned = true;
            }

            elapsed += dt;
            let raw_t = (elapsed / duration).clamp(0.0, 1.0);
            let scale = if raw_t < 0.35 {
                1.0 + (raw_t / 0.35) * 0.22
            } else {
                (1.22 * (1.0 - (raw_t - 0.35) / 0.65)).max(0.05)
            };
            let alpha = (1.0 - raw_t * 0.85).max(0.1);

            for (tile, mut tf, mut sprite) in &mut tile_q {
                if cleared_set.contains(&tile.pos) {
                    tf.scale = Vec3::splat(scale);
                    sprite.color = Color::srgba(1.35, 1.30, 1.05, alpha);
                }
            }

            if elapsed >= duration {
                let was_fury_ready = ctx
                    .active_session
                    .as_ref()
                    .is_some_and(|s| s.can_trigger_fury());
                let Some(step) = ctx.advance_turn() else {
                    // A retreat confirmed earlier in this frame has recorded the board.
                    input_state.phase = BoardAnimPhase::Idle;
                    return;
                };
                let TurnStep::Cleared(report) = step else {
                    debug_assert!(false, "a pending clear must report its committed step");
                    input_state.phase = BoardAnimPhase::Idle;
                    return;
                };
                if report.step.ice_broken > 0
                    || report.step.chains_broken > 0
                    || report.step.crates_broken > 0
                {
                    play_sfx(&mut commands, &sound_bank, SfxKind::IceBreak);
                }
                if !was_fury_ready
                    && ctx
                        .active_session
                        .as_ref()
                        .is_some_and(|s| s.can_trigger_fury())
                {
                    play_sfx(&mut commands, &sound_bank, SfxKind::FuryReady);
                }
                let combo = report.combo;
                if combo >= 3 {
                    haptics.send(HapticEvent(HapticKind::ComboSurge));
                } else if !report.cells.is_empty() {
                    haptics.send(HapticEvent(HapticKind::MatchClear));
                }
                let gained_score = report.score_awarded;
                let boss_damaged = report.boss.as_ref().is_some_and(|hit| hit.damage > 0);
                let boss_phase2_info =
                    report
                        .boss
                        .as_ref()
                        .filter(|hit| hit.entered_phase2)
                        .map(|hit| {
                            let bname = ctx.data.i18n.t(&hit.name_key).to_string();
                            let wname = ctx
                                .active_session
                                .as_ref()
                                .and_then(|s| s.boss.as_ref())
                                .map(|b| {
                                    ctx.data.i18n.t(b.active_weakness().i18n_key()).to_string()
                                })
                                .unwrap_or_default();
                            (bname, wname)
                        });
                let boss_staggered_name = report
                    .boss
                    .as_ref()
                    .filter(|hit| hit.staggered)
                    .map(|hit| ctx.data.i18n.t(&hit.name_key).to_string());
                let mut fall_map = HashMap::new();
                for fm in &report.fall {
                    fall_map.insert(CellPos::new(fm.col, fm.to_row), fm.from_row);
                }
                if boss_damaged {
                    input_state.boss_hit_flash_secs = 0.38;
                }
                if report.overdrive_triggered {
                    play_sfx(&mut commands, &sound_bank, SfxKind::FuryUnleash);
                    input_state.shake_secs = SHAKE_DURATION_SECS * 1.35;
                    spawn_floating_score(
                        &mut commands,
                        &report.cells,
                        ctx.data.i18n.t("match3.callout.overdrive").to_string(),
                        COLOR_ACCENT_GOLD,
                        34.0,
                        &input_state,
                    );
                }
                if let Some(stagger_boss) = boss_staggered_name {
                    play_sfx(&mut commands, &sound_bank, SfxKind::FuryReady);
                    if !input_state.reduced_motion {
                        input_state.hit_stop_secs =
                            input_state.hit_stop_secs.max(ctx.anim_duration(0.045));
                    }
                    spawn_floating_score(
                        &mut commands,
                        &report.cells,
                        ctx.data
                            .i18n
                            .t_fmt("match3.boss.staggered", &[("boss", stagger_boss)]),
                        COLOR_ACCENT_TEAL_TEXT,
                        30.0,
                        &input_state,
                    );
                }
                if let Some((bname, wname)) = boss_phase2_info {
                    play_sfx(&mut commands, &sound_bank, SfxKind::BossRiposte);
                    let msg = ctx
                        .data
                        .i18n
                        .t_fmt("match3.boss.phase2", &[("boss", bname), ("rune", wname)]);
                    commands.spawn((
                        Match3Cleanup,
                        FloatingScore {
                            elapsed: 0.0,
                            lifetime: 1.35,
                        },
                        Text2d::new(msg),
                        TextFont {
                            font_size: 32.0,
                            ..default()
                        },
                        TextColor(COLOR_ACCENT_CRIMSON_TEXT),
                        Transform::from_xyz(
                            0.0,
                            input_state.board_center_y + 20.0,
                            Z_SELECTION_RING + 3.0,
                        ),
                    ));
                    input_state.shake_secs = SHAKE_DURATION_SECS * 1.4;
                }
                if gained_score > 0 {
                    let i18n = &ctx.data.i18n;
                    let popup_label = if combo >= COMBO_TIER_5 {
                        i18n.t_fmt("match3.callout.combo5", &[("combo", combo.to_string())])
                    } else if combo == COMBO_TIER_4 {
                        i18n.t_fmt("match3.callout.combo4", &[("combo", combo.to_string())])
                    } else if combo == COMBO_TIER_3 {
                        i18n.t_fmt("match3.callout.combo3", &[("combo", combo.to_string())])
                    } else if combo == COMBO_TIER_2 {
                        i18n.t_fmt(
                            "match3.callout.combo2",
                            &[("score", gained_score.to_string())],
                        )
                    } else {
                        i18n.t_fmt("match3.popup.score", &[("n", gained_score.to_string())])
                    };
                    let popup_color = if combo >= COMBO_TIER_2 {
                        COLOR_ACCENT_GOLD
                    } else {
                        COLOR_TEXT_PRIMARY
                    };
                    let popup_size = match combo {
                        c if c < COMBO_TIER_2 => COMBO_POPUP_SIZE_BASE,
                        COMBO_TIER_2 => COMBO_POPUP_SIZE_TIER_2,
                        COMBO_TIER_3 => COMBO_POPUP_SIZE_TIER_3,
                        _ => COMBO_POPUP_SIZE_TOP,
                    };
                    spawn_floating_score(
                        &mut commands,
                        &report.cells,
                        popup_label,
                        popup_color,
                        popup_size,
                        &input_state,
                    );
                }
                if combo >= 3 || report.cells.len() >= 6 {
                    input_state.shake_secs = SHAKE_DURATION_SECS;
                }
                if let Some(session) = ctx.active_session.as_ref() {
                    rebuild_board_now(
                        &mut commands,
                        session,
                        &textures,
                        &vfx,
                        window,
                        *safe_area,
                        &mut input_state,
                        &all_sprites,
                        Some(&fall_map),
                        ctx.colorblind_mode,
                    );
                }
                input_state.idle_secs = 0.0;
                input_state.hint_pair = None;
                input_state.dirty_hud_soft = true;
                input_state.phase = BoardAnimPhase::Falling {
                    moves: fall_map,
                    elapsed: 0.0,
                    duration: ctx.anim_duration(ctx.data.balance.fall_anim_seconds),
                };
            } else {
                input_state.phase = BoardAnimPhase::Clearing {
                    preview,
                    cleared_set,
                    elapsed,
                    duration,
                    particles_spawned,
                };
            }
        }
        BoardAnimPhase::Falling {
            moves,
            mut elapsed,
            duration,
        } => {
            elapsed += dt;
            let raw_t = (elapsed / duration).clamp(0.0, 1.0);
            let t = ease_out_back_soft(raw_t);
            // Subtle squash-and-stretch as tiles accelerate then cushion into place.
            let impact_squash = if raw_t > 0.72 {
                let s = ((raw_t - 0.72) / 0.28 * std::f32::consts::PI).sin();
                s * 0.08
            } else {
                0.0
            };
            for (tile, mut tf, _) in &mut tile_q {
                if let Some(&from_row) = moves.get(&tile.pos) {
                    let start = grid_to_world_f(tile.pos.col as f32, from_row as f32, &input_state);
                    let end = cell_to_world(tile.pos, &input_state);
                    let p = start.lerp(end, t);
                    tf.translation.x = p.x;
                    tf.translation.y = p.y;
                    tf.scale = Vec3::new(1.0 + impact_squash, 1.0 - impact_squash * 0.85, 1.0);
                }
            }

            if elapsed >= duration {
                // Read before the step which may end the turn and drop it.
                let consumes_turn = ctx.turn_consumes_move();
                let Some(step) = ctx.advance_turn() else {
                    // A retreat confirmed earlier in this frame has recorded the board.
                    input_state.phase = BoardAnimPhase::Idle;
                    return;
                };
                match step {
                    TurnStep::RelicsDropped(relics) => {
                        let mut relic_fall_map = HashMap::new();
                        for fm in &relics.fall {
                            relic_fall_map.insert(CellPos::new(fm.col, fm.to_row), fm.from_row);
                        }
                        play_sfx(&mut commands, &sound_bank, SfxKind::RelicDrop);
                        if let Some(session) = ctx.active_session.as_ref() {
                            spawn_clear_particles(
                                &mut commands,
                                &vfx,
                                &relics.positions,
                                session,
                                &input_state,
                            );
                            spawn_flying_orbs(
                                &mut commands,
                                &vfx,
                                &relics.positions,
                                session,
                                &input_state,
                                window.width(),
                                window.height(),
                                ctx.anim_duration(0.55),
                            );
                            rebuild_board_now(
                                &mut commands,
                                session,
                                &textures,
                                &vfx,
                                window,
                                *safe_area,
                                &mut input_state,
                                &all_sprites,
                                Some(&relic_fall_map),
                                ctx.colorblind_mode,
                            );
                        }
                        input_state.dirty_hud_soft = true;
                        input_state.phase = BoardAnimPhase::Falling {
                            moves: relic_fall_map,
                            elapsed: 0.0,
                            duration: ctx.anim_duration(ctx.data.balance.fall_anim_seconds),
                        };
                    }
                    TurnStep::ClearPending(preview) => {
                        let cleared_set: HashSet<CellPos> =
                            preview.prepared.cells.iter().copied().collect();
                        input_state.dirty_hud_soft = true;
                        input_state.phase = BoardAnimPhase::Clearing {
                            preview,
                            cleared_set,
                            elapsed: 0.0,
                            duration: ctx.anim_duration(ctx.data.balance.clear_anim_seconds),
                            particles_spawned: false,
                        };
                    }
                    TurnStep::Ended(end) => {
                        debug_assert!(!ctx.has_running_turn(), "an ended turn must be finished");
                        let did_shuffle = end.shuffled;
                        let frost_pos = end.frost;
                        let curse_hits = end.curse_hits;
                        let (boss_riposte_hits, boss_riposte_name) = match end.riposte {
                            Some((hits, name_key)) => {
                                (hits, Some(ctx.data.i18n.t(&name_key).to_string()))
                            }
                            None => (Vec::new(), None),
                        };
                        if !curse_hits.is_empty() {
                            play_sfx(&mut commands, &sound_bank, SfxKind::BossRiposte);
                            for &cp in &curse_hits {
                                let w = cell_to_world(cp, &input_state);
                                spawn_shockwave_ring(
                                    &mut commands,
                                    &vfx,
                                    w,
                                    Vec2::splat(input_state.cell_step * 1.55),
                                    Color::srgba(0.96, 0.18, 0.44, 0.94),
                                    0.40,
                                );
                            }
                            let msg = ctx.data.i18n.t("match3.curse.detonate").to_string();
                            spawn_floating_score(
                                &mut commands,
                                &curse_hits,
                                msg,
                                COLOR_ACCENT_CRIMSON_TEXT,
                                28.0,
                                &input_state,
                            );
                            input_state.shake_secs = SHAKE_DURATION_SECS;
                            input_state.dirty_board = true;
                        } else if consumes_turn {
                            // Refresh cursed rune countdown badges on board after a player turn.
                            if end.cursed_runes_remain {
                                input_state.dirty_board = true;
                            }
                        }
                        if !boss_riposte_hits.is_empty() {
                            play_sfx(&mut commands, &sound_bank, SfxKind::BossRiposte);
                            for &rp in &boss_riposte_hits {
                                let w = cell_to_world(rp, &input_state);
                                spawn_shockwave_ring(
                                    &mut commands,
                                    &vfx,
                                    w,
                                    Vec2::splat(input_state.cell_step * 1.6),
                                    Color::srgba(0.98, 0.24, 0.30, 0.94),
                                    0.40,
                                );
                            }
                            if let Some(bname) = boss_riposte_name {
                                let msg = ctx
                                    .data
                                    .i18n
                                    .t_fmt("match3.boss.riposte", &[("boss", bname)]);
                                spawn_floating_score(
                                    &mut commands,
                                    &boss_riposte_hits,
                                    msg,
                                    COLOR_ACCENT_CRIMSON_TEXT,
                                    28.0,
                                    &input_state,
                                );
                            }
                            input_state.shake_secs = SHAKE_DURATION_SECS;
                            input_state.dirty_board = true;
                            input_state.stale_hud = true;
                        }
                        if let Some(fp) = frost_pos {
                            let w = cell_to_world(fp, &input_state);
                            spawn_shockwave_ring(
                                &mut commands,
                                &vfx,
                                w,
                                Vec2::splat(input_state.cell_step * 1.45),
                                Color::srgba(0.45, 0.90, 1.0, 0.92),
                                0.38,
                            );
                            input_state.dirty_board = true;
                            input_state.stale_hud = true;
                        }
                        if did_shuffle {
                            input_state.dirty_board = true;
                            input_state.stale_hud = true;
                        }
                        // Set by the clears of this turn only, and told once.
                        if std::mem::take(&mut ctx.new_sea_record) {
                            spawn_turn_callout(
                                &mut commands,
                                &ctx,
                                ctx.data.i18n.t("result.blitz.new_best").to_string(),
                                &input_state,
                            );
                        }
                        match end.outcome {
                            LevelOutcome::Victory => {
                                play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                                haptics.send(HapticEvent(HapticKind::Victory));
                                // A Survival run ends; it is not won.
                                let survival =
                                    ctx.active_session.as_ref().is_some_and(|s| s.is_survival());
                                let banner_key = if survival {
                                    "result.survival.title"
                                } else {
                                    "result.victory.title"
                                };
                                let banner = ctx.data.i18n.t(banner_key).to_string();
                                commands.spawn((
                                    Match3Cleanup,
                                    FloatingScore {
                                        elapsed: 0.0,
                                        lifetime: 2.2,
                                    },
                                    Text2d::new(banner),
                                    TextFont {
                                        // The longer title must fit a narrow board.
                                        font_size: if survival { 36.0 } else { 48.0 },
                                        ..default()
                                    },
                                    TextColor(COLOR_ACCENT_GOLD),
                                    Transform::from_xyz(
                                        0.0,
                                        input_state.board_center_y + 10.0,
                                        Z_SELECTION_RING + 3.0,
                                    ),
                                ));
                                let victory_secs = ctx.anim_duration(
                                    (VICTORY_BASE_SECS
                                        + end.remaining_boosters as f32 * VICTORY_SECS_PER_BOOSTER)
                                        .min(VICTORY_MAX_SECS),
                                );
                                input_state.dirty_hud = true;
                                input_state.valhalla_bonus_shown = false;
                                input_state.phase = BoardAnimPhase::VictoryCelebration {
                                    elapsed: 0.0,
                                    duration: victory_secs,
                                    next_burst_at: ctx
                                        .anim_duration(VICTORY_FIRST_BURST_DELAY_SECS),
                                    burst_index: 0,
                                };
                                ctx.save_won_board();
                            }
                            LevelOutcome::Defeat => {
                                enter_defeat_beat(
                                    &mut commands,
                                    &ctx,
                                    &sound_bank,
                                    &mut input_state,
                                    false,
                                );
                            }
                            LevelOutcome::InProgress => {
                                // Survival always answers a cascade.
                                let answer = if end.moves_back > 0 {
                                    Some(ctx.data.i18n.t_fmt(
                                        "match3.hud.moves_back",
                                        &[("moves", end.moves_back.to_string())],
                                    ))
                                } else if end.moves_gain_cut {
                                    Some(ctx.data.i18n.t("match3.hud.moves_full").to_string())
                                } else {
                                    None
                                };
                                if let Some(answer) = answer {
                                    spawn_turn_callout(&mut commands, &ctx, answer, &input_state);
                                }
                                if consumes_turn
                                    && curse_hits.is_empty()
                                    && boss_riposte_hits.is_empty()
                                    && ctx.active_session.as_ref().is_some_and(|s| {
                                        !s.is_trial && s.moves_left >= 1 && super::hud::low_moves(s)
                                    })
                                {
                                    play_sfx(&mut commands, &sound_bank, SfxKind::LowMovesTick);
                                }
                                input_state.phase = BoardAnimPhase::Idle;
                            }
                        }
                    }
                    TurnStep::Cleared(_) => {
                        debug_assert!(
                            false,
                            "a fallen board must report relics, a cascade or the end"
                        );
                        input_state.phase = BoardAnimPhase::Idle;
                    }
                }
            } else {
                input_state.phase = BoardAnimPhase::Falling {
                    moves,
                    elapsed,
                    duration,
                };
            }
        }
        BoardAnimPhase::VictoryCelebration {
            mut elapsed,
            duration,
            mut next_burst_at,
            mut burst_index,
        } => {
            if input_state.skip_valhalla {
                input_state.skip_valhalla = false;
                ctx.flush_remaining_bonus_boosters();
                if !finalize_level_transition(
                    &mut commands,
                    &mut ctx,
                    &sound_bank,
                    &mut input_state,
                    &mut next_state,
                ) {
                    input_state.phase = BoardAnimPhase::Idle;
                }
                return;
            }
            elapsed += dt;
            if input_state.reduced_motion {
                for (_, mut tf, mut sprite) in &mut tile_q {
                    if tf.scale != Vec3::ONE {
                        tf.scale = Vec3::ONE;
                    }
                    if sprite.color != Color::WHITE {
                        sprite.color = Color::WHITE;
                    }
                }
            } else {
                for (tile, mut tf, mut sprite) in &mut tile_q {
                    let wave =
                        ((elapsed * 7.5) - (tile.pos.col + tile.pos.row) as f32 * 0.45).sin();
                    tf.scale = Vec3::splat(1.0 + 0.10 * wave.max(0.0));
                    sprite.color =
                        Color::srgb(1.0 + 0.20 * wave.max(0.0), 1.0 + 0.16 * wave.max(0.0), 1.0);
                }
            }

            if elapsed >= next_burst_at && elapsed < duration - 0.20 {
                burst_index += 1;
                // Priority 1: Sequentially detonate every remaining charged rune (booster) on the board for real bonus points!
                let blast = {
                    let ctx_ref = ctx.as_mut();
                    ctx_ref.active_session.as_mut().and_then(|session| {
                        session.detonate_next_bonus_booster(&ctx_ref.data.balance, &mut ctx_ref.rng)
                    })
                };

                if let Some(blast) = blast {
                    ctx.city.stats.record_clear(blast.stats);
                    next_burst_at += ctx.anim_duration(VICTORY_BURST_INTERVAL_SECS);
                    let b_pos = blast.pos;
                    let b_kind = blast.booster;
                    let gained_pts = blast.score_awarded;
                    let cleared_cells = blast.cleared;
                    let (cols, rows) = ctx
                        .active_session
                        .as_ref()
                        .map(|s| (s.board.cols(), s.board.rows()))
                        .unwrap_or((8, 8));
                    spawn_booster_vfx_for(
                        &mut commands,
                        &vfx,
                        b_pos,
                        b_kind,
                        cols,
                        rows,
                        &input_state,
                    );
                    if let Some(session) = ctx.active_session.as_ref() {
                        if !cleared_cells.is_empty() {
                            spawn_clear_particles(
                                &mut commands,
                                &vfx,
                                &cleared_cells,
                                session,
                                &input_state,
                            );
                            spawn_flying_orbs(
                                &mut commands,
                                &vfx,
                                &cleared_cells,
                                session,
                                &input_state,
                                window.width(),
                                window.height(),
                                ctx.anim_duration(0.54),
                            );
                        }
                        rebuild_board_now(
                            &mut commands,
                            session,
                            &textures,
                            &vfx,
                            window,
                            *safe_area,
                            &mut input_state,
                            &all_sprites,
                            None,
                            ctx.colorblind_mode,
                        );
                    }
                    if gained_pts > 0 {
                        spawn_floating_score(
                            &mut commands,
                            &[b_pos],
                            ctx.data
                                .i18n
                                .t_fmt("match3.popup.score", &[("n", gained_pts.to_string())]),
                            COLOR_ACCENT_GOLD,
                            34.0,
                            &input_state,
                        );
                    }
                    play_sfx(&mut commands, &sound_bank, SfxKind::ToolBlast);
                    input_state.shake_secs = SHAKE_DURATION_SECS * 1.15;
                    input_state.dirty_hud = true;
                } else {
                    // Priority 2: Valhalla Bonus golden lightning celebration strikes.
                    next_burst_at += ctx.anim_duration(0.42);
                    if let Some(session) = ctx.active_session.as_ref() {
                        let cols = session.board.cols();
                        let rows = session.board.rows();
                        let mut burst_cells = Vec::new();
                        for k in 0..4usize {
                            let c = ((burst_index as usize * 3 + k * 5) % cols).min(cols - 1);
                            let r = ((burst_index as usize * 2 + k * 3) % rows).min(rows - 1);
                            let p = CellPos::new(c, r);
                            if session
                                .board
                                .get(p)
                                .map(|cell| !cell.blocked)
                                .unwrap_or(false)
                            {
                                burst_cells.push(p);
                            }
                        }
                        if !burst_cells.is_empty() {
                            let board_h = rows as f32 * input_state.cell_step;
                            let center_y = input_state.board_center_y;
                            let strike_world = cell_to_world(burst_cells[0], &input_state);
                            spawn_lightning_strike(
                                &mut commands,
                                &vfx,
                                Vec2::new(strike_world.x, center_y),
                                input_state.tile_size * 0.92,
                                board_h * 1.06,
                                false,
                                Color::srgba(1.0, 0.88, 0.36, 0.96),
                                0.56,
                            );
                            spawn_clear_particles(
                                &mut commands,
                                &vfx,
                                &burst_cells,
                                session,
                                &input_state,
                            );
                            // The move bonus was scored once: later strikes are decoration.
                            let bonus = session
                                .moves_left
                                .saturating_mul(ctx.data.balance.remaining_move_bonus);
                            if !input_state.valhalla_bonus_shown && bonus > 0 {
                                input_state.valhalla_bonus_shown = true;
                                let label = ctx
                                    .data
                                    .i18n
                                    .t_fmt("match3.valhalla.bonus", &[("pts", bonus.to_string())]);
                                spawn_floating_score(
                                    &mut commands,
                                    &[burst_cells[0]],
                                    label,
                                    COLOR_ACCENT_GOLD,
                                    32.0,
                                    &input_state,
                                );
                            }
                            play_sfx(&mut commands, &sound_bank, SfxKind::MatchCombo(burst_index));
                        }
                    }
                }
            }

            if elapsed >= duration {
                ctx.flush_remaining_bonus_boosters();
                if !finalize_level_transition(
                    &mut commands,
                    &mut ctx,
                    &sound_bank,
                    &mut input_state,
                    &mut next_state,
                ) {
                    input_state.phase = BoardAnimPhase::Idle;
                }
            } else {
                input_state.phase = BoardAnimPhase::VictoryCelebration {
                    elapsed,
                    duration,
                    next_burst_at,
                    burst_index,
                };
            }
        }
        BoardAnimPhase::DefeatBeat {
            mut elapsed,
            duration,
            out_of_time,
        } => {
            if input_state.skip_valhalla {
                input_state.skip_valhalla = false;
                if !finalize_level_transition(
                    &mut commands,
                    &mut ctx,
                    &sound_bank,
                    &mut input_state,
                    &mut next_state,
                ) {
                    input_state.phase = BoardAnimPhase::Idle;
                }
                return;
            }
            elapsed += dt;
            if !input_state.reduced_motion {
                for (_, _, mut sprite) in &mut tile_q {
                    sprite.color = Color::srgba(0.60, 0.65, 0.76, 1.0);
                }
            }
            if elapsed >= duration {
                if !finalize_level_transition(
                    &mut commands,
                    &mut ctx,
                    &sound_bank,
                    &mut input_state,
                    &mut next_state,
                ) {
                    input_state.phase = BoardAnimPhase::Idle;
                }
            } else {
                input_state.phase = BoardAnimPhase::DefeatBeat {
                    elapsed,
                    duration,
                    out_of_time,
                };
            }
        }
    }
}

/// A short line floating over the lower board at the end of a turn, under the score popups.
fn spawn_turn_callout(
    commands: &mut Commands,
    ctx: &GameContext,
    label: String,
    layout: &Match3InputState,
) {
    let Some(session) = ctx.active_session.as_ref() else {
        return;
    };
    let at = CellPos::new(
        session.board.cols() / 2,
        session.board.rows().saturating_sub(2),
    );
    spawn_floating_score(commands, &[at], label, COLOR_ACCENT_GOLD, 28.0, layout);
}

fn ease_out_quad(t: f32) -> f32 {
    1.0 - (1.0 - t) * (1.0 - t)
}

/// Smooth fall curve with a very gentle cushion overshoot at the end.
fn ease_out_back_soft(t: f32) -> f32 {
    let c1 = 0.85_f32;
    let c3 = c1 + 1.0;
    let u = t - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

fn enter_defeat_beat(
    commands: &mut Commands,
    ctx: &GameContext,
    sound_bank: &SoundBank,
    input_state: &mut Match3InputState,
    out_of_time: bool,
) {
    let key = if out_of_time {
        "match3.defeat.out_of_time"
    } else {
        "match3.defeat.out_of_moves"
    };
    play_sfx(commands, sound_bank, SfxKind::BossRiposte);
    commands
        .spawn((
            Match3Cleanup,
            FloatingScore {
                elapsed: 0.0,
                lifetime: 1.4,
            },
            Text2d::new(ctx.data.i18n.t(key).to_string()),
            TextFont {
                font_size: 36.0,
                ..default()
            },
            TextColor(COLOR_ACCENT_CRIMSON_TEXT),
            Transform::from_xyz(
                0.0,
                input_state.board_center_y + 20.0,
                Z_SELECTION_RING + 3.0,
            )
            .with_scale(Vec3::splat(0.75)),
        ))
        .with_children(|p| {
            p.spawn((
                FloatingScoreShadow { base_alpha: 0.90 },
                Text2d::new(ctx.data.i18n.t(key).to_string()),
                TextFont {
                    font_size: 36.0,
                    ..default()
                },
                TextColor(Color::srgba(0.03, 0.04, 0.08, 0.90)),
                Transform::from_xyz(1.8, -1.8, -0.05),
            ));
        });
    input_state.buffered_swap = None;
    input_state.skip_valhalla = false;
    input_state.shake_secs = SHAKE_DURATION_SECS;
    input_state.dirty_hud = true;
    input_state.phase = BoardAnimPhase::DefeatBeat {
        elapsed: 0.0,
        duration: ctx.anim_duration(1.15),
        out_of_time,
    };
}

/// When the window closes or the app is suspended, records a board still in its celebration, as
/// a tap skipping it would, and saves. A won board is already in the file since its celebration
/// started (see [`GameContext::save_won_board`]): recording it here brings the running game in
/// line. A lost one reaches the file only once recorded. A close saves even with no celebration
/// running, so that a Weekly or Gauntlet run is settled with its latest score. A read-only
/// session writes nothing.
///
/// Bevy runs one more frame for both: the window is despawned the frame after its close request,
/// and `bevy_winit` forces an update when it suspends.
pub fn settle_on_exit(
    mut commands: Commands,
    mut ctx: ResMut<GameContext>,
    sound_bank: Res<SoundBank>,
    input_state: Option<ResMut<Match3InputState>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut close_requests: EventReader<WindowCloseRequested>,
    mut lifecycle: EventReader<AppLifecycle>,
) {
    let closing = close_requests.read().count() > 0;
    let suspending = lifecycle
        .read()
        .filter(|e| matches!(e, AppLifecycle::WillSuspend | AppLifecycle::Suspended))
        .count()
        > 0;
    if !(closing || suspending) || ctx.save_read_only {
        return;
    }
    if let Some(mut input_state) = input_state {
        let won = matches!(input_state.phase, BoardAnimPhase::VictoryCelebration { .. });
        if won || matches!(input_state.phase, BoardAnimPhase::DefeatBeat { .. }) {
            if won {
                ctx.flush_remaining_bonus_boosters();
            }
            // Recording saves. The phase is left, so a second event records nothing.
            if !finalize_level_transition(
                &mut commands,
                &mut ctx,
                &sound_bank,
                &mut input_state,
                &mut next_state,
            ) {
                input_state.phase = BoardAnimPhase::Idle;
            }
            return;
        }
    }
    // A suspend with no celebration is saved by the lifecycle handler. A turn which wins is
    // saved as recorded by either one.
    if closing {
        ctx.persist();
    }
}

/// Returns true when the Match-3 scene transitions in-place to a new stage (e.g. Ragnarok Gauntlet).
pub(super) fn finalize_level_transition(
    commands: &mut Commands,
    ctx: &mut GameContext,
    sound_bank: &SoundBank,
    input_state: &mut Match3InputState,
    next_state: &mut NextState<AppState>,
) -> bool {
    match ctx.record_finished_board() {
        BoardRecord::Nothing => {}
        BoardRecord::NextGauntletStage {
            stage_num,
            total_stages,
            cols,
            rows,
            boss_name_key,
        } => {
            *input_state = Match3InputState {
                reduced_motion: ctx.reduced_motion,
                hud_mode: input_state.hud_mode,
                side_rail_width_px: input_state.side_rail_width_px,
                last_fullscreen: input_state.last_fullscreen,
                measured_top_hud_px: input_state.measured_top_hud_px,
                measured_bottom_hud_px: input_state.measured_bottom_hud_px,
                tile_size: input_state.tile_size,
                cell_step: input_state.cell_step,
                board_origin: input_state.board_origin,
                board_center_y: input_state.board_center_y,
                dirty_static_board: true,
                dirty_board: true,
                dirty_hud: true,
                ..default()
            };
            play_sfx(commands, sound_bank, SfxKind::BossRiposte);
            spawn_floating_score(
                commands,
                &[CellPos::new(cols / 2, rows / 2)],
                ctx.data.i18n.t_fmt(
                    "match3.callout.gauntlet_next",
                    &[
                        ("stage", stage_num.to_string()),
                        ("total", total_stages.to_string()),
                        ("boss", ctx.data.i18n.t(&boss_name_key).to_string()),
                        (
                            "bonus",
                            wyrdstone_core::GAUNTLET_STAGE_BONUS_MOVES.to_string(),
                        ),
                    ],
                ),
                COLOR_ACCENT_GOLD,
                30.0,
                input_state,
            );
            return true;
        }
        BoardRecord::ExpeditionBoons => next_state.set(AppState::FjordCity),
        BoardRecord::ResultScreen => next_state.set(AppState::LevelResult),
    }
    false
}

#[allow(clippy::type_complexity)]
type PulseBorderQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut BorderColor,
        Option<&'static FuryReadyPulse>,
        Option<&'static LowMovesPulse>,
    ),
    Or<(With<FuryReadyPulse>, With<LowMovesPulse>)>,
>;

/// Moves and fades out burst particles, flying orbs, VFX beams, sanctuary ambience, shimmers, popups, camera shake, and window resize.
#[allow(clippy::too_many_arguments)]
pub fn animate_particles(
    mut commands: Commands,
    time: Res<Time>,
    (vfx, safe_area): (Res<VfxTextures>, Res<crate::platform::SafeAreaInsets>),
    mut input_state: ResMut<Match3InputState>,
    mut resize_events: EventReader<WindowResized>,
    mut backdrops: BackdropQuery,
    mut particles: ParticleQuery,
    mut beams: BeamQuery,
    mut orbs: FlyingOrbQuery,
    mut shimmers: ShimmerQuery,
    (mut popups, mut shadow_cols): (PopupQuery, PopupShadowQuery),
    mut boosters: BoosterPulseQuery,
    mut torches: TorchGlowQuery,
    mut embers: SanctuaryEmberQuery,
    mut pulse_borders: PulseBorderQuery,
    mut cameras: Query<&mut Transform, With<Camera2d>>,
) {
    let dt = time.delta_secs();
    let elapsed = time.elapsed_secs();

    for ev in resize_events.read() {
        if !ev.width.is_finite() || !ev.height.is_finite() || ev.width < 100.0 || ev.height < 100.0
        {
            continue;
        }
        let bg_w = ev.width.max(ev.height * (16.0 / 9.0));
        let bg_h = ev.height.max(ev.width * (9.0 / 16.0));
        for mut bg in &mut backdrops {
            bg.custom_size = Some(Vec2::new(bg_w, bg_h));
        }
        for (torch, mut tf, _) in &mut torches {
            tf.translation.x = torch.norm_x * bg_w;
            tf.translation.y = torch.norm_y * bg_h;
        }
        let ember_half_w = ev.width * SANCTUARY_EMBER_HALF_W_RATIO;
        let ember_half_h = ev.height * SANCTUARY_EMBER_HALF_H_RATIO;
        for (mut ember, mut tf, _) in &mut embers {
            ember.half_w = ember_half_w;
            ember.half_h = ember_half_h;
            ember.base_x = ember.lane * ember_half_w;
            ember.y = ember.y.clamp(-ember_half_h, ember_half_h);
            tf.translation.x = ember.base_x;
            tf.translation.y = ember.y;
        }
        let now_mode = HudLayoutMode::from_viewport(ev.width, ev.height);
        if now_mode != input_state.hud_mode {
            input_state.hud_mode = now_mode;
            if !now_mode.is_mobile() {
                input_state.active_drawer = super::Match3Drawer::None;
            }
            input_state.dirty_hud = true;
        }
        if now_mode.is_phone_landscape() {
            let new_rail_w =
                super::compute_phone_landscape_rail_width(ev.width, ev.height, *safe_area);
            if (new_rail_w - input_state.side_rail_width_px).abs() >= 1.0 {
                input_state.side_rail_width_px = new_rail_w;
                input_state.dirty_hud = true;
            }
        } else if now_mode.is_desktop_wide() {
            input_state.side_rail_width_px = DESKTOP_SIDE_RAIL_WIDTH_PX;
        }
        input_state.measured_top_hud_px = 0.0;
        input_state.measured_bottom_hud_px = 0.0;
        input_state.dirty_static_board = true;
        input_state.dirty_board = true;
    }

    if !input_state.reduced_motion {
        for (torch, _, mut sprite) in &mut torches {
            let flicker = (elapsed * 7.3 + torch.phase).sin() * 0.5
                + (elapsed * 13.1 + torch.phase * 1.7).cos() * 0.35
                + (elapsed * 21.7 + torch.phase * 0.6).sin() * 0.15;
            let alpha = (0.30 + flicker * 0.08).clamp(0.18, 0.44);
            let size = torch.base_size * (1.0 + flicker * 0.09);
            sprite.color = Color::srgba(1.0, 0.60 + flicker * 0.06, 0.20, alpha);
            sprite.custom_size = Some(Vec2::splat(size));
        }

        for (mut ember, mut tf, mut sprite) in &mut embers {
            ember.y += ember.speed_y * dt;
            if ember.y > ember.half_h {
                ember.y = -ember.half_h;
            }
            let drift = (elapsed * 1.2 + ember.phase).sin() * 22.0;
            tf.translation.x = ember.base_x + drift;
            tf.translation.y = ember.y;
            let norm_y = ((ember.y + ember.half_h) / (ember.half_h * 2.0)).clamp(0.0, 1.0);
            let fade = (norm_y * std::f32::consts::PI).sin().clamp(0.0, 1.0);
            sprite.color = sprite.color.with_alpha(fade * 0.42);
        }
    }

    for (entity, mut p, mut tf, mut sprite) in &mut particles {
        p.elapsed += dt;
        if p.elapsed >= p.lifetime {
            commands.entity(entity).try_despawn_recursive();
            continue;
        }
        let progress = p.elapsed / p.lifetime;
        p.velocity.y -= PARTICLE_GRAVITY_PX * dt;
        tf.translation.x += p.velocity.x * dt * (1.0 - progress * 0.45);
        tf.translation.y += p.velocity.y * dt;
        tf.rotate_z(p.spin * dt);
        let scale = if progress < 0.2 {
            0.7 + (progress / 0.2) * 0.45
        } else {
            (1.15 * (1.0 - (progress - 0.2) / 0.8)).max(0.08)
        };
        tf.scale = Vec3::splat(scale);
        sprite.color = sprite.color.with_alpha((1.0 - progress).powf(1.2));
    }

    for (entity, mut b, mut tf, mut sprite) in &mut beams {
        b.elapsed += dt;
        if b.elapsed >= b.lifetime {
            commands.entity(entity).try_despawn_recursive();
            continue;
        }
        let progress = b.elapsed / b.lifetime;
        let eased = ease_out_quad(progress);
        let scale = b.start_scale + (b.end_scale - b.start_scale) * eased;
        tf.scale = Vec3::splat(scale);
        if b.rotation_speed.abs() > f32::EPSILON {
            tf.rotate_z(b.rotation_speed * dt);
        }
        sprite.color = sprite.color.with_alpha((1.0 - progress).powf(1.5));
    }

    for (entity, mut orb, mut tf, mut sprite) in &mut orbs {
        orb.elapsed += dt;
        if orb.elapsed >= orb.duration {
            // Crisp mini shockwave impact where the orb lands on the HUD/Boss bar.
            spawn_shockwave_ring(
                &mut commands,
                &vfx,
                orb.target,
                Vec2::splat(48.0),
                orb.color.with_alpha(0.85),
                0.24,
            );
            commands.entity(entity).try_despawn_recursive();
            continue;
        }
        let u = (orb.elapsed / orb.duration).clamp(0.0, 1.0);
        let t = u * u * (3.0 - 2.0 * u);
        let inv = 1.0 - t;
        let pos = orb.start * (inv * inv) + orb.control * (2.0 * inv * t) + orb.target * (t * t);
        tf.translation.x = pos.x;
        tf.translation.y = pos.y;
        tf.rotate_z(7.5 * dt);
        let size_curve = 0.72 + (u * std::f32::consts::PI).sin() * 0.55;
        tf.scale = Vec3::splat(size_curve);
        sprite.color = orb.color.with_alpha((1.0 - u * 0.25).clamp(0.2, 1.0));
    }

    for (shimmer, mut tf, mut sprite) in &mut shimmers {
        if input_state.reduced_motion {
            sprite.color = Color::srgba(1.0, 0.96, 0.80, 0.0);
            continue;
        }
        // Periodic diagonal gleam sweeping over boosters every ~2.6 seconds.
        let cycle = (elapsed * 0.42 + shimmer.phase).fract();
        if cycle < 0.28 {
            let p = cycle / 0.28;
            let offset = (p - 0.5) * 18.0;
            tf.translation.x = offset;
            tf.translation.y = offset * 0.7;
            let alpha = (p * std::f32::consts::PI).sin() * 0.68;
            sprite.color = Color::srgba(1.0, 0.96, 0.80, alpha);
        } else {
            sprite.color = Color::srgba(1.0, 0.96, 0.80, 0.0);
        }
    }

    for (entity, mut f, mut tf, mut col, children) in &mut popups {
        f.elapsed += dt;
        if f.elapsed >= f.lifetime {
            commands.entity(entity).try_despawn_recursive();
            continue;
        }
        let progress = f.elapsed / f.lifetime;
        tf.translation.y += FLOATING_TEXT_RISE_SPEED_PX * dt * (1.0 - progress * 0.4);
        let pop_scale = if progress < 0.18 {
            0.65 + (progress / 0.18) * 0.50
        } else if progress < 0.34 {
            1.15 - ((progress - 0.18) / 0.16) * 0.15
        } else {
            1.0
        };
        tf.scale = Vec3::splat(pop_scale);
        let alpha = if progress < 0.65 {
            1.0
        } else {
            (1.0 - (progress - 0.65) / 0.35).max(0.0)
        };
        col.0 = col.0.with_alpha(alpha);
        if let Some(children) = children {
            for &child in children {
                if let Ok((shadow, mut scol)) = shadow_cols.get_mut(child) {
                    scol.0 = scol.0.with_alpha(alpha * shadow.base_alpha);
                }
            }
        }
    }

    let fury_glow = if input_state.reduced_motion {
        0.65
    } else {
        0.5 + 0.5 * (elapsed * 5.2).sin()
    };
    let fury_border_col = Color::srgb(
        0.96 + 0.04 * fury_glow,
        0.74 + 0.24 * fury_glow,
        0.24 + 0.52 * fury_glow,
    );
    let low_moves_glow = if input_state.reduced_motion {
        0.65
    } else {
        0.5 + 0.5 * (elapsed * 7.5).sin()
    };
    let low_moves_col = Color::srgb(
        0.80 + 0.20 * low_moves_glow,
        0.16 + 0.22 * low_moves_glow,
        0.18 + 0.16 * low_moves_glow,
    );
    for (mut border, is_fury, is_low_moves) in &mut pulse_borders {
        if is_fury.is_some() {
            border.0 = fury_border_col;
        } else if is_low_moves.is_some() {
            border.0 = low_moves_col;
        }
    }

    if input_state.is_idle() {
        let pulse = if input_state.reduced_motion {
            1.0
        } else {
            1.0 + 0.08 * (elapsed * 4.2).sin()
        };
        for mut tf in &mut boosters {
            tf.scale = Vec3::splat(pulse);
        }
    }

    if input_state.shake_secs > 0.0 && !input_state.reduced_motion {
        input_state.shake_secs = (input_state.shake_secs - dt).max(0.0);
        let norm = (input_state.shake_secs / SHAKE_DURATION_SECS).clamp(0.0, 1.5);
        let intensity = norm * norm * SHAKE_AMPLITUDE_PX;
        let phase = elapsed * 62.0;
        for mut cam in &mut cameras {
            cam.translation.x = phase.sin() * intensity;
            cam.translation.y = (phase * 1.37).cos() * intensity;
        }
    } else {
        input_state.shake_secs = 0.0;
        for mut cam in &mut cameras {
            cam.translation.x = 0.0;
            cam.translation.y = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn tick_floating_popups(
        mut commands: Commands,
        time: Res<Time>,
        (mut popups, mut shadow_cols): (PopupQuery, PopupShadowQuery),
    ) {
        let dt = time.delta_secs();
        for (entity, mut f, mut tf, mut col, children) in &mut popups {
            f.elapsed += dt;
            if f.elapsed >= f.lifetime {
                commands.entity(entity).despawn_recursive();
                continue;
            }
            let progress = f.elapsed / f.lifetime;
            tf.translation.y += FLOATING_TEXT_RISE_SPEED_PX * dt * (1.0 - progress * 0.4);
            let alpha = if progress < 0.65 {
                1.0
            } else {
                (1.0 - (progress - 0.65) / 0.35).max(0.0)
            };
            col.0 = col.0.with_alpha(alpha);
            if let Some(children) = children {
                for &child in children {
                    if let Ok((shadow, mut scol)) = shadow_cols.get_mut(child) {
                        scol.0 = scol.0.with_alpha(alpha * shadow.base_alpha);
                    }
                }
            }
        }
    }

    #[test]
    fn board_toast_lifetime_grows_with_the_message() {
        assert_eq!(board_toast_lifetime("ok"), BOARD_TOAST_MIN_LIFETIME_SECS);
        let medium = board_toast_lifetime(&"x".repeat(80));
        assert!(medium > BOARD_TOAST_MIN_LIFETIME_SECS && medium < BOARD_TOAST_MAX_LIFETIME_SECS);
        assert_eq!(
            board_toast_lifetime(&"x".repeat(400)),
            BOARD_TOAST_MAX_LIFETIME_SECS
        );
    }

    #[test]
    fn leaving_the_board_removes_the_toast() {
        let mut app = App::new();
        let layout = Match3InputState::default();
        spawn_board_toast(&mut app.world_mut().commands(), "up".to_string(), &layout);
        app.update();
        app.world_mut()
            .run_system_once(crate::match3_scene::cleanup_match3_scene)
            .expect("cleanup runs");
        let world = app.world_mut();
        let left = world.query::<&BoardToastText>().iter(world).count();
        assert_eq!(left, 0);
    }

    #[test]
    fn a_tall_board_toast_is_set_smaller_on_both_phone_layouts() {
        for (hud_mode, smaller) in [
            (HudLayoutMode::PhoneLandscape, true),
            (HudLayoutMode::Portrait, true),
            (HudLayoutMode::DesktopWide, false),
        ] {
            let mut app = App::new();
            app.init_resource::<Time>()
                .insert_resource(GameContext::for_tests())
                .insert_resource(Match3InputState {
                    hud_mode,
                    ..default()
                })
                .add_systems(Update, animate_board_toast);
            let layout = Match3InputState::default();
            spawn_board_toast(&mut app.world_mut().commands(), "up".to_string(), &layout);
            app.update();
            let world = app.world_mut();
            let text = world
                .query_filtered::<Entity, With<BoardToastText>>()
                .single(world);
            // As tall as five lines, which no test lays out.
            let mut node = ComputedNode::DEFAULT;
            let bevy::reflect::ReflectMut::Struct(fields) =
                bevy::reflect::PartialReflect::reflect_mut(&mut node)
            else {
                panic!("ComputedNode is a struct");
            };
            let tall = Vec2::new(300.0, BOARD_TOAST_FONT_SIZE * BOARD_TOAST_LINE_HEIGHT * 5.0);
            bevy::reflect::PartialReflect::apply(fields.field_mut("size").expect("a size"), &tall);
            world.entity_mut(text).insert(node);
            app.update();
            let font = app.world().get::<TextFont>(text).expect("a font").font_size;
            let expected = if smaller {
                FONT_BODY
            } else {
                BOARD_TOAST_FONT_SIZE
            };
            assert_eq!(font, expected, "{hud_mode:?}");
        }
    }

    #[test]
    fn a_board_toast_does_not_expire_behind_a_modal() {
        fn tick(mut commands: Commands, mut toasts: BoardToasts, covered: Res<Covered>) {
            let long = BOARD_TOAST_MAX_LIFETIME_SECS * 2.0;
            tick_board_toasts(&mut commands, &mut toasts, long, covered.0, false);
        }
        #[derive(Resource)]
        struct Covered(bool);
        let mut app = App::new();
        app.insert_resource(Covered(true));
        app.add_systems(Update, tick);
        let layout = Match3InputState::default();
        spawn_board_toast(&mut app.world_mut().commands(), "up".to_string(), &layout);
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&BoardToastText>().iter(world).count(), 1);

        world.resource_mut::<Covered>().0 = false;
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&BoardToastText>().iter(world).count(), 0);
    }

    #[test]
    fn a_newer_board_toast_replaces_the_older_one() {
        fn tick(mut commands: Commands, mut toasts: BoardToasts) {
            tick_board_toasts(&mut commands, &mut toasts, 0.1, false, false);
        }
        let mut app = App::new();
        app.add_systems(Update, tick);
        let layout = Match3InputState::default();
        for label in ["first", "second"] {
            spawn_board_toast(&mut app.world_mut().commands(), label.to_string(), &layout);
            app.update();
        }
        let world = app.world_mut();
        let labels: Vec<String> = world
            .query_filtered::<&Text, With<BoardToastText>>()
            .iter(world)
            .map(|text| text.0.clone())
            .collect();
        assert_eq!(labels, ["second"]);
    }

    #[test]
    fn floating_score_expiry_despawns_shadow_children_and_fades_in_sync() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.add_systems(Update, tick_floating_popups);

        let shadow = app
            .world_mut()
            .spawn((
                FloatingScoreShadow { base_alpha: 0.88 },
                Text2d::new("+200"),
                TextColor(Color::srgba(0.03, 0.04, 0.08, 0.88)),
                Transform::default(),
            ))
            .id();
        let parent = app
            .world_mut()
            .spawn((
                FloatingScore {
                    elapsed: 0.0,
                    lifetime: 1.0,
                },
                Text2d::new("+200"),
                TextColor(Color::srgba(1.0, 0.8, 0.2, 1.0)),
                Transform::default(),
            ))
            .add_child(shadow)
            .id();

        app.world_mut()
            .resource_mut::<Time<()>>()
            .advance_by(std::time::Duration::from_secs_f32(0.825));
        app.update();

        let parent_alpha = app
            .world()
            .get::<TextColor>(parent)
            .expect("parent alive")
            .0
            .alpha();
        let shadow_alpha = app
            .world()
            .get::<TextColor>(shadow)
            .expect("shadow alive")
            .0
            .alpha();
        assert!((parent_alpha - 0.5).abs() < 0.02, "got {parent_alpha}");
        assert!((shadow_alpha - 0.44).abs() < 0.02, "got {shadow_alpha}");

        app.world_mut()
            .resource_mut::<Time<()>>()
            .advance_by(std::time::Duration::from_secs_f32(0.25));
        app.update();

        assert!(app.world().get_entity(parent).is_err());
        assert!(
            app.world().get_entity(shadow).is_err(),
            "shadow child must be despawned recursively when FloatingScore expires"
        );
    }
}

#[cfg(test)]
mod voyage_finish_tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn finish(mut ctx: ResMut<GameContext>, mut commands: Commands, sound: Res<SoundBank>) {
        let mut input = Match3InputState::default();
        let mut next = NextState::<AppState>::default();
        finalize_level_transition(&mut commands, &mut ctx, &sound, &mut input, &mut next);
    }

    #[test]
    fn a_voyage_boss_victory_is_recorded_as_a_stage_and_not_as_a_raid() {
        let mut ctx = GameContext::for_tests();
        let hub = ctx.data.buildings[0].id.clone();
        ctx.city.building_tiers.insert(hub, 1);
        let boss_stage = wyrdstone_core::voyage_stages(&ctx.data.voyage)
            .find(|(_, stage)| stage.boss_id.is_some())
            .map(|(_, stage)| stage.id.clone())
            .expect("a boss stage");
        let before: Vec<String> = wyrdstone_core::voyage_stages(&ctx.data.voyage)
            .map(|(_, stage)| stage.id.clone())
            .take_while(|id| *id != boss_stage)
            .collect();
        ctx.city.completed_levels.extend(before);
        ctx.city.energy = 5;
        ctx.start_voyage_stage(&boss_stage)
            .expect("boss stage starts");
        if let Some(session) = ctx.active_session.as_mut() {
            session.outcome = LevelOutcome::Victory;
        }

        let mut world = World::new();
        world.init_resource::<Assets<AudioSource>>();
        world.insert_resource(ctx);
        world
            .run_system_once(crate::audio::init_sound_bank)
            .expect("sounds build");
        // A first clear pays the whole stage reward, plus the bonus of every star earned.
        let ctx = world.resource::<GameContext>();
        let session = ctx.active_session.as_ref().expect("boss board");
        let balance = &ctx.data.balance;
        let stars = u32::from(session.earned_stars_with(&balance.session));
        let mut expected = session.earned_rewards(balance);
        let mut glory = balance.victory_glory;
        for _ in 0..stars {
            expected.add(&balance.voyage.new_star_reward);
            glory += balance.voyage.new_star_glory;
        }
        assert!(stars > 0 && expected.wood > 0);
        let glory_before = ctx.city.glory;

        world.run_system_once(finish).expect("the board finishes");

        let ctx = world.resource::<GameContext>();
        assert!(ctx.city.completed_levels.contains(&boss_stage));
        assert!(ctx.city.defeated_bosses.is_empty());
        assert_eq!(ctx.city.stats.bosses_defeated, 0);
        assert_eq!(ctx.last_rewards, expected);
        assert_eq!(ctx.city.glory, glory_before + glory);
    }
}

#[cfg(test)]
mod exit_tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use rand::rngs::StdRng;
    use rand::SeedableRng;
    use std::path::PathBuf;
    use wyrdstone_core::{CityState, SaveData};

    struct SaveDir(PathBuf);

    impl SaveDir {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("wyrdstone_exit_test_{tag}_{}", std::process::id()));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn file(&self) -> PathBuf {
            self.0.join("save.json")
        }

        fn saved_city(&self) -> CityState {
            let json = std::fs::read_to_string(self.file()).expect("saved");
            SaveData::from_json(&json).expect("readable").city
        }
    }

    impl Drop for SaveDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn context(dir: &SaveDir) -> GameContext {
        let mut ctx = GameContext::for_tests();
        ctx.save_path = Some(dir.file());
        let hub = ctx.data.buildings[0].id.clone();
        ctx.city.building_tiers.insert(hub, 1);
        ctx.city.energy = 9;
        ctx
    }

    /// An app holding `ctx` on a board in the given phase.
    fn board_app(mut ctx: GameContext, outcome: LevelOutcome, phase: BoardAnimPhase) -> App {
        if let Some(session) = ctx.active_session.as_mut() {
            session.outcome = outcome;
        }
        let mut app = App::new();
        app.init_resource::<Assets<AudioSource>>()
            .insert_resource(ctx)
            .insert_resource(Match3InputState { phase, ..default() })
            .insert_resource(NextState::<AppState>::default())
            .add_event::<WindowCloseRequested>()
            .add_event::<AppLifecycle>()
            .add_systems(Update, settle_on_exit);
        app.world_mut()
            .run_system_once(crate::audio::init_sound_bank)
            .expect("sounds build");
        app
    }

    fn celebrating() -> BoardAnimPhase {
        BoardAnimPhase::VictoryCelebration {
            elapsed: 0.0,
            duration: 2.0,
            next_burst_at: 0.3,
            burst_index: 0,
        }
    }

    fn close(app: &mut App) {
        app.world_mut().send_event(WindowCloseRequested {
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    fn suspend(app: &mut App) {
        app.world_mut().send_event(AppLifecycle::Suspended);
        app.update();
    }

    /// Closes, suspends and closes again, checking that only the first one records the board.
    fn settle_three_times(app: &mut App, dir: &SaveDir) -> CityState {
        close(app);
        let first = dir.saved_city();
        suspend(app);
        close(app);
        assert_same_pay(&dir.saved_city(), &first);
        first
    }

    fn assert_same_pay(city: &CityState, first: &CityState) {
        assert_eq!(city.resources, first.resources);
        assert_eq!(city.glory, first.glory);
        assert_eq!(city.stats.total_victories, first.stats.total_victories);
        assert_eq!(city.energy, first.energy);
    }

    #[test]
    fn a_won_village_board_is_recorded_once_when_the_window_closes() {
        let dir = SaveDir::new("village");
        let mut ctx = context(&dir);
        let level_id = ctx.data.levels[0].id.clone();
        ctx.start_level(&level_id).expect("starts");
        let (resources, energy) = (ctx.city.resources, ctx.city.energy);
        let mut app = board_app(ctx, LevelOutcome::Victory, celebrating());

        let saved = settle_three_times(&mut app, &dir);

        assert!(saved.completed_levels.contains(&level_id));
        assert!(saved.level_best_stars[&level_id] > 0);
        assert!(saved.resources.gold > resources.gold);
        assert_eq!(saved.stats.total_victories, 1);
        assert_eq!(saved.energy, energy, "Endurance is not spent again");
        assert_same_pay(&app.world().resource::<GameContext>().city, &saved);
    }

    #[test]
    fn a_won_raid_is_recorded_once_when_the_app_is_suspended() {
        let dir = SaveDir::new("raid");
        let mut ctx = context(&dir);
        let boss = ctx.data.bosses[0].clone();
        ctx.city.glory = boss.required_glory;
        ctx.start_boss_raid(&boss.id).expect("raid starts");
        let mut app = board_app(ctx, LevelOutcome::Victory, celebrating());

        suspend(&mut app);
        let first = dir.saved_city();
        let again = settle_three_times(&mut app, &dir);

        assert!(first.defeated_bosses.contains(&boss.id));
        assert_eq!(again.stats.total_victories, first.stats.total_victories);
        assert_eq!(again.resources, first.resources);
    }

    #[test]
    fn a_won_voyage_stage_is_recorded_once() {
        let dir = SaveDir::new("voyage");
        let mut ctx = context(&dir);
        let stage_id = ctx.data.voyage[0].stages[0].id.clone();
        ctx.start_voyage_stage(&stage_id).expect("stage starts");
        let mut app = board_app(ctx, LevelOutcome::Victory, celebrating());

        let saved = settle_three_times(&mut app, &dir);

        assert!(saved.completed_levels.contains(&stage_id));
        assert!(saved.level_best_stars[&stage_id] > 0);
        assert_eq!(saved.stats.total_victories, 1);
    }

    #[test]
    fn a_won_gauntlet_stage_is_paid_once_and_the_run_moves_on() {
        let dir = SaveDir::new("gauntlet");
        let mut ctx = context(&dir);
        ctx.city.glory = wyrdstone_core::GAUNTLET_UNLOCK_GLORY;
        ctx.start_gauntlet().expect("gauntlet starts");
        let glory = ctx.city.glory;
        let mut app = board_app(ctx, LevelOutcome::Victory, celebrating());

        let saved = settle_three_times(&mut app, &dir);

        assert_eq!(
            saved.glory,
            glory + wyrdstone_core::GAUNTLET_STAGE_PARTIAL_GLORY
        );
        assert_eq!(saved.stats.best_gauntlet_stage, 1);
        let ctx = app.world().resource::<GameContext>();
        assert_eq!(ctx.active_gauntlet.as_ref().map(|r| r.stage_index), Some(1));
    }

    #[test]
    fn closing_without_a_celebration_saves_and_suspending_leaves_it_to_the_lifecycle() {
        let dir = SaveDir::new("idle");
        let ctx = context(&dir);
        let mut app = board_app(ctx, LevelOutcome::InProgress, BoardAnimPhase::Idle);
        suspend(&mut app);
        assert!(!dir.file().exists());
        close(&mut app);
        assert!(dir.file().exists());
    }

    #[test]
    fn closing_a_read_only_session_writes_nothing() {
        let dir = SaveDir::new("read_only");
        std::fs::write(dir.file(), "a newer save").expect("seed");
        let mut ctx = context(&dir);
        let level_id = ctx.data.levels[0].id.clone();
        ctx.start_level(&level_id).expect("starts");
        std::fs::write(dir.file(), "a newer save").expect("seed");
        ctx.save_read_only = true;
        let mut app = board_app(ctx, LevelOutcome::Victory, celebrating());

        close(&mut app);
        suspend(&mut app);

        assert_eq!(
            std::fs::read_to_string(dir.file()).expect("kept"),
            "a newer save"
        );
        let ctx = app.world().resource::<GameContext>();
        assert!(!ctx.city.completed_levels.contains(&level_id));
    }

    /// What the file holds, timestamps aside and with the unordered sets sorted.
    fn normalized(path: &std::path::Path) -> serde_json::Value {
        fn settle(value: &mut serde_json::Value) {
            match value {
                serde_json::Value::Array(items) => {
                    items.iter_mut().for_each(settle);
                    items.sort_by_key(ToString::to_string);
                }
                serde_json::Value::Object(map) => {
                    map.remove("last_saved_unix_secs");
                    map.remove("last_harvest_unix_secs");
                    map.values_mut().for_each(settle);
                }
                _ => {}
            }
        }
        let json = std::fs::read_to_string(path).expect("saved");
        let mut value = serde_json::from_str(&json).expect("json");
        settle(&mut value);
        value
    }

    fn win(ctx: &mut GameContext) {
        let session = ctx.active_session.as_mut().expect("a board");
        session.outcome = LevelOutcome::Victory;
        session.score = session.score.max(1_000_000);
    }

    fn voyage_board(ctx: &mut GameContext, boss: bool) {
        let ids: Vec<(String, bool)> = wyrdstone_core::voyage_stages(&ctx.data.voyage)
            .map(|(_, stage)| (stage.id.clone(), stage.boss_id.is_some()))
            .collect();
        let at = ids.iter().position(|(_, b)| *b == boss).expect("a stage");
        let before = ids[..at].iter().map(|(id, _)| id.clone());
        ctx.city.completed_levels.extend(before);
        ctx.start_voyage_stage(&ids[at].0).expect("stage starts");
    }

    fn gauntlet_board(ctx: &mut GameContext, cleared: u32) {
        ctx.start_gauntlet().expect("gauntlet starts");
        for _ in 0..cleared {
            win(ctx);
            ctx.record_finished_board();
        }
    }

    fn expedition_board(ctx: &mut GameContext, boss: bool) {
        ctx.start_expedition().expect("expedition starts");
        while ctx
            .active_session
            .as_ref()
            .is_some_and(|s| s.boss.is_some())
            != boss
        {
            win(ctx);
            ctx.record_finished_board();
            ctx.continue_expedition_with_boon(0).expect("next wave");
        }
    }

    type Launch = fn(&mut GameContext);

    const MODES: [(&str, Launch); 13] = [
        ("village", |ctx| {
            let id = ctx.data.levels[0].id.clone();
            ctx.start_level(&id).expect("level starts");
            // A rune still charged, for the flush of the remaining boosters to set off.
            let board = &mut ctx.active_session.as_mut().expect("a board").board;
            let cell = board.get_mut(CellPos::new(0, 0)).expect("a cell");
            cell.booster = wyrdstone_core::Booster::Bomb;
        }),
        ("voyage", |ctx| voyage_board(ctx, false)),
        ("voyage_boss", |ctx| voyage_board(ctx, true)),
        ("raid", |ctx| {
            let id = ctx.data.bosses[0].id.clone();
            ctx.start_boss_raid(&id).expect("raid starts");
        }),
        ("gauntlet_first", |ctx| gauntlet_board(ctx, 0)),
        ("gauntlet_last", |ctx| {
            let stages = wyrdstone_core::GauntletRun::new(&ctx.data.bosses).total_stages;
            gauntlet_board(ctx, stages as u32 - 1);
        }),
        ("expedition", |ctx| expedition_board(ctx, false)),
        ("expedition_boss", |ctx| expedition_board(ctx, true)),
        ("weekly", |ctx| {
            ctx.start_weekly_challenge().expect("weekly starts")
        }),
        ("daily", |ctx| {
            ctx.start_daily_trial().expect("daily starts")
        }),
        ("blitz", |ctx| {
            ctx.start_valhalla_blitz().expect("blitz starts")
        }),
        ("trial", |ctx| {
            let id = ctx.data.trials[0].id.clone();
            ctx.start_trial(&id).expect("trial starts");
        }),
        ("tutorial", |ctx| {
            ctx.tutorial_step = 1;
            let id = ctx.data.levels[0].id.clone();
            ctx.start_level(&id).expect("level starts");
        }),
    ];

    #[test]
    fn the_save_on_entry_matches_what_closing_would_save_in_every_mode() {
        for (name, launch) in MODES {
            let dir = SaveDir::new(&format!("entry_{name}"));
            let mut ctx = context(&dir);
            ctx.city.energy = 99;
            ctx.city.glory = 1_000_000;
            launch(&mut ctx);
            ctx.persist();
            let before = normalized(&dir.file());
            win(&mut ctx);

            let closing_dir = SaveDir::new(&format!("closing_{name}"));
            let mut closing = ctx.clone();
            closing.save_path = Some(closing_dir.file());
            close(&mut board_app(
                closing,
                LevelOutcome::Victory,
                celebrating(),
            ));

            ctx.save_won_board();
            let entry = normalized(&dir.file());
            assert_ne!(entry, before, "{name}: the win is not in the file");
            assert_eq!(entry, normalized(&closing_dir.file()), "{name}");
        }
    }

    /// An app running the board animation on `ctx`, starting from `phase`.
    fn scene_app(ctx: GameContext, phase: BoardAnimPhase) -> App {
        let mut app = App::new();
        app.init_resource::<Assets<AudioSource>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Time>()
            .init_resource::<SafeAreaInsets>()
            .insert_resource(ctx)
            .insert_resource(Match3InputState { phase, ..default() })
            .insert_resource(NextState::<AppState>::default())
            .add_event::<HapticEvent>()
            .add_systems(Update, tick_board_animation);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let world = app.world_mut();
        world
            .run_system_once(crate::audio::init_sound_bank)
            .expect("sounds build");
        world
            .run_system_once(crate::vfx_art::init_vfx_textures)
            .expect("effects build");
        world
            .run_system_once(crate::runes_art::init_rune_textures)
            .expect("runes build");
        app
    }

    fn step(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(secs));
        app.update();
    }

    /// Ticks into the celebration, then checks that the win was saved on entry and only then.
    fn assert_saved_on_entry_only(app: &mut App, dir: &SaveDir) {
        let in_celebration = |app: &App| {
            matches!(
                app.world().resource::<Match3InputState>().phase,
                BoardAnimPhase::VictoryCelebration { .. }
            )
        };
        for _ in 0..200 {
            if in_celebration(app) {
                break;
            }
            step(app, 1.0);
        }
        assert!(in_celebration(app), "the board was not won");
        assert_eq!(dir.saved_city().stats.total_victories, 1);
        std::fs::remove_file(dir.file()).expect("delete the save");
        for _ in 0..5 {
            step(app, 0.05);
        }
        assert!(in_celebration(app), "the celebration ended too soon");
        assert!(!dir.file().exists(), "saved again during the celebration");
    }

    #[test]
    fn a_blitz_won_on_the_clock_is_saved_as_its_celebration_starts() {
        let dir = SaveDir::new("entry_clock");
        let mut ctx = context(&dir);
        ctx.start_valhalla_blitz().expect("blitz starts");
        let session = ctx.active_session.as_mut().expect("a board");
        session.score = 100;
        session.time_left_secs = Some(0.5);
        let mut app = scene_app(ctx, BoardAnimPhase::Idle);
        assert_saved_on_entry_only(&mut app, &dir);
    }

    #[test]
    fn a_board_won_by_a_swap_is_saved_as_its_celebration_starts() {
        let dir = SaveDir::new("entry_swap");
        let mut ctx = context(&dir);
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
        let (a, b) = session.board.find_hint_move().expect("a move");
        let swap = BoardAnimPhase::Swapping {
            a,
            b,
            elapsed: 0.0,
            duration: 0.1,
        };
        let mut app = scene_app(ctx, swap);
        tick_until(&mut app, |p| !matches!(p, BoardAnimPhase::Swapping { .. }));
        // The landing already saved: only the celebration may bring the file back.
        std::fs::remove_file(dir.file()).expect("delete the save");
        assert_saved_on_entry_only(&mut app, &dir);
    }

    /// Longest step which still ends exactly one animation phase per tick in these tests.
    const TICK_SECS: f32 = 0.05;
    /// More than the longest turn of these tests takes.
    const MAX_TURN_FRAMES: usize = 600;
    const SWAP_SECS: f32 = 0.1;

    fn one_point_goal(ctx: &mut GameContext) {
        let session = ctx.active_session.as_mut().expect("a board");
        let goal = wyrdstone_core::Objective::ReachScore { target: 1 };
        session.level.objectives = vec![goal.clone()];
        session.objectives = vec![wyrdstone_core::ObjectiveProgress {
            objective: goal,
            done: 0,
            target: 1,
        }];
    }

    fn hint_swap(ctx: &GameContext) -> BoardAnimPhase {
        let session = ctx.active_session.as_ref().expect("a board");
        let (a, b) = session.board.find_hint_move().expect("a move");
        BoardAnimPhase::Swapping {
            a,
            b,
            elapsed: 0.0,
            duration: SWAP_SECS,
        }
    }

    fn phase(app: &App) -> &BoardAnimPhase {
        &app.world().resource::<Match3InputState>().phase
    }

    fn live(app: &App) -> &GameContext {
        app.world().resource::<GameContext>()
    }

    fn resolving(phase: &BoardAnimPhase) -> bool {
        matches!(
            phase,
            BoardAnimPhase::Swapping { .. }
                | BoardAnimPhase::SuperComboCharge { .. }
                | BoardAnimPhase::Clearing { .. }
                | BoardAnimPhase::Falling { .. }
        )
    }

    fn tick_until(app: &mut App, wanted: fn(&BoardAnimPhase) -> bool) {
        for _ in 0..MAX_TURN_FRAMES {
            if wanted(phase(app)) {
                return;
            }
            step(app, TICK_SECS);
        }
        panic!("the phase was never reached");
    }

    #[test]
    fn a_winning_swap_is_in_the_file_as_soon_as_it_lands() {
        let dir = SaveDir::new("lands");
        let mut ctx = context(&dir);
        let level_id = ctx.data.levels[0].id.clone();
        ctx.start_level(&level_id).expect("level starts");
        one_point_goal(&mut ctx);
        ctx.persist();
        let swap = hint_swap(&ctx);
        let mut app = scene_app(ctx, swap);

        tick_until(&mut app, |p| !matches!(p, BoardAnimPhase::Swapping { .. }));

        assert_eq!(dir.saved_city().stats.total_victories, 1);
        assert_eq!(
            live(&app).city.stats.total_victories,
            0,
            "recorded too early"
        );
    }

    #[test]
    fn a_winning_board_given_up_during_the_cascade_is_not_left_in_the_file() {
        type At = fn(&BoardAnimPhase) -> bool;
        type Drop = fn(&mut GameContext);
        let trial: Launch = |ctx| {
            let id = ctx.data.trials[0].id.clone();
            ctx.start_trial(&id).expect("trial starts");
        };
        let daily: Launch = |ctx| ctx.start_daily_trial().expect("daily starts");
        let moments: [(&str, At); 2] = [
            ("clearing", |p| matches!(p, BoardAnimPhase::Clearing { .. })),
            ("falling", |p| matches!(p, BoardAnimPhase::Falling { .. })),
        ];
        let drops: [(&str, Drop); 2] = [
            ("restart", |ctx| {
                ctx.restart_board().expect("restarted");
            }),
            ("abandon", |ctx| {
                ctx.abandon_active_session();
            }),
        ];
        for (mode, launch) in [("trial", trial), ("daily", daily)] {
            for (moment, at) in moments {
                for (how, give_up) in drops {
                    let name = format!("{mode}_{how}_{moment}");
                    let dir = SaveDir::new(&name);
                    let mut ctx = context(&dir);
                    launch(&mut ctx);
                    one_point_goal(&mut ctx);
                    ctx.persist();
                    let before = dir.saved_city();
                    let swap = hint_swap(&ctx);
                    let mut app = scene_app(ctx, swap);
                    tick_until(&mut app, at);
                    assert_eq!(dir.saved_city().stats.total_victories, 1, "{name}");

                    give_up(&mut app.world_mut().resource_mut::<GameContext>());

                    let saved = dir.saved_city();
                    assert_eq!(saved.stats.total_victories, 0, "{name}");
                    assert_eq!(saved.completed_trials, before.completed_trials, "{name}");
                    assert_eq!(saved.glory, before.glory, "{name}");
                    let today = crate::state::today_day_index();
                    assert!(saved.is_daily_available(today), "{name}");
                }
            }
        }
    }

    /// The HUD and the board animation in the order the game runs them.
    fn hud_app(ctx: GameContext) -> App {
        const WINDOW: Vec2 = Vec2::new(1280.0, 720.0);
        let mut app = App::new();
        app.add_systems(
            Update,
            (
                super::super::handle_match3_hud_buttons,
                tick_board_animation,
            )
                .chain(),
        );
        super::super::press_tests::set_up(&mut app, ctx, WINDOW);
        hud_frame(&mut app, 0.0);
        app
    }

    fn hud_frame(app: &mut App, secs: f32) {
        step(app, secs);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
    }

    /// Holds Retreat, already asked once, so that letting go of it confirms.
    fn hold_retreat(app: &mut App) -> Entity {
        let world = app.world_mut();
        let button = world
            .query::<(Entity, &super::super::Match3UiAction)>()
            .iter(world)
            .find(|(_, a)| matches!(a, super::super::Match3UiAction::Retreat))
            .map(|(entity, _)| entity)
            .expect("the button is drawn");
        world.resource_mut::<Match3InputState>().confirm_retreat = true;
        world.entity_mut(button).insert(Interaction::Pressed);
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        hud_frame(app, 0.0);
        button
    }

    type InPhase = fn(&BoardAnimPhase) -> bool;

    fn clearing(phase: &BoardAnimPhase) -> bool {
        matches!(phase, BoardAnimPhase::Clearing { .. })
    }

    fn falling(phase: &BoardAnimPhase) -> bool {
        matches!(phase, BoardAnimPhase::Falling { .. })
    }

    /// Frames a turn takes until a `wanted` phase ends: the first one, or the one ending the turn.
    fn frames_until_end_of(ctx: &GameContext, wanted: InPhase, ends_turn: bool) -> usize {
        let mut probe_ctx = ctx.clone();
        probe_ctx.save_path = None;
        let swap = hint_swap(&probe_ctx);
        let mut probe = hud_app(probe_ctx);
        probe.world_mut().resource_mut::<Match3InputState>().phase = swap;
        for frame in 1..MAX_TURN_FRAMES {
            let was_wanted = wanted(phase(&probe));
            hud_frame(&mut probe, TICK_SECS);
            let now = phase(&probe);
            let ended = if ends_turn {
                !resolving(now)
            } else {
                !wanted(now)
            };
            if was_wanted && ended {
                return frame;
            }
        }
        panic!("the phase never ended");
    }

    /// Plays a swap and stops one frame short of the end of a `wanted` phase, Retreat held.
    fn retreat_held_before_end_of(
        ctx: GameContext,
        wanted: InPhase,
        ends_turn: bool,
    ) -> (App, Entity) {
        let frames = frames_until_end_of(&ctx, wanted, ends_turn);
        let swap = hint_swap(&ctx);
        let mut app = hud_app(ctx);
        let button = hold_retreat(&mut app);
        app.world_mut().resource_mut::<Match3InputState>().phase = swap;
        for _ in 1..frames {
            hud_frame(&mut app, TICK_SECS);
        }
        assert!(wanted(phase(&app)));
        (app, button)
    }

    /// Lets go of Retreat on the next frame, in which the animation also advances.
    fn confirm_retreat_on_next_frame(app: &mut App, button: Entity) {
        app.world_mut()
            .entity_mut(button)
            .insert(Interaction::Hovered);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        hud_frame(app, TICK_SECS);
    }

    fn weekly_retreat_is_paid_once(name: &str, wanted: InPhase, ends_turn: bool) {
        let dir = SaveDir::new(name);
        let mut ctx = context(&dir);
        ctx.start_weekly_challenge().expect("weekly starts");
        ctx.active_session.as_mut().expect("a board").score =
            wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[0];
        assert_eq!(ctx.secure_weekly_medal(), Some(1));

        let (mut app, button) = retreat_held_before_end_of(ctx, wanted, ends_turn);
        let mut banked = live(&app).clone();
        banked.save_path = None;
        assert!(banked
            .active_session
            .as_mut()
            .is_some_and(|s| s.bank_weekly_run()));
        banked.record_finished_board();

        confirm_retreat_on_next_frame(&mut app, button);

        for round in ["retreat", "later save"] {
            let saved = dir.saved_city();
            for city in [&saved, &live(&app).city] {
                assert_eq!(city.stats.total_victories, 1, "{name}: {round}");
                assert_eq!(city.resources, banked.city.resources, "{name}: {round}");
                assert_eq!(city.glory, banked.city.glory, "{name}: {round}");
            }
            app.world_mut().resource_mut::<GameContext>().persist();
        }
        assert!(matches!(phase(&app), BoardAnimPhase::Idle), "{name}");
        assert!(!live(&app).has_running_turn(), "{name}");
    }

    #[test]
    fn a_weekly_retreat_on_the_frame_the_last_fall_ends_is_paid_once() {
        weekly_retreat_is_paid_once("weekly_last_fall", falling, true);
    }

    #[test]
    fn a_weekly_retreat_on_the_frame_a_clear_ends_is_paid_once() {
        weekly_retreat_is_paid_once("weekly_clear_end", clearing, false);
    }

    #[test]
    fn a_retreat_on_the_frame_a_step_ends_leaves_the_scene_idle() {
        for (name, wanted) in [
            ("retreat_clear_end", clearing as InPhase),
            ("retreat_fall_end", falling),
        ] {
            let dir = SaveDir::new(name);
            let mut ctx = context(&dir);
            level_board(&mut ctx);
            out_of_reach(&mut ctx);
            let (mut app, button) = retreat_held_before_end_of(ctx, wanted, false);

            confirm_retreat_on_next_frame(&mut app, button);

            assert!(live(&app).active_session.is_none(), "{name}: not given up");
            assert!(matches!(phase(&app), BoardAnimPhase::Idle), "{name}");
            assert!(!live(&app).has_running_turn(), "{name}");
            assert_eq!(live(&app).city.stats.total_victories, 0, "{name}");
        }
    }

    #[test]
    fn a_weekly_medal_secured_during_the_winning_turn_keeps_every_save_alike() {
        let dir = SaveDir::new("weekly_medal_turn");
        let other = SaveDir::new("weekly_medal_turn_copy");
        let mut ctx = context(&dir);
        ctx.start_weekly_challenge().expect("weekly starts");
        ctx.active_session.as_mut().expect("a board").score =
            wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[2] - 1;
        assert_eq!(ctx.secure_weekly_medal(), Some(SILVER_MEDAL));
        let swap = hint_swap(&ctx);
        let mut app = scene_app(ctx, swap);
        app.add_systems(
            Update,
            super::secure_weekly_medal.after(tick_board_animation),
        );
        let claimed = |app: &App| live(app).city.weekly_challenge.claimed_medal;

        tick_until(&mut app, |p| !matches!(p, BoardAnimPhase::Swapping { .. }));
        let mut during = vec![normalized(&dir.file())];
        std::fs::remove_file(dir.file()).expect("delete the save");
        let mut secured_live = false;
        for _ in 0..MAX_TURN_FRAMES {
            if !resolving(phase(&app)) {
                break;
            }
            save_copy(&app, other.file());
            during.push(normalized(&other.file()));
            step(&mut app, TICK_SECS);
            if resolving(phase(&app)) {
                secured_live |= claimed(&app) == wyrdstone_core::WEEKLY_GOLD_MEDAL;
                // The medal saves by itself: take that file too, and clear the way.
                if dir.file().exists() {
                    during.push(normalized(&dir.file()));
                    std::fs::remove_file(dir.file()).expect("delete the save");
                }
            }
        }

        assert!(matches!(
            phase(&app),
            BoardAnimPhase::VictoryCelebration { .. }
        ));
        assert!(secured_live, "no medal secured before the celebration");
        let entry = normalized(&dir.file());
        for (at, saved) in during.iter().enumerate() {
            assert_eq!(*saved, entry, "save {at}");
        }
    }

    const SILVER_MEDAL: u8 = 2;
    /// A countdown long enough to outlast the turn.
    const CURSE_TURNS: u8 = 9;

    /// Plays `swap` and returns whether the board was marked to be redrawn when the turn ended.
    fn redrawn_at_turn_end(ctx: GameContext, swap: BoardAnimPhase) -> bool {
        let mut app = scene_app(ctx, swap);
        for _ in 0..MAX_TURN_FRAMES {
            app.world_mut()
                .resource_mut::<Match3InputState>()
                .dirty_board = false;
            step(&mut app, TICK_SECS);
            if !resolving(phase(&app)) {
                assert!(matches!(phase(&app), BoardAnimPhase::Idle));
                return app.world().resource::<Match3InputState>().dirty_board;
            }
        }
        panic!("the turn did not end");
    }

    #[test]
    fn a_turn_ending_with_a_cursed_rune_redraws_its_countdown() {
        let dir = SaveDir::new("curse_redraw");
        let mut ctx = context(&dir);
        level_board(&mut ctx);
        out_of_reach(&mut ctx);
        let swap = hint_swap(&ctx);
        assert!(
            !redrawn_at_turn_end(ctx.clone(), swap),
            "redrawn without any curse"
        );

        let board = &ctx.active_session.as_ref().expect("a board").board;
        let cells: Vec<CellPos> = (0..board.rows())
            .flat_map(|row| (0..board.cols()).map(move |col| CellPos::new(col, row)))
            .filter(|&pos| plain_cell(&ctx, pos))
            .collect();
        let cursed = cells
            .into_iter()
            .find_map(|pos| {
                let mut cursed = ctx.clone();
                let board = &mut cursed.active_session.as_mut().expect("a board").board;
                board.get_mut(pos).expect("a cell").curse_turns = CURSE_TURNS;
                let after = played_out(&cursed, hint_swap(&ctx));
                let session = live(&after).active_session.as_ref().expect("a board");
                session.board.has_cursed_runes().then_some(cursed)
            })
            .expect("a cursed rune which outlasts the turn");

        assert!(redrawn_at_turn_end(cursed, hint_swap(&ctx)));
    }

    /// The fired-booster Decree of a late cycle: its high target cannot hide a double count.
    const DECREE_BOOSTERS_INDEX: u32 = 38;
    /// Seeds tried to find a turn with the property a test needs.
    const MAX_SEEDS: u64 = 400;
    /// The first clear is combo 1 and each cascade adds one.
    const TWO_CASCADES_COMBO: u32 = 3;
    const WIN_STREAK: u32 = 4;
    const AWAY_SECS: u64 = 7_200;

    fn one_move_from_victory(ctx: &mut GameContext) {
        let session = ctx.active_session.as_mut().expect("a board");
        if let Some(boss) = session.boss.as_mut() {
            boss.hp = 1;
        } else if session.is_weekly_challenge() {
            session.score = wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[2];
        } else {
            one_point_goal(ctx);
        }
    }

    fn out_of_reach(ctx: &mut GameContext) {
        one_point_goal(ctx);
        let session = ctx.active_session.as_mut().expect("a board");
        let goal = wyrdstone_core::Objective::ReachScore { target: u32::MAX };
        session.level.objectives = vec![goal.clone()];
        session.objectives[0].objective = goal;
        session.objectives[0].target = u32::MAX;
    }

    fn level_board(ctx: &mut GameContext) {
        let id = ctx.data.levels[0].id.clone();
        ctx.start_level(&id).expect("level starts");
    }

    /// Endless Decrees open, on the one which counts fired boosters.
    fn booster_decree(ctx: &mut GameContext) {
        let quests: Vec<String> = ctx.data.quests.iter().map(|q| q.id.clone()).collect();
        ctx.city.claimed_quests.extend(quests);
        ctx.city.endless_decree.index = DECREE_BOOSTERS_INDEX;
        ctx.city.endless_decree.progress = 0;
    }

    fn plain_cell(ctx: &GameContext, pos: CellPos) -> bool {
        let session = ctx.active_session.as_ref().expect("a board");
        session.board.get(pos).is_some_and(|c| {
            !c.blocked
                && !c.chained
                && !c.relic
                && c.crate_layers == 0
                && c.ice_layers == 0
                && c.rune.is_some()
        })
    }

    /// Two charged runes side by side, whose swap starts a super combo.
    fn super_combo_swap(ctx: &mut GameContext) -> BoardAnimPhase {
        let board = &ctx.active_session.as_ref().expect("a board").board;
        let (a, b) = (0..board.rows())
            .flat_map(|row| (0..board.cols() - 1).map(move |col| (col, row)))
            .map(|(col, row)| (CellPos::new(col, row), CellPos::new(col + 1, row)))
            .find(|&(a, b)| plain_cell(ctx, a) && plain_cell(ctx, b))
            .expect("two plain cells");
        let board = &mut ctx.active_session.as_mut().expect("a board").board;
        board.get_mut(a).expect("a cell").booster = Booster::BifrostShard;
        board.get_mut(b).expect("a cell").booster = Booster::Bomb;
        BoardAnimPhase::Swapping {
            a,
            b,
            elapsed: 0.0,
            duration: SWAP_SECS,
        }
    }

    /// Leaves one obstacle on the board, a curse over a bomb: Thor strikes obstacles before
    /// plain runes, and the level's own would compete for his strikes.
    fn curse_a_bomb(ctx: &mut GameContext) {
        let board = &mut ctx.active_session.as_mut().expect("a board").board;
        for row in 0..board.rows() {
            for col in 0..board.cols() {
                let cell = board.get_mut(CellPos::new(col, row)).expect("a cell");
                cell.chained = false;
                cell.crate_layers = 0;
                cell.ice_layers = 0;
                cell.curse_turns = 0;
            }
        }
        let board = &ctx.active_session.as_ref().expect("a board").board;
        let pos = (0..board.rows())
            .flat_map(|row| (0..board.cols()).map(move |col| CellPos::new(col, row)))
            .find(|&pos| plain_cell(ctx, pos))
            .expect("a plain cell");
        let board = &mut ctx.active_session.as_mut().expect("a board").board;
        let cell = board.get_mut(pos).expect("a cell");
        cell.booster = Booster::Bomb;
        cell.curse_turns = CURSE_TURNS;
    }

    /// A relic already on the bottom row, collected after the first fall.
    fn bury_relic(ctx: &mut GameContext) {
        let board = &mut ctx.active_session.as_mut().expect("a board").board;
        let pos = CellPos::new(0, board.rows() - 1);
        let cell = board.get_mut(pos).expect("a cell");
        assert!(!cell.blocked, "the bottom cell is playable");
        cell.relic = true;
        cell.rune = None;
        cell.booster = Booster::None;
    }

    fn has_relic(ctx: &GameContext) -> bool {
        let board = &ctx.active_session.as_ref().expect("a board").board;
        (0..board.rows()).any(|row| {
            (0..board.cols()).any(|col| board.get(CellPos::new(col, row)).is_some_and(|c| c.relic))
        })
    }

    /// Plays `swap` to its end on a copy which saves nothing, and returns the copy.
    fn played_out(ctx: &GameContext, swap: BoardAnimPhase) -> App {
        let mut copy = ctx.clone();
        copy.save_path = None;
        let mut app = scene_app(copy, swap);
        for _ in 0..MAX_TURN_FRAMES {
            if !resolving(phase(&app)) {
                return app;
            }
            step(&mut app, TICK_SECS);
        }
        panic!("the turn did not end");
    }

    /// Picks dice with which the turn of `swap` cascades twice or more.
    fn seed_a_cascade(ctx: &mut GameContext, swap: fn(&GameContext) -> BoardAnimPhase) {
        for seed in 0..MAX_SEEDS {
            ctx.rng = StdRng::seed_from_u64(seed);
            if live(&played_out(ctx, swap(ctx))).city.stats.best_combo >= TWO_CASCADES_COMBO {
                return;
            }
        }
        panic!("no cascade found");
    }

    fn save_copy(app: &App, path: PathBuf) {
        let mut copy = live(app).clone();
        copy.save_path = Some(path);
        copy.persist();
    }

    #[test]
    fn a_save_at_any_tick_of_a_winning_turn_matches_the_celebration_save() {
        #[derive(Clone, Copy, PartialEq)]
        enum Extra {
            Plain,
            Relic,
            SuperCombo,
            Cascade,
        }
        let village = MODES[0].1;
        let cases = MODES
            .into_iter()
            .filter(|(name, _)| *name != "blitz")
            .map(|(name, launch)| (name, launch, Extra::Plain))
            .chain([
                ("relic", village, Extra::Relic),
                ("super_combo", village, Extra::SuperCombo),
                ("cascade", village, Extra::Cascade),
            ]);
        for (name, launch, extra) in cases {
            let dir = SaveDir::new(&format!("ticks_{name}"));
            let other = SaveDir::new(&format!("ticks_copy_{name}"));
            let mut ctx = context(&dir);
            ctx.city.energy = 99;
            ctx.city.glory = 1_000_000;
            launch(&mut ctx);
            one_move_from_victory(&mut ctx);
            if extra == Extra::Relic {
                bury_relic(&mut ctx);
            }
            let swap = match extra {
                Extra::SuperCombo => super_combo_swap(&mut ctx),
                Extra::Cascade => {
                    seed_a_cascade(&mut ctx, hint_swap);
                    hint_swap(&ctx)
                }
                _ => hint_swap(&ctx),
            };
            ctx.persist();
            let before = normalized(&dir.file());
            let mut app = scene_app(ctx, swap);
            tick_until(&mut app, |p| !matches!(p, BoardAnimPhase::Swapping { .. }));
            let at_landing = normalized(&dir.file());
            assert_ne!(at_landing, before, "{name}: the win is not in the file");
            // Whatever the file holds from here on was written by the celebration.
            std::fs::remove_file(dir.file()).expect("delete the save");

            let (mut charged, mut cleared, mut fell) = (false, false, false);
            let mut during = Vec::new();
            while resolving(phase(&app)) {
                charged |= matches!(phase(&app), BoardAnimPhase::SuperComboCharge { .. });
                cleared |= matches!(phase(&app), BoardAnimPhase::Clearing { .. });
                fell |= matches!(phase(&app), BoardAnimPhase::Falling { .. });
                save_copy(&app, other.file());
                during.push(normalized(&other.file()));
                step(&mut app, TICK_SECS);
                assert!(during.len() < MAX_TURN_FRAMES, "{name}: no end");
            }
            assert!(
                matches!(phase(&app), BoardAnimPhase::VictoryCelebration { .. }),
                "{name}: not won"
            );
            let entry = normalized(&dir.file());
            assert_eq!(at_landing, entry, "{name}: at the landing");
            for (tick, saved) in during.iter().enumerate() {
                assert_eq!(*saved, entry, "{name}: tick {tick}");
            }
            assert!(cleared && fell, "{name}");
            match extra {
                Extra::Plain => {}
                Extra::Relic => assert!(!has_relic(live(&app)), "no relic dropped"),
                Extra::SuperCombo => assert!(charged, "no super combo"),
                Extra::Cascade => {
                    let combo = live(&app).city.stats.best_combo;
                    assert!(combo >= TWO_CASCADES_COMBO, "no second cascade")
                }
            }
        }
    }

    #[test]
    fn a_blitz_move_saves_nothing_early() {
        let dir = SaveDir::new("blitz_early");
        let mut ctx = context(&dir);
        ctx.start_valhalla_blitz().expect("blitz starts");
        ctx.persist();
        std::fs::remove_file(dir.file()).expect("delete the save");
        let swap = hint_swap(&ctx);
        let mut app = scene_app(ctx, swap);
        tick_until(&mut app, |p| !resolving(p));
        assert!(matches!(phase(&app), BoardAnimPhase::Idle));
        assert!(!dir.file().exists());
    }

    #[test]
    fn a_turn_which_does_not_win_saves_as_if_no_turn_ran() {
        type Setup = fn(&mut GameContext);
        let goes_on: Setup = out_of_reach;
        let loses: Setup = |ctx| {
            out_of_reach(ctx);
            ctx.active_session.as_mut().expect("a board").moves_left = 1;
        };
        let expedition: Launch = |ctx| ctx.start_expedition().expect("expedition starts");
        for (mode, launch) in [
            ("village", level_board as Launch),
            ("expedition", expedition),
        ] {
            for (end, setup) in [("goes_on", goes_on), ("loses", loses)] {
                let name = format!("{mode}_{end}");
                let dir = SaveDir::new(&name);
                let other = SaveDir::new(&format!("{name}_copy"));
                let plain = SaveDir::new(&format!("{name}_plain"));
                let mut ctx = context(&dir);
                ctx.city.stats.win_streak = WIN_STREAK;
                launch(&mut ctx);
                setup(&mut ctx);
                if let Some(boss) = ctx.active_session.as_mut().and_then(|s| s.boss.as_mut()) {
                    boss.hp = u32::MAX;
                }
                ctx.persist();
                std::fs::remove_file(dir.file()).expect("delete the save");
                let swap = hint_swap(&ctx);
                let mut app = scene_app(ctx, swap);
                let mut ticks = 0;
                while resolving(phase(&app)) {
                    step(&mut app, TICK_SECS);
                    ticks += 1;
                    assert!(ticks < MAX_TURN_FRAMES, "{name}: no end");
                    if !resolving(phase(&app)) {
                        break;
                    }
                    save_copy(&app, other.file());
                    // Without a board, only the live city is left to write.
                    let mut bare = live(&app).clone();
                    bare.save_path = Some(plain.file());
                    bare.active_session = None;
                    bare.persist();
                    assert_eq!(
                        normalized(&other.file()),
                        normalized(&plain.file()),
                        "{name}"
                    );
                    let saved = other.saved_city();
                    assert_eq!(saved.stats.total_victories, 0, "{name}");
                    assert_eq!(saved.stats.win_streak, WIN_STREAK, "{name}");
                    let json = std::fs::read_to_string(other.file()).expect("saved");
                    let file = SaveData::from_json(&json).expect("readable");
                    assert_eq!(file.active_expedition.is_some(), mode == "expedition");
                }
                assert!(!dir.file().exists(), "{name}: the turn wrote the save");
                assert_eq!(
                    matches!(phase(&app), BoardAnimPhase::DefeatBeat { .. }),
                    end == "loses",
                    "{name}"
                );
            }
        }
    }

    /// Uses Mjolnir on a charged rune, as the call sites do, and returns the animation phase.
    fn charged_hammer(ctx: &mut GameContext) -> (BoardAnimPhase, u32) {
        let cell = CellPos::new(3, 3);
        assert!(plain_cell(ctx, cell), "a plain cell");
        let board = &mut ctx.active_session.as_mut().expect("a board").board;
        board.get_mut(cell).expect("a cell").booster = Booster::Bomb;
        ctx.city.tools.grant_one(ActiveTool::Mjolnir);
        let preview = super::super::start_tool_turn(ctx, ActiveTool::Mjolnir, cell)
            .ok()
            .expect("the tool starts");
        ctx.persist();
        let fired = preview.fired_boosters.len() as u32;
        let phase = BoardAnimPhase::Clearing {
            cleared_set: preview.prepared.cells.iter().copied().collect(),
            preview,
            elapsed: 0.0,
            duration: SWAP_SECS,
            particles_spawned: false,
        };
        (phase, fired)
    }

    #[test]
    fn a_booster_fired_by_a_tool_is_counted_at_the_first_clear_and_not_before() {
        let dir = SaveDir::new("tool_decree");
        let mut ctx = context(&dir);
        level_board(&mut ctx);
        out_of_reach(&mut ctx);
        booster_decree(&mut ctx);
        let (phase_in, fired) = charged_hammer(&mut ctx);
        assert!(fired > 0);
        assert_eq!(dir.saved_city().endless_decree.progress, 0);
        assert_eq!(ctx.city.endless_decree.progress, 0);

        let mut app = scene_app(ctx, phase_in);
        let mut counted = FiredCount::default();
        counted.observe(phase(&app));
        step(&mut app, TICK_SECS / 10.0);
        assert_eq!(live(&app).city.endless_decree.progress, fired);
        step(&mut app, TICK_SECS / 10.0);
        assert_eq!(live(&app).city.endless_decree.progress, fired);
        play_counting(&mut app, &mut counted, |_| {});
        assert_decree_total(&app, counted.total);
    }

    #[test]
    fn a_save_during_a_super_combo_charge_leaves_the_boosters_uncounted() {
        let dir = SaveDir::new("charge_decree");
        let mut ctx = context(&dir);
        level_board(&mut ctx);
        out_of_reach(&mut ctx);
        booster_decree(&mut ctx);
        let swap = super_combo_swap(&mut ctx);
        let mut app = scene_app(ctx, swap);
        tick_until(&mut app, |p| {
            matches!(p, BoardAnimPhase::SuperComboCharge { .. })
        });
        app.world_mut().resource_mut::<GameContext>().persist();
        assert_eq!(dir.saved_city().endless_decree.progress, 0);
        assert_eq!(live(&app).city.endless_decree.progress, 0);
        let mut counted = FiredCount::default();
        play_counting(&mut app, &mut counted, |_| {});
        assert!(counted.total > 0);
        assert_decree_total(&app, counted.total);
    }

    /// The boosters announced by the clears of a turn, each clear counted once.
    #[derive(Default)]
    struct FiredCount {
        first: Option<u32>,
        total: u32,
        clearing: bool,
    }

    impl FiredCount {
        fn observe(&mut self, phase: &BoardAnimPhase) {
            let BoardAnimPhase::Clearing { preview, .. } = phase else {
                self.clearing = false;
                return;
            };
            if !std::mem::replace(&mut self.clearing, true) {
                let fired = preview.fired_boosters.len() as u32;
                self.first.get_or_insert(fired);
                self.total += fired;
            }
        }
    }

    /// Plays the turn to its end, counting its fired boosters.
    fn play_counting(
        app: &mut App,
        counted: &mut FiredCount,
        mut each_frame: impl FnMut(&mut App),
    ) {
        for _ in 0..MAX_TURN_FRAMES {
            if !resolving(phase(app)) {
                return;
            }
            counted.observe(phase(app));
            each_frame(app);
            step(app, TICK_SECS);
        }
        panic!("the turn did not end");
    }

    fn assert_decree_total(app: &App, expected: u32) {
        let decree = &live(app).city.endless_decree;
        assert!(
            expected < decree.target(),
            "the cap would hide a double count"
        );
        assert_eq!(decree.progress, expected);
    }

    #[derive(Debug, PartialEq)]
    struct DecreeRun {
        first: u32,
        /// Counted from the announced clears, apart from the Decree itself.
        expected: u32,
        total: u32,
    }

    fn decree_of_a_turn(mut ctx: GameContext, every_frame: bool) -> DecreeRun {
        let swap = super_combo_swap(&mut ctx);
        let mut app = scene_app(ctx, swap);
        let mut counted = FiredCount::default();
        play_counting(&mut app, &mut counted, |app| {
            if every_frame {
                app.world_mut().resource_mut::<GameContext>().persist();
            }
        });
        DecreeRun {
            first: counted.first.expect("a first clear"),
            expected: counted.total,
            total: live(&app).city.endless_decree.progress,
        }
    }

    #[test]
    fn saving_during_a_winning_turn_does_not_change_its_decree_total() {
        let dir = SaveDir::new("decree_total");
        let other = SaveDir::new("decree_total_copy");
        let mut ctx = context(&dir);
        level_board(&mut ctx);
        one_point_goal(&mut ctx);
        booster_decree(&mut ctx);
        let target = ctx.city.endless_decree.target();
        // No save path: nothing is ever written.
        ctx.save_path = None;
        let never = (0..MAX_SEEDS)
            .find_map(|seed| {
                ctx.rng = StdRng::seed_from_u64(seed);
                let run = decree_of_a_turn(ctx.clone(), false);
                (run.expected > run.first).then_some(run)
            })
            .expect("a cascade firing boosters");
        assert!(never.expected < target, "the cap would hide a double count");
        assert_eq!(never.total, never.expected);
        ctx.save_path = Some(dir.file());
        assert_eq!(decree_of_a_turn(ctx.clone(), false), never, "at the start");
        assert_eq!(dir.saved_city().endless_decree.progress, never.total);
        assert_eq!(decree_of_a_turn(ctx.clone(), true), never, "every frame");
        assert_eq!(dir.saved_city().endless_decree.progress, never.total);

        // What the files written during the turn hold, before the celebration rewrites them.
        // No file from an earlier run may answer for this turn.
        std::fs::remove_file(dir.file()).expect("delete the save");
        let swap = super_combo_swap(&mut ctx);
        let mut app = scene_app(ctx, swap);
        tick_until(&mut app, |p| !matches!(p, BoardAnimPhase::Swapping { .. }));
        assert_eq!(dir.saved_city().endless_decree.progress, never.total);
        play_counting(&mut app, &mut FiredCount::default(), |app| {
            save_copy(app, other.file());
            assert_eq!(other.saved_city().endless_decree.progress, never.total);
        });
        assert!(matches!(
            phase(&app),
            BoardAnimPhase::VictoryCelebration { .. }
        ));
    }

    #[test]
    fn a_winning_tool_spends_its_charge_and_writes_once() {
        let dir = SaveDir::new("tool_once");
        let mut ctx = context(&dir);
        level_board(&mut ctx);
        one_point_goal(&mut ctx);
        ctx.city.tools.grant_one(ActiveTool::Mjolnir);
        let charges = ctx.city.tools.count(ActiveTool::Mjolnir);
        ctx.armed_tool = Some(ActiveTool::Mjolnir);
        ctx.persist();
        let before = std::fs::read(dir.file()).expect("saved");
        let mut app = hud_app(ctx);
        app.world_mut()
            .resource_mut::<Match3InputState>()
            .kbd_cursor = Some(CellPos::new(3, 3));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);

        hud_frame(&mut app, 0.0);

        assert!(matches!(phase(&app), BoardAnimPhase::Clearing { .. }));
        assert_eq!(
            live(&app).city.tools.count(ActiveTool::Mjolnir),
            charges - 1
        );
        let saved = dir.saved_city();
        assert_eq!(saved.stats.total_victories, 1);
        // A second write would have rotated the won file over the backup.
        let backup = std::fs::read(SaveData::backup_path(&dir.file())).expect("rotated");
        assert_eq!(backup, before);
        // Winning may grant tools: the celebration shows what the first file had to hold.
        let first = saved.tools.count(ActiveTool::Mjolnir);
        tick_until(&mut app, |p| {
            matches!(p, BoardAnimPhase::VictoryCelebration { .. })
        });
        assert_eq!(dir.saved_city().tools.count(ActiveTool::Mjolnir), first);
    }

    #[test]
    fn the_first_file_of_a_winning_fury_holds_what_casting_it_earned() {
        fn cast(
            mut commands: Commands,
            mut ctx: ResMut<GameContext>,
            vfx: Res<VfxTextures>,
            sound: Res<SoundBank>,
            mut input: ResMut<Match3InputState>,
        ) {
            super::super::execute_patron_fury(&mut commands, &mut ctx, &vfx, &sound, &mut input);
        }
        let dir = SaveDir::new("fury_first");
        let mut ctx = context(&dir);
        ctx.city.selected_patron = wyrdstone_core::PatronGod::Thor;
        level_board(&mut ctx);
        one_point_goal(&mut ctx);
        booster_decree(&mut ctx);
        let today = crate::state::today_day_index();
        ctx.roll_daily_bounties(today);
        ctx.city.daily_bounties.bounties[0] = wyrdstone_core::DailyBounty {
            kind: wyrdstone_core::DailyBountyKind::TriggerFury,
            target: 5,
            progress: 0,
            claimed: false,
            skald_xp: 0,
            reward: wyrdstone_core::ResourceBundle::default(),
        };
        let session = ctx.active_session.as_mut().expect("a board");
        session.fury = session.fury_max;
        curse_a_bomb(&mut ctx);
        ctx.persist();
        let mut app = scene_app(ctx, BoardAnimPhase::Idle);

        app.world_mut().run_system_once(cast).expect("fury is cast");

        assert!(matches!(phase(&app), BoardAnimPhase::Clearing { .. }));
        let saved = dir.saved_city();
        assert_eq!(saved.stats.total_victories, 1);
        assert!(saved.seen_fury_tip);
        assert!(saved.endless_decree.progress >= 1);
        let bounty = saved
            .daily_bounties
            .bounties
            .iter()
            .find(|b| b.kind == wyrdstone_core::DailyBountyKind::TriggerFury)
            .expect("the bounty");
        assert_eq!(bounty.progress, 1);

        let mut counted = FiredCount::default();
        play_counting(&mut app, &mut counted, |_| {});
        assert!(counted.total > 0, "the Fury must fire a booster");
        // One for the Fury itself, then one for each booster it fired.
        let expected = 1 + counted.total;
        assert_decree_total(&app, expected);
        assert_eq!(saved.endless_decree.progress, expected);
    }

    /// Skips the celebration of a won board, which records it.
    fn finish_celebration(app: &mut App) {
        tick_until(app, |p| {
            matches!(p, BoardAnimPhase::VictoryCelebration { .. })
        });
        app.world_mut()
            .resource_mut::<Match3InputState>()
            .skip_valhalla = true;
        step(app, TICK_SECS);
    }

    #[test]
    fn a_refused_restart_keeps_the_winning_turn() {
        let dir = SaveDir::new("refused_restart");
        let mut ctx = context(&dir);
        ctx.start_expedition().expect("expedition starts");
        one_move_from_victory(&mut ctx);
        let swap = hint_swap(&ctx);
        let mut app = scene_app(ctx, swap);
        tick_until(&mut app, |p| matches!(p, BoardAnimPhase::Clearing { .. }));

        let mut ctx = app.world_mut().resource_mut::<GameContext>();
        assert!(ctx.restart_board().is_err());
        assert!(ctx.has_running_turn());
        assert_eq!(dir.saved_city().stats.total_victories, 1);
        finish_celebration(&mut app);

        assert_eq!(live(&app).city.stats.total_victories, 1);
        assert_eq!(dir.saved_city().stats.total_victories, 1);
    }

    #[test]
    fn a_middle_gauntlet_stage_won_by_a_turn_is_paid_once() {
        let dir = SaveDir::new("gauntlet_turn");
        let mut ctx = context(&dir);
        ctx.city.glory = wyrdstone_core::GAUNTLET_UNLOCK_GLORY;
        ctx.start_gauntlet().expect("gauntlet starts");
        one_move_from_victory(&mut ctx);
        let paid = ctx.city.glory + wyrdstone_core::GAUNTLET_STAGE_PARTIAL_GLORY;
        let swap = hint_swap(&ctx);
        let mut app = scene_app(ctx, swap);
        tick_until(&mut app, |p| matches!(p, BoardAnimPhase::Clearing { .. }));
        let stage = |app: &App| live(app).active_gauntlet.as_ref().map(|r| r.stage_index);
        assert_eq!(dir.saved_city().glory, paid);
        assert_eq!(stage(&app), Some(0));

        finish_celebration(&mut app);

        assert_eq!(stage(&app), Some(1));
        app.world_mut().resource_mut::<GameContext>().persist();
        assert_eq!(dir.saved_city().glory, paid);
        assert_eq!(dir.saved_city().stats.best_gauntlet_stage, 1);
    }

    #[test]
    fn muting_and_waking_up_during_a_winning_cascade_keep_everything_once() {
        let dir = SaveDir::new("mute_wake");
        let other = SaveDir::new("mute_wake_copy");
        let mut ctx = context(&dir);
        let buildings: Vec<String> = ctx.data.buildings.iter().map(|b| b.id.clone()).collect();
        for id in buildings {
            ctx.city.building_tiers.insert(id, 1);
        }
        level_board(&mut ctx);
        one_point_goal(&mut ctx);
        let swap = hint_swap(&ctx);
        let mut app = scene_app(ctx, swap);
        tick_until(&mut app, |p| matches!(p, BoardAnimPhase::Falling { .. }));

        app.world_mut().resource_mut::<GameContext>().audio_muted = true;
        save_copy(&app, other.file());
        let without = other.saved_city().resources;
        let mut ctx = app.world_mut().resource_mut::<GameContext>();
        let now = ctx.wall_clock_seen_unix_secs;
        ctx.wall_clock_seen_unix_secs = now - AWAY_SECS;
        ctx.observe_wall_clock(now);
        let vault = ctx.pending_offline_vault.as_ref().expect("a vault").rewards;
        assert!(!vault.is_zero());
        ctx.persist();

        let mut expected = without;
        expected.add(&vault);
        let json = std::fs::read_to_string(dir.file()).expect("saved");
        let saved = SaveData::from_json(&json).expect("readable");
        assert!(saved.muted);
        assert_eq!(saved.city.stats.total_victories, 1);
        assert_eq!(saved.city.resources, expected);
    }
}
