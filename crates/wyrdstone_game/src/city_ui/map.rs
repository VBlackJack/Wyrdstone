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

//! Pins of the painted Fjord map: building and Yggdrasil sprites, name plates and harvest bubbles.

use super::{
    BuildingBuildAnim, BuildingBuildRing, CityAction, CityRightDrawerPanel, CityTooltipTarget,
    FjordBeaconGlow, FjordEmber, FjordMapBackdrop, FjordMapContainer, FjordSmokePuff,
    QuestBeaconPin, EMBER_RISE_PCT, FJORD_MAP_ASPECT, SMOKE_RISE_PCT,
};
use crate::fjord_art::{FjordTextures, MapSprite, CAMPAIGN_PIN_PCT};
use crate::state::{ActiveModal, GameContext};
use crate::theme::*;
use crate::vfx_art::VfxTextures;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::LineBreak;
use wyrdstone_core::{
    format_building_bonus, BuildingDef, PlayMode, ResourceBundle, WONDER_MAX_STAGE,
};

/// Base of the Yggdrasil sprite on the left headland, in map percentages.
const WONDER_MAP_X_PCT: f32 = 33.2;
const WONDER_MAP_Y_PCT: f32 = 40.0;

/// Plates pushed sideways, in map percentages, where a neighbour's art reaches under a base.
const PLATE_NUDGE_PCT: [(&str, f32); 2] = [("longship_dock", -4.4), ("watchtower", 3.5)];
/// Extra plate push on phones only, clear of the action column and of each other.
const PHONE_NUDGE_PCT: [(&str, f32); 3] = [
    ("watchtower", -5.0),
    ("meadery", -1.4),
    ("longship_dock", -0.8),
];
/// Space a pin keeps from the edges of the map.
const PIN_EDGE_PX: f32 = 4.0;
/// Smallest width of a pin's touch area.
const MIN_PIN_TOUCH_PX: f32 = 48.0;
/// How much wider than its building a name plate may be.
const PLATE_EXTRA_PX: f32 = 24.0;
/// Maps shorter than this (phone landscape) use the small plate metrics.
const COMPACT_MAP_HEIGHT_PX: f32 = 500.0;
const PLATE_PAD_X_PX: f32 = 4.0;
/// Phone plate widths of the two pins with little room: Yggdrasil, between the forge and
/// the great hall, and the watchtower, between the dock and the action column.
const PHONE_WONDER_PLATE_MAX_PX: f32 = 76.0;
const PHONE_WATCHTOWER_PLATE_MAX_PX: f32 = 56.0;
const PHONE_MEADERY_PLATE_MAX_PX: f32 = 90.0;
const PLATE_BORDER_PX: f32 = 1.0;
const PLATE_FONT_MAX_PX: f32 = 13.0;
const PLATE_FONT_MAX_COMPACT_PX: f32 = 11.0;
/// Below this size the full name gives way to the short one.
const PLATE_FONT_MIN_FULL_PX: f32 = 10.0;
const PLATE_FONT_MIN_PX: f32 = 8.0;
/// Average advance of the UI font, in em, used to size a name before it is laid out.
const GLYPH_ADVANCE_EM: f32 = 0.56;
const PIP_PX: f32 = 6.0;
const PIP_COMPACT_PX: f32 = 4.0;
const PIP_GAP_PX: f32 = 2.0;
const PLATE_GAP_PX: f32 = 4.0;

const BUBBLE_HIT_PX: f32 = 48.0;
const BUBBLE_PX: f32 = 38.0;
const BUBBLE_ICON_PX: f32 = 24.0;
/// How far the bubble rises above the top of its building.
const BUBBLE_RISE_PX: f32 = 24.0;
const BUBBLE_BOB_PX: f32 = 4.0;
/// Bottom of the top bar that lies over a short map.
const TOP_BAR_CLEAR_PX: f32 = 46.0;
const BUBBLE_BOB_SPEED: f32 = 3.0;

const RUIN_GLOW_ALPHA: f32 = 0.55;
const RUIN_GLOW_PULSE: f32 = 0.2;
const RUIN_GLOW_SPEED: f32 = 2.2;

const PLATE_BG: Color = Color::srgba(0.04, 0.07, 0.12, 0.80);
const DIMMED_TINT: Color = Color::srgb(0.74, 0.76, 0.82);
const PIP_EMPTY: Color = Color::srgba(0.55, 0.62, 0.74, 0.55);

/// Terrain anchor (bottom centre, map percentages) and size of a pin on the map.
#[derive(Component, Clone, Copy)]
pub struct MapBuildingPin {
    pub map_x_pct: f32,
    pub map_y_pct: f32,
    pub width_pct: f32,
    /// Sprite height over width.
    pub aspect: f32,
    /// Sideways offset of the name plate from the sprite centre.
    pub plate_nudge_pct: f32,
    /// Extra sideways push on a phone, where the action column lies over the map.
    pub phone_nudge_pct: f32,
    /// Widest the name plate may be on a phone, where a narrow gap calls for the short name.
    pub phone_plate_max_px: f32,
}

impl MapBuildingPin {
    fn plate_max_px(&self, box_w: f32, compact: bool) -> f32 {
        if compact {
            box_w.min(self.phone_plate_max_px)
        } else {
            box_w
        }
    }

    /// Sideways offset of the name plate from the centre of its building, in pixels.
    fn plate_shift_px(&self, map_w: f32, map_h: f32) -> f32 {
        let phone = if map_h < COMPACT_MAP_HEIGHT_PX {
            self.phone_nudge_pct
        } else {
            0.0
        };
        (self.plate_nudge_pct + phone) / 100.0 * map_w
    }
}

/// Marker on the sprite box of a pin; it is resized with the map.
#[derive(Component)]
pub struct MapBuildingStage;

/// Marks the pin button itself, which is only as wide as its sprite so that neighbouring
/// touch areas stay apart. The plate layer above keeps the wider box.
#[derive(Component)]
pub(super) struct PinFootprint;

impl PinLayout {
    /// Left edge and width of the pin button.
    fn footprint(&self) -> (f32, f32) {
        (
            self.left + (self.box_w - self.sprite_w) * 0.5,
            self.sprite_w,
        )
    }
}

#[derive(Component)]
pub(super) struct PinPlate {
    pin: MapBuildingPin,
}

#[derive(Component)]
pub(super) struct PinLabel {
    pin: MapBuildingPin,
    full: String,
    short: String,
    pips: u32,
}

/// Bobbing "tribute ready" bubble above a building.
#[derive(Component)]
pub struct HarvestBubble {
    phase: f32,
    pin: MapBuildingPin,
}

/// Soft pulse behind a ruin that can be restored now.
#[derive(Component)]
pub struct RuinGlow {
    phase: f32,
}

/// Pixel placement of a pin inside the map.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PinLayout {
    pub left: f32,
    pub top: f32,
    pub box_w: f32,
    pub sprite_w: f32,
    pub sprite_h: f32,
    /// Top of the harvest bubble, relative to the sprite.
    pub bubble_top: f32,
}

pub(crate) fn compute_pin_layout(pin: &MapBuildingPin, map_w: f32, map_h: f32) -> PinLayout {
    // Sprites follow the shorter side, so they never outgrow a map flatter than 16:9.
    let scale_w = map_w.min(map_h * FJORD_MAP_ASPECT);
    let sprite_w = (pin.width_pct / 100.0 * scale_w).max(MIN_PIN_TOUCH_PX);
    let sprite_h = sprite_w * pin.aspect;
    let box_w = sprite_w + PLATE_EXTRA_PX;
    let anchor_x = pin.map_x_pct / 100.0 * map_w;
    let anchor_y = pin.map_y_pct / 100.0 * map_h;
    let max_left = (map_w - box_w - PIN_EDGE_PX).max(PIN_EDGE_PX);
    let top = (anchor_y - sprite_h).max(PIN_EDGE_PX);
    // On a short map the top bar lies over the sky; bubbles stay below it.
    let bubble_top = if map_h < COMPACT_MAP_HEIGHT_PX {
        let circle_inset = (BUBBLE_HIT_PX - BUBBLE_PX) * 0.5;
        (TOP_BAR_CLEAR_PX - circle_inset + BUBBLE_BOB_PX - top).max(-BUBBLE_RISE_PX)
    } else {
        -BUBBLE_RISE_PX
    };
    PinLayout {
        bubble_top,
        left: (anchor_x - box_w * 0.5).clamp(PIN_EDGE_PX, max_left),
        top,
        box_w,
        sprite_w,
        sprite_h,
    }
}

fn plate_nudge_pct(building_id: &str) -> f32 {
    PLATE_NUDGE_PCT
        .iter()
        .find(|(id, _)| *id == building_id)
        .map_or(0.0, |(_, nudge)| *nudge)
}

fn phone_nudge_pct(building_id: &str) -> f32 {
    PHONE_NUDGE_PCT
        .iter()
        .find(|(id, _)| *id == building_id)
        .map_or(0.0, |(_, nudge)| *nudge)
}

fn phone_plate_max_px(building_id: &str) -> f32 {
    match building_id {
        "watchtower" => PHONE_WATCHTOWER_PLATE_MAX_PX,
        "meadery" => PHONE_MEADERY_PLATE_MAX_PX,
        _ => f32::INFINITY,
    }
}

/// Locale key of the short name a plate falls back to.
fn short_name_key(building_id: &str) -> &'static str {
    match building_id {
        "forge" => "building.forge.short_name",
        "longship_dock" => "building.longship_dock.short_name",
        "odin_shrine" => "building.odin_shrine.short_name",
        "meadery" => "building.meadery.short_name",
        "watchtower" => "building.watchtower.short_name",
        _ => "building.great_hall.short_name",
    }
}

fn pip_px(compact: bool) -> f32 {
    if compact {
        PIP_COMPACT_PX
    } else {
        PIP_PX
    }
}

/// Width taken on a plate by everything but the name.
fn plate_chrome_px(pips: u32, compact: bool) -> f32 {
    let pips_w = if pips == 0 {
        0.0
    } else {
        PLATE_GAP_PX + pips as f32 * pip_px(compact) + (pips - 1) as f32 * PIP_GAP_PX
    };
    pips_w + 2.0 * (PLATE_PAD_X_PX + PLATE_BORDER_PX)
}

/// Chooses the name variant and font size that keep a single-line plate within `max_w`.
/// Returns `(use_short, font_px)`.
pub(crate) fn fit_plate(
    full_chars: usize,
    short_chars: usize,
    pips: u32,
    max_w: f32,
    compact: bool,
) -> (bool, f32) {
    let max_font = if compact {
        PLATE_FONT_MAX_COMPACT_PX
    } else {
        PLATE_FONT_MAX_PX
    };
    let room = (max_w - plate_chrome_px(pips, compact)).max(0.0);
    let font_for = |chars: usize| room / (chars.max(1) as f32 * GLYPH_ADVANCE_EM);
    let full = font_for(full_chars);
    if full >= PLATE_FONT_MIN_FULL_PX {
        (false, full.min(max_font))
    } else {
        (
            true,
            font_for(short_chars).clamp(PLATE_FONT_MIN_PX, max_font),
        )
    }
}

impl PinLabel {
    fn fitted(&self, map_w: f32, map_h: f32) -> (&str, f32) {
        let layout = compute_pin_layout(&self.pin, map_w, map_h);
        let (use_short, font) = fit_plate(
            self.full.chars().count(),
            self.short.chars().count(),
            self.pips,
            self.pin
                .plate_max_px(layout.box_w, map_h < COMPACT_MAP_HEIGHT_PX),
            map_h < COMPACT_MAP_HEIGHT_PX,
        );
        (if use_short { &self.short } else { &self.full }, font)
    }
}

type PinQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static MapBuildingPin,
        &'static mut Node,
        &'static Children,
        Has<PinFootprint>,
    ),
    (
        Without<FjordMapContainer>,
        Without<FjordMapBackdrop>,
        Without<CityRightDrawerPanel>,
        Without<MapBuildingStage>,
        Without<PinPlate>,
    ),
>;

type StageQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<MapBuildingStage>,
        Without<FjordMapContainer>,
        Without<FjordMapBackdrop>,
        Without<CityRightDrawerPanel>,
        Without<PinPlate>,
    ),
>;

type PlateQuery<'w, 's> = Query<
    'w,
    's,
    (&'static PinPlate, &'static mut Node),
    (
        Without<FjordMapContainer>,
        Without<FjordMapBackdrop>,
        Without<CityRightDrawerPanel>,
        Without<MapBuildingStage>,
    ),
>;

type BubbleQuery<'w, 's> = Query<
    'w,
    's,
    (&'static HarvestBubble, &'static mut Node),
    (
        Without<MapBuildingPin>,
        Without<FjordMapContainer>,
        Without<FjordMapBackdrop>,
        Without<CityRightDrawerPanel>,
        Without<MapBuildingStage>,
        Without<PinPlate>,
    ),
>;

/// Every map node that follows the map size.
#[derive(SystemParam)]
pub struct PinNodes<'w, 's> {
    pins: PinQuery<'w, 's>,
    stages: StageQuery<'w, 's>,
    plates: PlateQuery<'w, 's>,
    labels: Query<'w, 's, (&'static PinLabel, &'static mut Text, &'static mut TextFont)>,
    bubbles: BubbleQuery<'w, 's>,
}

impl PinNodes<'_, '_> {
    pub(super) fn relayout(&mut self, map_w: f32, map_h: f32) {
        for (pin, mut node, children, is_button) in &mut self.pins {
            let layout = compute_pin_layout(pin, map_w, map_h);
            let (left, width) = if is_button {
                layout.footprint()
            } else {
                (layout.left, layout.box_w)
            };
            node.left = Val::Px(left);
            node.top = Val::Px(layout.top);
            node.width = Val::Px(width);
            let mut stages = self.stages.iter_many_mut(children);
            while let Some(mut stage) = stages.fetch_next() {
                stage.width = Val::Px(layout.sprite_w);
                stage.height = Val::Px(layout.sprite_h);
            }
        }
        for (plate, mut node) in &mut self.plates {
            let box_w = compute_pin_layout(&plate.pin, map_w, map_h).box_w;
            node.max_width = Val::Px(plate.pin.plate_max_px(box_w, map_h < COMPACT_MAP_HEIGHT_PX));
            node.left = Val::Px(plate.pin.plate_shift_px(map_w, map_h));
        }
        for (bubble, mut node) in &mut self.bubbles {
            node.top = Val::Px(compute_pin_layout(&bubble.pin, map_w, map_h).bubble_top);
        }
        for (label, mut text, mut font) in &mut self.labels {
            let (name, size) = label.fitted(map_w, map_h);
            if text.0 != name {
                text.0 = name.to_string();
            }
            font.font_size = size;
        }
    }
}

/// Bobs harvest bubbles and pulses restorable ruins. Runs after layout.
pub fn animate_map_pins(
    time: Res<Time>,
    ctx: Res<GameContext>,
    mut bubbles: Query<(&HarvestBubble, &mut Transform)>,
    mut glows: Query<(&RuinGlow, &mut ImageNode)>,
) {
    let t = time.elapsed_secs();
    if !ctx.reduced_motion {
        for (bubble, mut transform) in &mut bubbles {
            transform.translation.y += (t * BUBBLE_BOB_SPEED + bubble.phase).sin() * BUBBLE_BOB_PX;
        }
    }
    for (glow, mut image) in &mut glows {
        let wave = if ctx.reduced_motion {
            0.0
        } else {
            (t * RUIN_GLOW_SPEED + glow.phase).sin()
        };
        image.color = image
            .color
            .with_alpha(RUIN_GLOW_ALPHA + wave * RUIN_GLOW_PULSE);
    }
}

/// What a map spawn needs to know about the screen.
pub(super) struct MapView<'a> {
    pub ctx: &'a GameContext,
    pub art: &'a FjordTextures,
    pub vfx: &'a VfxTextures,
    pub map_w: f32,
    pub map_h: f32,
    pub now_secs: u64,
    pub quest_building: Option<&'a str>,
    pub just_built: Option<&'a str>,
}

/// Spawns every pin, farthest first so that nearer buildings are drawn over them. Name plates
/// and harvest bubbles follow in a second pass, so that no building ever covers them.
pub(super) fn spawn_map_pins(map: &mut ChildBuilder, view: &MapView) {
    let mut entries: Vec<(f32, Option<&BuildingDef>)> = view
        .ctx
        .data
        .buildings
        .iter()
        .map(|b| (b.map_y_pct, Some(b)))
        .collect();
    entries.push((WONDER_MAP_Y_PCT, None));
    entries.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The voyage gate stands on the headland, behind every building.
    let gate = spawn_voyage_pin(map, view);
    let mut overlays: Vec<PinOverlay> = entries
        .into_iter()
        .filter_map(|(_, entry)| match entry {
            Some(building) => spawn_building_pin(map, view, building),
            None => Some(spawn_wonder_pin(map, view)),
        })
        .collect();
    overlays.push(gate);
    for overlay in overlays {
        spawn_overlay(map, view, overlay);
    }
}

/// Everything of a pin that is drawn above all the sprites.
struct PinOverlay<'a> {
    anchor: MapBuildingPin,
    action: CityAction,
    tooltip: String,
    style: PlateStyle,
    harvest: Option<&'a BuildingDef>,
}

fn spawn_overlay(map: &mut ChildBuilder, view: &MapView, overlay: PinOverlay) {
    let PinOverlay {
        anchor,
        action,
        tooltip,
        style,
        harvest,
    } = overlay;
    let layout = compute_pin_layout(&anchor, view.map_w, view.map_h);
    map.spawn((anchor, pin_node(layout), PickingBehavior::IGNORE))
        .with_children(|cap| {
            cap.spawn((
                MapBuildingStage,
                stage_node(layout),
                PickingBehavior::IGNORE,
            ))
            .with_children(|stage| {
                if let Some(building) = harvest {
                    spawn_harvest_bubble(stage, view, anchor, building);
                }
            });
            spawn_plate(cap, view, anchor, layout, action, tooltip, style);
        });
}

struct PlateStyle {
    full: String,
    short: String,
    text_color: Color,
    border: Color,
    /// `(built tiers, max tiers, next tier affordable)`; `None` draws no pips.
    pips: Option<(u32, u32, bool)>,
    beacon: bool,
}

fn pin_node(layout: PinLayout) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(layout.left),
        top: Val::Px(layout.top),
        width: Val::Px(layout.box_w),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        ..default()
    }
}

fn button_node(layout: PinLayout) -> Node {
    let (left, width) = layout.footprint();
    Node {
        left: Val::Px(left),
        width: Val::Px(width),
        ..pin_node(layout)
    }
}

fn stage_node(layout: PinLayout) -> Node {
    Node {
        width: Val::Px(layout.sprite_w),
        height: Val::Px(layout.sprite_h),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::FlexEnd,
        ..default()
    }
}

fn fill_node() -> Node {
    Node {
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    }
}

/// Elliptical halo under or behind a sprite.
fn spawn_halo(stage: &mut ChildBuilder, vfx: &VfxTextures, color: Color, height_pct: f32) {
    stage.spawn((
        ImageNode::new(vfx.soft_orb.clone()).with_color(color),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Percent(-8.0),
            width: Val::Percent(108.0),
            height: Val::Percent(height_pct),
            ..default()
        },
        PickingBehavior::IGNORE,
    ));
}

fn spawn_plate(
    pin: &mut ChildBuilder,
    view: &MapView,
    anchor: MapBuildingPin,
    layout: PinLayout,
    action: CityAction,
    tooltip: String,
    style: PlateStyle,
) {
    let compact = view.map_h < COMPACT_MAP_HEIGHT_PX;
    let pips = style.pips.map_or(0, |(_, max, _)| max);
    let label = PinLabel {
        pin: anchor,
        full: style.full,
        short: style.short,
        pips,
    };
    let (name, font_size) = label.fitted(view.map_w, view.map_h);
    let name = name.to_string();
    let mut plate = pin.spawn((
        Button,
        action,
        CityTooltipTarget(tooltip),
        PinPlate { pin: anchor },
        Node {
            left: Val::Px(anchor.plate_shift_px(view.map_w, view.map_h)),
            max_width: Val::Px(anchor.plate_max_px(layout.box_w, compact)),
            align_items: AlignItems::Center,
            column_gap: Val::Px(PLATE_GAP_PX),
            padding: UiRect::axes(Val::Px(PLATE_PAD_X_PX), Val::Px(1.0)),
            border: UiRect::all(Val::Px(PLATE_BORDER_PX)),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(PLATE_BG),
        BorderColor(style.border),
        BorderRadius::all(Val::Px(RADIUS_SM)),
    ));
    if style.beacon {
        plate.insert(QuestBeaconPin);
    }
    plate.with_children(|plate| {
        plate.spawn((
            label,
            Text::new(name),
            TextFont {
                font_size,
                ..default()
            },
            TextColor(style.text_color),
            TextLayout::new_with_linebreak(LineBreak::NoWrap),
        ));
        let Some((built, max, upgradable)) = style.pips else {
            return;
        };
        plate
            .spawn(Node {
                column_gap: Val::Px(PIP_GAP_PX),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|row| {
                for idx in 0..max {
                    let color = if idx < built {
                        COLOR_ACCENT_GOLD
                    } else if idx == built && upgradable {
                        COLOR_ACCENT_GREEN_TEXT
                    } else {
                        PIP_EMPTY
                    };
                    row.spawn((
                        Node {
                            width: Val::Px(pip_px(compact)),
                            height: Val::Px(pip_px(compact)),
                            ..default()
                        },
                        BackgroundColor(color),
                        BorderRadius::all(Val::Percent(50.0)),
                    ));
                }
            });
    });
}

/// Icon of the resource a building yields the most.
fn harvest_icon(vfx: &VfxTextures, yields: ResourceBundle) -> Handle<Image> {
    [
        (yields.gold, &vfx.icon_gold),
        (yields.wood, &vfx.icon_wood),
        (yields.stone, &vfx.icon_stone),
        (yields.mead, &vfx.icon_mead),
    ]
    .into_iter()
    .rev()
    .max_by_key(|(amount, _)| *amount)
    .map_or_else(|| vfx.icon_gold.clone(), |(_, icon)| icon.clone())
}

fn spawn_harvest_bubble(
    stage: &mut ChildBuilder,
    view: &MapView,
    anchor: MapBuildingPin,
    b: &BuildingDef,
) {
    stage
        .spawn((
            Button,
            CityAction::CollectHarvest(b.id.clone()),
            CityTooltipTarget(view.ctx.data.i18n.t("city.harvest.ready").to_string()),
            HarvestBubble {
                phase: b.map_x_pct * 0.2,
                pin: anchor,
            },
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(compute_pin_layout(&anchor, view.map_w, view.map_h).bubble_top),
                left: Val::Percent(50.0),
                margin: UiRect::left(Val::Px(-BUBBLE_HIT_PX * 0.5)),
                width: Val::Px(BUBBLE_HIT_PX),
                height: Val::Px(BUBBLE_HIT_PX),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::NONE),
        ))
        .with_children(|hit| {
            hit.spawn((
                Node {
                    width: Val::Px(BUBBLE_PX),
                    height: Val::Px(BUBBLE_PX),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(PLATE_BG),
                BorderColor(COLOR_ACCENT_GOLD),
                BorderRadius::all(Val::Percent(50.0)),
                crate::ui_style::gold_glow_shadow(),
                PickingBehavior::IGNORE,
            ))
            .with_children(|circle| {
                circle.spawn((
                    ImageNode::new(harvest_icon(view.vfx, b.harvest_per_tier)),
                    Node {
                        width: Val::Px(BUBBLE_ICON_PX),
                        height: Val::Px(BUBBLE_ICON_PX),
                        ..default()
                    },
                    PickingBehavior::IGNORE,
                ));
            });
        });
}

const EMBERS_PER_BUILDING: usize = 3;
const PUFFS_PER_CHIMNEY: usize = 3;
const EMBER_PX: f32 = 4.0;
const PUFF_PX: f32 = 16.0;
const BEACON_W_PCT: f32 = 44.0;
const BEACON_H_PCT: f32 = 20.0;

/// Where the fires and chimneys are painted on a sprite, in percent of its width and height.
#[derive(Default)]
struct Hearth {
    chimneys: &'static [(f32, f32)],
    fires: &'static [(f32, f32)],
    beacon: Option<(f32, f32)>,
}

fn hearth(building_id: &str, tier: u32) -> Hearth {
    let smoke = |chimneys| Hearth {
        chimneys,
        ..Hearth::default()
    };
    let flames = |fires| Hearth {
        fires,
        ..Hearth::default()
    };
    let tower = |fires: &'static [(f32, f32)]| Hearth {
        fires,
        beacon: fires.first().copied(),
        ..Hearth::default()
    };
    match (building_id, tier) {
        ("forge", 1) => Hearth {
            chimneys: &[(63.0, 9.0)],
            fires: &[(77.0, 71.0)],
            beacon: None,
        },
        ("forge", 2) => Hearth {
            chimneys: &[(64.0, 8.5)],
            fires: &[(75.0, 70.0)],
            beacon: None,
        },
        ("forge", _) => Hearth {
            chimneys: &[(65.0, 7.5)],
            fires: &[(78.0, 70.0)],
            beacon: None,
        },
        ("meadery", 1) => smoke(&[(62.5, 19.0)]),
        ("meadery", 2) => smoke(&[(44.0, 18.0), (65.0, 14.0)]),
        ("meadery", _) => smoke(&[(40.0, 18.0), (58.0, 14.0)]),
        ("great_hall", 1) => flames(&[(11.0, 72.0)]),
        ("great_hall", 2) => flames(&[(6.0, 79.0), (29.0, 92.0)]),
        ("great_hall", _) => flames(&[(8.0, 84.0), (31.0, 91.0)]),
        ("watchtower", 1) => tower(&[(40.0, 35.0)]),
        ("watchtower", 2) => tower(&[(47.0, 31.0)]),
        ("watchtower", _) => tower(&[(45.0, 26.0)]),
        _ => Hearth::default(),
    }
}

/// A dot of `size` pixels centred on a point of the sprite.
fn dot_node(x_pct: f32, y_pct: f32, size: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(x_pct),
        top: Val::Percent(y_pct),
        margin: UiRect {
            left: Val::Px(-size * 0.5),
            top: Val::Px(-size * 0.5),
            ..default()
        },
        width: Val::Px(size),
        height: Val::Px(size),
        ..default()
    }
}

/// Ambient sparks, chimney smoke and beacon fire of a rebuilt building.
fn spawn_building_life(image: &mut ChildBuilder, vfx: &VfxTextures, b: &BuildingDef, tier: u32) {
    let hearth = hearth(&b.id, tier);
    for (k, &(x, y)) in (0..EMBERS_PER_BUILDING).zip(hearth.fires.iter().cycle()) {
        let start_y = y - k as f32 * EMBER_RISE_PCT / EMBERS_PER_BUILDING as f32;
        image.spawn((
            FjordEmber {
                source_y_pct: y,
                base_x_pct: x,
                base_y_pct: start_y,
                y_pct: start_y,
                phase: k as f32 * 2.1 + b.map_x_pct * 0.1,
            },
            ImageNode::new(vfx.soft_orb.clone()).with_color(Color::srgba(1.0, 0.78, 0.28, 0.85)),
            dot_node(x, start_y, EMBER_PX),
            PickingBehavior::IGNORE,
        ));
    }
    for (chimney, &(x, y)) in hearth.chimneys.iter().enumerate() {
        for s in 0..PUFFS_PER_CHIMNEY {
            let start_y = y - s as f32 * SMOKE_RISE_PCT / PUFFS_PER_CHIMNEY as f32;
            image.spawn((
                FjordSmokePuff {
                    source_y_pct: y,
                    base_y_pct: start_y,
                    y_pct: start_y,
                    phase: (chimney + s) as f32 * 2.1 + b.map_x_pct * 0.08,
                },
                ImageNode::new(vfx.soft_orb.clone())
                    .with_color(Color::srgba(0.84, 0.88, 0.94, 0.24)),
                dot_node(x, start_y, PUFF_PX),
                PickingBehavior::IGNORE,
            ));
        }
    }
    if let Some((x, y)) = hearth.beacon {
        image.spawn((
            FjordBeaconGlow {
                phase: b.map_y_pct * 0.1,
            },
            ImageNode::new(vfx.soft_orb.clone()).with_color(Color::srgba(1.0, 0.66, 0.20, 0.58)),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(x - BEACON_W_PCT * 0.5),
                top: Val::Percent(y - BEACON_H_PCT * 0.5),
                width: Val::Percent(BEACON_W_PCT),
                height: Val::Percent(BEACON_H_PCT),
                ..default()
            },
            PickingBehavior::IGNORE,
        ));
    }
}

fn spawn_sprite(
    stage: &mut ChildBuilder,
    sprite: &MapSprite,
    tint: Color,
    pop: bool,
    decorate: impl FnOnce(&mut ChildBuilder),
) {
    let mut image = stage.spawn((
        ImageNode {
            image: sprite.image.clone(),
            color: tint,
            ..default()
        },
        fill_node(),
    ));
    if pop {
        image.insert((
            BuildingBuildAnim {
                elapsed: 0.0,
                duration: 0.95,
            },
            Transform::from_scale(Vec3::splat(0.20)),
        ));
    }
    image.with_children(decorate);
}

fn spawn_build_rings(stage: &mut ChildBuilder, vfx: &VfxTextures) {
    for (duration, size_pct, color, start_scale) in [
        (1.05, 155.0, Color::srgba(1.0, 0.86, 0.34, 0.98), 0.30),
        (0.72, 125.0, Color::srgba(0.45, 0.94, 0.82, 0.85), 0.20),
    ] {
        stage.spawn((
            BuildingBuildRing {
                elapsed: 0.0,
                duration,
            },
            ImageNode::new(vfx.shockwave_ring.clone()).with_color(color),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(size_pct),
                height: Val::Percent(size_pct),
                ..default()
            },
            Transform::from_scale(Vec3::splat(start_scale)),
            PickingBehavior::IGNORE,
        ));
    }
}

fn building_tooltip(
    ctx: &GameContext,
    b: &BuildingDef,
    upgradable: bool,
    quest_target: bool,
) -> String {
    let i18n = &ctx.data.i18n;
    let tier = ctx.city.building_tier(&b.id);
    let name = i18n.t(&b.name_key).to_string();
    let mut tip = if !ctx.city.is_building_unlocked(b) {
        i18n.t_fmt("city.tooltip.building_locked", &[("name", name)])
    } else if tier == 0 {
        i18n.t_fmt("city.tooltip.building_ruined", &[("name", name)])
    } else {
        i18n.t_fmt(
            "city.tooltip.building",
            &[
                ("name", name),
                ("tier", tier.to_string()),
                ("bonus", format_building_bonus(i18n, b, &ctx.data.balance)),
            ],
        )
    };
    let mut extra = |text: &str| {
        tip.push_str(i18n.t("ui.separator.pipe"));
        tip.push_str(text);
    };
    if quest_target {
        extra(i18n.t("city.panel.quests.tag"));
    }
    if upgradable {
        extra(i18n.t("city.panel.building.status.ready"));
    }
    if ctx.city.building_mastery_stars(&b.id) >= wyrdstone_core::MAX_MASTERY_STARS {
        extra(i18n.t("city.pin.mastered_tag"));
    }
    tip
}

fn spawn_building_pin<'a>(
    map: &mut ChildBuilder,
    view: &MapView,
    b: &'a BuildingDef,
) -> Option<PinOverlay<'a>> {
    let ctx = view.ctx;
    let i18n = &ctx.data.i18n;
    let Some(art) = view.art.map_art(&b.id) else {
        warn!("No map art for building {}", b.id);
        return None;
    };
    let tier = ctx.city.building_tier(&b.id);
    let sprite = art.sprite(tier);
    let anchor = MapBuildingPin {
        map_x_pct: b.map_x_pct,
        map_y_pct: b.map_y_pct,
        width_pct: sprite.width_pct,
        aspect: sprite.aspect,
        plate_nudge_pct: plate_nudge_pct(&b.id),
        phone_nudge_pct: phone_nudge_pct(&b.id),
        phone_plate_max_px: phone_plate_max_px(&b.id),
    };
    let layout = compute_pin_layout(&anchor, view.map_w, view.map_h);
    let unlocked = ctx.city.is_building_unlocked(b);
    let selected = ctx.selected_building_id == b.id;
    let quest = view.quest_building == Some(b.id.as_str());
    let just_built = view.just_built == Some(b.id.as_str());
    let upgradable = unlocked
        && ctx
            .city
            .next_upgrade_cost(b)
            .is_some_and(|c| ctx.city.resources.can_afford(&c));
    let restorable = tier == 0 && upgradable;
    let tint = if !unlocked || (tier == 0 && !restorable) {
        DIMMED_TINT
    } else {
        Color::WHITE
    };

    let action = CityAction::SelectBuilding(b.id.clone());
    let tooltip = building_tooltip(ctx, b, upgradable, quest);
    map.spawn((
        anchor,
        Button,
        action.clone(),
        CityTooltipTarget(tooltip.clone()),
        PinFootprint,
        button_node(layout),
        BackgroundColor(Color::NONE),
    ))
    .with_children(|pin| {
        pin.spawn((MapBuildingStage, stage_node(layout)))
            .with_children(|stage| {
                let shadow = if selected || quest || just_built {
                    Color::srgba(0.98, 0.82, 0.30, 0.68)
                } else {
                    Color::srgba(0.02, 0.04, 0.08, 0.55)
                };
                spawn_halo(stage, view.vfx, shadow, 42.0);
                if restorable {
                    stage.spawn((
                        RuinGlow {
                            phase: b.map_x_pct * 0.1,
                        },
                        ImageNode::new(view.vfx.soft_orb.clone()).with_color(Color::srgba(
                            1.0,
                            0.82,
                            0.36,
                            RUIN_GLOW_ALPHA,
                        )),
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Percent(122.0),
                            height: Val::Percent(112.0),
                            ..default()
                        },
                        PickingBehavior::IGNORE,
                    ));
                }
                if just_built {
                    spawn_build_rings(stage, view.vfx);
                }
                spawn_sprite(stage, sprite, tint, just_built, |image| {
                    if tier > 0 {
                        spawn_building_life(image, view.vfx, b, tier);
                    }
                });
            });
    });

    Some(PinOverlay {
        anchor,
        action,
        tooltip,
        harvest: ctx
            .city
            .is_harvest_ready(&b.id, view.now_secs, &ctx.data.balance)
            .then_some(b),
        style: PlateStyle {
            full: i18n.t(&b.name_key).to_string(),
            short: i18n.t(short_name_key(&b.id)).to_string(),
            text_color: if selected || quest {
                COLOR_ACCENT_GOLD
            } else if unlocked {
                COLOR_TEXT_PRIMARY
            } else {
                COLOR_TEXT_MUTED
            },
            border: if selected {
                COLOR_ACCENT_GOLD
            } else if upgradable {
                COLOR_ACCENT_GREEN
            } else {
                Color::NONE
            },
            pips: Some((tier, b.max_tier, upgradable)),
            beacon: quest,
        },
    })
}

fn spawn_wonder_pin(map: &mut ChildBuilder, view: &MapView) -> PinOverlay<'static> {
    let ctx = view.ctx;
    let i18n = &ctx.data.i18n;
    let stage_no = ctx.city.wonder_stage;
    let unlocked = ctx.city.is_wonder_unlocked(&ctx.data.buildings);
    let affordable = unlocked
        && ctx
            .city
            .next_wonder_cost()
            .is_some_and(|c| ctx.city.resources.can_afford(&c));
    let sprite = view.art.wonder_tree(stage_no, WONDER_MAX_STAGE);
    let anchor = MapBuildingPin {
        map_x_pct: WONDER_MAP_X_PCT,
        map_y_pct: WONDER_MAP_Y_PCT,
        width_pct: sprite.width_pct,
        aspect: sprite.aspect,
        plate_nudge_pct: 0.0,
        phone_nudge_pct: 0.0,
        phone_plate_max_px: PHONE_WONDER_PLATE_MAX_PX,
    };
    let layout = compute_pin_layout(&anchor, view.map_w, view.map_h);
    let progress = [
        ("stage", stage_no.to_string()),
        ("max", WONDER_MAX_STAGE.to_string()),
    ];
    let (action, tip) = if unlocked {
        (
            CityAction::ToggleModal(ActiveModal::Wonder),
            i18n.t_fmt("city.wonder.tooltip", &progress),
        )
    } else {
        (
            CityAction::ShowWonderHint,
            i18n.t("city.wonder.locked").to_string(),
        )
    };

    map.spawn((
        anchor,
        Button,
        action.clone(),
        CityTooltipTarget(tip.clone()),
        PinFootprint,
        button_node(layout),
        BackgroundColor(Color::NONE),
    ))
    .with_children(|pin| {
        pin.spawn((MapBuildingStage, stage_node(layout)))
            .with_children(|stage| {
                if affordable {
                    spawn_halo(stage, view.vfx, Color::srgba(0.30, 0.95, 0.66, 0.55), 70.0);
                }
                let tint = if unlocked { Color::WHITE } else { DIMMED_TINT };
                spawn_sprite(stage, sprite, tint, false, |_| {});
            });
    });

    PinOverlay {
        anchor,
        action,
        tooltip: tip,
        harvest: None,
        style: PlateStyle {
            full: i18n.t_fmt("city.pin.wonder", &progress),
            short: i18n.t_fmt("city.pin.wonder_short", &progress),
            text_color: if unlocked {
                COLOR_ACCENT_GOLD
            } else {
                COLOR_TEXT_MUTED
            },
            border: if affordable {
                COLOR_ACCENT_GREEN
            } else {
                Color::NONE
            },
            pips: None,
            beacon: affordable,
        },
    }
}

fn voyage_anchor(sprite: &MapSprite) -> MapBuildingPin {
    let (map_x_pct, map_y_pct, _) = CAMPAIGN_PIN_PCT;
    MapBuildingPin {
        map_x_pct,
        map_y_pct,
        width_pct: sprite.width_pct,
        aspect: sprite.aspect,
        plate_nudge_pct: 0.0,
        phone_nudge_pct: 0.0,
        phone_plate_max_px: f32::INFINITY,
    }
}

/// The Bifrost gate, glowing while a stage or a star chest waits.
fn spawn_voyage_pin(map: &mut ChildBuilder, view: &MapView) -> PinOverlay<'static> {
    let ctx = view.ctx;
    let i18n = &ctx.data.i18n;
    let unlocked = ctx.city.is_mode_unlocked(PlayMode::Voyage);
    let waiting = unlocked
        && (ctx.city.voyage_next_stage(&ctx.data.voyage).is_some()
            || !ctx
                .city
                .claimable_voyage_chests(&ctx.data.voyage)
                .is_empty());
    let sprite = &view.art.bifrost_gate;
    let anchor = voyage_anchor(sprite);
    let layout = compute_pin_layout(&anchor, view.map_w, view.map_h);
    let (action, tip) = if unlocked {
        (CityAction::OpenVoyage, i18n.t("voyage.ui.pin_tooltip"))
    } else {
        (
            CityAction::ShowVoyageHint,
            i18n.t(PlayMode::Voyage.unlock_hint_key()),
        )
    };
    let tip = tip.to_string();
    map.spawn((
        anchor,
        Button,
        action.clone(),
        CityTooltipTarget(tip.clone()),
        pin_node(layout),
        BackgroundColor(Color::NONE),
    ))
    .with_children(|pin| {
        pin.spawn((MapBuildingStage, stage_node(layout)))
            .with_children(|stage| {
                if waiting {
                    spawn_halo(stage, view.vfx, Color::srgba(0.98, 0.84, 0.46, 0.62), 96.0);
                }
                let tint = if unlocked { Color::WHITE } else { DIMMED_TINT };
                spawn_sprite(stage, sprite, tint, false, |_| {});
            });
    });
    PinOverlay {
        anchor,
        action,
        tooltip: tip,
        harvest: None,
        style: PlateStyle {
            full: i18n.t("voyage.ui.pin").to_string(),
            short: i18n.t("voyage.ui.pin_short").to_string(),
            text_color: if unlocked {
                COLOR_ACCENT_GOLD
            } else {
                COLOR_TEXT_MUTED
            },
            border: if waiting {
                COLOR_ACCENT_GOLD
            } else {
                Color::NONE
            },
            pips: None,
            beacon: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city_ui::goal_card::{
        CARD_BORDER_PX, CARD_GAP_PX, CHIP_PAD_X_PX, DESKTOP_PADDING_PX, FACE_MIN_CARD_WIDTH_PX,
        PHONE_PADDING_PX, PORTRAIT_PADDING_PX, PORTRAIT_SIZE_PX, TITLE_GAP_PX,
    };
    use crate::city_ui::{
        compute_fjord_canvas_size, compute_portrait_map_top_px, desktop_dock_has_voyage,
        desktop_dock_max_px, landscape_quest_card_spot, DESKTOP_DOCK_BOTTOM_PX,
        DESKTOP_DOCK_EDGE_PX, DESKTOP_DOCK_HEIGHT_PX, PORTRAIT_TOP_BAR_ESTIMATE_PX,
    };
    use crate::city_ui::{phone_map_shift_px, quest_card_fits_bay};
    use crate::city_ui::{
        DOCK_BORDER_PX, DOCK_ROW_GAP_PX, PHONE_DOCK_EDGE_PX, PHONE_DOCK_PAD_PX,
        PHONE_DOCK_WIDTH_PX, QUEST_CARD_READABLE_WIDTH_PX,
    };
    use crate::fjord_art::init_fjord_textures;
    use crate::platform::HudLayoutMode;
    use crate::platform::SafeAreaInsets;
    use bevy::ecs::system::RunSystemOnce;
    use wyrdstone_core::EndlessDecreeKind;
    use wyrdstone_core::{GameDataBundle, Language};

    /// Window sizes the map is designed for, plus the smallest ones it must survive.
    const REVIEWED: [(f32, f32, bool); 7] = [
        (640.0, 360.0, false),
        (1280.0, 720.0, false),
        (1366.0, 768.0, false),
        (1360.0, 860.0, false),
        (1920.0, 1080.0, false),
        (412.0, 892.0, true),
        (844.0, 390.0, false),
    ];
    const ALSO_ANCHORED: [(f32, f32, bool); 4] = [
        (3440.0, 1440.0, false),
        (915.0, 412.0, false),
        (360.0, 640.0, true),
        (700.0, 900.0, true),
    ];
    /// Plate height over its font size, padding included.
    const PLATE_LINE: f32 = 1.2;
    const PLATE_PAD_Y: f32 = 4.0;
    const OPAQUE: u8 = 96;
    const SAMPLE_STEP_PX: f32 = 2.0;
    const PHONE_TOP_BAR_PX: f32 = 46.0;
    const FIT_EPSILON_PX: f32 = 0.01;

    #[derive(Debug, Clone, Copy)]
    struct Rect4 {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    }

    impl Rect4 {
        fn overlaps(&self, o: &Rect4) -> bool {
            self.x < o.x + o.w
                && o.x < self.x + self.w
                && self.y < o.y + o.h
                && o.y < self.y + self.h
        }
    }

    struct Placed {
        name: String,
        sprite: Rect4,
        plate: Rect4,
        /// The drawn circle of the harvest bubble; only built buildings have one.
        bubble: Option<Rect4>,
        image: Handle<Image>,
    }

    impl Placed {
        fn opaque_at(&self, images: &Assets<Image>, x: f32, y: f32) -> bool {
            let Some(image) = images.get(&self.image) else {
                return false;
            };
            let u = (x - self.sprite.x) / self.sprite.w;
            let v = (y - self.sprite.y) / self.sprite.h;
            if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                return false;
            }
            let px = (u * image.width() as f32) as usize;
            let py = (v * image.height() as f32) as usize;
            image.data[(py * image.width() as usize + px) * 4 + 3] >= OPAQUE
        }

        fn covered_by(&self, images: &Assets<Image>, area: &Rect4) -> bool {
            let mut y = area.y;
            while y < area.y + area.h {
                let mut x = area.x;
                while x < area.x + area.w {
                    if self.opaque_at(images, x, y) {
                        return true;
                    }
                    x += SAMPLE_STEP_PX;
                }
                y += SAMPLE_STEP_PX;
            }
            false
        }
    }

    fn art_world() -> World {
        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<Font>>();
        world
            .run_system_once(init_fjord_textures)
            .expect("art must load");
        world
    }

    fn place(
        name: String,
        anchor: MapBuildingPin,
        sprite: &MapSprite,
        label: (&str, &str, u32),
        map: (f32, f32),
    ) -> Placed {
        let layout = compute_pin_layout(&anchor, map.0, map.1);
        let compact = map.1 < COMPACT_MAP_HEIGHT_PX;
        let (full, short, pips) = label;
        let (use_short, font) = fit_plate(
            full.chars().count(),
            short.chars().count(),
            pips,
            anchor.plate_max_px(layout.box_w, compact),
            compact,
        );
        let chars = if use_short { short } else { full }.chars().count();
        let plate_w = chars as f32 * font * GLYPH_ADVANCE_EM + plate_chrome_px(pips, compact);
        let plate_max = anchor.plate_max_px(layout.box_w, compact);
        assert!(
            plate_w <= plate_max + FIT_EPSILON_PX,
            "{name} at map {map:?}: its name needs {plate_w} px of {plate_max}"
        );
        let center = layout.left + layout.box_w * 0.5;
        let base = layout.top + layout.sprite_h;
        Placed {
            name,
            sprite: Rect4 {
                x: center - layout.sprite_w * 0.5,
                y: layout.top,
                w: layout.sprite_w,
                h: layout.sprite_h,
            },
            plate: Rect4 {
                x: center + anchor.plate_shift_px(map.0, map.1) - plate_w * 0.5,
                y: base,
                w: plate_w,
                h: font * PLATE_LINE + PLATE_PAD_Y,
            },
            bubble: (pips > 0).then_some(Rect4 {
                x: center - BUBBLE_PX * 0.5,
                y: layout.top + layout.bubble_top + (BUBBLE_HIT_PX - BUBBLE_PX) * 0.5,
                w: BUBBLE_PX,
                h: BUBBLE_PX,
            }),
            image: sprite.image.clone(),
        }
    }

    fn village(world: &World, lang: Language, tier: u32, map: (f32, f32)) -> Vec<Placed> {
        let data = GameDataBundle::load_bundled(lang).expect("bundled data must parse");
        let art = world.resource::<FjordTextures>();
        let mut placed: Vec<Placed> = data
            .buildings
            .iter()
            .map(|b| {
                let sprite = art.map_art(&b.id).expect("art per building").sprite(tier);
                let anchor = MapBuildingPin {
                    map_x_pct: b.map_x_pct,
                    map_y_pct: b.map_y_pct,
                    width_pct: sprite.width_pct,
                    aspect: sprite.aspect,
                    plate_nudge_pct: plate_nudge_pct(&b.id),
                    phone_nudge_pct: phone_nudge_pct(&b.id),
                    phone_plate_max_px: phone_plate_max_px(&b.id),
                };
                let full = data.i18n.t(&b.name_key);
                let short = data.i18n.t(short_name_key(&b.id));
                place(b.id.clone(), anchor, sprite, (full, short, b.max_tier), map)
            })
            .collect();
        let stage = [0, 1, 5, WONDER_MAX_STAGE][tier as usize];
        let sprite = art.wonder_tree(stage, WONDER_MAX_STAGE);
        let anchor = MapBuildingPin {
            map_x_pct: WONDER_MAP_X_PCT,
            map_y_pct: WONDER_MAP_Y_PCT,
            width_pct: sprite.width_pct,
            aspect: sprite.aspect,
            plate_nudge_pct: 0.0,
            phone_nudge_pct: 0.0,
            phone_plate_max_px: PHONE_WONDER_PLATE_MAX_PX,
        };
        let progress = [
            ("stage", stage.to_string()),
            ("max", WONDER_MAX_STAGE.to_string()),
        ];
        let full = data.i18n.t_fmt("city.pin.wonder", &progress);
        let short = data.i18n.t_fmt("city.pin.wonder_short", &progress);
        placed.push(place(
            "wonder".to_string(),
            anchor,
            sprite,
            (&full, &short, 0),
            map,
        ));
        let gate = &art.bifrost_gate;
        placed.push(place(
            "voyage".to_string(),
            voyage_anchor(gate),
            gate,
            (
                data.i18n.t("voyage.ui.pin"),
                data.i18n.t("voyage.ui.pin_short"),
                0,
            ),
            map,
        ));
        placed
    }

    #[test]
    fn pins_stay_on_their_terrain_spot_and_inside_the_map() {
        let world = art_world();
        for &(win_w, win_h, portrait) in REVIEWED.iter().chain(&ALSO_ANCHORED) {
            let map = compute_fjord_canvas_size(win_w, win_h, portrait);
            let data = GameDataBundle::load_bundled(Language::En).expect("bundled data");
            for tier in 0..=3 {
                let placed = village(&world, Language::En, tier, map);
                for (pin, b) in placed.iter().zip(&data.buildings) {
                    let at = format!("{} tier {tier} at {win_w}x{win_h}", pin.name);
                    let center = pin.sprite.x + pin.sprite.w * 0.5;
                    let base = pin.sprite.y + pin.sprite.h;
                    assert!((center - b.map_x_pct / 100.0 * map.0).abs() <= 1.0, "{at}");
                    assert!((base - b.map_y_pct / 100.0 * map.1).abs() <= 1.0, "{at}");
                }
                for pin in &placed {
                    let at = format!("{} tier {tier} at {win_w}x{win_h}", pin.name);
                    assert!(
                        pin.sprite.x >= 0.0 && pin.sprite.x + pin.sprite.w <= map.0,
                        "{at}"
                    );
                    assert!(pin.sprite.y >= 0.0, "{at}");
                    assert!(pin.plate.y + pin.plate.h <= map.1, "{at}");
                    // A phone held sideways shows the top bar over the map.
                    if !portrait && map.1 < COMPACT_MAP_HEIGHT_PX {
                        assert!(pin.sprite.y >= PHONE_TOP_BAR_PX, "{at}: {}", pin.sprite.y);
                    }
                }
            }
        }
    }

    #[test]
    fn name_plates_never_cover_another_pin() {
        let world = art_world();
        let images = world.resource::<Assets<Image>>();
        let mut clashes = Vec::new();
        for &(win_w, win_h, portrait) in &REVIEWED {
            let map = compute_fjord_canvas_size(win_w, win_h, portrait);
            for lang in [Language::En, Language::Fr] {
                for tier in 0..=3 {
                    let placed = village(&world, lang, tier, map);
                    for a in &placed {
                        for b in placed.iter().filter(|b| b.name != a.name) {
                            if a.plate.overlaps(&b.plate) || b.covered_by(images, &a.plate) {
                                clashes.push(format!(
                                    "{win_w}x{win_h} tier {tier}: plate of {} over {}",
                                    a.name, b.name
                                ));
                            }
                        }
                    }
                }
            }
        }
        clashes.sort();
        clashes.dedup();
        assert!(clashes.is_empty(), "{clashes:#?}");
    }

    #[test]
    fn harvest_bubbles_stay_clear_of_plates_and_of_each_other() {
        let world = art_world();
        let mut clashes = Vec::new();
        for &(win_w, win_h, portrait) in &REVIEWED {
            let map = compute_fjord_canvas_size(win_w, win_h, portrait);
            for lang in [Language::En, Language::Fr] {
                for tier in 1..=3 {
                    let placed = village(&world, lang, tier, map);
                    for a in &placed {
                        let Some(bubble) = a.bubble else {
                            continue;
                        };
                        let at = format!("{} tier {tier} at {win_w}x{win_h}", a.name);
                        assert!(bubble.y >= 0.0, "{at}");
                        for b in &placed {
                            if bubble.overlaps(&b.plate) {
                                clashes.push(format!("{at}: over plate of {}", b.name));
                            }
                            let other = b.bubble.filter(|_| b.name != a.name);
                            if other.is_some_and(|o| bubble.overlaps(&o)) {
                                clashes.push(format!("{at}: over bubble of {}", b.name));
                            }
                        }
                    }
                }
            }
        }
        assert!(clashes.is_empty(), "{clashes:#?}");
    }

    const MIN_LANDSCAPE_MAP_WIDTH_PX: f32 = 1336.0;
    const MIN_LANDSCAPE_MAP_HEIGHT_PX: f32 = 500.0;
    const TOP_TIER: u32 = 3;

    /// Footprint of a pin: its sprite box and its name plate as drawn, longest of EN and FR.
    struct Footprint {
        name: String,
        rects: [Rect4; 2],
    }

    fn footprints(world: &World, tier: u32, map: (f32, f32)) -> Vec<Footprint> {
        village(world, Language::En, tier, map)
            .into_iter()
            .zip(village(world, Language::Fr, tier, map))
            .map(|(en, fr)| {
                let x = en.plate.x.min(fr.plate.x);
                let plate = Rect4 {
                    x,
                    y: en.plate.y,
                    w: (en.plate.x + en.plate.w).max(fr.plate.x + fr.plate.w) - x,
                    h: en.plate.h.max(fr.plate.h),
                };
                Footprint {
                    name: en.name,
                    rects: [en.sprite, plate],
                }
            })
            .collect()
    }

    /// Collects every pair of pins that touches, so a failure names them all.
    fn overlapping_pairs(pins: &[Footprint]) -> Vec<String> {
        let mut pairs = Vec::new();
        for (i, a) in pins.iter().enumerate() {
            for b in &pins[i + 1..] {
                if a.rects
                    .iter()
                    .any(|r| b.rects.iter().any(|other| r.overlaps(other)))
                {
                    pairs.push(format!("{} / {}", a.name, b.name));
                }
            }
        }
        pairs
    }

    fn assert_anchored(pins: &[Footprint], map: (f32, f32), at: &str) {
        let data = GameDataBundle::load_bundled(Language::En).expect("bundled data must parse");
        for (pin, b) in pins.iter().zip(&data.buildings) {
            let sprite = &pin.rects[0];
            let center = sprite.x + sprite.w * 0.5;
            let base = sprite.y + sprite.h;
            assert!(
                (center - b.map_x_pct / 100.0 * map.0).abs() <= 1.0,
                "{} drifted horizontally on {at}",
                b.id
            );
            assert!(
                (base - b.map_y_pct / 100.0 * map.1).abs() <= 1.0,
                "{} drifted vertically on {at}",
                b.id
            );
        }
    }

    fn assert_inside(pins: &[Footprint], map: (f32, f32), min_top: f32, at: &str) {
        for pin in pins {
            for area in &pin.rects {
                assert!(
                    area.x >= PIN_EDGE_PX && area.x + area.w <= map.0,
                    "{} leaves {at} horizontally",
                    pin.name
                );
                assert!(
                    area.y >= min_top && area.y + area.h <= map.1,
                    "{} leaves {at} vertically (top={}, bottom={})",
                    pin.name,
                    area.y,
                    area.y + area.h
                );
            }
        }
    }

    #[test]
    fn portrait_pins_never_overlap() {
        let world = art_world();
        for &(win_w, win_h) in &[
            (360.0_f32, 560.0_f32),
            (360.0, 640.0),
            (390.0, 844.0),
            (412.0, 915.0),
            (700.0, 900.0),
        ] {
            let map = compute_fjord_canvas_size(win_w, win_h, true);
            assert!(
                ((map.0 / map.1) - FJORD_MAP_ASPECT).abs() < 0.02,
                "portrait canvas at {win_w}x{win_h} must keep 16:9 ratio, got {map:?}"
            );
            let at = format!("portrait {win_w}x{win_h}");
            let placed = footprints(&world, TOP_TIER, map);
            assert_anchored(&placed, map, &at);
            assert_inside(&placed, map, PIN_EDGE_PX, &at);
            let pairs = overlapping_pairs(&placed);
            assert!(pairs.is_empty(), "{at}: {pairs:?}");
        }
    }

    #[test]
    fn landscape_tier3_pins_stay_within_map_and_separated() {
        let world = art_world();
        let map = (MIN_LANDSCAPE_MAP_WIDTH_PX, MIN_LANDSCAPE_MAP_HEIGHT_PX);
        let placed = footprints(&world, TOP_TIER, map);
        assert_inside(&placed, map, PIN_EDGE_PX, "landscape");
        let pairs = overlapping_pairs(&placed);
        assert!(pairs.is_empty(), "{pairs:?}");
    }

    #[test]
    fn landscape_buildings_keep_identical_relative_positions_across_resolutions() {
        for &(win_w, win_h, exp_w, exp_h) in &[
            (1280.0_f32, 720.0_f32, 1280.0_f32, 720.0_f32),
            (1920.0, 1080.0, 1920.0, 1080.0),
            (2560.0, 1440.0, 2560.0, 1440.0),
            (3440.0, 1440.0, 2560.0, 1440.0),
        ] {
            let (cw, ch) = compute_fjord_canvas_size(win_w, win_h, false);
            assert!((cw - exp_w).abs() < 0.5, "{cw} != {exp_w}");
            assert!((ch - exp_h).abs() < 0.5, "{ch} != {exp_h}");
        }

        let world = art_world();
        let base = compute_fjord_canvas_size(1920.0, 1080.0, false);
        let hd = compute_fjord_canvas_size(1280.0, 720.0, false);
        let uw = compute_fjord_canvas_size(3440.0, 1440.0, false);
        let at_size = |map| footprints(&world, TOP_TIER, map);
        let (on_base, on_hd, on_uw) = (at_size(base), at_size(hd), at_size(uw));
        for ((b, h), u) in on_base.iter().zip(&on_hd).zip(&on_uw) {
            let relative = |p: &Footprint, map: (f32, f32)| {
                [
                    (p.rects[0].x + p.rects[0].w * 0.5) / map.0,
                    (p.rects[0].y + p.rects[0].h) / map.1,
                    p.rects[0].w / map.0,
                ]
            };
            let expected = relative(b, base);
            for other in [relative(h, hd), relative(u, uw)] {
                for (a, o) in expected.iter().zip(other) {
                    assert!((a - o).abs() < 0.002, "{}: {a} != {o}", b.name);
                }
            }
        }
        assert_inside(&on_uw, uw, PIN_EDGE_PX, "ultrawide");
        let pairs = overlapping_pairs(&on_uw);
        assert!(pairs.is_empty(), "ultrawide: {pairs:?}");
    }

    #[test]
    fn wonder_pin_never_overlaps_buildings_or_hud() {
        let world = art_world();
        let portrait = compute_fjord_canvas_size(390.0, 844.0, true);
        for &(map, is_portrait) in &[
            (
                (MIN_LANDSCAPE_MAP_WIDTH_PX, MIN_LANDSCAPE_MAP_HEIGHT_PX),
                false,
            ),
            ((1280.0, 720.0), false),
            ((1920.0, 1080.0), false),
            ((2560.0, 1440.0), false),
            (portrait, true),
        ] {
            let at = format!("{map:?} (portrait={is_portrait})");
            let placed = footprints(&world, TOP_TIER, map);
            assert_inside(&placed, map, PIN_EDGE_PX, &at);
            let wonder = placed.last().expect("the wonder pin");
            if !is_portrait {
                // Keep top of Wonder clear of the top HUD bar strip.
                for rect in &wonder.rects {
                    assert!(
                        rect.y > 64.0,
                        "wonder top={} at {at} intrudes into HUD bar",
                        rect.y
                    );
                }
            }
            let pairs = overlapping_pairs(&placed);
            assert!(pairs.is_empty(), "{at}: {pairs:?}");
        }
    }

    #[test]
    fn phone_landscape_pins_and_wonder_never_overlap_or_clip() {
        let world = art_world();
        for &(win_w, win_h) in &[
            (640.0_f32, 360.0_f32),
            (667.0, 375.0),
            (844.0, 390.0),
            (915.0, 412.0),
        ] {
            let map = compute_fjord_canvas_size(win_w, win_h, false);
            let at = format!("PhoneLandscape {win_w}x{win_h}");
            let placed = footprints(&world, TOP_TIER, map);
            assert_inside(&placed, map, 48.0, &at);
            let pairs = overlapping_pairs(&placed);
            assert!(pairs.is_empty(), "{at}: {pairs:?}");
        }
    }

    #[test]
    fn fires_and_chimneys_sit_on_the_painted_sprite() {
        let world = art_world();
        let images = world.resource::<Assets<Image>>();
        let art = world.resource::<FjordTextures>();
        let data = GameDataBundle::load_bundled(Language::En).expect("bundled data must parse");
        for b in &data.buildings {
            for tier in 1..=TOP_TIER {
                let sprite = art.map_art(&b.id).expect("art per building").sprite(tier);
                let image = images.get(&sprite.image).expect("decoded sprite");
                let hearth = hearth(&b.id, tier);
                for &(x, y) in hearth.chimneys.iter().chain(hearth.fires) {
                    let px = (x / 100.0 * image.width() as f32) as usize;
                    let py = (y / 100.0 * image.height() as f32) as usize;
                    let alpha = image.data[(py * image.width() as usize + px) * 4 + 3];
                    assert!(alpha >= OPAQUE, "{} tier {tier} at ({x}, {y})", b.id);
                }
            }
        }
    }

    /// Button chrome around its label: padding and border.
    const BUTTON_PAD_PX: f32 = 24.0;
    /// Bar and counter under the text, with their margin.
    const CARD_PROGRESS_PX: f32 = 2.0 + FONT_SMALL * 1.2;
    const CHIP_PAD_PX: f32 = 2.0 * (CHIP_PAD_X_PX + 1.0);

    fn text_px(text: &str) -> f32 {
        text.chars().count() as f32 * FONT_SMALL * GLYPH_ADVANCE_EM
    }

    /// Height of the tallest card the data can produce, in either language.
    fn tallest_card_px(width: f32, mode: CardMode) -> f32 {
        let (pad_x, pad_y) = match mode {
            CardMode::Desktop => DESKTOP_PADDING_PX,
            CardMode::Phone => PHONE_PADDING_PX,
            CardMode::Portrait => PORTRAIT_PADDING_PX,
        };
        let portrait = match mode {
            CardMode::Desktop if width >= FACE_MIN_CARD_WIDTH_PX => PORTRAIT_SIZE_PX + CARD_GAP_PX,
            _ => 0.0,
        };
        let line = FONT_SMALL * PLATE_LINE;
        let lines = |text: &str, room: f32| (text_px(text) / room).ceil().max(1.0) * line;
        let mut tallest = MIN_TOUCH_TARGET_PX;
        for lang in [Language::En, Language::Fr] {
            let data = GameDataBundle::load_bundled(lang).expect("bundled data must parse");
            let i18n = &data.i18n;
            let button = ["claim", "open", "go", "play"]
                .iter()
                .map(|key| text_px(i18n.t(&format!("city.goal.{key}"))) + BUTTON_PAD_PX)
                .fold(MIN_TOUCH_TARGET_PX, f32::max);
            let room = width - 2.0 * (pad_x + CARD_BORDER_PX) - button - CARD_GAP_PX;
            let chip = text_px(&i18n.t_fmt(
                "city.goal.quest_chip",
                &[("cur", "99".to_string()), ("target", "99".to_string())],
            )) + CHIP_PAD_PX;

            // A goal with a speaker: a quest, or an endless decree.
            let mut told: Vec<(String, String)> = data
                .quests
                .iter()
                .map(|q| (i18n.t(&q.title_key).into(), i18n.t(&q.desc_key).into()))
                .collect();
            for index in 0..6 {
                let kind = EndlessDecreeKind::from_index(index);
                told.push((
                    i18n.t_fmt("city.decree.banner", &[("num", "999".to_string())]),
                    i18n.t_fmt(kind.desc_key(), &[("target", "9999".to_string())]),
                ));
            }
            for (title, detail) in &told {
                let room = room - portrait;
                // A landscape phone keeps the detail and drops the title.
                let head = match mode {
                    CardMode::Phone => 0.0,
                    _ => lines(title, room) + 1.0,
                };
                tallest = tallest.max(head + lines(detail, room) + 1.0 + CARD_PROGRESS_PX);
            }

            // A plain goal: a title, with the set-aside quest beside it on desktop.
            let mut plain: Vec<String> = [
                "tribute",
                "bounties",
                "feats",
                "collections",
                "daily",
                "wonder",
            ]
            .iter()
            .map(|key| i18n.t(&format!("city.goal.{key}")).to_string())
            .collect();
            for b in &data.buildings {
                let name = i18n.t(&b.name_key).to_string();
                plain.push(i18n.t_fmt("city.goal.upgrade", &[("building", name)]));
            }
            for boss in &data.bosses {
                let name = i18n.t(&boss.name_key).to_string();
                plain.push(i18n.t_fmt("city.goal.boss", &[("boss", name)]));
            }
            let title_room = match mode {
                CardMode::Portrait => room,
                CardMode::Phone => room,
                _ => room - chip - TITLE_GAP_PX,
            };
            let tag_line = match mode {
                CardMode::Phone => FONT_SMALL * PLATE_LINE + 2.0 + 1.0,
                _ => 0.0,
            };
            for title in &plain {
                let head = lines(title, title_room) + 1.0 + tag_line;
                tallest = tallest.max(head + CARD_PROGRESS_PX);
            }
        }
        tallest + 2.0 * (pad_y + CARD_BORDER_PX)
    }

    #[derive(Clone, Copy, PartialEq)]
    enum CardMode {
        Desktop,
        Phone,
        Portrait,
    }

    const PHONE_MAX_HEIGHT_PX: f32 = 500.0;
    /// The phone action column at its fullest: width, height and margin to the edges.
    /// Voyage, the realm ascension, Modes, Clan and Menu: on a phone the supplies stand in the
    /// left column.
    const DOCK_BUTTONS: usize = 5;
    const PHONE_ACTION_COLUMN_H_PX: f32 = DOCK_BUTTONS as f32 * MIN_TOUCH_TARGET_PX
        + (DOCK_BUTTONS - 1) as f32 * DOCK_ROW_GAP_PX
        + 2.0 * (PHONE_DOCK_PAD_PX + DOCK_BORDER_PX);
    const CARD_DOCK_CLEAR_PX: f32 = 4.0;

    /// Every 32 px of width of the landscape desktop windows, at the common heights.
    fn desktop_sweep() -> Vec<(f32, f32)> {
        let mut sizes = Vec::new();
        for win_h in [600.0_f32, 720.0, 768.0, 860.0, 1080.0] {
            for step in 0..=36 {
                let win_w = 760.0 + 32.0 * step as f32;
                let mode = HudLayoutMode::from_viewport(win_w, win_h);
                if !mode.is_mobile() && win_w <= 1920.0 {
                    sizes.push((win_w, win_h));
                }
            }
            sizes.push((1920.0, win_h));
        }
        sizes
    }

    #[test]
    fn quest_card_covers_no_pin() {
        let world = art_world();
        let images = world.resource::<Assets<Image>>();
        let mut clashes = Vec::new();
        let landscape = REVIEWED
            .iter()
            .filter(|size| !size.2)
            .map(|size| (size.0, size.1))
            .chain([(1600.0, 900.0), (780.0, 360.0)])
            // Where no bay is wide enough the card moves to the left edge, over the map.
            .chain(
                desktop_sweep()
                    .into_iter()
                    .filter(|&(w, h)| quest_card_fits_bay(w, h, SafeAreaInsets::default())),
            );
        for (win_w, win_h) in landscape {
            let is_phone = win_h < PHONE_MAX_HEIGHT_PX;
            let insets = [
                SafeAreaInsets::default(),
                SafeAreaInsets::for_android_viewport(win_w, win_h),
            ];
            // Only phones have insets.
            for safe in insets.into_iter().take(if is_phone { 2 } else { 1 }) {
                let map = compute_fjord_canvas_size(win_w, win_h, false);
                let data = GameDataBundle::load_bundled(Language::Fr).expect("bundled data");
                let dock_w = desktop_dock_max_px(win_w, win_h, &data, safe);
                let spot = landscape_quest_card_spot(win_w, win_h, is_phone, dock_w, safe);
                let (left, width) = (spot.left, spot.width);
                let mode = if is_phone {
                    CardMode::Phone
                } else {
                    CardMode::Desktop
                };
                let reach = tallest_card_px(width, mode) + spot.bottom + safe.bottom;
                // The map is centred in the window; the card hangs from the window's bottom.
                let card = Rect4 {
                    x: left - (win_w - map.0) * 0.5,
                    y: win_h - reach - (win_h - map.1) * 0.5,
                    w: width,
                    h: reach,
                };
                for lang in [Language::En, Language::Fr] {
                    for tier in 0..=TOP_TIER {
                        for pin in village(&world, lang, tier, map) {
                            if card.overlaps(&pin.plate)
                                || pin.covered_by(images, &card)
                                || pin.bubble.is_some_and(|b| card.overlaps(&b))
                            {
                                clashes.push(format!(
                                    "{win_w}x{win_h} inset {} tier {tier}: {} (card {reach})",
                                    safe.bottom, pin.name
                                ));
                            }
                        }
                    }
                }
            }
        }
        // In portrait the map scrolls sideways, so every plate can pass over the card.
        for &(win_w, win_h) in &[
            (360.0_f32, 780.0_f32),
            (360.0, 800.0),
            (390.0, 844.0),
            (412.0, 915.0),
        ] {
            for safe in [
                SafeAreaInsets::default(),
                SafeAreaInsets::for_android_viewport(win_w, win_h),
            ] {
                let map = compute_fjord_canvas_size(win_w, win_h, true);
                let map_top = compute_portrait_map_top_px(safe.top, PORTRAIT_TOP_BAR_ESTIMATE_PX);
                let card_w = win_w - 12.0;
                let card_top = win_h
                    - PORTRAIT_BOTTOM_NAV_HEIGHT_PX
                    - 10.0
                    - safe.bottom
                    - tallest_card_px(card_w, CardMode::Portrait);
                for lang in [Language::En, Language::Fr] {
                    for tier in 0..=TOP_TIER {
                        for pin in village(&world, lang, tier, map) {
                            let bottom = map_top + pin.plate.y + pin.plate.h;
                            if bottom > card_top {
                                clashes.push(format!(
                                    "{win_w}x{win_h} inset {} tier {tier}: {} plate {bottom} under card {card_top}",
                                    safe.bottom, pin.name
                                ));
                            }
                        }
                    }
                }
            }
        }
        clashes.dedup();
        assert!(clashes.is_empty(), "{clashes:#?}");
    }

    #[test]
    fn goal_card_never_touches_the_action_dock() {
        let world = art_world();
        let listed = [
            (1280.0_f32, 720.0_f32),
            (1360.0, 860.0),
            (1366.0, 768.0),
            (1600.0, 900.0),
            (1920.0, 1080.0),
            (2560.0, 1080.0),
        ];
        // The reviewed sizes all have room for the sixth button, the Voyage.
        for (win_w, win_h) in listed {
            assert!(
                desktop_dock_has_voyage(win_w, win_h, SafeAreaInsets::default()),
                "{win_w}x{win_h}"
            );
        }
        for lang in [Language::En, Language::Fr] {
            let data = GameDataBundle::load_bundled(lang).expect("bundled data must parse");
            // Android tablets held sideways, where the dock sits inside the right inset.
            let tablets = [
                (760.0, 600.0),
                (800.0, 600.0),
                (1060.0, 800.0),
                (1100.0, 800.0),
                (1200.0, 800.0),
            ];
            let windows = listed.into_iter().chain(tablets).chain(desktop_sweep());
            for (win_w, win_h, safe) in windows.flat_map(|(w, h)| {
                [
                    SafeAreaInsets::default(),
                    SafeAreaInsets::for_android_viewport(w, h),
                ]
                .map(|safe| (w, h, safe))
            }) {
                let at = format!("{win_w}x{win_h} inset {} {lang:?}", safe.right);
                let dock_w = desktop_dock_max_px(win_w, win_h, &data, safe);
                let spot = landscape_quest_card_spot(win_w, win_h, false, dock_w, safe);
                let dock = Rect4 {
                    x: win_w - safe.right - DESKTOP_DOCK_EDGE_PX - dock_w,
                    y: win_h - safe.bottom - DESKTOP_DOCK_BOTTOM_PX - DESKTOP_DOCK_HEIGHT_PX,
                    w: dock_w,
                    h: DESKTOP_DOCK_HEIGHT_PX,
                };
                let height = tallest_card_px(spot.width, CardMode::Desktop);
                let card = Rect4 {
                    x: spot.left,
                    y: win_h - safe.bottom - spot.bottom - height,
                    w: spot.width,
                    h: height,
                };
                let grown = Rect4 {
                    x: card.x - CARD_DOCK_CLEAR_PX,
                    y: card.y - CARD_DOCK_CLEAR_PX,
                    w: card.w + 2.0 * CARD_DOCK_CLEAR_PX,
                    h: card.h + 2.0 * CARD_DOCK_CLEAR_PX,
                };
                assert!(!grown.overlaps(&dock), "{at}: {card:?} {dock:?}");
                assert!(
                    card.x >= safe.left && card.x + card.w <= win_w - safe.right,
                    "{at}"
                );
                assert!(
                    card.w >= QUEST_CARD_READABLE_WIDTH_PX - FIT_EPSILON_PX,
                    "{at}: {}",
                    card.w
                );
            }
            // The dock keeps clear of the name plates above it.
            for (win_w, win_h) in listed {
                let none = SafeAreaInsets::default();
                let dock_w = desktop_dock_max_px(win_w, win_h, &data, none);
                let map = compute_fjord_canvas_size(win_w, win_h, false);
                let top = win_h - DESKTOP_DOCK_BOTTOM_PX - DESKTOP_DOCK_HEIGHT_PX;
                let dock = Rect4 {
                    x: win_w - DESKTOP_DOCK_EDGE_PX - dock_w - (win_w - map.0) * 0.5,
                    y: top - CARD_DOCK_CLEAR_PX - (win_h - map.1) * 0.5,
                    w: dock_w,
                    h: DESKTOP_DOCK_HEIGHT_PX,
                };
                for tier in 0..=TOP_TIER {
                    for pin in village(&world, lang, tier, map) {
                        assert!(
                            !pin.plate.overlaps(&dock),
                            "{win_w}x{win_h} {lang:?} tier {tier}: dock over {}",
                            pin.name
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn phone_dock_stays_below_the_top_bar() {
        // At its fullest, ascension included: the quest tap lives on the goal card.
        let height = PHONE_ACTION_COLUMN_H_PX;
        for &(win_w, win_h) in &[(640.0_f32, 360.0_f32), (780.0, 360.0)] {
            for safe in [
                SafeAreaInsets::default(),
                SafeAreaInsets::for_android_viewport(win_w, win_h),
            ] {
                let top = win_h - PHONE_DOCK_EDGE_PX - safe.bottom - height;
                assert!(
                    top >= TOP_BAR_CLEAR_PX + safe.top,
                    "dock top {top} at {win_w}x{win_h}, inset {}",
                    safe.bottom
                );
            }
        }
    }

    #[test]
    fn phone_action_column_covers_no_name_plate() {
        let world = art_world();
        let mut clashes = Vec::new();
        for &(win_w, win_h) in &[
            (640.0_f32, 360.0_f32),
            (667.0, 375.0),
            (844.0, 390.0),
            (915.0, 412.0),
        ] {
            let map = compute_fjord_canvas_size(win_w, win_h, false);
            for safe in [
                SafeAreaInsets::default(),
                SafeAreaInsets::for_android_viewport(win_w, win_h),
            ] {
                let map_left = (win_w - map.0) * 0.5 - phone_map_shift_px(win_w, map.0, safe.right);
                let right = win_w - PHONE_DOCK_EDGE_PX - safe.right - map_left;
                let bottom = win_h - PHONE_DOCK_EDGE_PX - safe.bottom - (win_h - map.1) * 0.5;
                let column = Rect4 {
                    x: right - PHONE_DOCK_WIDTH_PX,
                    y: bottom - PHONE_ACTION_COLUMN_H_PX,
                    w: PHONE_DOCK_WIDTH_PX,
                    h: PHONE_ACTION_COLUMN_H_PX,
                };
                for lang in [Language::En, Language::Fr] {
                    for tier in 0..=TOP_TIER {
                        for pin in village(&world, lang, tier, map) {
                            if column.overlaps(&pin.plate) {
                                let over = pin.plate.x + pin.plate.w - column.x;
                                clashes.push(format!(
                                    "{win_w}x{win_h} inset {} tier {tier} {lang:?}: {} by {over}",
                                    safe.right, pin.name
                                ));
                            }
                        }
                    }
                }
            }
        }
        clashes.dedup();
        assert!(clashes.is_empty(), "{clashes:#?}");
    }

    #[test]
    fn harvest_bubbles_stay_below_the_top_bar_on_phones() {
        let world = art_world();
        for &(win_w, win_h) in &[(640.0_f32, 360.0_f32), (844.0, 390.0), (915.0, 412.0)] {
            let map = compute_fjord_canvas_size(win_w, win_h, false);
            for pin in village(&world, Language::En, TOP_TIER, map) {
                if let Some(bubble) = pin.bubble {
                    assert!(
                        bubble.y >= TOP_BAR_CLEAR_PX,
                        "{} at {win_w}x{win_h}: {}",
                        pin.name,
                        bubble.y
                    );
                }
            }
        }
    }
}
