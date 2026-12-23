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

//! Interactive painted Fjord village map, building inspector drawer, passive harvests, and modals.

mod drawers;
mod goal_card;
mod inspector;
mod map;
pub(crate) mod modals;

pub use map::{animate_map_pins, MapBuildingPin, MapBuildingStage};

use crate::audio::{
    cycle_bgm_volume, cycle_sfx_volume, play_sfx, toggle_mute, BgmTrack, SfxKind, SoundBank,
};
use crate::fjord_art::FjordTextures;
use crate::platform::{HapticEvent, HapticKind, HudLayoutMode, SafeAreaInsets};
use crate::scroll::{PressArm, UiScrollMemory};
use crate::state::{
    now_unix_secs, today_day_index, ActiveModal, AppState, ChapterDialogue, GameContext,
};
use crate::theme::*;
use crate::ui_style::{
    display_font, modal_shadow, panel_shadow, sliced_panel_image, spawn_notice_toast,
    NoButtonScale, NOTICE_TOAST_DURATION_SECS,
};
use crate::vfx_art::VfxTextures;
use bevy::prelude::*;
use bevy::ui::FocusPolicy;
#[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode, WindowResized};
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
use bevy::window::{PrimaryWindow, WindowResized};
use wyrdstone_core::{
    ActiveTool, EndlessDecreeKind, EndlessMode, GameDataBundle, I18nCatalog, PatronGod, PlayMode,
    QuestCondition, RealmTheme,
};

const CELEBRATION_DURATION_SECS: f32 = 3.2;
const BACKUP_NOTICE_DURATION_SECS: f32 = 6.0;
const SNOWFLAKE_COUNT: usize = 22;
const HARVEST_POLL_SECS: f32 = 5.0;
const CITY_TOP_EDGE_LANDSCAPE_PX: f32 = 10.0;
const CITY_TOP_EDGE_PORTRAIT_PX: f32 = 6.0;
const CITY_DRAWER_TOP_GAP_PX: f32 = 8.0;
const MIN_CITY_TOP_BAR_HEIGHT_PX: f32 = 24.0;
/// Native aspect ratio of `assets/sprites/fjord_map.jpg` (1280x720 = 16:9).
/// Keeping the interactive Fjord map locked to this exact ratio guarantees identical
/// normalized building positions across every landscape resolution.
const FJORD_MAP_ASPECT: f32 = 1280.0 / 720.0;
const PORTRAIT_MAP_HUD_RESERVE_PX: f32 = 156.0;
/// Window height that is not available to the lowest map pins in portrait, with Android
/// insets: top bar 90 + 34 above the map, then plate 19, goal card 100, gap 10, bottom
/// bar 60 and gesture bar 20.
const PORTRAIT_CARD_CLEARANCE_PX: f32 = 333.0;
/// Base of the lowest pins (shrine, meadery) as a share of the map height.
const PORTRAIT_LOWEST_BASE: f32 = 0.88;
const PORTRAIT_MAP_MIN_HEIGHT_PX: f32 = 420.0;
const PORTRAIT_MAP_MAX_HEIGHT_PX: f32 = 560.0;
/// Height of the two-row portrait top bar, used until the first layout measures it.
const PORTRAIT_TOP_BAR_ESTIMATE_PX: f32 = 90.0;
const MAP_PAN_DEADZONE_PX: f32 = 6.0;
/// Width of the phone landscape action column, sized for the letterbox beside the map.
const PHONE_DOCK_WIDTH_PX: f32 = 70.0;
const PHONE_DOCK_EDGE_PX: f32 = 4.0;
const PHONE_DOCK_PAD_PX: f32 = 2.0;
const DOCK_ROW_GAP_PX: f32 = 4.0;
const DOCK_BORDER_PX: f32 = 1.0;
/// Height the desktop action dock keeps free below the drawer.
const DESKTOP_DOCK_RESERVE_PX: f32 = 60.0;
/// In landscape the quest card sits in the empty bay between the shrine and the meadery,
/// whose painted edges are these percentages of the map width.
const QUEST_CARD_LEFT_PCT: f32 = 31.0;
const QUEST_CARD_RIGHT_PCT: f32 = 73.5;
const QUEST_CARD_MAX_WIDTH_PX: f32 = 400.0;
const QUEST_CARD_MIN_WIDTH_PX: f32 = 180.0;
/// Right edge of Odin's Shrine at its largest, as a share of the map width.
const QUEST_CARD_MIN_LEFT_PCT: f32 = 28.5;
/// Narrowest the desktop card stays readable at; the action dock wraps its labels to keep it.
const QUEST_CARD_READABLE_WIDTH_PX: f32 = 300.0;
const QUEST_CARD_BOTTOM_PX: f32 = 14.0;
const PHONE_QUEST_CARD_BOTTOM_PX: f32 = 6.0;
/// Desktop action dock: margins, chrome and the widest a glyph of its labels gets, in em.
const DESKTOP_DOCK_EDGE_PX: f32 = 14.0;
const DESKTOP_DOCK_BOTTOM_PX: f32 = 6.0;
const DESKTOP_DOCK_PAD_PX: f32 = 2.0;
const DESKTOP_DOCK_GAP_PX: f32 = 6.0;
/// A wrapped label makes a button two lines tall.
const DESKTOP_DOCK_HEIGHT_PX: f32 = 56.0;
const DESKTOP_DOCK_GLYPH_EM: f32 = 0.52;
const HUB_BUTTON_CHROME_PX: f32 = 24.0;
/// Narrowest five buttons with two-line labels can get.
const DESKTOP_DOCK_MIN_WIDTH_PX: f32 = 424.0;
/// Room the sixth button, the Voyage, needs with its label wrapped.
const DESKTOP_DOCK_VOYAGE_MIN_PX: f32 = 96.0;
/// Free space kept between the goal card and the action dock.
const CARD_DOCK_GAP_PX: f32 = 8.0;
/// Widest the village banner gets, as a share of the window width.
const CITY_BANNER_MAX_WIDTH_VW: f32 = 86.0;
const THOUSAND: u32 = 1_000;
const COMPACT_FROM: u32 = 10_000;
const MILLION: u32 = 1_000_000;

#[derive(Component)]
pub struct CityRoot;

/// Marker on transient Fjord hub VFX nodes (flying harvest orbs) so exit cleanup clears them cleanly.
#[derive(Component)]
pub struct CityTransientVfx;

/// Quadratic-Bezier resource orb flying from a harvested building up to the top Fjord resource bar.
#[derive(Component)]
pub struct FjordHarvestOrb {
    pub start_px: Vec2,
    pub control_px: Vec2,
    pub target_px: Vec2,
    pub elapsed: f32,
    pub duration: f32,
}

/// Full-viewport dimmed cover copy of `fjord_map.jpg` behind the 16:9 interactive canvas
/// so ultrawide or tall windows never display harsh flat letterbox bars.
#[derive(Component)]
pub struct FjordMapBackdrop;

/// Computes exact `(width, height)` for the interactive `FjordMapContainer`.
/// Both landscape and portrait lock `fjord_map.jpg` to its native 16:9 ratio so every
/// building pin stays anchored directly on its painted terrain spot without distortion.
/// In portrait mode the 16:9 map expands horizontally past `win_w` and pans via touch drag.
pub(crate) fn compute_fjord_canvas_size(win_w: f32, win_h: f32, is_portrait: bool) -> (f32, f32) {
    if is_portrait {
        // The lowest name plates have to end above the goal card.
        let above_card = (win_h - PORTRAIT_CARD_CLEARANCE_PX) / PORTRAIT_LOWEST_BASE;
        let target_h = (win_h - PORTRAIT_MAP_HUD_RESERVE_PX)
            .min(above_card)
            .clamp(PORTRAIT_MAP_MIN_HEIGHT_PX, PORTRAIT_MAP_MAX_HEIGHT_PX)
            .min(win_h.max(1.0));
        let w = (target_h * FJORD_MAP_ASPECT).max(win_w.max(1.0));
        let h = (w / FJORD_MAP_ASPECT).max(1.0);
        return (w, h);
    }
    let w = win_w.min(win_h * FJORD_MAP_ASPECT).max(1.0);
    let h = (w / FJORD_MAP_ASPECT).max(1.0);
    (w, h)
}

/// How far a phone held sideways moves its map left, so that a side inset wider than the
/// letterbox does not push the action column onto the plates of the right-hand pins.
fn phone_map_shift_px(win_w: f32, map_w: f32, safe_right: f32) -> f32 {
    (safe_right - (win_w - map_w) * 0.5).max(0.0)
}

/// The longest label the Voyage button of the dock can show.
fn longest_voyage_label(data: &GameDataBundle) -> String {
    data.voyage
        .iter()
        .map(|realm| {
            let total = realm.stages.len().to_string();
            data.i18n.t_fmt(
                "voyage.ui.dock",
                &[
                    ("realm", data.i18n.t(&realm.name_key).to_string()),
                    ("n", total.clone()),
                    ("total", total),
                ],
            )
        })
        .chain([data.i18n.t("voyage.ui.dock_locked").to_string()])
        .max_by_key(|label| label.chars().count())
        .unwrap_or_default()
}

/// Width of the desktop dock with all its buttons on one line, two-digit badges included.
/// It errs on the wide side: the dock is capped to what is returned here.
fn desktop_dock_natural_px(data: &GameDataBundle, with_voyage: bool) -> f32 {
    let (i18n, balance) = (&data.i18n, &data.balance);
    let mut labels = vec![
        i18n.t_fmt("city.harvest.collect_all", &[("count", "99".to_string())]),
        i18n.t_fmt(
            "city.button.drink_mead",
            &[
                ("energy", balance.mead_refill_energy.to_string()),
                ("cost", balance.mead_refill_cost.to_string()),
            ],
        ),
        badged_label(i18n, "city.drawer.modes.button", 9),
        badged_label(i18n, "city.drawer.clan.button", 99),
        badged_label(i18n, "city.button.menu", 9),
    ];
    if with_voyage {
        labels.push(longest_voyage_label(data));
    }
    let buttons: f32 = labels
        .iter()
        .map(|label| {
            let text = label.chars().count() as f32 * FONT_SMALL * DESKTOP_DOCK_GLYPH_EM;
            (text + HUB_BUTTON_CHROME_PX).max(MIN_TOUCH_TARGET_PX)
        })
        .sum();
    buttons + (labels.len() - 1) as f32 * DESKTOP_DOCK_GAP_PX + 2.0 * DESKTOP_DOCK_PAD_PX + 2.0
}

/// Leftmost the landscape quest card may start: past Odin's Shrine.
fn quest_card_min_left(win_w: f32, win_h: f32) -> f32 {
    let (canvas_w, _) = compute_fjord_canvas_size(win_w, win_h, false);
    (win_w - canvas_w) * 0.5 + canvas_w * QUEST_CARD_MIN_LEFT_PCT / 100.0
}

/// Whether the card fits between Odin's Shrine and the dock; if not it goes to the left edge.
/// The dock sits inside the right inset.
fn quest_card_fits_bay(win_w: f32, win_h: f32, safe: SafeAreaInsets) -> bool {
    let beside = win_w
        - safe.right
        - DESKTOP_DOCK_EDGE_PX
        - CARD_DOCK_GAP_PX
        - quest_card_min_left(win_w, win_h)
        - DESKTOP_DOCK_MIN_WIDTH_PX;
    beside >= QUEST_CARD_READABLE_WIDTH_PX
}

/// Width the window leaves the desktop dock beside a readable goal card.
fn desktop_dock_room_px(win_w: f32, win_h: f32, safe: SafeAreaInsets) -> f32 {
    let card_left = if quest_card_fits_bay(win_w, win_h, safe) {
        quest_card_min_left(win_w, win_h)
    } else {
        DESKTOP_DOCK_EDGE_PX + safe.left
    };
    win_w
        - safe.right
        - DESKTOP_DOCK_EDGE_PX
        - CARD_DOCK_GAP_PX
        - card_left
        - QUEST_CARD_READABLE_WIDTH_PX
}

/// Whether the desktop dock carries the Voyage. Where it cannot, the map pin and the Modes
/// drawer still lead there.
fn desktop_dock_has_voyage(win_w: f32, win_h: f32, safe: SafeAreaInsets) -> bool {
    desktop_dock_room_px(win_w, win_h, safe)
        >= DESKTOP_DOCK_MIN_WIDTH_PX + DESKTOP_DOCK_VOYAGE_MIN_PX
}

/// Widest the desktop dock may be: narrower windows wrap its labels to make room for the card.
fn desktop_dock_max_px(win_w: f32, win_h: f32, data: &GameDataBundle, safe: SafeAreaInsets) -> f32 {
    let with_voyage = desktop_dock_has_voyage(win_w, win_h, safe);
    let min = DESKTOP_DOCK_MIN_WIDTH_PX
        + if with_voyage {
            DESKTOP_DOCK_VOYAGE_MIN_PX
        } else {
            0.0
        };
    desktop_dock_natural_px(data, with_voyage)
        .min(desktop_dock_room_px(win_w, win_h, safe))
        .max(min)
}

/// Where the landscape quest card goes, before the safe area.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CardSpot {
    pub left: f32,
    pub width: f32,
    pub bottom: f32,
}

/// `dock_w` is the desktop dock's widest; a phone has its dock in a column and ignores it.
fn landscape_quest_card_spot(
    win_w: f32,
    win_h: f32,
    is_phone: bool,
    dock_w: f32,
    safe: SafeAreaInsets,
) -> CardSpot {
    let (canvas_w, _) = compute_fjord_canvas_size(win_w, win_h, false);
    let preferred = (win_w - canvas_w) * 0.5 + canvas_w * QUEST_CARD_LEFT_PCT / 100.0;
    let bay = (canvas_w * (QUEST_CARD_RIGHT_PCT - QUEST_CARD_LEFT_PCT) / 100.0)
        .min(QUEST_CARD_MAX_WIDTH_PX);
    if is_phone {
        return CardSpot {
            left: preferred,
            width: bay.max(QUEST_CARD_MIN_WIDTH_PX),
            bottom: PHONE_QUEST_CARD_BOTTOM_PX,
        };
    }
    let right = win_w - safe.right - DESKTOP_DOCK_EDGE_PX - dock_w - CARD_DOCK_GAP_PX;
    if !quest_card_fits_bay(win_w, win_h, safe) {
        let left = DESKTOP_DOCK_EDGE_PX + safe.left;
        if right - left < QUEST_CARD_READABLE_WIDTH_PX {
            // Insets leave no room beside the dock: the card stands on it instead.
            return CardSpot {
                left,
                width: (win_w - safe.right - DESKTOP_DOCK_EDGE_PX - left)
                    .min(QUEST_CARD_MAX_WIDTH_PX),
                bottom: DESKTOP_DOCK_BOTTOM_PX + DESKTOP_DOCK_HEIGHT_PX + CARD_DOCK_GAP_PX,
            };
        }
        return CardSpot {
            left,
            width: (right - left).min(QUEST_CARD_MAX_WIDTH_PX),
            bottom: DESKTOP_DOCK_BOTTOM_PX,
        };
    }
    let min_left = quest_card_min_left(win_w, win_h);
    let width = (right - min_left).min(QUEST_CARD_MAX_WIDTH_PX);
    CardSpot {
        left: preferred.min(right - width).max(min_left),
        width,
        bottom: QUEST_CARD_BOTTOM_PX,
    }
}

/// Marks the desktop action dock so a window resize can cap it again.
#[derive(Component)]
pub struct DesktopActionDock;

/// Marks the slot of the Voyage button, which a narrow desktop window hides.
#[derive(Component)]
pub struct DockVoyageButton;

type VoyageSlotQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<DockVoyageButton>,
        Without<goal_card::GoalCard>,
        Without<goal_card::GoalCardFace>,
        Without<DesktopActionDock>,
    ),
>;

type CardFaceQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<goal_card::GoalCardFace>,
        Without<goal_card::GoalCard>,
        Without<DesktopActionDock>,
        Without<DockVoyageButton>,
    ),
>;

/// Where the landscape goal card goes in the window, safe area included.
fn placed_card_spot(
    window: Vec2,
    is_phone: bool,
    safe: SafeAreaInsets,
    data: &GameDataBundle,
) -> CardSpot {
    let dock_w = desktop_dock_max_px(window.x, window.y, data, safe);
    let spot = landscape_quest_card_spot(window.x, window.y, is_phone, dock_w, safe);
    // A phone card follows the map where an inset moves it.
    let shift = if is_phone {
        let (map_w, _) = compute_fjord_canvas_size(window.x, window.y, false);
        phone_map_shift_px(window.x, map_w, safe.right)
    } else {
        0.0
    };
    CardSpot {
        left: spot.left - shift,
        width: spot.width,
        bottom: spot.bottom + safe.bottom,
    }
}

/// Keeps the goal card and the dock apart while the window is resized.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system: the card, the dock and the parts that follow them"
)]
pub fn sync_card_and_dock(
    ctx: Res<GameContext>,
    layout_mode: Res<CityLayoutMode>,
    safe_area: Res<SafeAreaInsets>,
    mut last_size: Local<Vec2>,
    mut cards: Query<&mut Node, (With<goal_card::GoalCard>, Without<DesktopActionDock>)>,
    mut docks: Query<&mut Node, (With<DesktopActionDock>, Without<goal_card::GoalCard>)>,
    mut faces: CardFaceQuery,
    mut voyage_slots: VoyageSlotQuery,
) {
    let size = layout_mode.window_size;
    let hud_mode = layout_mode.hud_mode;
    // A portrait card hangs from both sides of the window and follows it by itself.
    if *last_size == size || hud_mode.is_portrait() {
        return;
    }
    *last_size = size;
    let safe = *safe_area;
    let is_phone = hud_mode.is_phone_landscape();
    if !is_phone {
        let dock_w = desktop_dock_max_px(size.x, size.y, &ctx.data, safe);
        for mut slot in &mut voyage_slots {
            slot.display = if desktop_dock_has_voyage(size.x, size.y, safe) {
                Display::Flex
            } else {
                Display::None
            };
        }
        for mut dock in &mut docks {
            dock.max_width = Val::Px(dock_w);
        }
    }
    let spot = placed_card_spot(size, is_phone, safe, &ctx.data);
    for mut card in &mut cards {
        card.left = Val::Px(spot.left);
        card.width = Val::Px(spot.width);
        card.bottom = Val::Px(spot.bottom);
    }
    for mut face in &mut faces {
        face.display = goal_card::face_display(spot.width);
    }
}

/// The portrait map starts right under the top bar.
fn compute_portrait_map_top_px(safe_top: f32, bar_h: f32) -> f32 {
    CITY_TOP_EDGE_PORTRAIT_PX + safe_top + bar_h
}

fn compute_portrait_pan_for_x_pct(canvas_w: f32, win_w: f32, focus_x_pct: f32) -> f32 {
    let max_pan = (canvas_w - win_w).max(0.0);
    ((focus_x_pct / 100.0) * canvas_w - win_w * 0.5).clamp(0.0, max_pan)
}

fn compute_backdrop_cover_size(win_w: f32, win_h: f32) -> (f32, f32) {
    let w = win_w.max(win_h * FJORD_MAP_ASPECT).max(1.0);
    let h = (w / FJORD_MAP_ASPECT).max(1.0);
    (w, h)
}

/// Marker on the Fjord map image container used to compute exact pixel anchor coordinates.
#[derive(Component)]
pub struct FjordMapContainer;

/// Horizontal scroll thumb displayed along the bottom of the Portrait 16:9 Fjord map.
#[derive(Component)]
pub struct PortraitPanThumb;

/// Marker on the building pin targeted by the active Saga quest so its border pulses gold.
#[derive(Component)]
pub struct QuestBeaconPin;

/// Animated Aurora Borealis ribbon drifting softly across the Fjord sky.
#[derive(Component)]
pub struct FjordAurora {
    pub base_left_pct: f32,
    pub phase: f32,
    pub base_alpha: f32,
}

/// Gentle falling snowflake drifting across the Fjord map.
#[derive(Component)]
pub struct FjordSnowflake {
    pub base_x_pct: f32,
    pub base_y_pct: f32,
    pub x_pct: f32,
    pub y_pct: f32,
    pub speed_y: f32,
    pub phase: f32,
}

/// How far a spark and a smoke puff rise, in percent of their building's height.
pub(super) const EMBER_RISE_PCT: f32 = 26.0;
pub(super) const SMOKE_RISE_PCT: f32 = 42.0;
const EMBER_SPEED_PCT: f32 = 14.0;
const EMBER_SWAY_PCT: f32 = 2.5;

/// Rising warm ember spark glowing on rebuilt (`tier > 0`) Fjord buildings.
#[derive(Component)]
pub struct FjordEmber {
    /// Height of the fire the spark rises from.
    pub source_y_pct: f32,
    pub base_x_pct: f32,
    pub base_y_pct: f32,
    pub y_pct: f32,
    pub phase: f32,
}

/// Gently rippling aurora reflection over the central Fjord bay water.
#[derive(Component)]
pub struct FjordWaterShimmer {
    pub base_left_pct: f32,
    pub phase: f32,
    pub base_alpha: f32,
}

/// Soft chimney smoke puff drifting above rebuilt Forge, Meadery, and Great Hall roofs.
#[derive(Component)]
pub struct FjordSmokePuff {
    /// Height of the chimney mouth.
    pub source_y_pct: f32,
    pub base_y_pct: f32,
    pub y_pct: f32,
    pub phase: f32,
}

/// Flickering signal fire beacon halo atop a rebuilt Watchtower.
#[derive(Component)]
pub struct FjordBeaconGlow {
    pub phase: f32,
}

/// Elastic rise-from-ground animation played on a building right after construction or upgrade.
#[derive(Component)]
pub struct BuildingBuildAnim {
    pub elapsed: f32,
    pub duration: f32,
}

/// Expanding golden celebration ring spawned over a newly built or upgraded Fjord building.
#[derive(Component)]
pub struct BuildingBuildRing {
    pub elapsed: f32,
    pub duration: f32,
}

/// Marker on the top bar's Endurance pill text so periodic energy regen & countdown update in-place.
#[derive(Component)]
pub struct CityEnergyText;

/// Marker on the building inspector's passive tribute countdown so it ticks in-place every second.
#[derive(Component)]
pub struct InspectorHarvestTimerText;

/// Localized hover tooltip text attached to Fjord interactive elements on desktop.
#[derive(Component)]
pub struct CityTooltipTarget(pub String);

/// Floating bottom-center tooltip container on desktop Fjord City.
#[derive(Component)]
pub struct FjordTooltipBar;

/// Text inside `FjordTooltipBar`, updated in-place on hover without rebuilding the hub.
#[derive(Component)]
pub struct FjordTooltipText;

/// Exclusive slide-out right drawer in the Fjord hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CityDrawer {
    #[default]
    None,
    Modes,
    Clan,
    Menu,
}

/// Active tab inside the building inspector drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum InspectorTab {
    #[default]
    Raid,
    Upgrade,
}

/// Width threshold in PhoneLandscape below which the top bar hides the title column to fit on one row.
const PHONE_LANDSCAPE_COMPACT_BAR_WIDTH_PX: f32 = 760.0;

/// Tracks City layout mode, displayed endurance, audio state, and periodic harvest readiness checks.
#[derive(Resource)]
pub struct CityLayoutMode {
    pub hud_mode: HudLayoutMode,
    pub is_portrait: bool,
    pub last_hide_landscape_title: bool,
    #[cfg(not(target_os = "android"))]
    pub last_fullscreen: bool,
    pub active_drawer: CityDrawer,
    pub inspector_open: bool,
    pub(super) inspector_tab: InspectorTab,
    pub last_displayed_energy: u32,
    pub last_ready_harvests: usize,
    pub last_muted: bool,
    pub harvest_poll_timer: Timer,
    pub ui_clock_timer: Timer,
    pub just_built_id: Option<String>,
    /// Last notice key rendered by the hub toast, used to detect changes and restart its timer.
    pub last_notice_key: Option<String>,
    /// Seconds left before the current notice toast is cleared.
    pub notice_secs_left: f32,
    pub pending_chapter_delay_secs: f32,
    pub last_map_size: Vec2,
    pub last_canvas_window_size: Vec2,
    pub last_top_bar_height: f32,
    /// Last measured portrait top bar height; unlike the field above it survives rebuilds.
    pub portrait_bar_height: f32,
    pub window_size: Vec2,
    pub pan_touch_id: Option<u64>,
    pub pan_last_x: f32,
    pub pan_dragging: bool,
    pub pan_mouse_last_x: Option<f32>,
    /// Button held down; lives here so a press left armed on exit cannot outlast the visit.
    press_arm: PressArm,
}

#[derive(Component)]
pub(crate) struct CityTopBarPanel;

#[derive(Component)]
pub(crate) struct CityRightDrawerPanel;

#[derive(Component, Clone)]
pub enum CityAction {
    SelectBuilding(String),
    /// Opens a building on its Upgrade tab.
    InspectUpgrade(String),
    CloseInspector,
    SelectInspectorTab(InspectorTab),
    SelectDifficulty(u8),
    CyclePatron,
    CycleAmulet,
    ShowWonderHint,
    OpenVoyage,
    ShowVoyageHint,
    ClaimLoginTribute,
    CollectHarvest(String),
    CollectAllHarvests,
    PlayBuildingLevel(String),
    PlayDailyTrial,
    StartExpedition,
    StartValhallaBlitz,
    /// Starts an endless board, or resumes the stored one.
    StartEndless(EndlessMode),
    StartWeeklyChallenge,
    StartTrial(String),
    StartGauntlet,
    PickExpeditionBoon(usize),
    ToggleExpeditionOath,
    EndExpedition,
    FightBoss(String),
    SelectPatron(PatronGod),
    UpgradePatronDevotion(PatronGod),
    ClaimAchievement(String),
    ClaimAllAchievements,
    UpgradeBuilding(String),
    UpgradeWonder,
    AscendRealm,
    DrinkMead,
    ClaimQuest(String),
    ClaimEndlessDecree,
    FocusActiveQuest,
    FocusFjordMap,
    FocusResourceSource(wyrdstone_core::ResourceKind),
    HuntCollectionSource(String),
    ClaimOfflineVault,
    ClaimBounty(usize),
    ClaimAllBounties,
    ClaimSkaldTier(u8),
    ClaimAllSkaldTiers,
    AdvanceSkaldCycle,
    ShowFlameInfo,
    ToggleDrawer(CityDrawer),
    ToggleModal(ActiveModal),
    CloseModal,
    ClaimCollection(String),
    ClaimAllCollections,
    CraftTool(ActiveTool),
    BrewWarDraught(wyrdstone_core::WarDraught),
    CraftOrEquipAmulet(String),
    EquipSecondaryAmulet(String),
    UpgradeAmulet(String),
    AdvanceTutorial,
    ToggleColorblind,
    ToggleFastAnim,
    ToggleReducedMotion,
    CycleBgmVolume,
    CycleSfxVolume,
    ExportBackup,
    ImportBackup,
    ToggleLanguage,
    ToggleAudio,
    #[cfg(not(target_os = "android"))]
    ToggleFullscreen,
    #[cfg(target_arch = "wasm32")]
    EnterFullscreen(crate::platform::FullscreenOrientation),
    BackToTitle,
}

/// Spawns the Fjord City hub UI.
#[allow(clippy::too_many_arguments)]
pub fn setup_city_ui(
    mut commands: Commands,
    mut ctx: ResMut<GameContext>,
    fjord_art: Res<FjordTextures>,
    vfx: Res<VfxTextures>,
    sound_bank: Res<SoundBank>,
    scroll_mem: Res<UiScrollMemory>,
    safe_area: Res<SafeAreaInsets>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    let (win_w, win_h, _is_fullscreen) = windows
        .get_single()
        .map(|w| {
            #[cfg(target_arch = "wasm32")]
            let fs = crate::platform::is_web_fullscreen();
            #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
            let fs = !matches!(w.mode, WindowMode::Windowed);
            #[cfg(target_os = "android")]
            let fs = true;
            (w.width(), w.height(), fs)
        })
        .unwrap_or((WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT, false));
    let hud_mode = HudLayoutMode::from_viewport(win_w, win_h);
    let is_portrait = hud_mode.is_portrait();
    let today = today_day_index();
    ctx.roll_daily_bounties(today);
    ctx.city
        .weekly_challenge
        .ensure_for_week(wyrdstone_core::weekly_challenge_week_index(today));
    if ctx.active_modal == ActiveModal::None {
        if ctx.pending_offline_vault.is_some() {
            ctx.active_modal = ActiveModal::WelcomeBack;
        } else if ctx.city.stats.total_victories >= 1
            && ctx.city.is_login_tribute_available(today_day_index())
        {
            ctx.active_modal = ActiveModal::LoginCalendar;
        } else if ctx.pending_dialogue.is_some() {
            ctx.active_modal = ActiveModal::ChapterDialogue;
        }
    }
    if ctx.active_modal == ActiveModal::None && !ctx.last_unlocked_modes.is_empty() {
        let modes = std::mem::take(&mut ctx.last_unlocked_modes);
        apply_mode_unlock_celebration(&mut ctx, &modes, 4.5);
    }
    let inspector_open = std::mem::take(&mut ctx.open_inspector_on_city_enter);
    let inspector_tab = if std::mem::take(&mut ctx.open_inspector_upgrade_tab) {
        InspectorTab::Upgrade
    } else {
        InspectorTab::Raid
    };
    let ready_harvests = count_ready_harvests(&ctx, now_unix_secs());
    commands.insert_resource(CityLayoutMode {
        hud_mode,
        is_portrait,
        last_hide_landscape_title: hud_mode.is_phone_landscape()
            && win_w < PHONE_LANDSCAPE_COMPACT_BAR_WIDTH_PX,
        #[cfg(not(target_os = "android"))]
        last_fullscreen: _is_fullscreen,
        active_drawer: CityDrawer::None,
        inspector_open,
        inspector_tab,
        last_displayed_energy: ctx.city.energy,
        last_ready_harvests: ready_harvests,
        last_muted: sound_bank.muted,
        harvest_poll_timer: Timer::from_seconds(HARVEST_POLL_SECS, TimerMode::Repeating),
        ui_clock_timer: Timer::from_seconds(1.0, TimerMode::Repeating),
        just_built_id: None,
        last_notice_key: ctx.status_notice_key.clone(),
        notice_secs_left: NOTICE_TOAST_DURATION_SECS,
        pending_chapter_delay_secs: 0.0,
        last_map_size: Vec2::ZERO,
        last_canvas_window_size: Vec2::new(win_w, win_h),
        last_top_bar_height: 0.0,
        portrait_bar_height: PORTRAIT_TOP_BAR_ESTIMATE_PX,
        window_size: Vec2::new(win_w, win_h),
        pan_touch_id: None,
        pan_last_x: 0.0,
        pan_dragging: false,
        pan_mouse_last_x: None,
        press_arm: PressArm::default(),
    });
    spawn_city_tree(
        &mut commands,
        &ctx,
        &fjord_art,
        &vfx,
        &sound_bank,
        &scroll_mem,
        hud_mode,
        #[cfg(not(target_os = "android"))]
        _is_fullscreen,
        win_w,
        win_h,
        *safe_area,
        PORTRAIT_TOP_BAR_ESTIMATE_PX,
        CityDrawer::None,
        inspector_open,
        inspector_tab,
        None,
    );
}

/// Cleans up the Fjord City UI on state exit.
pub fn cleanup_city_ui(
    mut commands: Commands,
    roots: Query<Entity, With<CityRoot>>,
    vfx_nodes: Query<Entity, With<CityTransientVfx>>,
) {
    for entity in &roots {
        commands.entity(entity).try_despawn_recursive();
    }
    for entity in &vfx_nodes {
        commands.entity(entity).try_despawn_recursive();
    }
    commands.remove_resource::<CityLayoutMode>();
}

pub(super) fn format_countdown(i18n: &I18nCatalog, secs: u64) -> String {
    let mins = secs / 60;
    let rem = secs % 60;
    if mins > 0 {
        i18n.t_fmt(
            "city.time.min_sec",
            &[("mins", mins.to_string()), ("secs", format!("{rem:02}"))],
        )
    } else {
        i18n.t_fmt("city.time.sec", &[("secs", rem.to_string())])
    }
}

/// Formats the "title - reward summary" line shown in claim celebrations.
fn celebration_claim_line(i18n: &I18nCatalog, title: String, summary: String) -> String {
    i18n.t_fmt(
        "city.celebration.claim_line",
        &[("title", title), ("summary", summary)],
    )
}

/// Announces newly unlocked play modes without overwriting an existing celebration banner.
fn apply_mode_unlock_celebration(ctx: &mut GameContext, modes: &[PlayMode], duration_secs: f32) {
    if modes.is_empty() {
        return;
    }
    let sep = ctx.data.i18n.t("ui.separator.comma");
    let names: Vec<String> = modes
        .iter()
        .map(|m| ctx.data.i18n.t(m.name_key()).to_string())
        .collect();
    let msg = ctx.data.i18n.t_fmt(
        "city.celebration.mode_unlocked",
        &[("modes", names.join(sep))],
    );
    ctx.celebration_message = Some(match ctx.celebration_message.take() {
        Some(existing) if !existing.is_empty() => {
            format!("{existing}{}{msg}", ctx.data.i18n.t("ui.separator.pipe"))
        }
        _ => msg,
    });
    ctx.celebration_timer_secs = ctx.celebration_timer_secs.max(duration_secs);
}

/// Formats one resource pill text ("Wood: 120") through the shared locale template.
fn resource_pill_text(i18n: &I18nCatalog, label_key: &str, amount: u32) -> String {
    i18n.t_fmt(
        "city.header.resource_pill",
        &[
            ("label", i18n.t(label_key).to_string()),
            ("amount", amount.to_string()),
        ],
    )
}

/// Shortens large amounts ("12.4k"), truncating so that an amount is never overstated.
pub(super) fn compact_number(i18n: &I18nCatalog, amount: u32) -> String {
    let (unit, key) = if amount >= MILLION {
        (MILLION, "ui.number.millions")
    } else if amount >= COMPACT_FROM {
        (THOUSAND, "ui.number.thousands")
    } else {
        return amount.to_string();
    };
    let tenths = amount / (unit / 10);
    let value = format!(
        "{}{}{}",
        tenths / 10,
        i18n.t("ui.number.decimal_separator"),
        tenths % 10
    );
    i18n.t_fmt(key, &[("value", value)])
}

fn format_energy_label(ctx: &GameContext, compact: bool) -> String {
    let i18n = &ctx.data.i18n;
    let max_energy = ctx.city.max_energy(&ctx.data.balance);
    if ctx.city.energy < max_energy {
        let speed_mult = 1.0
            + (ctx
                .city
                .compute_bonuses(&ctx.data.balance)
                .energy_regen_speed_pct as f32
                / 100.0);
        let rem_secs = (ctx.energy_regen_timer.remaining_secs() / speed_mult.max(0.1))
            .ceil()
            .max(1.0) as u64;
        i18n.t_fmt(
            if compact {
                "city.header.energy_regen_compact"
            } else {
                "city.header.energy_regen"
            },
            &[
                ("cur", ctx.city.energy.to_string()),
                ("max", max_energy.to_string()),
                ("time", format_countdown(i18n, rem_secs)),
            ],
        )
    } else {
        i18n.t_fmt(
            if compact {
                "city.header.energy_compact"
            } else {
                "city.header.energy_full"
            },
            &[
                ("cur", ctx.city.energy.to_string()),
                ("max", max_energy.to_string()),
            ],
        )
    }
}

fn count_ready_harvests(ctx: &GameContext, now: u64) -> usize {
    ctx.data
        .buildings
        .iter()
        .filter(|b| ctx.city.is_harvest_ready(&b.id, now, &ctx.data.balance))
        .count()
}

/// Formats the "X (N)" badge label when `count > 0`, falling back to the bare `base_key` label.
pub(super) fn badged_label(i18n: &I18nCatalog, base_key: &str, count: usize) -> String {
    if count > 0 {
        i18n.t_fmt(
            "city.button.label_with_count",
            &[
                ("label", i18n.t(base_key).to_string()),
                ("count", count.to_string()),
            ],
        )
    } else {
        i18n.t(base_key).to_string()
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_city_tree(
    commands: &mut Commands,
    ctx: &GameContext,
    fjord_art: &FjordTextures,
    vfx: &VfxTextures,
    sound_bank: &SoundBank,
    scroll_mem: &UiScrollMemory,
    hud_mode: HudLayoutMode,
    #[cfg(not(target_os = "android"))] is_fullscreen: bool,
    win_w: f32,
    win_h: f32,
    safe: SafeAreaInsets,
    portrait_bar_px: f32,
    active_drawer: CityDrawer,
    inspector_open: bool,
    inspector_tab: InspectorTab,
    just_built_id: Option<&str>,
) {
    let is_portrait = hud_mode.is_portrait();
    let is_phone_landscape = hud_mode.is_phone_landscape();
    let is_mobile = hud_mode.is_mobile();
    let i18n = &ctx.data.i18n;
    let max_energy = ctx.city.max_energy(&ctx.data.balance);
    let now = now_unix_secs();
    let (cover_w, cover_h) = compute_backdrop_cover_size(win_w, win_h);
    let (canvas_w, canvas_h) = compute_fjord_canvas_size(win_w, win_h, is_portrait);
    let ready_harvests = count_ready_harvests(ctx, now);
    let has_unlocked_modes = ctx.city.unlocked_mode_count() > 0;
    let daily_ready = ctx.city.is_mode_unlocked(PlayMode::DailyTrial)
        && ctx.city.is_daily_available(today_day_index());
    let claimable_feats = ctx.city.claimable_achievement_count(
        &ctx.data.achievements,
        &ctx.data.buildings,
        ctx.data.bosses.len(),
    );
    let claimable_cols = ctx.city.claimable_collection_count(&ctx.data.collections);
    let claimable_bounties = ctx.city.claimable_bounties_and_pass_count();
    let clan_badge = claimable_feats + claimable_cols + claimable_bounties;
    let tribute_ready = ctx.city.is_login_tribute_available(today_day_index());
    let right_panel_open = inspector_open || active_drawer != CityDrawer::None;
    // The first quest's card replaces the first step of the tutorial banner.
    let q1_active = ctx.tutorial_step == 0
        && ctx
            .city
            .active_quest(&ctx.data.quests)
            .is_some_and(|q| q.id == "q1");
    // The realm ascension is offered only while the hub is clean.
    let ascend_ready = ctx.active_modal == ActiveModal::None
        && !right_panel_open
        && ctx.celebration_message.is_none()
        && !(ctx.tutorial_step < 3 && !q1_active)
        && ctx.city.can_ascend_realm(&ctx.data.buildings);

    commands
        .spawn((
            CityRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(COLOR_BG_DEEP),
        ))
        .with_children(|viewport| {
            let map_tint = match ctx.city.realm_theme() {
                RealmTheme::Midgard => Color::WHITE,
                RealmTheme::Jotunheim => Color::srgba(0.88, 0.95, 1.04, 1.0),
                RealmTheme::Nidavellir => Color::srgba(1.04, 0.88, 0.80, 1.0),
                RealmTheme::Vanaheim => Color::srgba(0.90, 1.04, 0.90, 1.0),
                RealmTheme::Asgard => Color::srgba(1.00, 0.94, 1.06, 1.0),
            };
            // 0. Cover-scaled Fjord backdrop behind interactive map canvas (directly carries Portrait art without 16:9 stretch).
            viewport
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(0.0),
                        right: Val::Px(0.0),
                        bottom: Val::Px(0.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    ZIndex(0),
                    PickingBehavior::IGNORE,
                ))
                .with_children(|bg_wrap| {
                    let backdrop_tint = match ctx.city.realm_theme() {
                        RealmTheme::Midgard => Color::srgba(0.28, 0.34, 0.44, 1.0),
                        RealmTheme::Jotunheim => Color::srgba(0.20, 0.34, 0.50, 1.0),
                        RealmTheme::Nidavellir => Color::srgba(0.38, 0.24, 0.22, 1.0),
                        RealmTheme::Vanaheim => Color::srgba(0.20, 0.36, 0.28, 1.0),
                        RealmTheme::Asgard => Color::srgba(0.30, 0.26, 0.46, 1.0),
                    };
                    bg_wrap.spawn((
                        FjordMapBackdrop,
                        ImageNode::new(fjord_art.fjord_map.clone()).with_color(backdrop_tint),
                        Node {
                            width: Val::Px(cover_w),
                            height: Val::Px(cover_h),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        PickingBehavior::IGNORE,
                    ));
                });

            let selected_x_pct = ctx
                .data
                .building_by_id(&ctx.selected_building_id)
                .map(|b| b.map_x_pct)
                .unwrap_or(49.0);
            let max_pan_x = if is_portrait {
                (canvas_w - win_w).max(0.0)
            } else {
                0.0
            };
            let portrait_pan_x = scroll_mem
                .portrait_map_pan_x
                .unwrap_or_else(|| compute_portrait_pan_for_x_pct(canvas_w, win_w, selected_x_pct))
                .clamp(0.0, max_pan_x);
            let portrait_map_top = compute_portrait_map_top_px(safe.top, portrait_bar_px);

            // 1. Exact 16:9 Interactive Fjord Map Canvas (pins stay terrain-locked across every resolution).
            viewport
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(0.0),
                        right: Val::Px(0.0),
                        bottom: Val::Px(0.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    ZIndex(5),
                    PickingBehavior::IGNORE,
                ))
                .with_children(|stage| {
                    let map_node = if is_portrait {
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(-portrait_pan_x),
                            top: Val::Px(portrait_map_top),
                            width: Val::Px(canvas_w),
                            height: Val::Px(canvas_h),
                            flex_shrink: 0.0,
                            border: UiRect::vertical(Val::Px(1.5)),
                            overflow: Overflow::clip(),
                            ..default()
                        }
                    } else {
                        Node {
                            left: Val::Px(if hud_mode.is_phone_landscape() {
                                -phone_map_shift_px(win_w, canvas_w, safe.right)
                            } else {
                                0.0
                            }),
                            width: Val::Px(canvas_w),
                            height: Val::Px(canvas_h),
                            flex_shrink: 0.0,
                            border: UiRect::all(Val::Px(if is_mobile { 0.0 } else { 1.5 })),
                            overflow: Overflow::clip(),
                            ..default()
                        }
                    };
                    let mut map_cmd = stage.spawn((
                        FjordMapContainer,
                        Button,
                        NoButtonScale,
                        CityAction::CloseInspector,
                        ImageNode::new(fjord_art.fjord_map.clone()).with_color(map_tint),
                        map_node,
                        BorderColor(Color::srgba(0.93, 0.74, 0.29, 0.28)),
                        BorderRadius::all(Val::Px(if is_mobile { 0.0 } else { 10.0 })),
                        panel_shadow(),
                    ));
                    let _ = &mut map_cmd;
                    map_cmd.with_children(|map| {
                        // Animated Aurora Borealis ribbons glowing brighter with Clan Glory.
                        let aurora_intensity = (0.14 + (ctx.city.glory as f32 / 1200.0)).min(0.38);
                        let (aur0, aur1, aur2, wat0, wat1, wat2) = match ctx.city.realm_theme() {
                            RealmTheme::Midgard => (
                                Color::srgba(0.18, 0.92, 0.68, aurora_intensity),
                                Color::srgba(0.24, 0.72, 0.98, aurora_intensity * 0.85),
                                Color::srgba(0.62, 0.36, 0.94, aurora_intensity * 0.75),
                                Color::srgba(0.22, 0.90, 0.78, 0.24),
                                Color::srgba(0.32, 0.80, 0.98, 0.20),
                                Color::srgba(0.24, 0.92, 0.74, 0.18),
                            ),
                            RealmTheme::Jotunheim => (
                                Color::srgba(0.28, 0.92, 1.00, aurora_intensity),
                                Color::srgba(0.36, 0.68, 1.00, aurora_intensity * 0.85),
                                Color::srgba(0.64, 0.88, 1.00, aurora_intensity * 0.75),
                                Color::srgba(0.34, 0.90, 1.00, 0.24),
                                Color::srgba(0.42, 0.76, 1.00, 0.20),
                                Color::srgba(0.30, 0.94, 0.96, 0.18),
                            ),
                            RealmTheme::Nidavellir => (
                                Color::srgba(1.00, 0.56, 0.20, aurora_intensity),
                                Color::srgba(0.96, 0.34, 0.24, aurora_intensity * 0.85),
                                Color::srgba(1.00, 0.78, 0.28, aurora_intensity * 0.75),
                                Color::srgba(1.00, 0.58, 0.24, 0.24),
                                Color::srgba(0.96, 0.42, 0.22, 0.20),
                                Color::srgba(1.00, 0.72, 0.28, 0.18),
                            ),
                            RealmTheme::Vanaheim => (
                                Color::srgba(0.32, 0.94, 0.54, aurora_intensity),
                                Color::srgba(0.66, 0.96, 0.38, aurora_intensity * 0.85),
                                Color::srgba(0.98, 0.82, 0.34, aurora_intensity * 0.75),
                                Color::srgba(0.34, 0.92, 0.58, 0.24),
                                Color::srgba(0.60, 0.94, 0.46, 0.20),
                                Color::srgba(0.92, 0.82, 0.36, 0.18),
                            ),
                            RealmTheme::Asgard => (
                                Color::srgba(0.98, 0.82, 0.34, aurora_intensity),
                                Color::srgba(0.66, 0.46, 0.98, aurora_intensity * 0.85),
                                Color::srgba(0.36, 0.88, 1.00, aurora_intensity * 0.75),
                                Color::srgba(0.98, 0.84, 0.40, 0.24),
                                Color::srgba(0.68, 0.52, 0.98, 0.20),
                                Color::srgba(0.40, 0.90, 1.00, 0.18),
                            ),
                        };
                        let aurora_defs = [
                            (8.0, 2.0, 48.0, 14.0, aur0, 0.0),
                            (38.0, 5.0, 52.0, 12.0, aur1, 2.1),
                            (18.0, 8.0, 44.0, 10.0, aur2, 4.2),
                        ];
                        for (left_p, top_p, w_p, h_p, col, phase) in aurora_defs {
                            map.spawn((
                                FjordAurora {
                                    base_left_pct: left_p,
                                    phase,
                                    base_alpha: col.alpha(),
                                },
                                ImageNode::new(vfx.aurora_ribbon.clone()).with_color(col),
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: Val::Percent(left_p),
                                    top: Val::Percent(top_p),
                                    width: Val::Percent(w_p),
                                    height: Val::Percent(h_p + 4.0),
                                    ..default()
                                },
                                PickingBehavior::IGNORE,
                            ));
                        }

                        // Rippling aurora reflections across the central Fjord bay water.
                        let water_defs = [
                            (34.0, 31.0, 26.0, 12.0, wat0, 0.4),
                            (42.0, 37.0, 24.0, 11.0, wat1, 2.3),
                            (48.0, 44.0, 20.0, 9.0, wat2, 4.1),
                        ];
                        for (left_p, top_p, w_p, h_p, col, phase) in water_defs {
                            map.spawn((
                                FjordWaterShimmer {
                                    base_left_pct: left_p,
                                    phase,
                                    base_alpha: col.alpha(),
                                },
                                ImageNode::new(vfx.water_glint.clone()).with_color(col),
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: Val::Percent(left_p),
                                    top: Val::Percent(top_p),
                                    width: Val::Percent(w_p),
                                    height: Val::Percent(h_p),
                                    ..default()
                                },
                                PickingBehavior::IGNORE,
                            ));
                        }

                        for i in 0..SNOWFLAKE_COUNT {
                            let x_pct = ((i * 37 + 11) % 96) as f32 + 2.0;
                            let y_pct = ((i * 53 + 7) % 94) as f32 + 2.0;
                            let size = if i % 3 == 0 { 7.0 } else { 4.5 };
                            map.spawn((
                                FjordSnowflake {
                                    base_x_pct: x_pct,
                                    base_y_pct: y_pct,
                                    x_pct,
                                    y_pct,
                                    speed_y: 4.5 + (i % 5) as f32 * 1.4,
                                    phase: i as f32 * 0.9,
                                },
                                ImageNode::new(vfx.soft_orb.clone())
                                    .with_color(Color::srgba(0.92, 0.97, 1.0, 0.62)),
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: Val::Percent(x_pct),
                                    top: Val::Percent(y_pct),
                                    width: Val::Px(size),
                                    height: Val::Px(size),
                                    ..default()
                                },
                                PickingBehavior::IGNORE,
                            ));
                        }

                        let quest_target_bldg =
                            ctx.city.active_quest(&ctx.data.quests).and_then(|q| {
                                match &q.condition {
                                    QuestCondition::WinBuildingLevel { building_id, .. }
                                    | QuestCondition::ReachBuildingTier { building_id, .. } => {
                                        Some(building_id.as_str())
                                    }
                                    QuestCondition::WinSpecificLevel { level_id } => ctx
                                        .data
                                        .level_by_id(level_id)
                                        .map(|l| l.building_id.as_str()),
                                    QuestCondition::CraftAnyAmulet
                                    | QuestCondition::ClaimAnyCollection
                                    | QuestCondition::CompleteDailyTrials { .. }
                                    | QuestCondition::DefeatBosses { .. }
                                    | QuestCondition::ReachExpeditionWave { .. } => None,
                                }
                            });
                        map::spawn_map_pins(
                            map,
                            &map::MapView {
                                ctx,
                                art: fjord_art,
                                vfx,
                                map_w: canvas_w,
                                map_h: canvas_h,
                                now_secs: now,
                                quest_building: quest_target_bldg,
                                just_built: just_built_id,
                            },
                        );
                    });
                    if is_portrait && max_pan_x > 1.0 {
                        let thumb_w_pct = ((win_w / canvas_w) * 100.0).clamp(18.0, 92.0);
                        let thumb_left_pct =
                            (portrait_pan_x / max_pan_x).clamp(0.0, 1.0) * (100.0 - thumb_w_pct);
                        stage
                            .spawn((
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: Val::Px(32.0 + safe.left),
                                    right: Val::Px(32.0 + safe.right),
                                    top: Val::Px(portrait_map_top + canvas_h - 8.0),
                                    height: Val::Px(4.0),
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.06, 0.09, 0.14, 0.78)),
                                BorderRadius::all(Val::Px(2.0)),
                                PickingBehavior::IGNORE,
                            ))
                            .with_children(|track| {
                                track.spawn((
                                    PortraitPanThumb,
                                    Node {
                                        position_type: PositionType::Absolute,
                                        left: Val::Percent(thumb_left_pct),
                                        top: Val::Px(0.0),
                                        width: Val::Percent(thumb_w_pct),
                                        height: Val::Percent(100.0),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgba(0.93, 0.74, 0.29, 0.85)),
                                    BorderRadius::all(Val::Px(2.0)),
                                    PickingBehavior::IGNORE,
                                ));
                            });
                    }
                });

            // 2. Slim Floating Top HUD Bar + Contextual Banners (pass-through column wrapper).
            let edge_x = if is_mobile { 6.0 } else { 14.0 };
            let edge_y = if is_portrait {
                CITY_TOP_EDGE_PORTRAIT_PX
            } else if is_phone_landscape {
                4.0
            } else {
                CITY_TOP_EDGE_LANDSCAPE_PX
            };
            viewport
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(edge_y + safe.top),
                        left: Val::Px(edge_x + safe.left),
                        right: Val::Px(edge_x + safe.right),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(if is_phone_landscape { 4.0 } else { 6.0 }),
                        ..default()
                    },
                    ZIndex(39),
                    PickingBehavior::IGNORE,
                ))
                .with_children(|top_col| {
                    top_col
                        .spawn((
                            CityTopBarPanel,
                            FocusPolicy::Block,
                            Interaction::default(),
                            sliced_panel_image(vfx),
                            Node {
                                width: Val::Percent(100.0),
                                flex_wrap: if is_portrait {
                                    FlexWrap::Wrap
                                } else {
                                    FlexWrap::NoWrap
                                },
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                padding: if is_phone_landscape {
                                    UiRect::axes(Val::Px(6.0), Val::Px(2.0))
                                } else if is_mobile {
                                    UiRect::axes(Val::Px(6.0), Val::Px(3.0))
                                } else {
                                    UiRect::axes(Val::Px(12.0), Val::Px(6.0))
                                },
                                row_gap: Val::Px(4.0),
                                column_gap: Val::Px(if is_phone_landscape { 6.0 } else { 10.0 }),
                                ..default()
                            },
                            panel_shadow(),
                        ))
                        .with_children(|bar| {
                            let narrow_phone =
                                is_phone_landscape && win_w < PHONE_LANDSCAPE_COMPACT_BAR_WIDTH_PX;
                            if !narrow_phone {
                                spawn_rank_block(bar, ctx, fjord_art, is_phone_landscape);
                            }
                            let settings = |bar: &mut ChildBuilder| {
                                spawn_compact_top_button(
                                    bar,
                                    i18n.t("city.panel.settings.button"),
                                    CityAction::ToggleModal(ActiveModal::Settings),
                                    COLOR_PANEL_CARD,
                                    COLOR_TEXT_PRIMARY,
                                    true,
                                    if is_phone_landscape {
                                        36.0
                                    } else {
                                        MIN_TOUCH_TARGET_PX
                                    },
                                );
                            };
                            // Portrait wraps the resources onto a second row below the rank.
                            if is_portrait {
                                settings(bar);
                                spawn_top_resources(bar, ctx, vfx, hud_mode);
                            } else {
                                spawn_top_resources(bar, ctx, vfx, hud_mode);
                                settings(bar);
                            }
                        });

                    // Guided 3-step Tutorial Banner
                    if ctx.tutorial_step < 3 && !q1_active {
                        let step_key = match ctx.tutorial_step {
                            0 => "tutorial.step0",
                            1 => "tutorial.step1",
                            _ => "tutorial.step2",
                        };
                        let btn_key = if ctx.tutorial_step < 2 {
                            "tutorial.next"
                        } else {
                            "tutorial.done"
                        };
                        top_col
                            .spawn((
                                FocusPolicy::Block,
                                Interaction::default(),
                                Node {
                                    width: Val::Percent(100.0),
                                    max_width: Val::Px(640.0),
                                    align_self: AlignSelf::Center,
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                                    column_gap: Val::Px(12.0),
                                    border: UiRect::all(Val::Px(2.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.10, 0.22, 0.34, 0.96)),
                                BorderColor(COLOR_ACCENT_TEAL),
                                BorderRadius::all(Val::Px(8.0)),
                            ))
                            .with_children(|tut| {
                                tut.spawn((
                                    Text::new(i18n.t(step_key)),
                                    TextFont {
                                        font_size: FONT_SMALL,
                                        ..default()
                                    },
                                    TextColor(COLOR_TEXT_PRIMARY),
                                ));
                                spawn_small_button_colored(
                                    tut,
                                    i18n.t(btn_key),
                                    CityAction::AdvanceTutorial,
                                    COLOR_ACCENT_GOLD,
                                    COLOR_TEXT_DARK,
                                    true,
                                );
                            });
                    }

                    // Celebration Banner
                    if ctx.active_modal == ActiveModal::None {
                        if let Some(msg) = &ctx.celebration_message {
                            top_col
                                .spawn((
                                    FocusPolicy::Block,
                                    Interaction::default(),
                                    Node {
                                        align_self: AlignSelf::Center,
                                        justify_content: JustifyContent::Center,
                                        max_width: Val::Vw(CITY_BANNER_MAX_WIDTH_VW),
                                        padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                                        border: UiRect::all(Val::Px(1.5)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgba(0.14, 0.42, 0.26, 0.95)),
                                    BorderColor(COLOR_ACCENT_GOLD),
                                    BorderRadius::all(Val::Px(8.0)),
                                ))
                                .with_children(|cel| {
                                    cel.spawn((
                                        Text::new(msg.clone()),
                                        TextFont {
                                            font_size: FONT_BODY,
                                            ..default()
                                        },
                                        TextColor(COLOR_TEXT_PRIMARY),
                                        TextLayout::new_with_justify(JustifyText::Center),
                                        Node {
                                            flex_shrink: 1.0,
                                            min_width: Val::Px(0.0),
                                            ..default()
                                        },
                                    ));
                                });
                        }
                    }

                    // 2b. Left strip: supplies, and the realm ascension when the hub is clean
                    // The landscape phone dock has no height left for the supplies: they
                    // stand in a column in the free left margin instead.
                    let phone_column = hud_mode.is_phone_landscape();
                    let supplies = (is_portrait || phone_column)
                        && (ready_harvests >= 2 || ctx.city.energy < max_energy);
                    // A third button would push this column down onto the forge's name, so
                    // a landscape phone offers the ascension in the action column.
                    let ascend_here = ascend_ready && !phone_column;
                    if supplies || ascend_here {
                        top_col
                            .spawn((
                                FocusPolicy::Block,
                                Interaction::default(),
                                Node {
                                    align_self: AlignSelf::FlexStart,
                                    flex_direction: if phone_column {
                                        FlexDirection::Column
                                    } else {
                                        FlexDirection::Row
                                    },
                                    flex_wrap: if phone_column {
                                        FlexWrap::NoWrap
                                    } else {
                                        FlexWrap::Wrap
                                    },
                                    column_gap: Val::Px(6.0),
                                    row_gap: Val::Px(4.0),
                                    max_width: if phone_column {
                                        Val::Px(PHONE_DOCK_WIDTH_PX)
                                    } else if is_mobile && !is_portrait {
                                        Val::Percent(94.0)
                                    } else {
                                        Val::Percent(100.0)
                                    },
                                    ..default()
                                },
                            ))
                            .with_children(|qrow| {
                                if supplies {
                                    spawn_supply_buttons(qrow, ctx, ready_harvests, hud_mode);
                                }
                                if ascend_here {
                                    spawn_ascend_button(qrow, i18n);
                                }
                            });
                    }
                });

            // 3. Next goal card
            if !(is_mobile && right_panel_open) {
                goal_card::spawn_goal_card(
                    viewport,
                    ctx,
                    fjord_art,
                    hud_mode,
                    safe,
                    (win_w, win_h),
                );
            }

            // 4. Unified Slide-Out Drawer (Modes / Clan / Burger Menu / Building Inspector)
            if right_panel_open {
                if is_mobile && ctx.active_modal == ActiveModal::None {
                    viewport.spawn((
                        Button,
                        NoButtonScale,
                        CityAction::FocusFjordMap,
                        FocusPolicy::Block,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(0.0),
                            top: Val::Px(0.0),
                            width: Val::Percent(100.0),
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.56)),
                        ZIndex(38),
                    ));
                }
                let drawer_node = if is_portrait {
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(6.0 + safe.left),
                        right: Val::Px(6.0 + safe.right),
                        bottom: Val::Px(PORTRAIT_BOTTOM_NAV_HEIGHT_PX + 10.0 + safe.bottom),
                        height: Val::Percent(74.0),
                        max_height: Val::Percent(76.0),
                        min_height: Val::Px(0.0),
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::SpaceBetween,
                        padding: UiRect::all(Val::Px(14.0)),
                        row_gap: Val::Px(8.0),
                        overflow: Overflow::clip(),
                        ..default()
                    }
                } else if is_phone_landscape {
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(48.0 + safe.top),
                        bottom: Val::Px(6.0 + safe.bottom),
                        right: Val::Px(PHONE_DOCK_WIDTH_PX + 12.0 + safe.right),
                        width: Val::Px(340.0),
                        max_width: Val::Percent(62.0),
                        min_height: Val::Px(0.0),
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::SpaceBetween,
                        padding: UiRect::all(Val::Px(10.0)),
                        row_gap: Val::Px(6.0),
                        overflow: Overflow::clip(),
                        ..default()
                    }
                } else {
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(82.0 + safe.top),
                        bottom: Val::Px(14.0 + DESKTOP_DOCK_RESERVE_PX + safe.bottom),
                        right: Val::Px(14.0 + safe.right),
                        width: Val::Px(390.0),
                        max_width: Val::Percent(92.0),
                        min_height: Val::Px(0.0),
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::SpaceBetween,
                        padding: UiRect::all(Val::Px(15.0)),
                        row_gap: Val::Px(8.0),
                        overflow: Overflow::clip(),
                        ..default()
                    }
                };
                viewport
                    .spawn((
                        CityRightDrawerPanel,
                        FocusPolicy::Block,
                        Interaction::default(),
                        sliced_panel_image(vfx),
                        drawer_node,
                        modal_shadow(),
                        ZIndex(40),
                    ))
                    .with_children(|drawer| match active_drawer {
                        CityDrawer::Modes => {
                            drawers::spawn_modes_drawer(
                                drawer,
                                ctx,
                                fjord_art,
                                scroll_mem.inspector_offset_y,
                            );
                        }
                        CityDrawer::Clan => {
                            drawers::spawn_clan_drawer(
                                drawer,
                                ctx,
                                fjord_art,
                                scroll_mem.inspector_offset_y,
                            );
                        }
                        CityDrawer::Menu => {
                            drawers::spawn_menu_drawer(
                                drawer,
                                ctx,
                                fjord_art,
                                sound_bank,
                                scroll_mem.inspector_offset_y,
                                #[cfg(not(target_os = "android"))]
                                is_fullscreen,
                            );
                        }
                        CityDrawer::None => {
                            if let Some(selected) =
                                ctx.data.building_by_id(&ctx.selected_building_id)
                            {
                                inspector::spawn_building_inspector(
                                    drawer,
                                    selected,
                                    ctx,
                                    fjord_art,
                                    scroll_mem.inspector_offset_y,
                                    is_mobile,
                                    inspector_tab,
                                );
                            }
                        }
                    });
            }

            // 4a. Landscape action dock (portrait has its bottom navigation instead).
            if !is_portrait {
                spawn_action_dock(
                    viewport,
                    ctx,
                    hud_mode,
                    safe,
                    DockState {
                        active_drawer,
                        ready_harvests,
                        ascend_ready,
                    },
                    (win_w, win_h),
                );
            }

            // 4b. Portrait Thumb-Zone Bottom Navigation Bar OR Desktop Hover Tooltip Bar
            if is_portrait {
                let modes_open = active_drawer == CityDrawer::Modes;
                let clan_open = active_drawer == CityDrawer::Clan;
                let menu_open = active_drawer == CityDrawer::Menu;
                let modes_badge = usize::from(daily_ready);
                let menu_badge = usize::from(tribute_ready);
                let active_quest = ctx.city.active_quest(&ctx.data.quests);
                let quest_ready = active_quest.is_some_and(|q| ctx.city.is_quest_ready(q))
                    || ctx.city.is_endless_decree_ready(&ctx.data.quests);
                let quest_action = if let Some(q) = active_quest {
                    if ctx.city.is_quest_ready(q) {
                        CityAction::ClaimQuest(q.id.clone())
                    } else {
                        CityAction::FocusActiveQuest
                    }
                } else if ctx.city.is_endless_decree_ready(&ctx.data.quests) {
                    CityAction::ClaimEndlessDecree
                } else {
                    CityAction::FocusActiveQuest
                };
                viewport
                    .spawn((
                        FocusPolicy::Block,
                        Interaction::default(),
                        sliced_panel_image(vfx),
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(6.0 + safe.left),
                            right: Val::Px(6.0 + safe.right),
                            bottom: Val::Px(4.0 + safe.bottom),
                            min_height: Val::Px(PORTRAIT_BOTTOM_NAV_HEIGHT_PX),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceAround,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(3.0),
                            padding: UiRect::axes(Val::Px(4.0), Val::Px(5.0)),
                            ..default()
                        },
                        panel_shadow(),
                        ZIndex(45),
                    ))
                    .with_children(|nav| {
                        let (label, action, bg, fg) = voyage_entry(ctx);
                        spawn_portrait_nav_button(nav, &label, action, bg, fg);
                        spawn_portrait_nav_button(
                            nav,
                            i18n.t("city.nav.fjord"),
                            CityAction::FocusFjordMap,
                            if !right_panel_open {
                                COLOR_ACCENT_TEAL
                            } else {
                                COLOR_PANEL_CARD
                            },
                            COLOR_TEXT_PRIMARY,
                        );
                        if has_unlocked_modes {
                            spawn_portrait_nav_button(
                                nav,
                                &badged_label(i18n, "city.drawer.modes.button", modes_badge),
                                CityAction::ToggleDrawer(CityDrawer::Modes),
                                if modes_open {
                                    COLOR_ACCENT_TEAL
                                } else if daily_ready {
                                    COLOR_ACCENT_GOLD
                                } else {
                                    COLOR_PANEL_CARD
                                },
                                if !modes_open && daily_ready {
                                    COLOR_TEXT_DARK
                                } else {
                                    COLOR_TEXT_PRIMARY
                                },
                            );
                        }
                        spawn_portrait_nav_button(
                            nav,
                            &badged_label(i18n, "city.drawer.clan.button", clan_badge),
                            CityAction::ToggleDrawer(CityDrawer::Clan),
                            if clan_open {
                                COLOR_ACCENT_TEAL
                            } else if clan_badge > 0 {
                                COLOR_ACCENT_GREEN
                            } else {
                                COLOR_PANEL_CARD
                            },
                            COLOR_TEXT_PRIMARY,
                        );
                        spawn_portrait_nav_button(
                            nav,
                            &badged_label(i18n, "city.nav.quest", usize::from(quest_ready)),
                            quest_action,
                            if quest_ready {
                                COLOR_ACCENT_GREEN
                            } else {
                                COLOR_PANEL_CARD
                            },
                            COLOR_TEXT_PRIMARY,
                        );
                        spawn_portrait_nav_button(
                            nav,
                            &badged_label(i18n, "city.button.menu", menu_badge),
                            CityAction::ToggleDrawer(CityDrawer::Menu),
                            if menu_open {
                                COLOR_ACCENT_TEAL
                            } else if tribute_ready {
                                COLOR_ACCENT_GOLD
                            } else {
                                COLOR_PANEL_CARD
                            },
                            if !menu_open && tribute_ready {
                                COLOR_TEXT_DARK
                            } else {
                                COLOR_TEXT_PRIMARY
                            },
                        );
                    });
            } else if !is_mobile {
                viewport
                    .spawn((
                        FjordTooltipBar,
                        Node {
                            display: Display::None,
                            position_type: PositionType::Absolute,
                            left: Val::Px(safe.left),
                            right: Val::Px(safe.right),
                            bottom: Val::Px(96.0 + safe.bottom),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        ZIndex(48),
                        PickingBehavior::IGNORE,
                    ))
                    .with_children(|row| {
                        row.spawn((
                            Node {
                                max_width: Val::Px(560.0),
                                padding: UiRect::axes(Val::Px(14.0), Val::Px(7.0)),
                                border: UiRect::all(Val::Px(1.5)),
                                ..default()
                            },
                            BackgroundColor(COLOR_PANEL_DARK),
                            BorderColor(COLOR_ACCENT_GOLD),
                            BorderRadius::all(Val::Px(RADIUS_MD)),
                            panel_shadow(),
                            PickingBehavior::IGNORE,
                        ))
                        .with_children(|card| {
                            card.spawn((
                                FjordTooltipText,
                                Text::new(""),
                                TextFont {
                                    font_size: FONT_SMALL,
                                    ..default()
                                },
                                TextColor(COLOR_TEXT_PRIMARY),
                                PickingBehavior::IGNORE,
                            ));
                        });
                    });
            }

            // 5. Exclusive Modal Overlay
            let m_scroll = scroll_mem.modal_offset_y;
            match ctx.active_modal {
                ActiveModal::None => {}
                ActiveModal::Amulets => modals::spawn_amulets_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::Collections => modals::spawn_collections_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::Shop => modals::spawn_tool_shop_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::Stats => modals::spawn_stats_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::Settings => modals::spawn_settings_modal(
                    viewport,
                    ctx,
                    fjord_art,
                    vfx,
                    sound_bank,
                    safe,
                    m_scroll,
                    is_mobile,
                    #[cfg(not(target_os = "android"))]
                    is_fullscreen,
                ),
                ActiveModal::Help => modals::spawn_help_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::Raids => modals::spawn_raids_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::Trials => modals::spawn_trials_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::Patrons => modals::spawn_patrons_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::Achievements => modals::spawn_achievements_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::ExpeditionBoons => modals::spawn_expedition_boons_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::LoginCalendar => modals::spawn_login_calendar_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::ChapterDialogue => modals::spawn_chapter_dialogue_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::WelcomeBack => modals::spawn_welcome_back_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::Bounties => modals::spawn_bounties_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::Wonder => modals::spawn_wonder_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
                ActiveModal::Ascension => modals::spawn_ascension_modal(
                    viewport, ctx, fjord_art, vfx, safe, m_scroll, is_mobile,
                ),
            }

            // 5. Hub-level notice toast (modals and the inspector render notices themselves).
            if ctx.active_modal == ActiveModal::None && !inspector_open {
                if let Some(notice_key) = &ctx.status_notice_key {
                    let toast_bottom = if is_portrait {
                        PORTRAIT_BOTTOM_NAV_HEIGHT_PX + 10.0 + safe.bottom
                    } else {
                        safe.bottom
                    };
                    spawn_notice_toast(viewport, i18n.t(notice_key), None, toast_bottom);
                }
            }
        });
}

/// Player rank and Clan Glory, the left end of the top bar.
fn spawn_rank_block(
    bar: &mut ChildBuilder,
    ctx: &GameContext,
    fjord_art: &FjordTextures,
    one_line: bool,
) {
    let i18n = &ctx.data.i18n;
    bar.spawn(Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::FlexStart,
        flex_shrink: 1.0,
        min_width: Val::Px(0.0),
        overflow: Overflow::clip(),
        ..default()
    })
    .with_children(|col| {
        col.spawn((
            Text::new(rank_label(ctx)),
            display_font(fjord_art, if one_line { FONT_SMALL } else { FONT_BODY }),
            TextColor(COLOR_ACCENT_GOLD),
        ));
        if !one_line {
            col.spawn((
                Text::new(i18n.t_fmt(
                    "city.header.mastery",
                    &[("glory", ctx.city.glory.to_string())],
                )),
                TextFont {
                    font_size: FONT_SMALL,
                    ..default()
                },
                TextColor(COLOR_TEXT_MUTED),
            ));
        }
    });
}

/// Clan rank name, with the legend level once earned.
pub(super) fn rank_label(ctx: &GameContext) -> String {
    let i18n = &ctx.data.i18n;
    let rank = ctx.city.clan_rank_with_balance(&ctx.data.balance);
    let legend = ctx.city.legend_level(&ctx.data.balance);
    if legend > 0 {
        i18n.t_fmt(
            "city.header.legend_rank",
            &[
                ("rank", i18n.t(rank.i18n_key()).to_string()),
                ("level", legend.to_string()),
            ],
        )
    } else {
        i18n.t(rank.i18n_key()).to_string()
    }
}

/// Resource and Endurance pills: icons with compact amounts, full wording in the tooltips.
fn spawn_top_resources(
    bar: &mut ChildBuilder,
    ctx: &GameContext,
    vfx: &VfxTextures,
    hud_mode: HudLayoutMode,
) {
    let i18n = &ctx.data.i18n;
    let res = ctx.city.resources;
    let is_mobile = hud_mode.is_mobile();
    let pill_h = if hud_mode.is_portrait() {
        36.0
    } else if is_mobile {
        32.0
    } else {
        MIN_TOUCH_TARGET_PX
    };
    bar.spawn(Node {
        column_gap: Val::Px(if is_mobile { 4.0 } else { 6.0 }),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        width: if hud_mode.is_portrait() {
            Val::Percent(100.0)
        } else {
            Val::Auto
        },
        ..default()
    })
    .with_children(|pills| {
        use wyrdstone_core::ResourceKind;
        for (icon, amount, color, label, tooltip, kind) in [
            (
                &vfx.icon_wood,
                res.wood,
                COLOR_RES_WOOD,
                "resources.label.wood",
                "city.tooltip.wood",
                ResourceKind::Wood,
            ),
            (
                &vfx.icon_stone,
                res.stone,
                COLOR_RES_STONE,
                "resources.label.stone",
                "city.tooltip.stone",
                ResourceKind::Stone,
            ),
            (
                &vfx.icon_gold,
                res.gold,
                COLOR_ACCENT_GOLD,
                "resources.label.gold",
                "city.tooltip.gold",
                ResourceKind::Gold,
            ),
            (
                &vfx.icon_mead,
                res.mead,
                COLOR_RES_MEAD,
                "resources.label.mead",
                "city.tooltip.mead",
                ResourceKind::Mead,
            ),
        ] {
            let tip = format!(
                "{}{}{}",
                resource_pill_text(i18n, label, amount),
                i18n.t("ui.separator.pipe"),
                i18n.t(tooltip)
            );
            spawn_resource_pill_with_icon_tip(
                pills,
                icon.clone(),
                &compact_number(i18n, amount),
                color,
                Some(tip),
                Some(CityAction::FocusResourceSource(kind)),
                is_mobile,
                pill_h,
            );
        }
        let energy_tip = format!(
            "{}{}{}",
            format_energy_label(ctx, false),
            i18n.t("ui.separator.pipe"),
            i18n.t("city.tooltip.energy")
        );
        pills
            .spawn((
                Interaction::None,
                CityTooltipTarget(energy_tip),
                Node {
                    min_height: Val::Px(pill_h),
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                    column_gap: Val::Px(4.0),
                    align_items: AlignItems::Center,
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(COLOR_PANEL_CARD),
                BorderColor(COLOR_PANEL_BORDER),
                BorderRadius::all(Val::Px(RADIUS_SM)),
            ))
            .with_children(|pill| {
                pill.spawn((
                    ImageNode::new(vfx.icon_energy.clone()),
                    Node {
                        width: Val::Px(14.0),
                        height: Val::Px(14.0),
                        ..default()
                    },
                ));
                pill.spawn((
                    CityEnergyText,
                    Text::new(format_energy_label(ctx, true)),
                    TextFont {
                        font_size: if is_mobile {
                            FONT_SMALL - 1.0
                        } else {
                            FONT_SMALL
                        },
                        ..default()
                    },
                    TextColor(COLOR_RES_ENERGY),
                ));
            });
    });
}

#[allow(clippy::too_many_arguments)]
fn spawn_hub_button(
    parent: &mut ChildBuilder,
    hud_mode: HudLayoutMode,
    label: &str,
    action: CityAction,
    bg: Color,
    fg: Color,
    enabled: bool,
    tooltip: Option<&str>,
) {
    if hud_mode.is_mobile() {
        spawn_compact_top_button(parent, label, action, bg, fg, enabled, MIN_TOUCH_TARGET_PX);
    } else {
        spawn_small_button_with_opts(
            parent,
            label,
            action,
            bg,
            fg,
            enabled,
            tooltip.map(str::to_string),
            0.0,
        );
    }
}

/// "Harvest all" and the mead refill, shown only while they have something to do.
fn spawn_supply_buttons(
    parent: &mut ChildBuilder,
    ctx: &GameContext,
    ready_harvests: usize,
    hud_mode: HudLayoutMode,
) {
    let i18n = &ctx.data.i18n;
    if ready_harvests >= 2 {
        let label = i18n.t_fmt(
            "city.harvest.collect_all",
            &[("count", ready_harvests.to_string())],
        );
        spawn_hub_button(
            parent,
            hud_mode,
            &label,
            CityAction::CollectAllHarvests,
            COLOR_ACCENT_GOLD,
            COLOR_TEXT_DARK,
            true,
            None,
        );
    }
    if ctx.city.energy < ctx.city.max_energy(&ctx.data.balance) {
        let can_drink = ctx.city.resources.mead >= ctx.data.balance.mead_refill_cost;
        let label = i18n.t_fmt(
            "city.button.drink_mead",
            &[
                ("energy", ctx.data.balance.mead_refill_energy.to_string()),
                ("cost", ctx.data.balance.mead_refill_cost.to_string()),
            ],
        );
        spawn_hub_button(
            parent,
            hud_mode,
            &label,
            CityAction::DrinkMead,
            if can_drink {
                COLOR_ACCENT_GREEN
            } else {
                COLOR_BUTTON_DISABLED
            },
            COLOR_TEXT_PRIMARY,
            can_drink,
            None,
        );
    }
}

/// Label, action and colors of the voyage button that leads the dock and the bottom bar.
fn voyage_entry(ctx: &GameContext) -> (String, CityAction, Color, Color) {
    if ctx.city.is_mode_unlocked(PlayMode::Voyage) {
        (
            drawers::voyage_progress_label(ctx),
            CityAction::OpenVoyage,
            COLOR_ACCENT_GOLD,
            COLOR_TEXT_DARK,
        )
    } else {
        (
            ctx.data.i18n.t("voyage.ui.dock_locked").to_string(),
            CityAction::ShowVoyageHint,
            COLOR_BUTTON_DISABLED,
            COLOR_TEXT_MUTED,
        )
    }
}

fn spawn_ascend_button(parent: &mut ChildBuilder, i18n: &I18nCatalog) {
    spawn_small_button_colored(
        parent,
        i18n.t("city.quick.ascend"),
        CityAction::ToggleModal(ActiveModal::Ascension),
        COLOR_ACCENT_GOLD,
        COLOR_TEXT_DARK,
        true,
    );
}

/// What the action dock shows beyond the context.
struct DockState {
    active_drawer: CityDrawer,
    ready_harvests: usize,
    ascend_ready: bool,
}

/// Bottom-right tray in landscape; a column beside the map on phones.
fn spawn_action_dock(
    viewport: &mut ChildBuilder,
    ctx: &GameContext,
    hud_mode: HudLayoutMode,
    safe: SafeAreaInsets,
    state: DockState,
    window: (f32, f32),
) {
    let DockState {
        active_drawer,
        ready_harvests,
        ascend_ready,
    } = state;
    let i18n = &ctx.data.i18n;
    let phone = hud_mode.is_phone_landscape();
    let (edge, edge_bottom) = if phone {
        (PHONE_DOCK_EDGE_PX, PHONE_DOCK_EDGE_PX)
    } else {
        (DESKTOP_DOCK_EDGE_PX, DESKTOP_DOCK_BOTTOM_PX)
    };
    let max_width = if phone {
        Val::Auto
    } else {
        Val::Px(desktop_dock_max_px(window.0, window.1, &ctx.data, safe))
    };
    let voyage_display = phone || desktop_dock_has_voyage(window.0, window.1, safe);
    let daily_ready = ctx.city.is_mode_unlocked(PlayMode::DailyTrial)
        && ctx.city.is_daily_available(today_day_index());
    let clan_badge = ctx.city.claimable_achievement_count(
        &ctx.data.achievements,
        &ctx.data.buildings,
        ctx.data.bosses.len(),
    ) + ctx.city.claimable_collection_count(&ctx.data.collections)
        + ctx.city.claimable_bounties_and_pass_count();
    let tribute_ready = ctx.city.is_login_tribute_available(today_day_index());

    viewport
        .spawn((
            DesktopActionDock,
            FocusPolicy::Block,
            Interaction::default(),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(edge + safe.right),
                bottom: Val::Px(edge_bottom + safe.bottom),
                max_width,
                min_height: if phone {
                    Val::Auto
                } else {
                    Val::Px(DESKTOP_DOCK_HEIGHT_PX)
                },
                width: if phone {
                    Val::Px(PHONE_DOCK_WIDTH_PX)
                } else {
                    Val::Auto
                },
                flex_direction: if phone {
                    FlexDirection::Column
                } else {
                    FlexDirection::Row
                },
                align_items: if phone {
                    AlignItems::Stretch
                } else {
                    AlignItems::Center
                },
                column_gap: Val::Px(DESKTOP_DOCK_GAP_PX),
                row_gap: Val::Px(DOCK_ROW_GAP_PX),
                padding: UiRect::all(Val::Px(if phone {
                    PHONE_DOCK_PAD_PX
                } else {
                    DESKTOP_DOCK_PAD_PX
                })),
                border: UiRect::all(Val::Px(DOCK_BORDER_PX)),
                ..default()
            },
            BackgroundColor(COLOR_HUD_GROUP_BG),
            BorderColor(Color::srgba(0.93, 0.74, 0.29, 0.28)),
            BorderRadius::all(Val::Px(RADIUS_MD)),
            ZIndex(39),
        ))
        .with_children(|dock| {
            // A phone always has room for it; a narrow desktop window leaves the Voyage to
            // its map pin and the Modes drawer.
            let (label, action, bg, fg) = voyage_entry(ctx);
            dock.spawn((
                DockVoyageButton,
                Node {
                    display: if voyage_display {
                        Display::Flex
                    } else {
                        Display::None
                    },
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
            ))
            .with_children(|slot| {
                spawn_hub_button(
                    slot,
                    hud_mode,
                    &label,
                    action,
                    bg,
                    fg,
                    true,
                    Some(i18n.t("voyage.ui.pin_tooltip")),
                );
            });
            // On a landscape phone the supplies stand in the left column instead.
            if !phone {
                spawn_supply_buttons(dock, ctx, ready_harvests, hud_mode);
            } else if ascend_ready {
                spawn_ascend_button(dock, i18n);
            }
            let mut drawer_button =
                |drawer: CityDrawer, key: &str, badge: usize, ready_bg: Color, tip: &str| {
                    let open = active_drawer == drawer;
                    let bg = if open {
                        COLOR_ACCENT_TEAL
                    } else if badge > 0 {
                        ready_bg
                    } else {
                        COLOR_PANEL_CARD
                    };
                    let fg = if !open && badge > 0 && ready_bg == COLOR_ACCENT_GOLD {
                        COLOR_TEXT_DARK
                    } else {
                        COLOR_TEXT_PRIMARY
                    };
                    spawn_hub_button(
                        dock,
                        hud_mode,
                        &badged_label(i18n, key, badge),
                        CityAction::ToggleDrawer(drawer),
                        bg,
                        fg,
                        true,
                        Some(i18n.t(tip)),
                    );
                };
            if ctx.city.unlocked_mode_count() > 0 {
                drawer_button(
                    CityDrawer::Modes,
                    "city.drawer.modes.button",
                    usize::from(daily_ready),
                    COLOR_ACCENT_GOLD,
                    "city.tooltip.modes",
                );
            }
            drawer_button(
                CityDrawer::Clan,
                "city.drawer.clan.button",
                clan_badge,
                COLOR_ACCENT_GREEN,
                "city.tooltip.clan",
            );
            drawer_button(
                CityDrawer::Menu,
                "city.button.menu",
                usize::from(tribute_ready),
                COLOR_ACCENT_GOLD,
                "city.tooltip.menu",
            );
        });
}

pub(super) fn spawn_resource_pill_with_icon(
    parent: &mut ChildBuilder,
    icon: Handle<Image>,
    text: &str,
    text_color: Color,
) {
    spawn_resource_pill_with_icon_tip(
        parent,
        icon,
        text,
        text_color,
        None,
        None,
        false,
        MIN_TOUCH_TARGET_PX,
    );
}

#[allow(clippy::too_many_arguments)]
fn spawn_resource_pill_with_icon_tip(
    parent: &mut ChildBuilder,
    icon: Handle<Image>,
    text: &str,
    text_color: Color,
    tooltip: Option<String>,
    action: Option<CityAction>,
    compact_pill: bool,
    compact_min_h: f32,
) {
    let mut cmd = parent.spawn((
        Node {
            min_height: if action.is_some() {
                Val::Px(if compact_pill {
                    compact_min_h
                } else {
                    MIN_TOUCH_TARGET_PX
                })
            } else {
                Val::Auto
            },
            padding: if compact_pill {
                UiRect::axes(Val::Px(5.0), Val::Px(2.0))
            } else {
                UiRect::axes(Val::Px(8.0), Val::Px(4.0))
            },
            column_gap: Val::Px(if compact_pill { 4.0 } else { 5.0 }),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(COLOR_PANEL_CARD),
        BorderColor(COLOR_PANEL_BORDER),
        BorderRadius::all(Val::Px(6.0)),
    ));
    if let Some(act) = action {
        cmd.insert((Button, act));
    }
    if let Some(tip) = tooltip {
        cmd.insert((Interaction::None, CityTooltipTarget(tip)));
    }
    cmd.with_children(|pill| {
        let icon_px = if compact_pill { 14.0 } else { 16.0 };
        pill.spawn((
            ImageNode::new(icon),
            Node {
                width: Val::Px(icon_px),
                height: Val::Px(icon_px),
                ..default()
            },
        ));
        pill.spawn((
            Text::new(text),
            TextFont {
                font_size: if compact_pill {
                    FONT_SMALL - 1.0
                } else {
                    FONT_SMALL
                },
                ..default()
            },
            TextColor(text_color),
        ));
    });
}

pub(crate) fn spawn_resource_pill(parent: &mut ChildBuilder, text: &str, text_color: Color) {
    parent
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(COLOR_PANEL_CARD),
            BorderColor(COLOR_PANEL_BORDER),
            BorderRadius::all(Val::Px(6.0)),
        ))
        .with_children(|pill| {
            pill.spawn((
                Text::new(text),
                TextFont {
                    font_size: FONT_SMALL,
                    ..default()
                },
                TextColor(text_color),
            ));
        });
}

/// Spawns `label: have/need` cost pills; insufficient pills are clickable guidance buttons.
pub(super) fn spawn_cost_pills(
    parent: &mut ChildBuilder,
    i18n: &I18nCatalog,
    have: wyrdstone_core::ResourceBundle,
    cost: wyrdstone_core::ResourceBundle,
) {
    let entries = [
        (wyrdstone_core::ResourceKind::Wood, have.wood, cost.wood),
        (wyrdstone_core::ResourceKind::Stone, have.stone, cost.stone),
        (wyrdstone_core::ResourceKind::Gold, have.gold, cost.gold),
        (wyrdstone_core::ResourceKind::Mead, have.mead, cost.mead),
    ];
    parent
        .spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|row| {
            for (kind, cur, need) in entries {
                if need == 0 {
                    continue;
                }
                let label = i18n.t(kind.label_key());
                if cur >= need {
                    spawn_resource_pill(
                        row,
                        &i18n.t_fmt(
                            "city.panel.building.cost_pill",
                            &[
                                ("label", label.to_string()),
                                ("have", cur.to_string()),
                                ("need", need.to_string()),
                            ],
                        ),
                        COLOR_ACCENT_GREEN_TEXT,
                    );
                } else {
                    row.spawn((
                        Button,
                        CityAction::FocusResourceSource(kind),
                        CityTooltipTarget(
                            i18n.t_fmt("city.shortage.tooltip", &[("resource", label.to_string())]),
                        ),
                        Node {
                            min_height: Val::Px(MIN_TOUCH_TARGET_PX),
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border: UiRect::all(Val::Px(1.5)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.30, 0.10, 0.12, 0.90)),
                        BorderColor(COLOR_ACCENT_CRIMSON),
                        BorderRadius::all(Val::Px(6.0)),
                    ))
                    .with_children(|pill| {
                        pill.spawn((
                            Text::new(i18n.t_fmt(
                                "city.panel.building.cost_pill_missing",
                                &[
                                    ("label", label.to_string()),
                                    ("have", cur.to_string()),
                                    ("need", need.to_string()),
                                ],
                            )),
                            TextFont {
                                font_size: FONT_SMALL,
                                ..default()
                            },
                            TextColor(COLOR_ACCENT_CRIMSON_TEXT),
                        ));
                    });
                }
            }
        });
}

/// Swaps light text for the dark accent text colour when the button sits on a green or teal
/// accent, where light text only reaches about 2.8:1 contrast.
pub(crate) fn readable_text_color(bg_color: Color, text_color: Color) -> Color {
    if text_color == COLOR_TEXT_PRIMARY
        && (bg_color == COLOR_ACCENT_GREEN || bg_color == COLOR_ACCENT_TEAL)
    {
        COLOR_TEXT_ON_ACCENT
    } else {
        text_color
    }
}

/// Fixed beacon glow level used instead of the pulse when reduced motion is on.
const BEACON_STATIC_GLOW: f32 = 0.5;

fn spawn_portrait_nav_button(
    parent: &mut ChildBuilder,
    label: &str,
    action: CityAction,
    bg_color: Color,
    text_color: Color,
) {
    let text_color = readable_text_color(bg_color, text_color);
    parent
        .spawn((
            Button,
            action,
            Node {
                flex_grow: 1.0,
                flex_basis: Val::Px(0.0),
                min_height: Val::Px(MIN_TOUCH_TARGET_PX),
                min_width: Val::Px(0.0),
                padding: UiRect::axes(Val::Px(3.0), Val::Px(6.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(bg_color),
            BorderColor(COLOR_PANEL_BORDER),
            BorderRadius::all(Val::Px(RADIUS_SM)),
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(label),
                TextFont {
                    font_size: FONT_SMALL - 1.5,
                    ..default()
                },
                TextColor(text_color),
                TextLayout::new_with_justify(JustifyText::Center),
            ));
        });
}

fn spawn_compact_top_button(
    parent: &mut ChildBuilder,
    label: &str,
    action: CityAction,
    bg_color: Color,
    text_color: Color,
    enabled: bool,
    min_h: f32,
) {
    let text_color = if !enabled {
        COLOR_TEXT_MUTED
    } else {
        readable_text_color(bg_color, text_color)
    };
    let border_col = if enabled {
        COLOR_PANEL_BORDER
    } else {
        Color::srgba(0.28, 0.34, 0.42, 0.65)
    };
    let mut cmd = parent.spawn((
        Button,
        action,
        Node {
            min_height: Val::Px(min_h),
            padding: UiRect::axes(Val::Px(7.0), Val::Px(2.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(bg_color),
        BorderColor(border_col),
        BorderRadius::all(Val::Px(RADIUS_SM)),
    ));
    if !enabled {
        cmd.insert(NoButtonScale);
    }
    cmd.with_children(|btn| {
        btn.spawn((
            Text::new(label),
            TextFont {
                font_size: FONT_SMALL - 1.5,
                ..default()
            },
            TextColor(text_color),
        ));
    });
}

pub(crate) fn spawn_small_button(
    parent: &mut ChildBuilder,
    label: &str,
    action: CityAction,
    bg_color: Color,
    enabled: bool,
) {
    spawn_small_button_colored(parent, label, action, bg_color, COLOR_TEXT_PRIMARY, enabled);
}

pub(crate) fn spawn_small_button_colored(
    parent: &mut ChildBuilder,
    label: &str,
    action: CityAction,
    bg_color: Color,
    text_color: Color,
    enabled: bool,
) {
    spawn_small_button_with_opts(
        parent, label, action, bg_color, text_color, enabled, None, 0.0,
    );
}

#[allow(clippy::too_many_arguments)]
fn spawn_small_button_with_opts(
    parent: &mut ChildBuilder,
    label: &str,
    action: CityAction,
    bg_color: Color,
    text_color: Color,
    enabled: bool,
    tooltip: Option<String>,
    flex_grow: f32,
) {
    let text_color = if !enabled {
        COLOR_TEXT_MUTED
    } else {
        readable_text_color(bg_color, text_color)
    };
    let border_col = if enabled {
        COLOR_PANEL_BORDER
    } else {
        Color::srgba(0.28, 0.34, 0.42, 0.65)
    };
    let mut cmd = parent.spawn((
        Button,
        action,
        Node {
            flex_grow,
            flex_basis: if flex_grow > 0.0 {
                Val::Px(0.0)
            } else {
                Val::Auto
            },
            min_height: Val::Px(MIN_TOUCH_TARGET_PX),
            min_width: Val::Px(MIN_TOUCH_TARGET_PX),
            padding: UiRect::axes(
                Val::Px(if flex_grow > 0.0 { 6.0 } else { 11.0 }),
                Val::Px(7.0),
            ),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(bg_color),
        BorderColor(border_col),
        BorderRadius::all(Val::Px(RADIUS_SM)),
    ));
    if !enabled {
        cmd.insert(NoButtonScale);
    }
    if let Some(tip) = tooltip {
        cmd.insert(CityTooltipTarget(tip));
    }
    cmd.with_children(|btn| {
        btn.spawn((
            Text::new(label),
            TextFont {
                font_size: FONT_SMALL,
                ..default()
            },
            TextColor(text_color),
        ));
    });
}

pub(crate) fn spawn_full_button(
    parent: &mut ChildBuilder,
    label: &str,
    action: CityAction,
    bg_color: Color,
    text_color: Color,
    enabled: bool,
) {
    let text_color = if !enabled {
        COLOR_TEXT_MUTED
    } else {
        readable_text_color(bg_color, text_color)
    };
    let border_col = if enabled {
        COLOR_PANEL_BORDER
    } else {
        Color::srgba(0.28, 0.34, 0.42, 0.65)
    };
    let mut cmd = parent.spawn((
        Button,
        action,
        Node {
            flex_grow: 1.0,
            min_height: Val::Px(MIN_TOUCH_TARGET_PX),
            padding: UiRect::axes(Val::Px(12.0), Val::Px(11.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.5)),
            ..default()
        },
        BackgroundColor(bg_color),
        BorderColor(border_col),
        BorderRadius::all(Val::Px(RADIUS_MD)),
    ));
    if !enabled {
        cmd.insert(NoButtonScale);
    }
    cmd.with_children(|btn| {
        btn.spawn((
            Text::new(label),
            TextFont {
                font_size: FONT_BODY,
                ..default()
            },
            TextColor(text_color),
        ));
    });
}

type HarvestTimerQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Text, &'static mut TextColor),
    (With<InspectorHarvestTimerText>, Without<CityEnergyText>),
>;

type CityInputParams<'w, 's> = (
    Res<'w, Touches>,
    ResMut<'w, UiScrollMemory>,
    Res<'w, SafeAreaInsets>,
    EventWriter<'w, HapticEvent>,
    Query<'w, 's, &'static mut Window, With<PrimaryWindow>>,
);

/// Syncs the Portrait Fjord pan position to keep `building_id` centered horizontally.
fn sync_portrait_pan_for_building(
    ctx: &GameContext,
    layout_mode: &CityLayoutMode,
    scroll_mem: &mut UiScrollMemory,
    building_id: &str,
) {
    if !layout_mode.is_portrait {
        return;
    }
    if let Some(b) = ctx.data.building_by_id(building_id) {
        let (win_w, win_h) = (layout_mode.window_size.x, layout_mode.window_size.y);
        let (canvas_w, _) = compute_fjord_canvas_size(win_w, win_h, true);
        scroll_mem.portrait_map_pan_x =
            Some(compute_portrait_pan_for_x_pct(canvas_w, win_w, b.map_x_pct));
    }
}

/// Pans the 16:9 Portrait Fjord map horizontally via touch swipe or desktop mouse drag.
#[allow(clippy::too_many_arguments)]
pub fn handle_portrait_map_pan(
    touches: Res<Touches>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ctx: Res<GameContext>,
    mut layout_mode: ResMut<CityLayoutMode>,
    mut scroll_mem: ResMut<UiScrollMemory>,
    mut map_nodes: Query<&mut Node, (With<FjordMapContainer>, Without<PortraitPanThumb>)>,
    mut thumb_nodes: Query<&mut Node, (With<PortraitPanThumb>, Without<FjordMapContainer>)>,
) {
    let win_w = layout_mode.window_size.x;
    let win_h = layout_mode.window_size.y;
    let (canvas_w, _) = compute_fjord_canvas_size(win_w, win_h, layout_mode.is_portrait);
    let max_pan = (canvas_w - win_w).max(0.0);
    let can_pan = layout_mode.is_portrait
        && max_pan > 1.0
        && ctx.active_modal == ActiveModal::None
        && !layout_mode.inspector_open
        && layout_mode.active_drawer == CityDrawer::None;

    if !can_pan {
        layout_mode.pan_touch_id = None;
        layout_mode.pan_dragging = false;
        layout_mode.pan_mouse_last_x = None;
        return;
    }

    let mut applied_dx = 0.0f32;
    if let Some(touch) = touches.iter_just_pressed().next() {
        layout_mode.pan_touch_id = Some(touch.id());
        layout_mode.pan_last_x = touch.position().x;
        layout_mode.pan_dragging = false;
    } else if let Some(tid) = layout_mode.pan_touch_id {
        if let Some(touch) = touches.get_pressed(tid) {
            let x = touch.position().x;
            let dx = x - layout_mode.pan_last_x;
            if !layout_mode.pan_dragging && dx.abs() >= MAP_PAN_DEADZONE_PX {
                layout_mode.pan_dragging = true;
            }
            if layout_mode.pan_dragging && dx.abs() > f32::EPSILON {
                layout_mode.pan_last_x = x;
                applied_dx = dx;
                scroll_mem.suppress_touch_clicks();
            }
        } else {
            if layout_mode.pan_dragging {
                scroll_mem.suppress_touch_clicks();
            }
            layout_mode.pan_touch_id = None;
            layout_mode.pan_dragging = false;
        }
    } else if mouse_buttons.just_pressed(MouseButton::Left) {
        layout_mode.pan_mouse_last_x = windows
            .get_single()
            .ok()
            .and_then(|w| w.cursor_position())
            .map(|p| p.x);
        layout_mode.pan_dragging = false;
    } else if mouse_buttons.pressed(MouseButton::Left) {
        if let (Some(prev_x), Some(cur_x)) = (
            layout_mode.pan_mouse_last_x,
            windows
                .get_single()
                .ok()
                .and_then(|w| w.cursor_position())
                .map(|p| p.x),
        ) {
            let dx = cur_x - prev_x;
            if !layout_mode.pan_dragging && dx.abs() >= MAP_PAN_DEADZONE_PX {
                layout_mode.pan_dragging = true;
            }
            if layout_mode.pan_dragging && dx.abs() > f32::EPSILON {
                layout_mode.pan_mouse_last_x = Some(cur_x);
                applied_dx = dx;
                scroll_mem.suppress_touch_clicks();
            }
        }
    } else {
        if layout_mode.pan_dragging {
            scroll_mem.suppress_touch_clicks();
        }
        layout_mode.pan_mouse_last_x = None;
        layout_mode.pan_dragging = false;
    }

    if applied_dx.abs() > f32::EPSILON {
        let selected_x_pct = ctx
            .data
            .building_by_id(&ctx.selected_building_id)
            .map(|b| b.map_x_pct)
            .unwrap_or(49.0);
        let cur = scroll_mem
            .portrait_map_pan_x
            .unwrap_or_else(|| compute_portrait_pan_for_x_pct(canvas_w, win_w, selected_x_pct));
        let next_pan = (cur - applied_dx).clamp(0.0, max_pan);
        scroll_mem.portrait_map_pan_x = Some(next_pan);
        for mut map_node in &mut map_nodes {
            map_node.left = Val::Px(-next_pan);
        }
        let thumb_w_pct = ((win_w / canvas_w) * 100.0).clamp(18.0, 92.0);
        let thumb_left_pct = (next_pan / max_pan).clamp(0.0, 1.0) * (100.0 - thumb_w_pct);
        for mut thumb_node in &mut thumb_nodes {
            thumb_node.left = Val::Percent(thumb_left_pct);
        }
    }
}

/// Processes button presses, passive harvest checks, and Escape modal-close shortcut.
#[allow(clippy::too_many_arguments)]
pub fn handle_city_buttons(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut ctx: ResMut<GameContext>,
    (fjord_art, vfx): (Res<FjordTextures>, Res<VfxTextures>),
    mut sound_bank: ResMut<SoundBank>,
    mut bgm_sinks: Query<&mut AudioSink, With<BgmTrack>>,
    mut layout_mode: ResMut<CityLayoutMode>,
    mut resize_events: EventReader<WindowResized>,
    mut next_state: ResMut<NextState<AppState>>,
    roots: Query<Entity, With<CityRoot>>,
    mut energy_texts: Query<&mut Text, (With<CityEnergyText>, Without<InspectorHarvestTimerText>)>,
    mut harvest_texts: HarvestTimerQuery,
    (touches, mut scroll_mem, safe_area, mut haptics, mut windows): CityInputParams,
    buttons: Query<(Entity, &Interaction, &CityAction), Changed<Interaction>>,
) {
    let _ = &mut windows;
    let mut rebuild = false;

    // Actions fire on release so a touch that starts a scroll never triggers a button.
    let tapped = layout_mode.press_arm.completed_taps(
        buttons.iter().map(|(entity, i, _)| (entity, *i)),
        &touches,
        &scroll_mem,
    );
    // While a tap is in progress, background changes wait: a redraw would replace the button
    // under the finger and lose its tap, and a window must not open under a tap. The map is
    // itself a button, so panning it makes them wait too.
    let tap_pending = layout_mode.press_arm.is_armed() || !tapped.is_empty();

    if keys.just_pressed(KeyCode::Escape) {
        if ctx.active_modal != ActiveModal::None {
            if ctx.active_modal == ActiveModal::ChapterDialogue {
                ctx.pending_dialogue = None;
            }
            if ctx.active_modal == ActiveModal::WelcomeBack {
                ctx.pending_offline_vault = None;
            }
            ctx.active_modal = ActiveModal::None;
            ctx.confirm_import_backup = false;
            ctx.confirm_end_expedition = false;
            ctx.confirm_ascension = false;
            ctx.status_notice_key = None;
            scroll_mem.modal_offset_y = 0.0;
            rebuild = true;
        } else if layout_mode.active_drawer != CityDrawer::None {
            layout_mode.active_drawer = CityDrawer::None;
            rebuild = true;
        } else if layout_mode.inspector_open {
            layout_mode.inspector_open = false;
            rebuild = true;
        } else {
            // Nothing is open: Escape (and the Android Back button) leaves the hub.
            next_state.set(AppState::Title);
            return;
        }
    }

    // Keyboard confirm inside ChapterDialogue, LoginCalendar, and WelcomeBack (Enter / Space).
    if matches!(
        ctx.active_modal,
        ActiveModal::ChapterDialogue | ActiveModal::LoginCalendar | ActiveModal::WelcomeBack
    ) && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space))
    {
        if ctx.active_modal == ActiveModal::ChapterDialogue {
            ctx.pending_dialogue = None;
            ctx.active_modal = ActiveModal::None;
            scroll_mem.modal_offset_y = 0.0;
            play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
            rebuild = true;
        } else if ctx.active_modal == ActiveModal::WelcomeBack {
            if let Some(rewards) = claim_offline_vault_action(&mut commands, &mut ctx, &sound_bank)
            {
                if !ctx.reduced_motion {
                    let origin = Vec2::new(
                        layout_mode.window_size.x * 0.50,
                        layout_mode.window_size.y * 0.52,
                    );
                    let target = Vec2::new(layout_mode.window_size.x * 0.42, 26.0);
                    spawn_fjord_harvest_orbs(&mut commands, &vfx, origin, target, rewards);
                }
                haptics.send(HapticEvent(HapticKind::Victory));
            }
            rebuild = true;
        } else if !claim_login_tribute(&mut commands, &mut ctx, &sound_bank) {
            ctx.active_modal = ActiveModal::None;
            scroll_mem.modal_offset_y = 0.0;
            play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
            rebuild = true;
        } else {
            rebuild = true;
        }
    }

    // Keyboard shortcuts on the Fjord hub when no modal is open (1-6 buildings, Tab cycle, Enter play, C harvest all, Q quest, E modes, G clan, F1 guide).
    if ctx.active_modal == ActiveModal::None {
        let digit_keys = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
        ];
        for (idx, kc) in digit_keys.iter().enumerate() {
            if keys.just_pressed(*kc) {
                if let Some(b) = ctx.data.buildings.get(idx) {
                    ctx.selected_building_id = b.id.clone();
                    ctx.selected_difficulty = 0;
                    ctx.status_notice_key = None;
                    layout_mode.active_drawer = CityDrawer::None;
                    layout_mode.inspector_open = true;
                    scroll_mem.inspector_offset_y = 0.0;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    haptics.send(HapticEvent(HapticKind::LightTap));
                    rebuild = true;
                }
            }
        }
        if keys.just_pressed(KeyCode::Tab) {
            let reverse = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
            let mut candidates: Vec<&str> = ctx
                .data
                .buildings
                .iter()
                .filter(|b| ctx.city.is_building_unlocked(b))
                .map(|b| b.id.as_str())
                .collect();
            if candidates.is_empty() {
                candidates = ctx.data.buildings.iter().map(|b| b.id.as_str()).collect();
            }
            if !candidates.is_empty() {
                let cur_idx = candidates
                    .iter()
                    .position(|id| *id == ctx.selected_building_id)
                    .unwrap_or(0);
                let next_idx = if reverse {
                    (cur_idx + candidates.len() - 1) % candidates.len()
                } else {
                    (cur_idx + 1) % candidates.len()
                };
                ctx.selected_building_id = candidates[next_idx].to_string();
                ctx.selected_difficulty = 0;
                ctx.status_notice_key = None;
                layout_mode.active_drawer = CityDrawer::None;
                layout_mode.inspector_open = true;
                scroll_mem.inspector_offset_y = 0.0;
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                haptics.send(HapticEvent(HapticKind::LightTap));
                rebuild = true;
            }
        }
        if keys.just_pressed(KeyCode::KeyQ) {
            let ready_quest_id = ctx
                .city
                .active_quest(&ctx.data.quests)
                .filter(|q| ctx.city.is_quest_ready(q))
                .map(|q| q.id.clone());
            if let Some(quest_id) = ready_quest_id {
                if claim_quest_by_id(&mut commands, &mut ctx, &sound_bank, &quest_id) {
                    haptics.send(HapticEvent(HapticKind::Victory));
                    rebuild = true;
                }
            } else if ctx.city.is_endless_decree_ready(&ctx.data.quests) {
                if claim_endless_decree_action(&mut commands, &mut ctx, &sound_bank) {
                    haptics.send(HapticEvent(HapticKind::Victory));
                    rebuild = true;
                }
            } else {
                match focus_active_quest(
                    &mut commands,
                    &mut ctx,
                    &sound_bank,
                    &mut layout_mode,
                    &mut scroll_mem,
                    &mut next_state,
                ) {
                    FocusQuestResult::LaunchedMatch3 => return,
                    FocusQuestResult::UpdatedHub(ok) => {
                        if !ok {
                            haptics.send(HapticEvent(HapticKind::Error));
                        } else {
                            haptics.send(HapticEvent(HapticKind::LightTap));
                        }
                        rebuild = true;
                    }
                    FocusQuestResult::NoQuest => {}
                }
            }
        }
        if keys.just_pressed(KeyCode::KeyE) {
            if ctx.city.unlocked_mode_count() == 0 {
                ctx.status_notice_key = Some(PlayMode::DailyTrial.unlock_hint_key().to_string());
                play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
            } else {
                layout_mode.inspector_open = false;
                layout_mode.active_drawer = if layout_mode.active_drawer == CityDrawer::Modes {
                    CityDrawer::None
                } else {
                    CityDrawer::Modes
                };
                scroll_mem.inspector_offset_y = 0.0;
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
            }
            rebuild = true;
        }
        if keys.just_pressed(KeyCode::KeyG) {
            layout_mode.inspector_open = false;
            layout_mode.active_drawer = if layout_mode.active_drawer == CityDrawer::Clan {
                CityDrawer::None
            } else {
                CityDrawer::Clan
            };
            scroll_mem.inspector_offset_y = 0.0;
            play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
            rebuild = true;
        }
        if keys.just_pressed(KeyCode::F1) {
            layout_mode.active_drawer = CityDrawer::None;
            ctx.toggle_modal(ActiveModal::Help);
            scroll_mem.modal_offset_y = 0.0;
            play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
            rebuild = true;
        }
        if keys.just_pressed(KeyCode::KeyC) {
            let now = now_unix_secs();
            let (count, _) = {
                let s = &mut *ctx;
                s.city
                    .collect_all_harvests(&s.data.buildings, now, &s.data.balance)
            };
            if count > 0 {
                ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
                    "city.harvest.collected_all",
                    &[("count", count.to_string())],
                ));
                ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                layout_mode.last_ready_harvests = 0;
                ctx.persist();
                play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                haptics.send(HapticEvent(HapticKind::Victory));
                rebuild = true;
            }
        }
        if keys.just_pressed(KeyCode::Enter) {
            if !layout_mode.inspector_open {
                layout_mode.inspector_open = true;
                scroll_mem.inspector_offset_y = 0.0;
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                rebuild = true;
            } else if let Some(b) = ctx.data.building_by_id(&ctx.selected_building_id).cloned() {
                if ctx.city.is_building_unlocked(&b) {
                    let stars = ctx.city.building_mastery_stars(&b.id);
                    let level_id = match ctx.selected_difficulty {
                        2 if stars >= 3 => b
                            .legendary_level_id
                            .clone()
                            .unwrap_or_else(|| b.level_id.clone()),
                        1 if stars >= 1 => b
                            .mastery_level_id
                            .clone()
                            .unwrap_or_else(|| b.level_id.clone()),
                        _ => b.level_id.clone(),
                    };
                    match ctx.start_level(&level_id) {
                        Ok(()) => {
                            if ctx.tutorial_step == 0 {
                                ctx.tutorial_step = 1;
                                ctx.persist();
                            }
                            next_state.set(AppState::Match3);
                            return;
                        }
                        Err(err_key) => {
                            ctx.status_notice_key = Some(err_key.to_string());
                            play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                            rebuild = true;
                        }
                    }
                } else {
                    ctx.status_notice_key = Some("city.panel.building.locked".to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    rebuild = true;
                }
            }
        }
    }

    if !tap_pending {
        // Hub toast: restart its timer on a new notice, clear the notice once the timer runs out.
        // The read-only save warning is persistent: it is re-asserted instead of timing out.
        let read_only_notice = ctx.save_read_only_notice();
        if ctx.status_notice_key.is_none() {
            ctx.status_notice_key = read_only_notice.map(str::to_string);
        }
        let hub_toast_shown = ctx.active_modal == ActiveModal::None && !layout_mode.inspector_open;
        if ctx.status_notice_key.is_some() && ctx.status_notice_key == layout_mode.last_notice_key {
            if !hub_toast_shown || rebuild {
                // Count down only while the toast is visible; a rebuild caused by setting the same
                // key again restarts the timer.
                layout_mode.notice_secs_left = NOTICE_TOAST_DURATION_SECS;
            } else {
                layout_mode.notice_secs_left -= time.delta_secs();
                if layout_mode.notice_secs_left <= 0.0
                    && (read_only_notice.is_none()
                        || ctx.status_notice_key.as_deref() != read_only_notice)
                {
                    ctx.status_notice_key = None;
                }
            }
        }
        if ctx.status_notice_key != layout_mode.last_notice_key {
            layout_mode.last_notice_key = ctx.status_notice_key.clone();
            layout_mode.notice_secs_left = NOTICE_TOAST_DURATION_SECS;
            rebuild = true;
        }
    }

    if layout_mode.last_muted != sound_bank.muted {
        layout_mode.last_muted = sound_bank.muted;
        rebuild = true;
    }

    if !tap_pending {
        if ctx.celebration_timer_secs > 0.0 {
            ctx.celebration_timer_secs -= time.delta_secs();
            if ctx.celebration_timer_secs <= 0.0 {
                ctx.celebration_message = None;
                rebuild = true;
            }
        }

        if ctx.active_modal == ActiveModal::None && !ctx.last_unlocked_modes.is_empty() {
            let modes = std::mem::take(&mut ctx.last_unlocked_modes);
            apply_mode_unlock_celebration(&mut ctx, &modes, 4.5);
            rebuild = true;
        }

        // Checked first so that an idle frame does not mark the context as changed.
        if !ctx.pending_bounty_payout.is_zero()
            && ctx.active_modal == ActiveModal::None
            && ctx.celebration_message.is_none()
            && announce_bounty_payout(&mut ctx)
        {
            rebuild = true;
        }

        // The vault can be credited while the hub is up, when the app wakes from sleep.
        if ctx.pending_offline_vault.is_some() && ctx.active_modal == ActiveModal::None {
            ctx.active_modal = ActiveModal::WelcomeBack;
            scroll_mem.modal_offset_y = 0.0;
            rebuild = true;
        }

        // Open queued Chapter Dialogue once the building rise animation finishes and no other modal is open.
        if ctx.pending_dialogue.is_some() && ctx.active_modal == ActiveModal::None {
            if layout_mode.pending_chapter_delay_secs > 0.0 {
                layout_mode.pending_chapter_delay_secs -= time.delta_secs();
            }
            if layout_mode.pending_chapter_delay_secs <= 0.0 {
                ctx.active_modal = ActiveModal::ChapterDialogue;
                scroll_mem.modal_offset_y = 0.0;
                rebuild = true;
            }
        }

        if layout_mode.last_displayed_energy != ctx.city.energy {
            let max_energy = ctx.city.max_energy(&ctx.data.balance);
            let prev_below = layout_mode.last_displayed_energy < max_energy;
            let curr_below = ctx.city.energy < max_energy;
            layout_mode.last_displayed_energy = ctx.city.energy;
            if prev_below != curr_below {
                rebuild = true;
            } else {
                let formatted = format_energy_label(&ctx, true);
                for mut text in &mut energy_texts {
                    text.0 = formatted.clone();
                }
            }
        }
    }

    // Update live 1s countdowns for Endurance regen and selected building tribute in-place.
    if layout_mode
        .ui_clock_timer
        .tick(time.delta())
        .just_finished()
    {
        let max_energy = ctx.city.max_energy(&ctx.data.balance);
        if ctx.city.energy < max_energy {
            let formatted = format_energy_label(&ctx, true);
            for mut text in &mut energy_texts {
                text.0 = formatted.clone();
            }
        }
        if let Some(rem) = ctx.city.harvest_remaining_secs(
            &ctx.selected_building_id,
            now_unix_secs(),
            &ctx.data.balance,
        ) {
            let (lbl, col) = if rem == 0 {
                (
                    ctx.data
                        .i18n
                        .t("city.panel.building.harvest_ready")
                        .to_string(),
                    COLOR_ACCENT_GOLD,
                )
            } else {
                (
                    ctx.data.i18n.t_fmt(
                        "city.panel.building.harvest_in",
                        &[("time", format_countdown(&ctx.data.i18n, rem))],
                    ),
                    COLOR_ACCENT_TEAL_TEXT,
                )
            };
            for (mut text, mut text_col) in &mut harvest_texts {
                text.0 = lbl.clone();
                text_col.0 = col;
            }
        }
    }

    if !tap_pending
        && layout_mode
            .harvest_poll_timer
            .tick(time.delta())
            .just_finished()
    {
        let ready = count_ready_harvests(&ctx, now_unix_secs());
        if ready != layout_mode.last_ready_harvests {
            layout_mode.last_ready_harvests = ready;
            rebuild = true;
        }
    }

    for ev in resize_events.read() {
        if !ev.width.is_finite() || !ev.height.is_finite() || ev.width < 100.0 || ev.height < 100.0
        {
            continue;
        }
        layout_mode.window_size = Vec2::new(ev.width, ev.height);
        let now_mode = HudLayoutMode::from_viewport(ev.width, ev.height);
        let hide_title =
            now_mode.is_phone_landscape() && ev.width < PHONE_LANDSCAPE_COMPACT_BAR_WIDTH_PX;
        if now_mode != layout_mode.hud_mode || hide_title != layout_mode.last_hide_landscape_title {
            layout_mode.hud_mode = now_mode;
            layout_mode.is_portrait = now_mode.is_portrait();
            layout_mode.last_hide_landscape_title = hide_title;
            layout_mode.last_map_size = Vec2::ZERO;
            layout_mode.last_top_bar_height = 0.0;
            rebuild = true;
        }
    }

    let tapped_actions: Vec<&CityAction> = buttons
        .iter()
        .filter(|(entity, _, _)| tapped.contains(entity))
        .map(|(_, _, action)| action)
        .collect();
    let has_harvest_press = tapped_actions
        .iter()
        .any(|a| matches!(a, CityAction::CollectHarvest(_)));
    let has_pin_press = tapped_actions.iter().any(|a| {
        matches!(
            a,
            CityAction::SelectBuilding(_)
                | CityAction::InspectUpgrade(_)
                | CityAction::CollectHarvest(_)
        )
    });

    let before_modes_mask = ctx.city.unlocked_modes_mask();
    for action in tapped_actions {
        match action {
            CityAction::SelectBuilding(id) | CityAction::InspectUpgrade(id) => {
                if has_harvest_press {
                    continue;
                }
                ctx.selected_building_id = id.clone();
                ctx.selected_difficulty = 0;
                ctx.status_notice_key = None;
                ctx.shortage_guidance = None;
                layout_mode.active_drawer = CityDrawer::None;
                layout_mode.inspector_open = true;
                layout_mode.inspector_tab = if matches!(action, CityAction::InspectUpgrade(_)) {
                    InspectorTab::Upgrade
                } else {
                    InspectorTab::Raid
                };
                scroll_mem.inspector_offset_y = 0.0;
                sync_portrait_pan_for_building(&ctx, &layout_mode, &mut scroll_mem, id);
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                haptics.send(HapticEvent(HapticKind::LightTap));
                rebuild = true;
            }
            CityAction::CloseInspector => {
                if has_pin_press {
                    continue;
                }
                if layout_mode.inspector_open || layout_mode.active_drawer != CityDrawer::None {
                    layout_mode.inspector_open = false;
                    layout_mode.active_drawer = CityDrawer::None;
                    ctx.status_notice_key = None;
                    ctx.shortage_guidance = None;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    rebuild = true;
                }
            }
            CityAction::SelectInspectorTab(tab) => {
                layout_mode.inspector_tab = *tab;
                scroll_mem.inspector_offset_y = 0.0;
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                rebuild = true;
            }
            CityAction::SelectDifficulty(diff) => {
                let allowed = if *diff == 0 {
                    true
                } else if let Some(b) = ctx.data.building_by_id(&ctx.selected_building_id) {
                    let stars = ctx.city.building_mastery_stars(&b.id);
                    ctx.city.is_building_unlocked(b)
                        && ((*diff == 1 && stars >= 1 && b.mastery_level_id.is_some())
                            || (*diff == 2 && stars >= 3 && b.legendary_level_id.is_some()))
                } else {
                    false
                };
                if allowed {
                    ctx.selected_difficulty = *diff;
                    ctx.shortage_guidance = None;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    rebuild = true;
                }
            }
            CityAction::CyclePatron => {
                let idx = PatronGod::ALL
                    .iter()
                    .position(|&g| g == ctx.city.selected_patron)
                    .unwrap_or(0);
                ctx.city.selected_patron = PatronGod::ALL[(idx + 1) % PatronGod::ALL.len()];
                ctx.persist();
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                rebuild = true;
            }
            CityAction::CycleAmulet => {
                if ctx
                    .data
                    .amulets
                    .iter()
                    .all(|a| ctx.city.amulet_tier(&a.id) == 0)
                {
                    ctx.active_modal = ActiveModal::Amulets;
                    scroll_mem.modal_offset_y = 0.0;
                } else {
                    let s = &mut *ctx;
                    s.city.cycle_primary_amulet(&s.data.amulets);
                    ctx.persist();
                }
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                rebuild = true;
            }
            CityAction::ClaimLoginTribute => {
                if claim_login_tribute(&mut commands, &mut ctx, &sound_bank) {
                    rebuild = true;
                }
            }
            CityAction::CollectHarvest(building_id) => {
                if let Some(def) = ctx.data.building_by_id(building_id).cloned() {
                    let now = now_unix_secs();
                    let harvested = {
                        let s = &mut *ctx;
                        s.city.try_collect_harvest(&def, now, &s.data.balance)
                    };
                    if let Some(rewards) = harvested {
                        let bname = ctx.data.i18n.t(&def.name_key).to_string();
                        ctx.celebration_message = Some(
                            ctx.data
                                .i18n
                                .t_fmt("city.harvest.collected", &[("building", bname)]),
                        );
                        ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                        layout_mode.last_ready_harvests = count_ready_harvests(&ctx, now);
                        if !ctx.reduced_motion {
                            let (canvas_w, canvas_h) = compute_fjord_canvas_size(
                                layout_mode.window_size.x,
                                layout_mode.window_size.y,
                                layout_mode.is_portrait,
                            );
                            let (canvas_left, canvas_top) = if layout_mode.is_portrait {
                                let max_pan = (canvas_w - layout_mode.window_size.x).max(0.0);
                                let pan_x = scroll_mem
                                    .portrait_map_pan_x
                                    .unwrap_or_else(|| {
                                        compute_portrait_pan_for_x_pct(
                                            canvas_w,
                                            layout_mode.window_size.x,
                                            def.map_x_pct,
                                        )
                                    })
                                    .clamp(0.0, max_pan);
                                (
                                    -pan_x,
                                    compute_portrait_map_top_px(
                                        safe_area.top,
                                        layout_mode.portrait_bar_height,
                                    ),
                                )
                            } else {
                                (
                                    (layout_mode.window_size.x - canvas_w) * 0.5,
                                    (layout_mode.window_size.y - canvas_h) * 0.5,
                                )
                            };
                            let origin = Vec2::new(
                                (canvas_left + def.map_x_pct / 100.0 * canvas_w)
                                    .clamp(24.0, (layout_mode.window_size.x - 24.0).max(24.0)),
                                (canvas_top + def.map_y_pct / 100.0 * canvas_h)
                                    .clamp(48.0, (layout_mode.window_size.y - 48.0).max(48.0)),
                            );
                            let target = Vec2::new(layout_mode.window_size.x * 0.42, 26.0);
                            spawn_fjord_harvest_orbs(&mut commands, &vfx, origin, target, rewards);
                        }
                        ctx.persist();
                        play_sfx(&mut commands, &sound_bank, SfxKind::Upgrade);
                        haptics.send(HapticEvent(HapticKind::LightTap));
                        rebuild = true;
                    }
                }
            }
            CityAction::CollectAllHarvests => {
                let now = now_unix_secs();
                let (count, total_rewards) = {
                    let s = &mut *ctx;
                    s.city
                        .collect_all_harvests(&s.data.buildings, now, &s.data.balance)
                };
                if count > 0 {
                    ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
                        "city.harvest.collected_all",
                        &[("count", count.to_string())],
                    ));
                    ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                    layout_mode.last_ready_harvests = 0;
                    if !ctx.reduced_motion {
                        let origin = Vec2::new(
                            layout_mode.window_size.x * 0.50,
                            layout_mode.window_size.y * 0.55,
                        );
                        let target = Vec2::new(layout_mode.window_size.x * 0.42, 26.0);
                        spawn_fjord_harvest_orbs(
                            &mut commands,
                            &vfx,
                            origin,
                            target,
                            total_rewards,
                        );
                    }
                    ctx.persist();
                    play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                    haptics.send(HapticEvent(HapticKind::Victory));
                    rebuild = true;
                }
            }
            CityAction::StartExpedition => {
                if !ctx.city.is_mode_unlocked(PlayMode::Expedition) {
                    ctx.status_notice_key =
                        Some(PlayMode::Expedition.unlock_hint_key().to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    rebuild = true;
                    continue;
                }
                match ctx.start_or_resume_expedition() {
                    Ok(true) => {
                        next_state.set(AppState::Match3);
                        return;
                    }
                    Ok(false) => {
                        scroll_mem.modal_offset_y = 0.0;
                        rebuild = true;
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        rebuild = true;
                    }
                }
            }
            CityAction::StartValhallaBlitz => {
                if !ctx.city.is_mode_unlocked(PlayMode::ValhallaBlitz) {
                    ctx.status_notice_key =
                        Some(PlayMode::ValhallaBlitz.unlock_hint_key().to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    rebuild = true;
                    continue;
                }
                match ctx.start_valhalla_blitz() {
                    Ok(()) => {
                        next_state.set(AppState::Match3);
                        return;
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        rebuild = true;
                    }
                }
            }
            CityAction::StartEndless(mode) => match ctx.start_endless(*mode) {
                Ok(()) => {
                    next_state.set(AppState::Match3);
                    return;
                }
                Err(err_key) => {
                    ctx.status_notice_key = Some(err_key.to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    rebuild = true;
                }
            },
            CityAction::StartWeeklyChallenge => {
                if !ctx.city.is_mode_unlocked(PlayMode::WeeklyChallenge) {
                    ctx.status_notice_key =
                        Some(PlayMode::WeeklyChallenge.unlock_hint_key().to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    rebuild = true;
                    continue;
                }
                match ctx.start_weekly_challenge() {
                    Ok(()) => {
                        next_state.set(AppState::Match3);
                        return;
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        rebuild = true;
                    }
                }
            }
            CityAction::StartTrial(trial_id) => {
                if !ctx.city.is_mode_unlocked(PlayMode::YggdrasilTrials) {
                    ctx.status_notice_key =
                        Some(PlayMode::YggdrasilTrials.unlock_hint_key().to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    rebuild = true;
                    continue;
                }
                match ctx.start_trial(trial_id) {
                    Ok(()) => {
                        next_state.set(AppState::Match3);
                        return;
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        rebuild = true;
                    }
                }
            }
            CityAction::StartGauntlet => {
                if !ctx.city.is_mode_unlocked(PlayMode::BossRaids) {
                    ctx.status_notice_key = Some(PlayMode::BossRaids.unlock_hint_key().to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    rebuild = true;
                    continue;
                }
                match ctx.start_gauntlet() {
                    Ok(()) => {
                        next_state.set(AppState::Match3);
                        return;
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        rebuild = true;
                    }
                }
            }
            CityAction::PickExpeditionBoon(idx) => match ctx.continue_expedition_with_boon(*idx) {
                Ok(()) => {
                    next_state.set(AppState::Match3);
                    return;
                }
                Err(err_key) => {
                    ctx.status_notice_key = Some(err_key.to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    ctx.active_modal = ActiveModal::None;
                    scroll_mem.modal_offset_y = 0.0;
                    rebuild = true;
                }
            },
            CityAction::ToggleExpeditionOath => {
                if let Some(run) = ctx.active_expedition.as_mut() {
                    if run.pending_oath.is_some() {
                        run.oath_accepted = !run.oath_accepted;
                        play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                        ctx.persist();
                        rebuild = true;
                    }
                }
            }
            CityAction::EndExpedition => {
                if !ctx.confirm_end_expedition {
                    ctx.confirm_end_expedition = true;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    rebuild = true;
                    continue;
                }
                ctx.confirm_end_expedition = false;
                ctx.active_expedition = None;
                ctx.active_modal = ActiveModal::None;
                scroll_mem.modal_offset_y = 0.0;
                ctx.persist();
                rebuild = true;
            }
            CityAction::FightBoss(boss_id) => {
                if !ctx.city.is_mode_unlocked(PlayMode::BossRaids) {
                    ctx.status_notice_key = Some(PlayMode::BossRaids.unlock_hint_key().to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    rebuild = true;
                    continue;
                }
                match ctx.start_boss_raid(boss_id) {
                    Ok(()) => {
                        next_state.set(AppState::Match3);
                        return;
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        rebuild = true;
                    }
                }
            }
            CityAction::SelectPatron(god) => {
                ctx.city.selected_patron = *god;
                ctx.persist();
                play_sfx(&mut commands, &sound_bank, SfxKind::Upgrade);
                rebuild = true;
            }
            CityAction::UpgradePatronDevotion(god) => {
                match ctx.city.try_upgrade_patron_devotion(*god) {
                    Ok(tier) => {
                        let pname = ctx.data.i18n.t(god.name_key()).to_string();
                        ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
                            "patron.devotion.upgraded",
                            &[("patron", pname), ("tier", tier.to_string())],
                        ));
                        ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                        ctx.status_notice_key = None;
                        ctx.persist();
                        play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                        haptics.send(HapticEvent(HapticKind::Victory));
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        haptics.send(HapticEvent(HapticKind::Error));
                    }
                }
                rebuild = true;
            }
            CityAction::ClaimAchievement(ach_id) => {
                let achievements = ctx.data.achievements.clone();
                let buildings = ctx.data.buildings.clone();
                let boss_count = ctx.data.bosses.len();
                if ctx
                    .city
                    .try_claim_achievement(ach_id, &achievements, &buildings, boss_count)
                {
                    if let Some(ach) = achievements.iter().find(|a| a.id == *ach_id) {
                        let summary =
                            modals::format_reward_summary(&ctx.data.i18n, ach.reward, ach.glory);
                        ctx.celebration_message = Some(celebration_claim_line(
                            &ctx.data.i18n,
                            ctx.data.i18n.t(&ach.title_key).to_string(),
                            summary,
                        ));
                        ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                    }
                    ctx.status_notice_key = None;
                    ctx.persist();
                    play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                    rebuild = true;
                }
            }
            CityAction::ClaimAllAchievements => {
                let achievements = ctx.data.achievements.clone();
                let buildings = ctx.data.buildings.clone();
                let boss_count = ctx.data.bosses.len();
                let mut claimed_any = false;
                let mut total_res = wyrdstone_core::ResourceBundle::default();
                let mut total_glory = 0u32;
                for ach in &achievements {
                    if ctx.city.try_claim_achievement(
                        &ach.id,
                        &achievements,
                        &buildings,
                        boss_count,
                    ) {
                        claimed_any = true;
                        total_res.add(&ach.reward);
                        total_glory += ach.glory;
                    }
                }
                if claimed_any {
                    ctx.celebration_message = Some(modals::format_reward_summary(
                        &ctx.data.i18n,
                        total_res,
                        total_glory,
                    ));
                    ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                    ctx.status_notice_key = None;
                    ctx.persist();
                    play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                    rebuild = true;
                }
            }
            CityAction::PlayBuildingLevel(level_id) => {
                let is_unlocked = ctx
                    .data
                    .level_by_id(level_id)
                    .and_then(|l| ctx.data.building_by_id(&l.building_id))
                    .map(|b| ctx.city.is_building_unlocked(b))
                    .unwrap_or(false);
                if !is_unlocked {
                    ctx.status_notice_key = Some("city.panel.building.locked".to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    rebuild = true;
                } else {
                    match ctx.start_level(level_id) {
                        Ok(()) => {
                            if ctx.tutorial_step == 0 {
                                ctx.tutorial_step = 1;
                                ctx.persist();
                            }
                            next_state.set(AppState::Match3);
                            return;
                        }
                        Err(err_key) => {
                            ctx.status_notice_key = Some(err_key.to_string());
                            play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                            rebuild = true;
                        }
                    }
                }
            }
            CityAction::PlayDailyTrial => {
                if !ctx.city.is_mode_unlocked(PlayMode::DailyTrial) {
                    ctx.status_notice_key =
                        Some(PlayMode::DailyTrial.unlock_hint_key().to_string());
                } else if ctx.city.is_daily_available(today_day_index()) {
                    match ctx.start_daily_trial() {
                        Ok(()) => {
                            next_state.set(AppState::Match3);
                            return;
                        }
                        Err(err_key) => ctx.status_notice_key = Some(err_key.to_string()),
                    }
                } else {
                    ctx.status_notice_key = Some("city.panel.daily.done".to_string());
                }
                play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                rebuild = true;
            }
            CityAction::UpgradeBuilding(building_id) => {
                if let Some(def) = ctx.data.building_by_id(building_id).cloned() {
                    let upgrade_res = {
                        let s = &mut *ctx;
                        s.city.try_upgrade_building(&def, &s.data.balance)
                    };
                    match upgrade_res {
                        Ok(new_tier) => {
                            ctx.status_notice_key = None;
                            if ctx.tutorial_step == 2 {
                                ctx.tutorial_step = 3;
                            }
                            let bname = ctx.data.i18n.t(&def.name_key).to_string();
                            ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
                                "city.celebration.upgraded",
                                &[("building", bname), ("tier", new_tier.to_string())],
                            ));
                            ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                            layout_mode.last_ready_harvests =
                                count_ready_harvests(&ctx, now_unix_secs());
                            layout_mode.just_built_id = Some(def.id.clone());
                            // Close inspector so the player watches the building rise cleanly on the Fjord map.
                            layout_mode.inspector_open = false;
                            if new_tier == 1 && !ctx.city.seen_chapters.contains(&def.id) {
                                if let Some(dlg) = chapter_dialogue_for_building(&def.id) {
                                    ctx.city.seen_chapters.insert(def.id.clone());
                                    ctx.pending_dialogue = Some(dlg);
                                    layout_mode.pending_chapter_delay_secs = 1.15;
                                }
                            }
                            ctx.persist();
                            play_sfx(&mut commands, &sound_bank, SfxKind::Upgrade);
                            haptics.send(HapticEvent(HapticKind::Victory));
                        }
                        Err(err_key) => {
                            ctx.status_notice_key = Some(err_key.to_string());
                            play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                            haptics.send(HapticEvent(HapticKind::Error));
                        }
                    }
                    rebuild = true;
                }
            }
            CityAction::UpgradeWonder => {
                let res = {
                    let s = &mut *ctx;
                    s.city.try_upgrade_wonder(&s.data.buildings)
                };
                match res {
                    Ok((stage, glory, _tool)) => {
                        ctx.status_notice_key = None;
                        ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
                            "city.wonder.upgraded_toast",
                            &[
                                ("stage", stage.to_string()),
                                ("max", wyrdstone_core::WONDER_MAX_STAGE.to_string()),
                                ("glory", glory.to_string()),
                            ],
                        ));
                        ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                        ctx.persist();
                        play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                        haptics.send(HapticEvent(HapticKind::Victory));
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        haptics.send(HapticEvent(HapticKind::Error));
                    }
                }
                rebuild = true;
            }
            CityAction::AscendRealm => {
                if !ctx.city.can_ascend_realm(&ctx.data.buildings) {
                    ctx.status_notice_key = Some("city.ascension.locked".to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    haptics.send(HapticEvent(HapticKind::Error));
                    rebuild = true;
                    continue;
                }
                if !ctx.confirm_ascension {
                    ctx.confirm_ascension = true;
                    ctx.status_notice_key = None;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    rebuild = true;
                    continue;
                }
                ctx.confirm_ascension = false;
                let res = {
                    let s = &mut *ctx;
                    s.city.try_ascend_realm(&s.data.buildings, &s.data.balance)
                };
                match res {
                    Ok((new_era, glory_awarded)) => {
                        let realm_name = ctx
                            .data
                            .i18n
                            .t(ctx.city.realm_theme().name_key())
                            .to_string();
                        ctx.active_modal = ActiveModal::None;
                        layout_mode.inspector_open = false;
                        layout_mode.active_drawer = CityDrawer::None;
                        layout_mode.last_ready_harvests = 0;
                        ctx.status_notice_key = None;
                        ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
                            "city.ascension.celebration",
                            &[
                                ("realm", realm_name),
                                ("era", (new_era + 1).to_string()),
                                ("glory", glory_awarded.to_string()),
                            ],
                        ));
                        ctx.celebration_timer_secs = 4.5;
                        ctx.persist();
                        play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                        haptics.send(HapticEvent(HapticKind::Victory));
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        haptics.send(HapticEvent(HapticKind::Error));
                    }
                }
                rebuild = true;
            }
            CityAction::DrinkMead => {
                let drink_res = {
                    let s = &mut *ctx;
                    s.city.try_drink_mead(&s.data.balance)
                };
                match drink_res {
                    Ok(_) => {
                        ctx.status_notice_key = None;
                        ctx.persist();
                        play_sfx(&mut commands, &sound_bank, SfxKind::Upgrade);
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    }
                }
                rebuild = true;
            }
            CityAction::ClaimQuest(quest_id) => {
                if claim_quest_by_id(&mut commands, &mut ctx, &sound_bank, quest_id) {
                    haptics.send(HapticEvent(HapticKind::Victory));
                    rebuild = true;
                }
            }
            CityAction::ClaimEndlessDecree => {
                if claim_endless_decree_action(&mut commands, &mut ctx, &sound_bank) {
                    haptics.send(HapticEvent(HapticKind::Victory));
                    rebuild = true;
                }
            }
            CityAction::FocusActiveQuest => {
                match focus_active_quest(
                    &mut commands,
                    &mut ctx,
                    &sound_bank,
                    &mut layout_mode,
                    &mut scroll_mem,
                    &mut next_state,
                ) {
                    FocusQuestResult::LaunchedMatch3 => return,
                    FocusQuestResult::UpdatedHub(ok) => {
                        haptics.send(HapticEvent(if ok {
                            HapticKind::LightTap
                        } else {
                            HapticKind::Error
                        }));
                        rebuild = true;
                    }
                    FocusQuestResult::NoQuest => {}
                }
            }
            CityAction::FocusFjordMap => {
                if layout_mode.inspector_open || layout_mode.active_drawer != CityDrawer::None {
                    layout_mode.inspector_open = false;
                    layout_mode.active_drawer = CityDrawer::None;
                    ctx.status_notice_key = None;
                    ctx.shortage_guidance = None;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    haptics.send(HapticEvent(HapticKind::LightTap));
                    rebuild = true;
                }
            }
            CityAction::FocusResourceSource(kind) => {
                ctx.active_modal = ActiveModal::None;
                ctx.confirm_import_backup = false;
                ctx.confirm_end_expedition = false;
                ctx.confirm_ascension = false;
                ctx.status_notice_key = None;
                layout_mode.active_drawer = CityDrawer::None;
                scroll_mem.modal_offset_y = 0.0;
                scroll_mem.inspector_offset_y = 0.0;
                let source = ctx
                    .city
                    .best_source_for_resource(
                        *kind,
                        &ctx.data.buildings,
                        &ctx.data.levels,
                        Some(&ctx.selected_building_id),
                    )
                    .map(|(b, lvl, diff)| (b.id.clone(), diff, kind.amount_in(lvl.base_reward)));
                if let Some((bldg_id, diff, amount)) = source {
                    ctx.selected_building_id = bldg_id.clone();
                    ctx.selected_difficulty = diff;
                    sync_portrait_pan_for_building(&ctx, &layout_mode, &mut scroll_mem, &bldg_id);
                    ctx.shortage_guidance = Some((*kind, bldg_id, diff, amount));
                    layout_mode.inspector_open = true;
                    layout_mode.inspector_tab = InspectorTab::Raid;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    haptics.send(HapticEvent(HapticKind::LightTap));
                } else {
                    ctx.shortage_guidance = None;
                    let res_lbl = ctx.data.i18n.t(kind.label_key()).to_string();
                    ctx.celebration_message = Some(
                        ctx.data
                            .i18n
                            .t_fmt("city.shortage.none", &[("resource", res_lbl)]),
                    );
                    ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                }
                rebuild = true;
            }
            CityAction::HuntCollectionSource(source_id) => {
                ctx.active_modal = ActiveModal::None;
                ctx.confirm_import_backup = false;
                ctx.confirm_end_expedition = false;
                ctx.confirm_ascension = false;
                ctx.status_notice_key = None;
                ctx.shortage_guidance = None;
                layout_mode.active_drawer = CityDrawer::None;
                scroll_mem.modal_offset_y = 0.0;
                scroll_mem.inspector_offset_y = 0.0;
                if source_id == wyrdstone_core::DAILY_TRIAL_BUILDING_ID {
                    layout_mode.inspector_open = false;
                    if !ctx.city.is_mode_unlocked(PlayMode::DailyTrial) {
                        ctx.status_notice_key =
                            Some(PlayMode::DailyTrial.unlock_hint_key().to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    } else if ctx.city.is_daily_available(today_day_index())
                        && ctx.start_daily_trial().is_ok()
                    {
                        next_state.set(AppState::Match3);
                        return;
                    } else {
                        layout_mode.active_drawer = CityDrawer::Modes;
                        play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    }
                    rebuild = true;
                } else if let Some(b) = ctx.data.building_by_id(source_id).cloned() {
                    ctx.selected_building_id = b.id.clone();
                    ctx.selected_difficulty = 0;
                    sync_portrait_pan_for_building(&ctx, &layout_mode, &mut scroll_mem, &b.id);
                    layout_mode.inspector_open = true;
                    layout_mode.inspector_tab = InspectorTab::Raid;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    haptics.send(HapticEvent(HapticKind::LightTap));
                    rebuild = true;
                }
            }
            CityAction::ToggleDrawer(drawer) => {
                if *drawer == CityDrawer::Modes && ctx.city.unlocked_mode_count() == 0 {
                    ctx.status_notice_key =
                        Some(PlayMode::DailyTrial.unlock_hint_key().to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    rebuild = true;
                    continue;
                }
                layout_mode.inspector_open = false;
                layout_mode.active_drawer = if layout_mode.active_drawer == *drawer {
                    CityDrawer::None
                } else {
                    *drawer
                };
                scroll_mem.inspector_offset_y = 0.0;
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                rebuild = true;
            }
            CityAction::ToggleModal(modal) => {
                let gated_mode = match modal {
                    ActiveModal::Raids => Some(PlayMode::BossRaids),
                    ActiveModal::Trials => Some(PlayMode::YggdrasilTrials),
                    _ => None,
                };
                if let Some(mode) = gated_mode {
                    if !ctx.city.is_mode_unlocked(mode) {
                        ctx.status_notice_key = Some(mode.unlock_hint_key().to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        rebuild = true;
                        continue;
                    }
                }
                if ctx.active_modal == ActiveModal::ChapterDialogue {
                    ctx.pending_dialogue = None;
                }
                layout_mode.active_drawer = CityDrawer::None;
                ctx.toggle_modal(*modal);
                scroll_mem.modal_offset_y = 0.0;
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                rebuild = true;
            }
            CityAction::CloseModal => {
                if ctx.active_modal != ActiveModal::None {
                    if ctx.active_modal == ActiveModal::ChapterDialogue {
                        ctx.pending_dialogue = None;
                    }
                    if ctx.active_modal == ActiveModal::WelcomeBack {
                        ctx.pending_offline_vault = None;
                    }
                    ctx.active_modal = ActiveModal::None;
                    ctx.confirm_import_backup = false;
                    ctx.confirm_end_expedition = false;
                    ctx.confirm_ascension = false;
                    ctx.status_notice_key = None;
                    scroll_mem.modal_offset_y = 0.0;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    rebuild = true;
                }
            }
            CityAction::CraftTool(tool) => {
                if let Some(recipe) = ctx.data.tool_shop.iter().find(|r| r.tool == *tool).cloned() {
                    match ctx.city.try_craft_tool(&recipe) {
                        Ok(_) => {
                            let tool_label = ctx.data.i18n.t_fmt(
                                &recipe.name_key,
                                &[("count", ctx.city.tools.count(*tool).to_string())],
                            );
                            ctx.celebration_message = Some(
                                ctx.data
                                    .i18n
                                    .t_fmt("city.panel.shop.crafted", &[("tool", tool_label)]),
                            );
                            ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                            ctx.status_notice_key = None;
                            ctx.persist();
                            play_sfx(&mut commands, &sound_bank, SfxKind::Upgrade);
                            haptics.send(HapticEvent(HapticKind::Victory));
                        }
                        Err(err_key) => {
                            ctx.status_notice_key = Some(err_key.to_string());
                            play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                            haptics.send(HapticEvent(HapticKind::Error));
                        }
                    }
                    rebuild = true;
                }
            }
            CityAction::ClaimCollection(col_id) => {
                if let Some(col) = ctx
                    .data
                    .collections
                    .iter()
                    .find(|c| c.id == *col_id)
                    .cloned()
                {
                    let (reward_res, _, reward_glory) =
                        ctx.city.collection_claim_reward(&col, &ctx.data.balance);
                    let claimed = {
                        let s = &mut *ctx;
                        s.city.try_claim_collection(&col, &s.data.balance)
                    };
                    if claimed {
                        let summary =
                            modals::format_reward_summary(&ctx.data.i18n, reward_res, reward_glory);
                        ctx.celebration_message = Some(celebration_claim_line(
                            &ctx.data.i18n,
                            ctx.data.i18n.t(&col.name_key).to_string(),
                            summary,
                        ));
                        ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                        ctx.status_notice_key = None;
                        ctx.persist();
                        play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                        rebuild = true;
                    }
                }
            }
            CityAction::ClaimAllCollections => {
                let (claimed_any, total_res, total_glory) = {
                    let s = &mut *ctx;
                    let mut claimed_any = false;
                    let mut total_res = wyrdstone_core::ResourceBundle::default();
                    let mut total_glory = 0u32;
                    for col in &s.data.collections {
                        let (res, _, glory) = s.city.collection_claim_reward(col, &s.data.balance);
                        if s.city.try_claim_collection(col, &s.data.balance) {
                            claimed_any = true;
                            total_res.add(&res);
                            total_glory = total_glory.saturating_add(glory);
                        }
                    }
                    (claimed_any, total_res, total_glory)
                };
                if claimed_any {
                    ctx.celebration_message = Some(modals::format_reward_summary(
                        &ctx.data.i18n,
                        total_res,
                        total_glory,
                    ));
                    ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                    ctx.status_notice_key = None;
                    ctx.persist();
                    play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                    rebuild = true;
                }
            }
            CityAction::CraftOrEquipAmulet(amulet_id) => {
                if ctx.city.equipped_amulet.as_deref() == Some(amulet_id.as_str()) {
                    continue;
                }
                if let Some(amulet) = ctx.data.amulet_by_id(amulet_id).cloned() {
                    let res = {
                        let s = &mut *ctx;
                        s.city.try_craft_amulet(&amulet, &s.data.balance)
                    };
                    match res {
                        Ok(()) => {
                            ctx.status_notice_key = None;
                            ctx.persist();
                            play_sfx(&mut commands, &sound_bank, SfxKind::Upgrade);
                            haptics.send(HapticEvent(HapticKind::Victory));
                        }
                        Err(err_key) => {
                            ctx.status_notice_key = Some(err_key.to_string());
                            play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                            haptics.send(HapticEvent(HapticKind::Error));
                        }
                    }
                    rebuild = true;
                }
            }
            CityAction::EquipSecondaryAmulet(amulet_id) => {
                match ctx.city.try_equip_secondary_amulet(amulet_id) {
                    Ok(()) => {
                        ctx.status_notice_key = None;
                        ctx.persist();
                        play_sfx(&mut commands, &sound_bank, SfxKind::Upgrade);
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    }
                }
                rebuild = true;
            }
            CityAction::BrewWarDraught(draught) => {
                match ctx.city.try_brew_war_draught(*draught) {
                    Ok(()) => {
                        ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
                            "city.panel.shop.brewed",
                            &[("name", ctx.data.i18n.t(draught.name_key()).to_string())],
                        ));
                        ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                        ctx.status_notice_key = None;
                        ctx.persist();
                        play_sfx(&mut commands, &sound_bank, SfxKind::Upgrade);
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    }
                }
                rebuild = true;
            }
            CityAction::UpgradeAmulet(amulet_id) => {
                if let Some(amulet) = ctx.data.amulet_by_id(amulet_id).cloned() {
                    let res = {
                        let s = &mut *ctx;
                        s.city.try_upgrade_amulet(&amulet, &s.data.balance)
                    };
                    match res {
                        Ok(_) => {
                            ctx.status_notice_key = None;
                            ctx.persist();
                            play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                        }
                        Err(err_key) => {
                            ctx.status_notice_key = Some(err_key.to_string());
                            play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        }
                    }
                    rebuild = true;
                }
            }
            CityAction::AdvanceTutorial => {
                ctx.tutorial_step = ctx.tutorial_step.saturating_add(1).min(3);
                ctx.persist();
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                rebuild = true;
            }
            CityAction::ToggleColorblind => {
                ctx.confirm_import_backup = false;
                ctx.colorblind_mode = !ctx.colorblind_mode;
                ctx.persist();
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                rebuild = true;
            }
            CityAction::ToggleFastAnim => {
                ctx.confirm_import_backup = false;
                ctx.fast_animations = !ctx.fast_animations;
                ctx.persist();
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                rebuild = true;
            }
            CityAction::ToggleReducedMotion => {
                ctx.confirm_import_backup = false;
                ctx.reduced_motion = !ctx.reduced_motion;
                ctx.persist();
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                rebuild = true;
            }
            CityAction::CycleBgmVolume => {
                ctx.confirm_import_backup = false;
                cycle_bgm_volume(&mut ctx, &mut sound_bank, &mut bgm_sinks);
                rebuild = true;
            }
            CityAction::CycleSfxVolume => {
                ctx.confirm_import_backup = false;
                cycle_sfx_volume(&mut ctx, &mut sound_bank);
                play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                rebuild = true;
            }
            CityAction::ExportBackup => match ctx.export_backup() {
                Ok(dest_path) => {
                    ctx.confirm_import_backup = false;
                    ctx.status_notice_key = None;
                    ctx.celebration_message = Some(
                        ctx.data
                            .i18n
                            .t_fmt("city.panel.backup.exported_path", &[("path", dest_path)]),
                    );
                    ctx.celebration_timer_secs = BACKUP_NOTICE_DURATION_SECS;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Upgrade);
                    rebuild = true;
                }
                Err(err_key) => {
                    ctx.status_notice_key = Some(err_key.to_string());
                    play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                    rebuild = true;
                }
            },
            CityAction::ImportBackup => {
                if !ctx.confirm_import_backup {
                    ctx.confirm_import_backup = true;
                    ctx.status_notice_key = None;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    rebuild = true;
                    continue;
                }
                ctx.confirm_import_backup = false;
                match ctx.import_backup() {
                    Ok(()) => {
                        sound_bank.muted = ctx.audio_muted;
                        sound_bank.bgm_volume = ctx.bgm_volume;
                        sound_bank.sfx_volume = ctx.sfx_volume;
                        let target_vol = if sound_bank.muted {
                            0.0
                        } else {
                            sound_bank.bgm_volume
                        };
                        for sink in bgm_sinks.iter_mut() {
                            sink.set_volume(target_vol);
                        }
                        layout_mode.last_muted = sound_bank.muted;
                        layout_mode.last_displayed_energy = ctx.city.energy;
                        layout_mode.last_ready_harvests =
                            count_ready_harvests(&ctx, now_unix_secs());
                        if ctx.city.unlocked_mode_count() == 0
                            && layout_mode.active_drawer == CityDrawer::Modes
                        {
                            layout_mode.active_drawer = CityDrawer::None;
                        }
                        ctx.status_notice_key = None;
                        ctx.celebration_message =
                            Some(ctx.data.i18n.t("city.panel.backup.imported").to_string());
                        ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                        ctx.announce_kept_copy();
                        play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                        rebuild = true;
                    }
                    Err(err_key) => {
                        ctx.status_notice_key = Some(err_key.to_string());
                        play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                        rebuild = true;
                    }
                }
            }
            CityAction::ToggleLanguage => {
                ctx.confirm_import_backup = false;
                ctx.data.i18n.toggle_language();
                ctx.persist();
                rebuild = true;
            }
            CityAction::ToggleAudio => {
                ctx.confirm_import_backup = false;
                toggle_mute(&mut ctx, &mut sound_bank, &mut bgm_sinks);
                rebuild = true;
            }
            #[cfg(not(target_os = "android"))]
            CityAction::ToggleFullscreen => {
                ctx.confirm_import_backup = false;
                #[cfg(target_arch = "wasm32")]
                {
                    crate::platform::toggle_web_fullscreen();
                    layout_mode.last_fullscreen = crate::platform::is_web_fullscreen();
                }
                #[cfg(not(target_arch = "wasm32"))]
                if let Ok(mut win) = windows.get_single_mut() {
                    let next_mode = match win.mode {
                        WindowMode::Windowed => {
                            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                        }
                        _ => WindowMode::Windowed,
                    };
                    layout_mode.last_fullscreen = !matches!(next_mode, WindowMode::Windowed);
                    win.mode = next_mode;
                }
                rebuild = true;
            }
            #[cfg(target_arch = "wasm32")]
            CityAction::EnterFullscreen(ori) => {
                ctx.confirm_import_backup = false;
                crate::platform::enter_web_fullscreen(*ori);
                layout_mode.last_fullscreen = crate::platform::is_web_fullscreen();
                rebuild = true;
            }
            CityAction::ClaimOfflineVault => {
                if let Some(rewards) =
                    claim_offline_vault_action(&mut commands, &mut ctx, &sound_bank)
                {
                    layout_mode.last_ready_harvests = 0;
                    if !ctx.reduced_motion {
                        let origin = Vec2::new(
                            layout_mode.window_size.x * 0.50,
                            layout_mode.window_size.y * 0.52,
                        );
                        let target = Vec2::new(layout_mode.window_size.x * 0.42, 26.0);
                        spawn_fjord_harvest_orbs(&mut commands, &vfx, origin, target, rewards);
                    }
                    haptics.send(HapticEvent(HapticKind::Victory));
                }
                rebuild = true;
            }
            CityAction::ClaimBounty(idx) => {
                if let Some((reward, xp)) = ctx.city.try_claim_bounty(*idx) {
                    let summary = modals::format_reward_summary(&ctx.data.i18n, reward, 0);
                    ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
                        "city.bounties.claimed_toast",
                        &[("reward", summary), ("xp", xp.to_string())],
                    ));
                    ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                    ctx.status_notice_key = None;
                    ctx.persist();
                    play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                    haptics.send(HapticEvent(HapticKind::Victory));
                    rebuild = true;
                }
            }
            CityAction::ClaimAllBounties => {
                let mut claimed_count = 0u32;
                let mut total_res = wyrdstone_core::ResourceBundle::default();
                let mut total_xp = 0u32;
                let count = ctx.city.daily_bounties.bounties.len();
                for idx in 0..count {
                    if let Some((reward, xp)) = ctx.city.try_claim_bounty(idx) {
                        claimed_count += 1;
                        total_res.add(&reward);
                        total_xp = total_xp.saturating_add(xp);
                    }
                }
                if claimed_count > 0 {
                    let summary = modals::format_reward_summary(&ctx.data.i18n, total_res, 0);
                    ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
                        "city.bounties.claimed_all_toast",
                        &[
                            ("count", claimed_count.to_string()),
                            ("reward", summary),
                            ("xp", total_xp.to_string()),
                        ],
                    ));
                    ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                    ctx.status_notice_key = None;
                    ctx.persist();
                    play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                    haptics.send(HapticEvent(HapticKind::Victory));
                    rebuild = true;
                }
            }
            CityAction::ClaimSkaldTier(tier) => {
                if let Some((reward, _, glory)) = ctx.city.try_claim_skald_tier(*tier) {
                    let summary = modals::format_reward_summary(&ctx.data.i18n, reward, glory);
                    ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
                        "city.skald_pass.claimed_toast",
                        &[("tier", tier.to_string()), ("reward", summary)],
                    ));
                    ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                    ctx.status_notice_key = None;
                    ctx.persist();
                    play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                    haptics.send(HapticEvent(HapticKind::Victory));
                    rebuild = true;
                }
            }
            CityAction::ClaimAllSkaldTiers => {
                let (count, total_res, _tools, total_glory) = ctx.city.try_claim_all_skald_tiers();
                if count > 0 {
                    let summary =
                        modals::format_reward_summary(&ctx.data.i18n, total_res, total_glory);
                    ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
                        "city.skald_pass.claimed_all_toast",
                        &[("count", count.to_string()), ("reward", summary)],
                    ));
                    ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                    ctx.status_notice_key = None;
                    ctx.persist();
                    play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                    haptics.send(HapticEvent(HapticKind::Victory));
                    rebuild = true;
                }
            }
            CityAction::AdvanceSkaldCycle => {
                if ctx.city.try_advance_skald_cycle() {
                    let cycle_num = ctx.city.skald_pass.cycle + 1;
                    let bonus_pct = ctx
                        .city
                        .skald_pass
                        .cycle
                        .saturating_mul(wyrdstone_core::retention::SKALD_PASS_CYCLE_BONUS_PCT)
                        .min(wyrdstone_core::retention::SKALD_PASS_CYCLE_MAX_BONUS_PCT);
                    ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
                        "city.skald_pass.cycle_started",
                        &[
                            ("cycle", cycle_num.to_string()),
                            ("bonus", bonus_pct.to_string()),
                        ],
                    ));
                    ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
                    ctx.status_notice_key = None;
                    ctx.persist();
                    play_sfx(&mut commands, &sound_bank, SfxKind::Victory);
                    haptics.send(HapticEvent(HapticKind::Victory));
                    rebuild = true;
                }
            }
            CityAction::OpenVoyage => {
                if ctx.open_voyage() {
                    play_sfx(&mut commands, &sound_bank, SfxKind::Upgrade);
                    next_state.set(AppState::Voyage);
                    return;
                }
            }
            CityAction::ShowVoyageHint => {
                ctx.status_notice_key = Some(PlayMode::Voyage.unlock_hint_key().to_string());
                play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                rebuild = true;
            }
            CityAction::ShowWonderHint => {
                ctx.status_notice_key = Some("city.wonder.locked".to_string());
                play_sfx(&mut commands, &sound_bank, SfxKind::Invalid);
                rebuild = true;
            }
            CityAction::ShowFlameInfo => {
                let flame = ctx.city.valhalla_flame_tier();
                if flame != wyrdstone_core::ValhallaFlameTier::None {
                    let title = ctx.data.i18n.t_fmt(
                        "city.header.flame",
                        &[
                            ("tier", ctx.data.i18n.t(flame.name_key()).to_string()),
                            ("streak", ctx.city.stats.win_streak.to_string()),
                        ],
                    );
                    let desc = ctx.data.i18n.t(flame.desc_key()).to_string();
                    ctx.celebration_message =
                        Some(celebration_claim_line(&ctx.data.i18n, title, desc));
                    ctx.celebration_timer_secs = 4.5;
                    play_sfx(&mut commands, &sound_bank, SfxKind::Swap);
                    rebuild = true;
                }
            }
            CityAction::BackToTitle => {
                ctx.active_modal = ActiveModal::None;
                next_state.set(AppState::Title);
                return;
            }
        }
    }

    let newly_unlocked =
        wyrdstone_core::newly_unlocked_modes(before_modes_mask, ctx.city.unlocked_modes_mask());
    if !newly_unlocked.is_empty() {
        apply_mode_unlock_celebration(&mut ctx, &newly_unlocked, 5.0);
        rebuild = true;
    }

    #[cfg(not(target_os = "android"))]
    {
        #[cfg(target_arch = "wasm32")]
        let is_fs = crate::platform::is_web_fullscreen();
        #[cfg(not(target_arch = "wasm32"))]
        let is_fs = windows
            .get_single()
            .map(|win| !matches!(win.mode, WindowMode::Windowed))
            .unwrap_or(layout_mode.last_fullscreen);
        if is_fs != layout_mode.last_fullscreen {
            layout_mode.last_fullscreen = is_fs;
            rebuild = true;
        }
    }

    if rebuild {
        // The buttons are replaced, so a press armed on one of them can never complete.
        layout_mode.press_arm = PressArm::default();
        layout_mode.last_map_size = Vec2::ZERO;
        layout_mode.last_top_bar_height = 0.0;
        layout_mode.last_canvas_window_size = layout_mode.window_size;
        for entity in &roots {
            commands.entity(entity).try_despawn_recursive();
        }
        let just_built = layout_mode.just_built_id.take();
        spawn_city_tree(
            &mut commands,
            &ctx,
            &fjord_art,
            &vfx,
            &sound_bank,
            &scroll_mem,
            layout_mode.hud_mode,
            #[cfg(not(target_os = "android"))]
            layout_mode.last_fullscreen,
            layout_mode.window_size.x,
            layout_mode.window_size.y,
            *safe_area,
            layout_mode.portrait_bar_height,
            layout_mode.active_drawer,
            layout_mode.inspector_open,
            layout_mode.inspector_tab,
            just_built.as_deref(),
        );
    }
}

enum FocusQuestResult {
    NoQuest,
    UpdatedHub(bool),
    LaunchedMatch3,
}

/// Tells the player about bounties paid automatically at the last day change.
fn announce_bounty_payout(ctx: &mut GameContext) -> bool {
    if ctx.pending_bounty_payout.is_zero() || ctx.active_modal != ActiveModal::None {
        return false;
    }
    let paid = std::mem::take(&mut ctx.pending_bounty_payout);
    let summary = modals::format_reward_items(&ctx.data.i18n, paid, 0);
    let xp = std::mem::take(&mut ctx.pending_bounty_xp).to_string();
    ctx.celebration_message = Some(ctx.data.i18n.t_fmt(
        "city.bounties.auto_paid_toast",
        &[("reward", summary), ("xp", xp)],
    ));
    ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
    true
}

fn claim_quest_by_id(
    commands: &mut Commands,
    ctx: &mut GameContext,
    sound_bank: &SoundBank,
    quest_id: &str,
) -> bool {
    let Some(quest) = ctx.data.quests.iter().find(|q| q.id == quest_id).cloned() else {
        return false;
    };
    let claimed = {
        let s = &mut *ctx;
        s.city.try_claim_quest(&quest, &s.data.balance)
    };
    if claimed {
        let summary = modals::format_reward_summary(
            &ctx.data.i18n,
            quest.reward,
            ctx.data.balance.quest_glory,
        );
        ctx.celebration_message = Some(celebration_claim_line(
            &ctx.data.i18n,
            ctx.data.i18n.t(&quest.title_key).to_string(),
            summary,
        ));
        ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
        ctx.status_notice_key = None;
        ctx.persist();
        play_sfx(commands, sound_bank, SfxKind::Upgrade);
        return true;
    }
    false
}

fn claim_endless_decree_action(
    commands: &mut Commands,
    ctx: &mut GameContext,
    sound_bank: &SoundBank,
) -> bool {
    let decree_num = ctx.city.endless_decree.decree_number();
    let claimed = {
        let s = &mut *ctx;
        s.city.try_claim_endless_decree(&s.data.quests)
    };
    let Some((res, tool_opt, glory)) = claimed else {
        return false;
    };
    let mut summary = modals::format_reward_summary(&ctx.data.i18n, res, glory);
    if let Some(tool) = tool_opt {
        if let Some(recipe) = ctx.data.tool_shop.iter().find(|r| r.tool == tool) {
            let plus_one = ctx
                .data
                .i18n
                .t_fmt("match3.popup.score", &[("n", "1".to_string())]);
            let tool_lbl = ctx
                .data
                .i18n
                .t_fmt(&recipe.name_key, &[("count", plus_one)]);
            summary = ctx.data.i18n.t_fmt(
                "ui.reward.append_item",
                &[("base", summary), ("item", tool_lbl)],
            );
        }
    }
    let title = ctx
        .data
        .i18n
        .t_fmt("city.decree.banner", &[("num", decree_num.to_string())]);
    ctx.celebration_message = Some(celebration_claim_line(&ctx.data.i18n, title, summary));
    ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
    ctx.status_notice_key = None;
    ctx.persist();
    play_sfx(commands, sound_bank, SfxKind::Victory);
    true
}

fn focus_active_quest(
    commands: &mut Commands,
    ctx: &mut GameContext,
    sound_bank: &SoundBank,
    layout_mode: &mut CityLayoutMode,
    scroll_mem: &mut UiScrollMemory,
    next_state: &mut NextState<AppState>,
) -> FocusQuestResult {
    let Some(quest) = ctx.city.active_quest(&ctx.data.quests).cloned() else {
        ctx.status_notice_key = None;
        ctx.shortage_guidance = None;
        match ctx.city.endless_decree.kind() {
            EndlessDecreeKind::DefeatBosses => {
                if !ctx.city.is_mode_unlocked(PlayMode::BossRaids) {
                    layout_mode.inspector_open = false;
                    layout_mode.active_drawer = CityDrawer::None;
                    ctx.status_notice_key = Some(PlayMode::BossRaids.unlock_hint_key().to_string());
                    play_sfx(commands, sound_bank, SfxKind::Invalid);
                    return FocusQuestResult::UpdatedHub(false);
                }
                ctx.active_modal = ActiveModal::Raids;
                scroll_mem.modal_offset_y = 0.0;
                play_sfx(commands, sound_bank, SfxKind::Swap);
                return FocusQuestResult::UpdatedHub(true);
            }
            EndlessDecreeKind::CompleteExpeditionWaves => {
                if !ctx.city.is_mode_unlocked(PlayMode::Expedition) {
                    layout_mode.inspector_open = false;
                    layout_mode.active_drawer = CityDrawer::None;
                    ctx.status_notice_key =
                        Some(PlayMode::Expedition.unlock_hint_key().to_string());
                    play_sfx(commands, sound_bank, SfxKind::Invalid);
                    return FocusQuestResult::UpdatedHub(false);
                }
                layout_mode.inspector_open = false;
                layout_mode.active_drawer = CityDrawer::Modes;
                scroll_mem.inspector_offset_y = 0.0;
                play_sfx(commands, sound_bank, SfxKind::Swap);
                return FocusQuestResult::UpdatedHub(true);
            }
            EndlessDecreeKind::WinRaids
            | EndlessDecreeKind::ClearRunes
            | EndlessDecreeKind::TriggerBoostersOrFury
            | EndlessDecreeKind::EarnScore => {
                let target_bldg = ctx
                    .data
                    .buildings
                    .iter()
                    .find(|b| ctx.city.is_building_unlocked(b))
                    .map(|b| b.id.clone())
                    .unwrap_or_else(|| wyrdstone_core::HUB_BUILDING_ID.to_string());
                sync_portrait_pan_for_building(ctx, layout_mode, scroll_mem, &target_bldg);
                ctx.selected_building_id = target_bldg;
                ctx.selected_difficulty = 0;
                layout_mode.active_drawer = CityDrawer::None;
                layout_mode.inspector_open = true;
                layout_mode.inspector_tab = InspectorTab::Raid;
                scroll_mem.inspector_offset_y = 0.0;
                play_sfx(commands, sound_bank, SfxKind::Swap);
                return FocusQuestResult::UpdatedHub(true);
            }
        }
    };
    ctx.status_notice_key = None;
    ctx.shortage_guidance = None;
    match &quest.condition {
        QuestCondition::WinBuildingLevel { building_id, .. }
        | QuestCondition::ReachBuildingTier { building_id, .. } => {
            sync_portrait_pan_for_building(ctx, layout_mode, scroll_mem, building_id);
            ctx.selected_building_id = building_id.clone();
            ctx.selected_difficulty = 0;
            layout_mode.active_drawer = CityDrawer::None;
            layout_mode.inspector_open = true;
            layout_mode.inspector_tab = InspectorTab::Raid;
            scroll_mem.inspector_offset_y = 0.0;
            play_sfx(commands, sound_bank, SfxKind::Swap);
            FocusQuestResult::UpdatedHub(true)
        }
        QuestCondition::WinSpecificLevel { level_id } => {
            let Some(level) = ctx.data.level_by_id(level_id).cloned() else {
                return FocusQuestResult::NoQuest;
            };
            let diff = ctx
                .data
                .building_by_id(&level.building_id)
                .map(|b| {
                    if b.legendary_level_id.as_deref() == Some(level_id.as_str()) {
                        2
                    } else if b.mastery_level_id.as_deref() == Some(level_id.as_str()) {
                        1
                    } else {
                        0
                    }
                })
                .unwrap_or(0);
            ctx.selected_building_id = level.building_id.clone();
            sync_portrait_pan_for_building(ctx, layout_mode, scroll_mem, &level.building_id);
            ctx.selected_difficulty = diff;
            layout_mode.active_drawer = CityDrawer::None;
            layout_mode.inspector_open = true;
            layout_mode.inspector_tab = InspectorTab::Raid;
            scroll_mem.inspector_offset_y = 0.0;
            play_sfx(commands, sound_bank, SfxKind::Swap);
            FocusQuestResult::UpdatedHub(true)
        }
        QuestCondition::CraftAnyAmulet => {
            ctx.active_modal = ActiveModal::Amulets;
            scroll_mem.modal_offset_y = 0.0;
            play_sfx(commands, sound_bank, SfxKind::Swap);
            FocusQuestResult::UpdatedHub(true)
        }
        QuestCondition::ClaimAnyCollection => {
            ctx.active_modal = ActiveModal::Collections;
            scroll_mem.modal_offset_y = 0.0;
            play_sfx(commands, sound_bank, SfxKind::Swap);
            FocusQuestResult::UpdatedHub(true)
        }
        QuestCondition::DefeatBosses { .. } => {
            if !ctx.city.is_mode_unlocked(PlayMode::BossRaids) {
                layout_mode.inspector_open = false;
                layout_mode.active_drawer = CityDrawer::None;
                ctx.status_notice_key = Some(PlayMode::BossRaids.unlock_hint_key().to_string());
                play_sfx(commands, sound_bank, SfxKind::Invalid);
                return FocusQuestResult::UpdatedHub(false);
            }
            ctx.active_modal = ActiveModal::Raids;
            scroll_mem.modal_offset_y = 0.0;
            play_sfx(commands, sound_bank, SfxKind::Swap);
            FocusQuestResult::UpdatedHub(true)
        }
        QuestCondition::CompleteDailyTrials { .. } => {
            if !ctx.city.is_mode_unlocked(PlayMode::DailyTrial) {
                layout_mode.inspector_open = false;
                layout_mode.active_drawer = CityDrawer::None;
                ctx.status_notice_key = Some(PlayMode::DailyTrial.unlock_hint_key().to_string());
                play_sfx(commands, sound_bank, SfxKind::Invalid);
                return FocusQuestResult::UpdatedHub(false);
            }
            if ctx.city.is_daily_available(today_day_index()) && ctx.start_daily_trial().is_ok() {
                next_state.set(AppState::Match3);
                return FocusQuestResult::LaunchedMatch3;
            }
            layout_mode.inspector_open = false;
            layout_mode.active_drawer = CityDrawer::None;
            ctx.status_notice_key = Some("city.panel.daily.done".to_string());
            play_sfx(commands, sound_bank, SfxKind::Invalid);
            FocusQuestResult::UpdatedHub(false)
        }
        QuestCondition::ReachExpeditionWave { .. } => {
            if !ctx.city.is_mode_unlocked(PlayMode::Expedition) {
                layout_mode.inspector_open = false;
                layout_mode.active_drawer = CityDrawer::None;
                ctx.status_notice_key = Some(PlayMode::Expedition.unlock_hint_key().to_string());
                play_sfx(commands, sound_bank, SfxKind::Invalid);
                return FocusQuestResult::UpdatedHub(false);
            }
            match ctx.start_or_resume_expedition() {
                Ok(true) => {
                    next_state.set(AppState::Match3);
                    FocusQuestResult::LaunchedMatch3
                }
                Ok(false) => {
                    scroll_mem.modal_offset_y = 0.0;
                    FocusQuestResult::UpdatedHub(true)
                }
                Err(err_key) => {
                    layout_mode.inspector_open = false;
                    layout_mode.active_drawer = CityDrawer::None;
                    ctx.status_notice_key = Some(err_key.to_string());
                    play_sfx(commands, sound_bank, SfxKind::Invalid);
                    FocusQuestResult::UpdatedHub(false)
                }
            }
        }
    }
}

/// Updates the desktop Fjord hover tooltip bar in-place without rebuilding the hub UI.
pub fn update_city_hover_tooltip(
    ctx: Res<GameContext>,
    layout_mode: Res<CityLayoutMode>,
    targets: Query<(&Interaction, &CityTooltipTarget)>,
    mut bar_q: Query<&mut Node, With<FjordTooltipBar>>,
    mut text_q: Query<&mut Text, With<FjordTooltipText>>,
) {
    let hovered_tip = if layout_mode.hud_mode.is_mobile() || ctx.active_modal != ActiveModal::None {
        None
    } else {
        targets
            .iter()
            .find(|(interaction, _)| **interaction == Interaction::Hovered)
            .map(|(_, tip)| tip.0.as_str())
    };
    for mut node in &mut bar_q {
        let want = if hovered_tip.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    if let Some(tip) = hovered_tip {
        for mut text in &mut text_q {
            if text.0 != tip {
                text.0 = tip.to_string();
            }
        }
    }
}

fn spawn_fjord_harvest_orbs(
    commands: &mut Commands,
    vfx: &VfxTextures,
    origin_px: Vec2,
    target_px: Vec2,
    rewards: wyrdstone_core::ResourceBundle,
) {
    let icons = [
        (rewards.wood, vfx.icon_wood.clone()),
        (rewards.stone, vfx.icon_stone.clone()),
        (rewards.gold, vfx.icon_gold.clone()),
        (rewards.mead, vfx.icon_mead.clone()),
    ];
    let mut idx = 0usize;
    for (amt, icon) in icons {
        if amt == 0 {
            continue;
        }
        let spread = (idx as f32 - 1.5) * 38.0;
        let start = origin_px + Vec2::new(spread * 0.45, (idx % 2) as f32 * 10.0 - 5.0);
        let mid = start.lerp(target_px, 0.45);
        let control = mid + Vec2::new(spread * 1.4, -46.0 - (idx as f32 * 12.0));
        let duration = 0.50 + idx as f32 * 0.05;
        commands.spawn((
            CityTransientVfx,
            FjordHarvestOrb {
                start_px: start,
                control_px: control,
                target_px: target_px + Vec2::new(spread * 0.3, 0.0),
                elapsed: 0.0,
                duration,
            },
            ImageNode::new(icon),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(start.x - 12.0),
                top: Val::Px(start.y - 12.0),
                width: Val::Px(24.0),
                height: Val::Px(24.0),
                ..default()
            },
            PickingBehavior::IGNORE,
            GlobalZIndex(60),
        ));
        idx += 1;
    }
}

/// Animates Fjord passive harvest resource orbs arcing cleanly to the top HUD bar.
pub fn animate_fjord_harvest_orbs(
    mut commands: Commands,
    time: Res<Time>,
    mut orbs: Query<(Entity, &mut FjordHarvestOrb, &mut Node, &mut ImageNode)>,
) {
    let dt = time.delta_secs();
    for (entity, mut orb, mut node, mut img) in &mut orbs {
        orb.elapsed += dt;
        let u = (orb.elapsed / orb.duration).clamp(0.0, 1.0);
        if u >= 1.0 {
            commands.entity(entity).try_despawn_recursive();
            continue;
        }
        let t = u * u * (3.0 - 2.0 * u);
        let inv = 1.0 - t;
        let pos =
            orb.start_px * (inv * inv) + orb.control_px * (2.0 * inv * t) + orb.target_px * (t * t);
        let size = 24.0 + (u * std::f32::consts::PI).sin() * 6.0;
        node.left = Val::Px(pos.x - size * 0.5);
        node.top = Val::Px(pos.y - size * 0.5);
        node.width = Val::Px(size);
        node.height = Val::Px(size);
        let alpha = if u < 0.78 {
            1.0
        } else {
            (1.0 - (u - 0.78) / 0.22).max(0.0)
        };
        img.color = Color::WHITE.with_alpha(alpha);
    }
}

fn claim_offline_vault_action(
    commands: &mut Commands,
    ctx: &mut GameContext,
    sound_bank: &SoundBank,
) -> Option<wyrdstone_core::ResourceBundle> {
    // Already credited when it was computed: this only closes the receipt.
    let summary = ctx.pending_offline_vault.take()?;
    let reward_str = modals::format_reward_summary(&ctx.data.i18n, summary.rewards, 0);
    ctx.celebration_message = Some(
        ctx.data
            .i18n
            .t_fmt("city.vault.claimed", &[("reward", reward_str)]),
    );
    ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
    ctx.active_modal = ActiveModal::None;
    ctx.status_notice_key = None;
    play_sfx(commands, sound_bank, SfxKind::Victory);
    Some(summary.rewards)
}

fn claim_login_tribute(
    commands: &mut Commands,
    ctx: &mut GameContext,
    sound_bank: &SoundBank,
) -> bool {
    let claim = ctx
        .city
        .try_claim_login_tribute_with(today_day_index(), &ctx.data.balance);
    if let Some((day, res, _tool)) = claim {
        let summary = modals::format_reward_summary(&ctx.data.i18n, res, 0);
        let title = ctx
            .data
            .i18n
            .t_fmt("city.panel.tribute.day", &[("day", day.to_string())]);
        ctx.celebration_message = Some(celebration_claim_line(&ctx.data.i18n, title, summary));
        ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
        ctx.status_notice_key = None;
        ctx.persist();
        play_sfx(commands, sound_bank, SfxKind::Victory);
        return true;
    }
    false
}

fn chapter_dialogue_for_building(building_id: &str) -> Option<ChapterDialogue> {
    let speaker = match building_id {
        wyrdstone_core::HUB_BUILDING_ID | "watchtower" => "jarl",
        "forge" | "meadery" => "brokk",
        "longship_dock" | "odin_shrine" => "volva",
        _ => return None,
    };
    Some(ChapterDialogue {
        speaker: speaker.to_string(),
        title_key: format!("chapter.{building_id}.title"),
        line1_key: format!("chapter.{building_id}.line1"),
        line2_key: format!("chapter.{building_id}.line2"),
    })
}

/// Animates gentle falling snow, aurora borealis ribbons, water reflections, rising building embers, smoke, build pops, and beacons.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn animate_city_ambience(
    mut commands: Commands,
    time: Res<Time>,
    ctx: Res<GameContext>,
    parent_nodes: Query<
        &ComputedNode,
        (
            Without<FjordSnowflake>,
            Without<FjordAurora>,
            Without<FjordEmber>,
            Without<FjordWaterShimmer>,
            Without<FjordSmokePuff>,
            Without<BuildingBuildAnim>,
            Without<BuildingBuildRing>,
        ),
    >,
    mut snow_q: Query<
        (&mut FjordSnowflake, &Parent, &mut Transform),
        (
            Without<FjordAurora>,
            Without<FjordEmber>,
            Without<FjordWaterShimmer>,
            Without<FjordSmokePuff>,
            Without<FjordBeaconGlow>,
            Without<BuildingBuildAnim>,
            Without<BuildingBuildRing>,
        ),
    >,
    mut aurora_q: Query<
        (&FjordAurora, &Parent, &mut Transform, &mut ImageNode),
        (
            Without<FjordSnowflake>,
            Without<FjordEmber>,
            Without<FjordWaterShimmer>,
            Without<FjordSmokePuff>,
            Without<FjordBeaconGlow>,
            Without<BuildingBuildAnim>,
            Without<BuildingBuildRing>,
        ),
    >,
    mut ember_q: Query<
        (&mut FjordEmber, &Parent, &mut Transform, &mut ImageNode),
        (
            Without<FjordSnowflake>,
            Without<FjordAurora>,
            Without<FjordWaterShimmer>,
            Without<FjordSmokePuff>,
            Without<FjordBeaconGlow>,
            Without<BuildingBuildAnim>,
            Without<BuildingBuildRing>,
        ),
    >,
    mut water_q: Query<
        (&FjordWaterShimmer, &Parent, &mut Transform, &mut ImageNode),
        (
            Without<FjordSnowflake>,
            Without<FjordAurora>,
            Without<FjordEmber>,
            Without<FjordSmokePuff>,
            Without<FjordBeaconGlow>,
            Without<BuildingBuildAnim>,
            Without<BuildingBuildRing>,
        ),
    >,
    mut smoke_q: Query<
        (&mut FjordSmokePuff, &Parent, &mut Transform, &mut ImageNode),
        (
            Without<FjordSnowflake>,
            Without<FjordAurora>,
            Without<FjordEmber>,
            Without<FjordWaterShimmer>,
            Without<FjordBeaconGlow>,
            Without<BuildingBuildAnim>,
            Without<BuildingBuildRing>,
        ),
    >,
    mut beacon_glow_q: Query<
        (&FjordBeaconGlow, &mut ImageNode),
        (
            Without<FjordSnowflake>,
            Without<FjordAurora>,
            Without<FjordEmber>,
            Without<FjordWaterShimmer>,
            Without<FjordSmokePuff>,
            Without<BuildingBuildRing>,
        ),
    >,
    mut build_anim_q: Query<
        (Entity, &mut BuildingBuildAnim, &mut Transform),
        (
            Without<FjordSnowflake>,
            Without<FjordAurora>,
            Without<FjordEmber>,
            Without<FjordWaterShimmer>,
            Without<FjordSmokePuff>,
            Without<BuildingBuildRing>,
        ),
    >,
    mut build_ring_q: Query<
        (
            Entity,
            &mut BuildingBuildRing,
            &mut Transform,
            &mut ImageNode,
        ),
        (
            Without<FjordSnowflake>,
            Without<FjordAurora>,
            Without<FjordEmber>,
            Without<FjordWaterShimmer>,
            Without<FjordSmokePuff>,
            Without<FjordBeaconGlow>,
            Without<BuildingBuildAnim>,
        ),
    >,
    mut beacon_q: Query<&mut BorderColor, With<QuestBeaconPin>>,
) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();

    if !ctx.reduced_motion {
        for (mut flake, parent, mut tf) in &mut snow_q {
            flake.y_pct += flake.speed_y * dt;
            if flake.y_pct > 98.0 {
                flake.y_pct = 1.0;
            }
            let sway = (t * 1.1 + flake.phase).sin() * 1.6;
            let target_x = (flake.x_pct + sway).clamp(1.0, 98.0);
            let psize = parent_nodes
                .get(parent.get())
                .map(|n| n.size())
                .unwrap_or(Vec2::ZERO);
            tf.translation.x += (target_x - flake.base_x_pct) * 0.01 * psize.x;
            tf.translation.y += (flake.y_pct - flake.base_y_pct) * 0.01 * psize.y;
        }

        for (aurora, parent, mut tf, mut img) in &mut aurora_q {
            let drift = (t * 0.35 + aurora.phase).sin() * 5.0;
            let pulse = 0.72 + 0.28 * (t * 0.8 + aurora.phase).sin();
            let target_left = (aurora.base_left_pct + drift).clamp(0.0, 60.0);
            let pw = parent_nodes
                .get(parent.get())
                .map(|n| n.size().x)
                .unwrap_or(0.0);
            tf.translation.x += (target_left - aurora.base_left_pct) * 0.01 * pw;
            img.color = img
                .color
                .with_alpha((aurora.base_alpha * pulse).clamp(0.05, 0.45));
        }

        for (water, parent, mut tf, mut img) in &mut water_q {
            let ripple = (t * 0.65 + water.phase).sin() * 2.2;
            let glint = 0.65 + 0.35 * (t * 1.4 + water.phase * 1.3).cos();
            let target_left = (water.base_left_pct + ripple).clamp(15.0, 70.0);
            let pw = parent_nodes
                .get(parent.get())
                .map(|n| n.size().x)
                .unwrap_or(0.0);
            tf.translation.x += (target_left - water.base_left_pct) * 0.01 * pw;
            img.color = img
                .color
                .with_alpha((water.base_alpha * glint).clamp(0.05, 0.36));
        }

        for (mut ember, parent, mut tf, mut img) in &mut ember_q {
            ember.y_pct -= EMBER_SPEED_PCT * dt;
            let top = ember.source_y_pct - EMBER_RISE_PCT;
            if ember.y_pct < top {
                ember.y_pct = ember.source_y_pct;
            }
            let sway = (t * 2.4 + ember.phase).sin() * EMBER_SWAY_PCT;
            let alpha = ((ember.y_pct - top) / EMBER_RISE_PCT).clamp(0.1, 0.9);
            let target_x = ember.base_x_pct + sway;
            let psize = parent_nodes
                .get(parent.get())
                .map(|n| n.size())
                .unwrap_or(Vec2::ZERO);
            tf.translation.x += (target_x - ember.base_x_pct) * 0.01 * psize.x;
            tf.translation.y += (ember.y_pct - ember.base_y_pct) * 0.01 * psize.y;
            img.color = img.color.with_alpha(alpha);
        }

        for (mut smoke, parent, mut tf, mut img) in &mut smoke_q {
            smoke.y_pct -= 12.0 * dt;
            if smoke.y_pct < smoke.source_y_pct - SMOKE_RISE_PCT {
                smoke.y_pct = smoke.source_y_pct;
            }
            let life = ((smoke.source_y_pct - smoke.y_pct) / SMOKE_RISE_PCT).clamp(0.0, 1.0);
            let sway = (t * 1.4 + smoke.phase).sin() * (4.0 + life * 8.0);
            let size = 12.0 + life * 16.0;
            let psize = parent_nodes
                .get(parent.get())
                .map(|n| n.size())
                .unwrap_or(Vec2::ZERO);
            tf.translation.x += sway * 0.01 * psize.x;
            tf.translation.y += (smoke.y_pct - smoke.base_y_pct) * 0.01 * psize.y;
            tf.scale = Vec3::splat(size / 16.0);
            img.color = img.color.with_alpha((1.0 - life) * 0.28);
        }

        for (b_glow, mut img) in &mut beacon_glow_q {
            let flicker =
                (t * 6.8 + b_glow.phase).sin() * 0.5 + (t * 13.4 + b_glow.phase * 1.5).cos() * 0.5;
            img.color = Color::srgba(
                1.0,
                0.66 + flicker * 0.08,
                0.20,
                (0.50 + flicker * 0.16).clamp(0.28, 0.72),
            );
        }
    }

    for (entity, mut anim, mut tf) in &mut build_anim_q {
        anim.elapsed += dt;
        let u = (anim.elapsed / anim.duration).clamp(0.0, 1.0);
        if u >= 1.0 || ctx.reduced_motion {
            tf.scale = Vec3::ONE;
            commands.entity(entity).remove::<BuildingBuildAnim>();
        } else {
            // Elastic construction pop: 0.25 -> 1.18 -> 1.0
            let scale = if u < 0.62 {
                let p = u / 0.62;
                0.25 + (1.0 - (1.0 - p) * (1.0 - p)) * 0.93
            } else {
                let p = (u - 0.62) / 0.38;
                1.18 - 0.18 * p
            };
            tf.scale = Vec3::splat(scale);
        }
    }

    for (entity, mut ring, mut tf, mut img) in &mut build_ring_q {
        ring.elapsed += dt;
        let u = (ring.elapsed / ring.duration).clamp(0.0, 1.0);
        if u >= 1.0 || ctx.reduced_motion {
            commands.entity(entity).try_despawn();
        } else {
            let eased = 1.0 - (1.0 - u) * (1.0 - u);
            tf.scale = Vec3::splat(0.35 + eased * 1.45);
            img.color = Color::srgba(1.0, 0.86, 0.34, (1.0 - u).powf(1.4));
        }
    }

    let glow = if ctx.reduced_motion {
        BEACON_STATIC_GLOW
    } else {
        0.5 + 0.5 * (t * 4.5).sin()
    };
    let beacon_col = Color::srgb(0.95 + 0.05 * glow, 0.72 + 0.25 * glow, 0.24 + 0.45 * glow);
    for mut border in &mut beacon_q {
        border.0 = beacon_col;
    }
}

#[allow(clippy::type_complexity)]
type CityBackdropNodeQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<FjordMapBackdrop>,
        Without<FjordMapContainer>,
        Without<MapBuildingPin>,
        Without<MapBuildingStage>,
        Without<CityRightDrawerPanel>,
    ),
>;

#[allow(clippy::type_complexity)]
type CityMapContainerQuery<'w, 's> = Query<
    'w,
    's,
    (&'static ComputedNode, &'static mut Node),
    (
        With<FjordMapContainer>,
        Without<FjordMapBackdrop>,
        Without<MapBuildingPin>,
        Without<MapBuildingStage>,
        Without<CityRightDrawerPanel>,
    ),
>;

#[allow(clippy::type_complexity)]
type CityRightDrawerQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Node,
    (
        With<CityRightDrawerPanel>,
        Without<FjordMapBackdrop>,
        Without<FjordMapContainer>,
        Without<MapBuildingPin>,
        Without<MapBuildingStage>,
    ),
>;

/// Keeps the 16:9 Fjord map canvas, every building pin, and landscape drawer clearance aligned across window resolutions.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn sync_map_building_layout(
    mut layout_mode: ResMut<CityLayoutMode>,
    mut scroll_mem: ResMut<UiScrollMemory>,
    windows: Query<&Window, With<PrimaryWindow>>,
    safe_area: Res<SafeAreaInsets>,
    mut backdrop_q: CityBackdropNodeQuery,
    mut map_q: CityMapContainerQuery,
    top_bar_q: Query<&ComputedNode, With<CityTopBarPanel>>,
    mut drawer_q: CityRightDrawerQuery,
    mut pin_nodes: map::PinNodes,
) {
    if let Ok(top_computed) = top_bar_q.get_single() {
        let top_inv = top_computed.inverse_scale_factor();
        if top_inv.is_finite() && top_inv > 0.0 {
            let bar_h = top_computed.size().y * top_inv;
            if bar_h.is_finite()
                && bar_h >= MIN_CITY_TOP_BAR_HEIGHT_PX
                && (layout_mode.last_top_bar_height == 0.0
                    || (bar_h - layout_mode.last_top_bar_height).abs() >= 1.0)
            {
                layout_mode.last_top_bar_height = bar_h;
                if layout_mode.is_portrait {
                    layout_mode.portrait_bar_height = bar_h;
                    let map_top = compute_portrait_map_top_px(safe_area.top, bar_h);
                    for (_, mut map_node) in &mut map_q {
                        map_node.top = Val::Px(map_top);
                    }
                    let top_edge =
                        CITY_TOP_EDGE_PORTRAIT_PX + safe_area.top + bar_h + CITY_DRAWER_TOP_GAP_PX;
                    let bottom_edge = PORTRAIT_BOTTOM_NAV_HEIGHT_PX + 10.0 + safe_area.bottom;
                    let max_h = (layout_mode.window_size.y - top_edge - bottom_edge).max(200.0);
                    for mut drawer_node in &mut drawer_q {
                        drawer_node.max_height = Val::Px(max_h);
                    }
                } else {
                    let (top_edge, gap) = if layout_mode.hud_mode.is_phone_landscape() {
                        (4.0, 4.0)
                    } else {
                        (CITY_TOP_EDGE_LANDSCAPE_PX, CITY_DRAWER_TOP_GAP_PX)
                    };
                    let target_top = top_edge + safe_area.top + bar_h + gap;
                    for mut drawer_node in &mut drawer_q {
                        drawer_node.top = Val::Px(target_top);
                    }
                }
            }
        }
    }
    if let Ok(win) = windows.get_single() {
        let (win_w, win_h) = (win.width(), win.height());
        if win_w.is_finite()
            && win_h.is_finite()
            && win_w >= 100.0
            && win_h >= 100.0
            && ((win_w - layout_mode.last_canvas_window_size.x).abs() >= 1.0
                || (win_h - layout_mode.last_canvas_window_size.y).abs() >= 1.0)
        {
            layout_mode.last_canvas_window_size = Vec2::new(win_w, win_h);
            let (cover_w, cover_h) = compute_backdrop_cover_size(win_w, win_h);
            for mut bd_node in &mut backdrop_q {
                bd_node.width = Val::Px(cover_w);
                bd_node.height = Val::Px(cover_h);
            }
            let (canvas_w, canvas_h) =
                compute_fjord_canvas_size(win_w, win_h, layout_mode.is_portrait);
            for (_, mut map_node) in &mut map_q {
                map_node.width = Val::Px(canvas_w);
                map_node.height = Val::Px(canvas_h);
                if layout_mode.hud_mode.is_phone_landscape() {
                    map_node.left = Val::Px(-phone_map_shift_px(win_w, canvas_w, safe_area.right));
                }
                if layout_mode.is_portrait {
                    let max_pan = (canvas_w - win_w).max(0.0);
                    let pan_x = scroll_mem
                        .portrait_map_pan_x
                        .unwrap_or(0.0)
                        .clamp(0.0, max_pan);
                    scroll_mem.portrait_map_pan_x = Some(pan_x);
                    map_node.left = Val::Px(-pan_x);
                    map_node.top = Val::Px(compute_portrait_map_top_px(
                        safe_area.top,
                        layout_mode.portrait_bar_height,
                    ));
                }
            }
        }
    }
    let Ok((map_computed, _)) = map_q.get_single() else {
        return;
    };
    let inv = map_computed.inverse_scale_factor();
    if !inv.is_finite() || inv <= 0.0 {
        return;
    }
    let map_w = map_computed.size().x * inv;
    let map_h = map_computed.size().y * inv;
    if !map_w.is_finite() || !map_h.is_finite() || map_w < 100.0 || map_h < 100.0 {
        return;
    }
    if (map_w - layout_mode.last_map_size.x).abs() < 1.0
        && (map_h - layout_mode.last_map_size.y).abs() < 1.0
    {
        return;
    }
    layout_mode.last_map_size = Vec2::new(map_w, map_h);

    pin_nodes.relayout(map_w, map_h);
}

#[cfg(test)]
mod tests {
    use super::*;
    use wyrdstone_core::{GameDataBundle, Language};

    #[test]
    fn landscape_canvases_keep_the_map_ratio_at_every_resolution() {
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
        for &(win_w, win_h) in &[(360.0_f32, 640.0_f32), (390.0, 844.0), (700.0, 900.0)] {
            let (map_w, map_h) = compute_fjord_canvas_size(win_w, win_h, true);
            assert!(((map_w / map_h) - FJORD_MAP_ASPECT).abs() < 0.02);
        }
    }

    #[test]
    fn large_amounts_are_shortened_without_overstating_them() {
        let data = GameDataBundle::load_bundled(Language::En).expect("bundled data must parse");
        for (amount, text) in [
            (0, "0"),
            (9_999, "9999"),
            (10_000, "10.0k"),
            (12_499, "12.4k"),
            (999_999, "999.9k"),
            (1_250_000, "1.2M"),
        ] {
            assert_eq!(compact_number(&data.i18n, amount), text);
        }
    }

    use bevy::ecs::system::RunSystemOnce;
    use std::time::Duration;
    use wyrdstone_core::{OfflineVaultSummary, ResourceBundle};

    const NOTICE_KEY: &str = "voyage.ui.chest_claimed";
    /// Long enough for a notice or a celebration to run out in one frame.
    const PAST_MESSAGE_SECS: f32 = 30.0;
    const PAST_POLL_SECS: f32 = HARVEST_POLL_SECS + 1.0;

    /// The village hub with real art; building it is slow, so one app serves several visits.
    fn village_app() -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Assets<Font>>()
            .init_resource::<Assets<AudioSource>>()
            .init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Touches>()
            .init_resource::<UiScrollMemory>()
            .init_resource::<NextState<AppState>>()
            .insert_resource(SafeAreaInsets::default())
            .add_event::<WindowResized>()
            .add_event::<HapticEvent>();
        let world = app.world_mut();
        // The sound bank reads the volume settings.
        world.insert_resource(GameContext::for_tests());
        world.spawn((Window::default(), PrimaryWindow));
        world
            .run_system_once(crate::audio::init_sound_bank)
            .expect("sounds build");
        world
            .run_system_once(crate::fjord_art::init_fjord_textures)
            .expect("paintings decode");
        world
            .run_system_once(crate::vfx_art::init_vfx_textures)
            .expect("effects build");
        app.add_systems(Update, handle_city_buttons);
        app
    }

    /// Enters the village on a fresh context and runs its first frame.
    fn visit(app: &mut App, arrange: impl FnOnce(&mut GameContext)) {
        let world = app.world_mut();
        world
            .run_system_once(cleanup_city_ui)
            .expect("village leaves");
        let mut ctx = GameContext::for_tests();
        arrange(&mut ctx);
        world.insert_resource(ctx);
        world.run_system_once(setup_city_ui).expect("village opens");
        frame(app, 0.0);
    }

    fn frame(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(secs));
        app.update();
    }

    fn ctx(app: &mut App) -> Mut<'_, GameContext> {
        app.world_mut().resource_mut::<GameContext>()
    }

    fn button(app: &mut App, wanted: fn(&CityAction) -> bool) -> Entity {
        let world = app.world_mut();
        world
            .query::<(Entity, &CityAction)>()
            .iter(world)
            .find(|(_, action)| wanted(action))
            .map(|(entity, _)| entity)
            .expect("the button is on screen")
    }

    fn clan_button(app: &mut App) -> Entity {
        button(app, |a| {
            matches!(a, CityAction::ToggleDrawer(CityDrawer::Clan))
        })
    }

    fn exists(app: &App, entity: Entity) -> bool {
        app.world().get_entity(entity).is_ok()
    }

    fn set(app: &mut App, button: Entity, interaction: Interaction) {
        if let Ok(mut entity) = app.world_mut().get_entity_mut(button) {
            entity.insert(interaction);
        }
    }

    fn is_drawn(app: &mut App, line: &str) -> bool {
        let world = app.world_mut();
        world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.0.contains(line))
    }

    fn notice_line(app: &mut App) -> String {
        ctx(app).data.i18n.t(NOTICE_KEY).to_string()
    }

    /// A background change that happens while a button is held.
    struct Case {
        name: &'static str,
        arrange: fn(&mut GameContext),
        during_hold: fn(&mut GameContext),
        secs: f32,
        shown: fn(&mut App) -> bool,
    }

    fn hub_tier_one(ctx: &mut GameContext) {
        let hub = ctx.data.buildings[0].id.clone();
        ctx.city.building_tiers.insert(hub, 1);
    }

    fn payout(ctx: &mut GameContext) {
        ctx.pending_bounty_payout = ResourceBundle {
            gold: 25,
            ..default()
        };
        ctx.pending_bounty_xp = 10;
    }

    const CASES: [Case; 9] = [
        Case {
            name: "notice expiring",
            arrange: |ctx| ctx.status_notice_key = Some(NOTICE_KEY.into()),
            during_hold: |_| {},
            secs: PAST_MESSAGE_SECS,
            shown: |app| {
                let line = notice_line(app);
                ctx(app).status_notice_key.is_none() && !is_drawn(app, &line)
            },
        },
        Case {
            name: "notice arriving",
            arrange: |_| {},
            during_hold: |ctx| ctx.status_notice_key = Some(NOTICE_KEY.into()),
            secs: 0.0,
            shown: |app| {
                let line = notice_line(app);
                is_drawn(app, &line)
            },
        },
        Case {
            name: "celebration expiring",
            arrange: |ctx| {
                ctx.celebration_message = Some("well done".into());
                ctx.celebration_timer_secs = CELEBRATION_DURATION_SECS;
            },
            during_hold: |_| {},
            secs: PAST_MESSAGE_SECS,
            shown: |app| ctx(app).celebration_message.is_none() && !is_drawn(app, "well done"),
        },
        Case {
            name: "modes unlocked",
            arrange: |_| {},
            during_hold: |ctx| ctx.last_unlocked_modes = vec![PlayMode::DailyTrial],
            secs: 0.0,
            shown: |app| {
                let message = ctx(app).celebration_message.clone();
                message.is_some_and(|line| is_drawn(app, &line))
            },
        },
        Case {
            name: "bounty payout",
            arrange: |_| {},
            during_hold: payout,
            secs: 0.0,
            shown: |app| {
                let message = ctx(app).celebration_message.clone();
                ctx(app).pending_bounty_payout.is_zero()
                    && message.is_some_and(|line| is_drawn(app, &line))
            },
        },
        Case {
            name: "offline vault window",
            arrange: |_| {},
            during_hold: |ctx| {
                ctx.pending_offline_vault = Some(OfflineVaultSummary {
                    elapsed_secs: 3600,
                    capped_secs: 3600,
                    max_hours: 8,
                    cycles: 4,
                    rewards: ResourceBundle::default(),
                })
            },
            secs: 0.0,
            shown: |app| ctx(app).active_modal == ActiveModal::WelcomeBack,
        },
        Case {
            name: "chapter window",
            arrange: |_| {},
            during_hold: |ctx| {
                ctx.pending_dialogue = chapter_dialogue_for_building(&ctx.data.buildings[0].id);
                assert!(ctx.pending_dialogue.is_some(), "the hub has a chapter");
            },
            secs: 0.0,
            shown: |app| ctx(app).active_modal == ActiveModal::ChapterDialogue,
        },
        Case {
            name: "Endurance reaching the cap",
            arrange: |ctx| ctx.city.energy = ctx.city.max_energy(&ctx.data.balance) - 1,
            during_hold: |ctx| ctx.city.energy += 1,
            secs: 0.0,
            shown: |app| {
                let label = format_energy_label(&ctx(app), true);
                let energy = ctx(app).city.energy;
                app.world()
                    .resource::<CityLayoutMode>()
                    .last_displayed_energy
                    == energy
                    && is_drawn(app, &label)
            },
        },
        Case {
            name: "harvest becoming ready",
            arrange: |ctx| {
                hub_tier_one(ctx);
                let hub = ctx.data.buildings[0].id.clone();
                ctx.city.last_harvest_unix_secs.insert(hub, now_unix_secs());
            },
            during_hold: |ctx| ctx.city.last_harvest_unix_secs.clear(),
            secs: PAST_POLL_SECS,
            shown: |app| app.world().resource::<CityLayoutMode>().last_ready_harvests == 1,
        },
    ];

    #[test]
    fn a_background_change_waits_for_the_held_button() {
        let mut app = village_app();
        let mut failures = Vec::new();
        for case in &CASES {
            let mut fail = |what: &str| failures.push(format!("{}: {what}", case.name));
            visit(&mut app, case.arrange);
            let held = clan_button(&mut app);
            set(&mut app, held, Interaction::Pressed);
            frame(&mut app, 0.0);
            (case.during_hold)(&mut ctx(&mut app));
            frame(&mut app, case.secs);
            if !exists(&app, held) {
                fail("redrawn under the finger");
            }
            set(&mut app, held, Interaction::Hovered);
            frame(&mut app, 0.0);
            if app.world().resource::<CityLayoutMode>().active_drawer != CityDrawer::Clan {
                fail("the tap was lost");
            }
            frame(&mut app, case.secs);
            if !(case.shown)(&mut app) {
                fail("the change is not shown after the release");
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn a_payout_arriving_on_the_release_frame_is_announced_after_the_tapped_message() {
        let mut app = village_app();
        visit(&mut app, |ctx| ctx.city.stats.win_streak = 3);
        let clan = clan_button(&mut app);
        set(&mut app, clan, Interaction::Pressed);
        frame(&mut app, 0.0);
        set(&mut app, clan, Interaction::Hovered);
        frame(&mut app, 0.0);

        let flame = button(&mut app, |a| matches!(a, CityAction::ShowFlameInfo));
        set(&mut app, flame, Interaction::Pressed);
        frame(&mut app, 0.0);
        payout(&mut ctx(&mut app));
        set(&mut app, flame, Interaction::Hovered);
        frame(&mut app, 0.0);
        let own = ctx(&mut app).celebration_message.clone();
        assert!(own.is_some(), "the flame button says nothing");

        frame(&mut app, PAST_MESSAGE_SECS);
        frame(&mut app, 0.0);
        let after = ctx(&mut app).celebration_message.clone();
        assert!(
            after.is_some() && ctx(&mut app).pending_bounty_payout.is_zero(),
            "the payout message was overwritten: {after:?}"
        );
    }

    const ENDLESS_MODES: [EndlessMode; 2] = [EndlessMode::CalmSea, EndlessMode::Survival];

    /// Leaves a board of `mode` stored in the village, with `moves` left.
    fn store_board(ctx: &mut GameContext, mode: EndlessMode, moves: u32) {
        ctx.start_endless(mode).expect("the board starts");
        ctx.leave_endless_board();
        let board = ctx.city.endless.slot_mut(mode).as_mut().expect("stored");
        board.moves_left = moves;
    }

    fn tap(app: &mut App, button: Entity) {
        set(app, button, Interaction::Pressed);
        frame(app, 0.0);
        set(app, button, Interaction::Hovered);
        frame(app, 0.0);
    }

    /// Visits the village and opens the Modes drawer, with the first modes unlocked.
    fn visit_modes(app: &mut App, arrange: impl FnOnce(&mut GameContext)) {
        app.world_mut()
            .insert_resource(NextState::<AppState>::default());
        visit(app, |ctx| {
            arrange(ctx);
            hub_tier_one(ctx);
        });
        let modes = button(app, |a| {
            matches!(a, CityAction::ToggleDrawer(CityDrawer::Modes))
        });
        tap(app, modes);
    }

    fn endless_button(app: &mut App, mode: EndlessMode) -> Entity {
        let world = app.world_mut();
        world
            .query::<(Entity, &CityAction)>()
            .iter(world)
            .find(|(_, action)| matches!(action, CityAction::StartEndless(m) if *m == mode))
            .map(|(entity, _)| entity)
            .expect("the card is in the drawer")
    }

    fn starts_a_board(app: &App) -> bool {
        matches!(
            app.world().resource::<NextState<AppState>>(),
            NextState::Pending(AppState::Match3)
        )
    }

    #[test]
    fn the_modes_drawer_starts_and_resumes_both_endless_boards() {
        let mut app = village_app();
        for mode in ENDLESS_MODES {
            for stored in [false, true] {
                visit_modes(&mut app, |ctx| {
                    if stored {
                        store_board(ctx, mode, 7);
                    }
                });
                let energy = ctx(&mut app).city.energy;
                let cost = ctx(&mut app).data.balance.energy_cost_per_level;
                let card = endless_button(&mut app, mode);
                tap(&mut app, card);

                let case = format!("{mode:?}, stored: {stored}");
                assert!(starts_a_board(&app), "{case}");
                let ctx = ctx(&mut app);
                let session = ctx.active_session.as_ref().expect("a board");
                assert_eq!(session.endless.map(|run| run.mode), Some(mode), "{case}");
                if stored && mode == EndlessMode::Survival {
                    assert_eq!(session.moves_left, 7, "{case}");
                }
                let spent = if mode == EndlessMode::Survival && !stored {
                    cost
                } else {
                    0
                };
                assert_eq!(energy - ctx.city.energy, spent, "{case}");
            }
        }
    }

    #[test]
    fn survival_without_endurance_starts_nothing_but_resumes() {
        let mut app = village_app();
        let mode = EndlessMode::Survival;
        visit_modes(&mut app, |ctx| ctx.city.energy = 0);
        let card = endless_button(&mut app, mode);
        tap(&mut app, card);
        assert!(!starts_a_board(&app));
        let line = {
            let ctx = ctx(&mut app);
            assert!(ctx.active_session.is_none());
            assert_eq!(ctx.city.energy, 0);
            assert_eq!(ctx.city.endless.slot(mode), None);
            assert_eq!(
                ctx.status_notice_key.as_deref(),
                Some("city.error.not_enough_energy")
            );
            ctx.data.i18n.t("city.error.not_enough_energy").to_string()
        };
        assert!(is_drawn(&mut app, &line));

        visit_modes(&mut app, |ctx| {
            store_board(ctx, mode, 3);
            ctx.city.energy = 0;
        });
        let card = endless_button(&mut app, mode);
        tap(&mut app, card);
        assert!(starts_a_board(&app));
        assert_eq!(ctx(&mut app).city.energy, 0);
    }

    #[test]
    fn the_endless_cards_show_their_state_and_record_in_both_languages() {
        let mut app = village_app();
        for language in [Language::En, Language::Fr] {
            for stored in [false, true] {
                for (record, runes) in [(0, 0), (12, 0), (0, 340), (12, 340)] {
                    visit_modes(&mut app, |ctx| {
                        ctx.data =
                            GameDataBundle::load_bundled(language).expect("bundled data loads");
                        ctx.city.endless.best_sea_cascade = record;
                        ctx.city.endless.best_survival_score = record;
                        ctx.city.endless.sea_runes_cleared = runes;
                        if stored {
                            for mode in ENDLESS_MODES {
                                store_board(ctx, mode, 1);
                            }
                        }
                    });
                    let lines =
                        {
                            let ctx = ctx(&mut app);
                            let i18n = &ctx.data.i18n;
                            let cost = ctx.data.balance.energy_cost_per_level.to_string();
                            let desc = |mode: &str, arg: &str| {
                                let mut desc = i18n.t(&format!("endless.{mode}.desc")).to_string();
                                if record > 0 {
                                    desc.push('\n');
                                    desc.push_str(&i18n.t_fmt(
                                        &format!("endless.{mode}.record"),
                                        &[(arg, record.to_string())],
                                    ));
                                }
                                desc
                            };
                            let mut sea_desc = desc("calm_sea", "cascade");
                            if runes > 0 {
                                sea_desc.push('\n');
                                sea_desc.push_str(&i18n.t_fmt(
                                    "endless.calm_sea.runes",
                                    &[("runes", runes.to_string())],
                                ));
                            }
                            let buttons = if stored {
                                [
                                    i18n.t("endless.button.resume").to_string(),
                                    i18n.t_fmt("endless.survival.resume", &[("moves", "1".into())]),
                                ]
                            } else {
                                let start = i18n.t("endless.button.start").to_string();
                                [
                                    start.clone(),
                                    i18n.t_fmt(
                                        "city.button.play_cost",
                                        &[("label", start), ("cost", cost)],
                                    ),
                                ]
                            };
                            let [sea_button, survival_button] = buttons;
                            [
                                i18n.t("endless.calm_sea.name").to_string(),
                                sea_desc,
                                sea_button,
                                i18n.t("endless.survival.name").to_string(),
                                desc("survival", "score"),
                                survival_button,
                            ]
                        };
                    let world = app.world_mut();
                    let drawn: Vec<String> = world
                        .query::<&Text>()
                        .iter(world)
                        .map(|text| text.0.clone())
                        .collect();
                    for line in lines {
                        assert!(
                            drawn.contains(&line),
                            "{language:?}, stored: {stored}, record: {record}, runes: {runes}: {line}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_resize_redraws_under_a_finger_and_later_changes_still_do() {
        let mut app = village_app();
        visit(&mut app, |_| {});
        let held = clan_button(&mut app);
        set(&mut app, held, Interaction::Pressed);
        frame(&mut app, 0.0);
        app.world_mut().send_event(WindowResized {
            window: Entity::PLACEHOLDER,
            width: 390.0,
            height: 844.0,
        });
        frame(&mut app, 0.0);
        assert!(!exists(&app, held), "the new size waited for the release");

        ctx(&mut app).status_notice_key = Some(NOTICE_KEY.into());
        frame(&mut app, 0.0);
        let line = notice_line(&mut app);
        assert!(is_drawn(&mut app, &line), "stuck on the lost press");
    }

    #[test]
    fn a_press_left_armed_on_leaving_does_not_block_the_next_visit() {
        let mut app = village_app();
        visit(&mut app, |_| {});
        let held = clan_button(&mut app);
        set(&mut app, held, Interaction::Pressed);
        frame(&mut app, 0.0);

        visit(&mut app, |_| {});
        ctx(&mut app).status_notice_key = Some(NOTICE_KEY.into());
        frame(&mut app, 0.0);
        let line = notice_line(&mut app);
        assert!(is_drawn(&mut app, &line), "stuck on the old press");
    }
}
