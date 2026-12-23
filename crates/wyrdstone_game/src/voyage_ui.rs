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

//! The Great Voyage screens: painted realm, medallion path, stage card, story and chests.

use crate::audio::{play_sfx, SfxKind, SoundBank};
use crate::fjord_art::{decode_image, FjordTextures};
use crate::platform::{HudLayoutMode, SafeAreaInsets};
use crate::runes_art::RuneTextures;
use crate::scroll::{PressArm, UiScrollMemory};
use crate::state::{AppState, GameContext, NOTICE_SAVE_OTHER_TAB};
use crate::theme::*;
use crate::ui_style::{button_shadow, display_font, modal_shadow, sliced_panel_image, CoverImage};
use crate::ui_style::{NoButtonScale, ScreenFadeOverlay};
use crate::vfx_art::VfxTextures;
use bevy::ecs::system::SystemParam;
use bevy::image::Image;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::FocusPolicy;
use bevy::window::PrimaryWindow;
use wyrdstone_core::{
    voyage_stage_by_id, Objective, PlayMode, ResourceBundle, VoyageRealmDef,
    VOYAGE_STAGES_PER_REALM,
};

/// Aspect ratio of the realm paintings (1440x810).
const BACKDROP_ASPECT: f32 = 16.0 / 9.0;
/// Decoded realm paintings kept at once.
const MAX_DECODED_BACKDROPS: usize = 2;

/// Widest path, as a multiple of its height, so that ultrawide screens keep it in the calm centre.
const PATH_MAX_ASPECT: f32 = 2.1;
const PATH_MARGIN_PX: f32 = 8.0;
/// Horizontal winding of the portrait path, one entry per stage, as a share of the amplitude.
const PORTRAIT_WIND: [f32; VOYAGE_STAGES_PER_REALM] = [-0.55, 0.65, -0.35, 0.85, -0.65, 0.15];
/// Vertical winding of the landscape path.
const LANDSCAPE_WIND: [f32; VOYAGE_STAGES_PER_REALM] = [0.55, -0.45, 0.35, -0.75, 0.3, -0.25];
const CURRENT_SCALE: f32 = 1.2;
const BOSS_SCALE: f32 = 1.32;
const NODE_MIN_PX: f32 = 50.0;
const NODE_MAX_PX: f32 = 132.0;
/// Inner disc of the boss medallion: centre and diameter, in shares of its image.
const BOSS_DISC: (f32, f32, f32) = (0.5, 0.525, 0.68);
/// Height over width of the boss medallion painting.
const BOSS_ASPECT: f32 = 208.0 / 196.0;

const SWIPE_MIN_PX: f32 = 70.0;
/// How many times wider than tall a travel must be to count as a swipe.
const SWIPE_FLATNESS: f32 = 1.5;
const TOAST_SECS: f32 = 2.8;
const PULSE_SPEED: f32 = 2.6;
const PULSE_AMOUNT: f32 = 0.05;
const SPARK_COUNT: usize = 36;

const SCRIM: Color = Color::srgba(0.02, 0.04, 0.08, 0.72);
const PANEL_GLASS: Color = Color::srgba(0.04, 0.07, 0.12, 0.82);
const GOLD_GLOW: Color = Color::srgba(1.0, 0.80, 0.32, 0.85);
const BOSS_GLOW: Color = Color::srgba(1.0, 0.24, 0.20, 0.70);
const DROP_SHADOW: Color = Color::srgba(0.0, 0.01, 0.03, 0.78);
const CHEST_GAP_PX: f32 = 4.0;
const LOCKED_TINT: Color = Color::srgb(0.26, 0.30, 0.40);
const MODAL_Z: i32 = 60;
const TOAST_Z: i32 = 80;

const NODE_DONE_PNG: &[u8] = include_bytes!("../../../assets/sprites/node_done.png");
const NODE_CURRENT_PNG: &[u8] = include_bytes!("../../../assets/sprites/node_current.png");
const NODE_LOCKED_PNG: &[u8] = include_bytes!("../../../assets/sprites/node_locked.png");
const NODE_BOSS_PNG: &[u8] = include_bytes!("../../../assets/sprites/node_boss.png");
const CHEST_WOOD_PNG: &[u8] = include_bytes!("../../../assets/sprites/chest_wood.png");
const CHEST_SILVER_PNG: &[u8] = include_bytes!("../../../assets/sprites/chest_silver.png");
const CHEST_GOLD_PNG: &[u8] = include_bytes!("../../../assets/sprites/chest_gold.png");
const CHEST_OPEN_PNG: &[u8] = include_bytes!("../../../assets/sprites/chest_open.png");
const ICON_STAR_PNG: &[u8] = include_bytes!("../../../assets/sprites/icon_star.png");
const ICON_STAR_EMPTY_PNG: &[u8] = include_bytes!("../../../assets/sprites/icon_star_empty.png");

/// Painting of each realm, in sailing order.
const REALM_JPGS: [(&str, &[u8]); 9] = [
    (
        "midgard",
        include_bytes!("../../../assets/sprites/realm_midgard.jpg"),
    ),
    (
        "alfheim",
        include_bytes!("../../../assets/sprites/realm_alfheim.jpg"),
    ),
    (
        "nidavellir",
        include_bytes!("../../../assets/sprites/realm_nidavellir.jpg"),
    ),
    (
        "jotunheim",
        include_bytes!("../../../assets/sprites/realm_jotunheim.jpg"),
    ),
    (
        "vanaheim",
        include_bytes!("../../../assets/sprites/realm_vanaheim.jpg"),
    ),
    (
        "niflheim",
        include_bytes!("../../../assets/sprites/realm_niflheim.jpg"),
    ),
    (
        "muspelheim",
        include_bytes!("../../../assets/sprites/realm_muspelheim.jpg"),
    ),
    (
        "helheim",
        include_bytes!("../../../assets/sprites/realm_helheim.jpg"),
    ),
    (
        "asgard",
        include_bytes!("../../../assets/sprites/realm_asgard.jpg"),
    ),
];

/// Small paintings of the voyage screens, decoded once at start.
#[derive(Resource)]
pub struct VoyageArt {
    node_done: Handle<Image>,
    node_current: Handle<Image>,
    node_locked: Handle<Image>,
    node_boss: Handle<Image>,
    chests: [Handle<Image>; 3],
    chest_open: Handle<Image>,
    star: Handle<Image>,
    star_empty: Handle<Image>,
    /// Vertical alpha ramp, opaque at the top.
    scrim: Handle<Image>,
}

pub fn init_voyage_textures(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mut load = |bytes: &[u8]| images.add(decode_image(bytes));
    let art = VoyageArt {
        node_done: load(NODE_DONE_PNG),
        node_current: load(NODE_CURRENT_PNG),
        node_locked: load(NODE_LOCKED_PNG),
        node_boss: load(NODE_BOSS_PNG),
        chests: [
            load(CHEST_WOOD_PNG),
            load(CHEST_SILVER_PNG),
            load(CHEST_GOLD_PNG),
        ],
        chest_open: load(CHEST_OPEN_PNG),
        star: load(ICON_STAR_PNG),
        star_empty: load(ICON_STAR_EMPTY_PNG),
        scrim: images.add(scrim_image()),
    };
    commands.insert_resource(art);
}

fn scrim_image() -> Image {
    const STEPS: u32 = 64;
    let data = (0..STEPS)
        .flat_map(|row| {
            let t = 1.0 - row as f32 / (STEPS - 1) as f32;
            [5u8, 10, 20, (t.powf(1.4) * 225.0) as u8]
        })
        .collect();
    Image::new(
        Extent3d {
            width: 1,
            height: STEPS,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Decoded realm paintings, most recently used last. Only the realm on screen and the one
/// left just before stay in memory.
#[derive(Resource, Default)]
pub struct RealmBackdrops {
    decoded: Vec<(&'static str, Handle<Image>)>,
}

impl RealmBackdrops {
    pub fn get(&mut self, images: &mut Assets<Image>, realm_id: &str) -> Option<Handle<Image>> {
        if let Some(idx) = self.decoded.iter().position(|(id, _)| *id == realm_id) {
            let entry = self.decoded.remove(idx);
            let handle = entry.1.clone();
            self.decoded.push(entry);
            return Some(handle);
        }
        let (id, bytes) = REALM_JPGS.iter().find(|(id, _)| *id == realm_id)?;
        while self.decoded.len() >= MAX_DECODED_BACKDROPS {
            let (_, old) = self.decoded.remove(0);
            images.remove(&old);
        }
        let handle = images.add(decode_image(bytes));
        self.decoded.push((id, handle.clone()));
        Some(handle)
    }

    pub fn release(&mut self, images: &mut Assets<Image>) {
        for (_, handle) in self.decoded.drain(..) {
            images.remove(&handle);
        }
    }
}

/// Frees the realm paintings once the player is back in the village or on the title.
pub fn release_realm_backdrops(
    mut backdrops: ResMut<RealmBackdrops>,
    mut images: ResMut<Assets<Image>>,
) {
    backdrops.release(&mut images);
}

/// Cover-fit size of a 16:9 painting in a `w` x `h` window.
pub fn cover_size(w: f32, h: f32) -> Vec2 {
    let width = w.max(h * BACKDROP_ASPECT);
    Vec2::new(width, width / BACKDROP_ASPECT)
}

/// Node holding the painting, centred and cropped like a CSS `cover` background.
fn backdrop_node(win: Vec2) -> Node {
    let size = cover_size(win.x, win.y);
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px((win.x - size.x) * 0.5),
        top: Val::Px((win.y - size.y) * 0.5),
        width: Val::Px(size.x),
        height: Val::Px(size.y),
        ..default()
    }
}

/// Swaps the fjord behind a voyage result for the painting of the realm.
pub fn paint_result_backdrop(
    ctx: Res<GameContext>,
    mut backdrops: ResMut<RealmBackdrops>,
    mut images: ResMut<Assets<Image>>,
    mut covers: Query<(&mut ImageNode, &mut CoverImage), Added<CoverImage>>,
) {
    let Some(realm_id) = ctx.voyage_result_realm().map(|realm| realm.id.clone()) else {
        return;
    };
    for (mut image, mut cover) in &mut covers {
        if let Some(handle) = backdrops.get(&mut images, &realm_id) {
            image.image = handle;
            cover.aspect = BACKDROP_ASPECT;
        }
    }
}

/// Screen-only state of the voyage, rebuilt each time the screen opens.
#[derive(Resource, Default)]
pub struct VoyageScreen {
    window: Vec2,
    safe: SafeAreaInsets,
    /// Endurance last seen; `stale` stays set until it is drawn.
    energy: u32,
    /// Redraw now: a player action, or a window or safe-area change.
    dirty: bool,
    /// Redraw once no button is pressed: something changed behind the player's back.
    stale: bool,
    toast: Option<(String, f32)>,
    /// Chest just opened, shown until dismissed.
    opened_chest: Option<String>,
    /// Where the mouse was pressed.
    press_at: Option<Vec2>,
    /// The fingers that landed on this screen and may still swipe.
    swipers: Vec<u64>,
    press_arm: PressArm,
}

impl VoyageScreen {
    /// Returns the swipe of a finger lifted this frame and updates who may still swipe.
    fn follow_swipers(&mut self, touches: &Touches) -> Option<VoyageAction> {
        // The smallest id wins: the release order comes from a hash and varies.
        let swipe = touches
            .iter_just_released()
            .filter(|t| {
                let id = t.id();
                // A finger that landed and lifted within this frame is not listed yet.
                self.swipers.contains(&id)
                    || (touches.just_pressed(id) && touches.get_pressed(id).is_none())
            })
            .filter_map(|t| swipe_action(t.distance()).map(|action| (t.id(), action)))
            .min_by_key(|&(id, _)| id)
            .map(|(_, action)| action);
        // One page per gesture: the other fingers of a swipe must lift and land again.
        if swipe.is_some() {
            self.swipers.clear();
        }
        // Drops lifted and cancelled fingers. An id that landed again is a new finger.
        self.swipers
            .retain(|&id| touches.get_pressed(id).is_some() && !touches.just_pressed(id));
        self.swipers.extend(
            touches
                .iter_just_pressed()
                .map(|t| t.id())
                .filter(|&id| touches.get_pressed(id).is_some()),
        );
        swipe
    }
}

/// The realm change asked for by a press that travelled `delta` before its release.
fn swipe_action(delta: Vec2) -> Option<VoyageAction> {
    if delta.x.abs() < SWIPE_MIN_PX || delta.x.abs() <= delta.y.abs() * SWIPE_FLATNESS {
        return None;
    }
    Some(if delta.x < 0.0 {
        VoyageAction::NextRealm
    } else {
        VoyageAction::PreviousRealm
    })
}

#[derive(Component)]
pub struct VoyageRoot;

#[derive(Component, Clone, PartialEq, Eq, Debug)]
pub enum VoyageAction {
    Back,
    PreviousRealm,
    NextRealm,
    Node(usize),
    CloseCard,
    Play,
    DrinkMead,
    Chest(usize),
    DismissStory,
    DismissChest,
}

/// Slow breathing scale of the current medallion and its glow.
#[derive(Component)]
pub struct Pulse;

/// Falling gold spark of the realm celebration.
#[derive(Component)]
pub struct Spark {
    x: f32,
    speed: f32,
    phase: f32,
}

/// Positions and sizes of the realm screen, in logical pixels.
#[derive(Debug, Clone, Copy)]
pub struct VoyageLayout {
    pub header_h: f32,
    pub footer_h: f32,
    #[cfg(test)]
    pub path: Rect,
    pub node_px: f32,
    pub centers: [Vec2; VOYAGE_STAGES_PER_REALM],
}

pub fn compute_layout(win: Vec2, safe: SafeAreaInsets) -> VoyageLayout {
    let mode = HudLayoutMode::from_viewport(win.x, win.y);
    let (header_h, footer_h) = match mode {
        HudLayoutMode::Portrait => (138.0, 118.0),
        HudLayoutMode::PhoneLandscape => (62.0, 74.0),
        _ => (118.0, 122.0),
    };
    let top = safe.top + header_h;
    let height = (win.y - top - footer_h - safe.bottom).max(1.0);
    let inner_w = (win.x - safe.left - safe.right - 2.0 * PATH_MARGIN_PX).max(1.0);
    let width = inner_w.min(height * PATH_MAX_ASPECT);
    let left = safe.left + PATH_MARGIN_PX + (inner_w - width) * 0.5;
    let path = Rect::new(left, top, left + width, top + height);
    let mut centers = [Vec2::ZERO; VOYAGE_STAGES_PER_REALM];
    let steps = (VOYAGE_STAGES_PER_REALM - 1) as f32;
    let node_px = if mode.is_portrait() {
        let d = (height / 8.0)
            .min(width * 0.23)
            .clamp(NODE_MIN_PX, NODE_MAX_PX);
        let amp = ((width - d * 1.7) * 0.5).clamp(0.0, width * 0.3);
        let first = path.max.y - d * 0.95;
        let last = path.min.y + d * 0.75;
        for (i, c) in centers.iter_mut().enumerate() {
            let t = i as f32 / steps;
            *c = Vec2::new(
                path.center().x + amp * PORTRAIT_WIND[i],
                first + (last - first) * t,
            );
        }
        d
    } else {
        let d = (width / 9.0)
            .min(height * 0.36)
            .clamp(NODE_MIN_PX, NODE_MAX_PX);
        let amp = ((height - d * 1.9) * 0.5).clamp(0.0, d * 1.3);
        let first = path.min.x + d * 0.75;
        let last = path.max.x - d * 0.85;
        // Stars hang under a medallion, so the path sits a little above the middle.
        let mid = path.center().y - d * 0.14;
        for (i, c) in centers.iter_mut().enumerate() {
            let t = i as f32 / steps;
            *c = Vec2::new(first + (last - first) * t, mid + amp * LANDSCAPE_WIND[i]);
        }
        d
    };
    VoyageLayout {
        header_h,
        footer_h,
        #[cfg(test)]
        path,
        node_px,
        centers,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeState {
    Done(u8),
    Current,
    Locked,
}

fn node_state(ctx: &GameContext, stage_id: &str) -> NodeState {
    if ctx.city.completed_levels.contains(stage_id) {
        NodeState::Done(ctx.city.level_stars(stage_id))
    } else if ctx
        .city
        .is_voyage_stage_unlocked(&ctx.data.voyage, stage_id)
    {
        NodeState::Current
    } else {
        NodeState::Locked
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Story {
    Intro,
    Outro,
}

/// Locale key of the name of a story speaker, spelled out so the key guard sees it.
fn speaker_name_key(speaker: &str) -> &'static str {
    match speaker {
        "volva" => "voyage.ui.speaker.volva",
        "brokk" => "voyage.ui.speaker.brokk",
        _ => "voyage.ui.speaker.jarl",
    }
}

fn story_id(realm_id: &str, story: Story) -> String {
    let suffix = match story {
        Story::Intro => "intro",
        Story::Outro => "outro",
    };
    format!("voyage_{realm_id}_{suffix}")
}

fn realm_unlocked(ctx: &GameContext, realm: &VoyageRealmDef) -> bool {
    realm.stages.first().is_some_and(|stage| {
        ctx.city
            .is_voyage_stage_unlocked(&ctx.data.voyage, &stage.id)
    })
}

/// The story still to be told on the realm shown, if any.
fn pending_story(ctx: &GameContext, realm: &VoyageRealmDef) -> Option<Story> {
    if !realm_unlocked(ctx, realm) {
        return None;
    }
    let seen = |story| ctx.city.seen_chapters.contains(&story_id(&realm.id, story));
    if !seen(Story::Intro) {
        return Some(Story::Intro);
    }
    let done = realm
        .stages
        .iter()
        .all(|stage| ctx.city.completed_levels.contains(&stage.id));
    (done && !seen(Story::Outro)).then_some(Story::Outro)
}

fn shown_realm(ctx: &GameContext) -> Option<&VoyageRealmDef> {
    ctx.data.voyage.get(
        ctx.voyage_realm
            .min(ctx.data.voyage.len().saturating_sub(1)),
    )
}

/// What the screen needs to spawn itself.
#[derive(SystemParam)]
pub struct VoyageDeps<'w> {
    fjord: Res<'w, FjordTextures>,
    vfx: Res<'w, VfxTextures>,
    art: Res<'w, VoyageArt>,
    runes: Res<'w, RuneTextures>,
    backdrops: ResMut<'w, RealmBackdrops>,
    images: ResMut<'w, Assets<Image>>,
}

pub fn setup_voyage(mut screen: ResMut<VoyageScreen>) {
    *screen = VoyageScreen {
        dirty: true,
        ..default()
    };
}

pub fn cleanup_voyage(mut commands: Commands, roots: Query<Entity, With<VoyageRoot>>) {
    for entity in &roots {
        commands.entity(entity).try_despawn_recursive();
    }
}

/// Reads taps, swipes and keys, then rebuilds the screen when something changed.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "a Bevy system lists every input it reads"
)]
pub fn handle_voyage(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    scroll: Res<UiScrollMemory>,
    sound: Res<SoundBank>,
    safe: Res<SafeAreaInsets>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut ctx: ResMut<GameContext>,
    mut screen: ResMut<VoyageScreen>,
    mut next_state: ResMut<NextState<AppState>>,
    buttons: Query<(Entity, &Interaction, &VoyageAction), Changed<Interaction>>,
    roots: Query<Entity, With<VoyageRoot>>,
    mut deps: VoyageDeps,
) {
    let Ok(window) = windows.get_single() else {
        return;
    };
    let win = Vec2::new(window.width(), window.height());
    if win != screen.window || *safe != screen.safe {
        screen.window = win;
        screen.safe = *safe;
        screen.dirty = true;
    }
    // Endurance comes back and messages come and go while the screen is open. These only mark
    // the screen stale: a redraw would replace the button under a finger and lose its tap.
    if ctx.city.energy != screen.energy {
        screen.energy = ctx.city.energy;
        screen.stale = true;
    }
    if let Some(key) = ctx.status_notice_key.take() {
        // The web build draws the other-tab warning itself, over this screen.
        if key != NOTICE_SAVE_OTHER_TAB {
            screen.toast = Some((ctx.data.i18n.t(&key).to_string(), TOAST_SECS));
            screen.stale = true;
        }
    }
    // A message that is not drawn yet keeps its whole duration.
    if !screen.stale {
        if let Some((_, left)) = screen.toast.as_mut() {
            *left -= time.delta_secs();
            if *left <= 0.0 {
                screen.toast = None;
                screen.stale = true;
            }
        }
    }

    let tapped =
        screen
            .press_arm
            .completed_taps(buttons.iter().map(|(e, i, _)| (e, *i)), &touches, &scroll);
    let mut action = buttons
        .iter()
        .find(|(e, _, _)| tapped.contains(e))
        .map(|(_, _, a)| a.clone());

    if mouse.just_pressed(MouseButton::Left) {
        if let Some(at) = window.cursor_position() {
            screen.press_at = Some(at);
        }
    }
    let mut swipe = None;
    if mouse.just_released(MouseButton::Left) {
        let from = screen.press_at.take();
        swipe = from
            .zip(window.cursor_position())
            .and_then(|(from, to)| swipe_action(to - from));
    }
    // Fingers are followed on every frame, whether or not a swipe can change anything.
    swipe = screen.follow_swipers(&touches).or(swipe);
    if swipe.is_some() && !overlay_open(&ctx, &screen) {
        action = swipe;
    }

    if action.is_none() {
        action = key_action(&keys, &ctx, &screen);
    }

    if let Some(action) = action {
        apply_action(
            action,
            &mut commands,
            &sound,
            &mut ctx,
            &mut screen,
            &mut next_state,
        );
    }

    // A mouse press and release in one frame fires on the next one only: until then the
    // armed button must stay, although nothing is held any more.
    let busy = mouse.pressed(MouseButton::Left)
        || touches.iter().next().is_some()
        || screen.press_arm.is_armed();
    if screen.dirty || (screen.stale && !busy) {
        screen.dirty = false;
        screen.stale = false;
        // The buttons are replaced, so a press armed on one of them can never complete.
        screen.press_arm = PressArm::default();
        for root in &roots {
            commands.entity(root).try_despawn_recursive();
        }
        spawn_screen(&mut commands, &ctx, &screen, &mut deps);
    }
}

fn overlay_open(ctx: &GameContext, screen: &VoyageScreen) -> bool {
    ctx.voyage_card.is_some()
        || screen.opened_chest.is_some()
        || shown_realm(ctx).is_some_and(|realm| pending_story(ctx, realm).is_some())
}

fn key_action(
    keys: &ButtonInput<KeyCode>,
    ctx: &GameContext,
    screen: &VoyageScreen,
) -> Option<VoyageAction> {
    let realm = shown_realm(ctx)?;
    let story = pending_story(ctx, realm).is_some();
    let escape = keys.just_pressed(KeyCode::Escape);
    let enter = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);
    if escape || enter {
        if story {
            return Some(VoyageAction::DismissStory);
        }
        if screen.opened_chest.is_some() {
            return Some(VoyageAction::DismissChest);
        }
    }
    if ctx.voyage_card.is_some() {
        return if escape {
            Some(VoyageAction::CloseCard)
        } else {
            enter.then_some(VoyageAction::Play)
        };
    }
    if escape {
        return Some(VoyageAction::Back);
    }
    if story || screen.opened_chest.is_some() {
        return None;
    }
    if enter {
        let next = ctx.city.voyage_next_stage(&ctx.data.voyage)?;
        return realm
            .stages
            .iter()
            .position(|s| s.id == next.id)
            .map(VoyageAction::Node);
    }
    if keys.just_pressed(KeyCode::ArrowLeft) {
        return Some(VoyageAction::PreviousRealm);
    }
    keys.just_pressed(KeyCode::ArrowRight)
        .then_some(VoyageAction::NextRealm)
}

fn apply_action(
    action: VoyageAction,
    commands: &mut Commands,
    sound: &SoundBank,
    ctx: &mut GameContext,
    screen: &mut VoyageScreen,
    next_state: &mut NextState<AppState>,
) {
    let Some(realm) = shown_realm(ctx).cloned() else {
        next_state.set(AppState::FjordCity);
        return;
    };
    screen.dirty = true;
    let mut sfx = SfxKind::Swap;
    match action {
        VoyageAction::Back => next_state.set(AppState::FjordCity),
        VoyageAction::PreviousRealm => ctx.voyage_realm = ctx.voyage_realm.saturating_sub(1),
        VoyageAction::NextRealm => {
            ctx.voyage_realm = (ctx.voyage_realm + 1).min(ctx.data.voyage.len().saturating_sub(1));
        }
        VoyageAction::Node(idx) => {
            let Some(stage) = realm.stages.get(idx) else {
                return;
            };
            if node_state(ctx, &stage.id) == NodeState::Locked {
                sfx = SfxKind::Invalid;
                let text = if realm_unlocked(ctx, &realm) {
                    ctx.data
                        .i18n
                        .t_fmt("voyage.ui.locked_stage", &[("n", idx.to_string())])
                } else {
                    locked_realm_line(ctx)
                };
                screen.toast = Some((text, TOAST_SECS));
            } else {
                ctx.voyage_card = Some(stage.id.clone());
            }
        }
        VoyageAction::CloseCard => ctx.voyage_card = None,
        VoyageAction::Play => {
            let Some(stage_id) = ctx.voyage_card.clone() else {
                return;
            };
            match ctx.start_voyage_stage(&stage_id) {
                Ok(()) => next_state.set(AppState::Match3),
                Err(key) => {
                    sfx = SfxKind::Invalid;
                    screen.toast = Some((ctx.data.i18n.t(key).to_string(), TOAST_SECS));
                }
            }
        }
        VoyageAction::DrinkMead => {
            if ctx.city.try_drink_mead(&ctx.data.balance).is_ok() {
                ctx.persist();
                sfx = SfxKind::Upgrade;
            } else {
                sfx = SfxKind::Invalid;
            }
        }
        VoyageAction::Chest(idx) => {
            let id = wyrdstone_core::voyage_chest_id(&realm.id, idx);
            let voyage = ctx.data.voyage.clone();
            if ctx.city.try_claim_voyage_chest(&voyage, &id).is_some() {
                ctx.persist();
                screen.opened_chest = Some(id);
                sfx = SfxKind::Upgrade;
            } else if let Some(chest) = realm.chests.get(idx) {
                let text = if ctx.city.claimed_voyage_chests.contains(&id) {
                    ctx.data.i18n.t("voyage.ui.chest_claimed").to_string()
                } else {
                    ctx.data.i18n.t_fmt(
                        "voyage.ui.chest_locked",
                        &[("stars", chest.stars.to_string())],
                    )
                };
                screen.toast = Some((text, TOAST_SECS));
            }
        }
        VoyageAction::DismissStory => {
            if let Some(story) = pending_story(ctx, &realm) {
                ctx.city.seen_chapters.insert(story_id(&realm.id, story));
                ctx.persist();
            }
        }
        VoyageAction::DismissChest => screen.opened_chest = None,
    }
    play_sfx(commands, sound, sfx);
}

fn locked_realm_line(ctx: &GameContext) -> String {
    let previous = ctx
        .voyage_realm
        .checked_sub(1)
        .and_then(|i| ctx.data.voyage.get(i));
    match previous {
        Some(realm) => ctx.data.i18n.t_fmt(
            "voyage.ui.locked_realm",
            &[("realm", ctx.data.i18n.t(&realm.name_key).to_string())],
        ),
        // No realm comes before the first one: it opens with the voyage itself.
        None => ctx
            .data
            .i18n
            .t(PlayMode::Voyage.unlock_hint_key())
            .to_string(),
    }
}

fn absolute(rect: Rect) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(rect.min.x),
        top: Val::Px(rect.min.y),
        width: Val::Px(rect.width()),
        height: Val::Px(rect.height()),
        ..default()
    }
}

fn centred(center: Vec2, size: Vec2) -> Node {
    absolute(Rect::from_center_size(center, size))
}

fn full_screen() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(0.0),
        top: Val::Px(0.0),
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

fn label(
    parent: &mut ChildBuilder,
    text: impl Into<String>,
    font: TextFont,
    color: Color,
) -> Entity {
    parent
        .spawn((
            Text::new(text),
            font,
            TextColor(color),
            TextLayout::new_with_justify(JustifyText::Center),
            PickingBehavior::IGNORE,
        ))
        .id()
}

fn body_font(size: f32) -> TextFont {
    TextFont {
        font_size: size,
        ..default()
    }
}

/// Carved display text with a dark offset copy, readable on any painting.
fn carved(parent: &mut ChildBuilder, text: &str, font: TextFont, color: Color) {
    let offset = (font.font_size * 0.07).max(1.5);
    parent.spawn(Node::default()).with_children(|stack| {
        stack.spawn((
            Text::new(text),
            font.clone(),
            TextColor(Color::srgba(0.01, 0.02, 0.05, 0.95)),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(offset),
                top: Val::Px(offset),
                ..default()
            },
            PickingBehavior::IGNORE,
        ));
        label(stack, text, font, color);
    });
}

fn image_at(parent: &mut ChildBuilder, image: &Handle<Image>, node: Node, tint: Color) -> Entity {
    parent
        .spawn((
            ImageNode::new(image.clone()).with_color(tint),
            node,
            PickingBehavior::IGNORE,
        ))
        .id()
}

fn icon(parent: &mut ChildBuilder, image: &Handle<Image>, px: f32) {
    image_at(
        parent,
        image,
        Node {
            width: Val::Px(px),
            height: Val::Px(px),
            flex_shrink: 0.0,
            ..default()
        },
        Color::WHITE,
    );
}

fn stars_row(parent: &mut ChildBuilder, art: &VoyageArt, stars: u8, px: f32) {
    parent
        .spawn(Node {
            column_gap: Val::Px(1.0),
            align_items: AlignItems::FlexStart,
            ..default()
        })
        .with_children(|row| {
            for i in 0..3u8 {
                let image = if i < stars {
                    &art.star
                } else {
                    &art.star_empty
                };
                image_at(
                    row,
                    image,
                    Node {
                        width: Val::Px(px),
                        height: Val::Px(px),
                        // The middle star hangs lower, like an arc under the medallion.
                        margin: UiRect::top(Val::Px(if i == 1 { px * 0.28 } else { 0.0 })),
                        ..default()
                    },
                    Color::WHITE,
                );
            }
        });
}

/// A small padlock drawn with two nodes, `px` wide.
fn padlock(parent: &mut ChildBuilder, center: Vec2, px: f32) {
    let metal = Color::srgb(0.80, 0.84, 0.90);
    let shackle = Vec2::new(px * 0.62, px * 0.62);
    parent.spawn((
        Node {
            border: UiRect::all(Val::Px((px * 0.13).max(2.0))),
            ..centred(center - Vec2::new(0.0, px * 0.22), shackle)
        },
        BorderColor(metal),
        BorderRadius::all(Val::Percent(50.0)),
        PickingBehavior::IGNORE,
    ));
    parent
        .spawn((
            Node {
                border: UiRect::all(Val::Px(1.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..centred(
                    center + Vec2::new(0.0, px * 0.2),
                    Vec2::new(px * 0.94, px * 0.7),
                )
            },
            BackgroundColor(metal),
            BorderColor(Color::srgb(0.20, 0.24, 0.32)),
            BorderRadius::all(Val::Px(px * 0.14)),
            PickingBehavior::IGNORE,
        ))
        .with_children(|body| {
            body.spawn((
                Node {
                    width: Val::Px(px * 0.14),
                    height: Val::Px(px * 0.30),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.16, 0.20, 0.28)),
                BorderRadius::all(Val::Px(px * 0.07)),
            ));
        });
}

/// A button of the voyage screens; `enabled` only changes its look, taps stay reported.
fn button(
    parent: &mut ChildBuilder,
    action: VoyageAction,
    text: &str,
    font: TextFont,
    (bg, fg): (Color, Color),
    mut node: Node,
) {
    node.justify_content = JustifyContent::Center;
    node.align_items = AlignItems::Center;
    node.border = UiRect::all(Val::Px(1.5));
    if node.min_height == Val::Auto {
        node.min_height = Val::Px(MIN_TOUCH_TARGET_PX);
    }
    parent
        .spawn((
            Button,
            action,
            node,
            BackgroundColor(bg),
            BorderColor(Color::srgba(0.93, 0.74, 0.29, 0.75)),
            BorderRadius::all(Val::Px(RADIUS_LG)),
            button_shadow(),
        ))
        .with_children(|btn| {
            label(btn, text, font, fg);
        });
}

fn spawn_screen(
    commands: &mut Commands,
    ctx: &GameContext,
    screen: &VoyageScreen,
    deps: &mut VoyageDeps,
) {
    let Some(realm) = shown_realm(ctx) else {
        return;
    };
    let win = screen.window;
    let safe = screen.safe;
    let layout = compute_layout(win, safe);
    let unlocked = realm_unlocked(ctx, realm);
    let backdrop = deps.backdrops.get(&mut deps.images, &realm.id);
    let deps = &*deps;
    commands
        .spawn((
            VoyageRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(COLOR_BG_DEEP),
        ))
        .with_children(|root| {
            if let Some(image) = backdrop {
                let tint = if unlocked { Color::WHITE } else { LOCKED_TINT };
                image_at(root, &image, backdrop_node(win), tint);
            }
            // Darkened top and bottom edges carry the header and the chest bar.
            image_at(
                root,
                &deps.art.scrim,
                absolute(Rect::new(
                    0.0,
                    0.0,
                    win.x,
                    safe.top + layout.header_h * 1.45,
                )),
                Color::WHITE,
            );
            root.spawn((
                ImageNode::new(deps.art.scrim.clone()).with_flip_y(),
                absolute(Rect::new(
                    0.0,
                    win.y - layout.footer_h * 1.5 - safe.bottom,
                    win.x,
                    win.y,
                )),
                PickingBehavior::IGNORE,
            ));

            spawn_path(root, ctx, deps, realm, &layout);
            spawn_header(root, ctx, deps, realm, screen);
            // A locked realm has no stars to count: the condition takes the bar's place.
            if unlocked {
                spawn_chest_bar(root, ctx, deps, realm, &layout, screen);
            } else {
                spawn_locked_notice(root, ctx, &layout, screen);
            }
            if let Some(story) = pending_story(ctx, realm) {
                spawn_story(root, ctx, deps, realm, story, screen);
            } else if let Some(chest_id) = &screen.opened_chest {
                spawn_chest_reward(root, ctx, deps, realm, chest_id, safe);
            } else if let Some(stage_id) = &ctx.voyage_card {
                spawn_card(root, ctx, deps, realm, stage_id, screen);
            }
            if let Some((text, _)) = &screen.toast {
                spawn_toast(root, text, safe.bottom + layout.footer_h + 8.0);
            }
        });
}

fn spawn_header(
    root: &mut ChildBuilder,
    ctx: &GameContext,
    deps: &VoyageDeps,
    realm: &VoyageRealmDef,
    screen: &VoyageScreen,
) {
    let i18n = &ctx.data.i18n;
    let win = screen.window;
    let safe = screen.safe;
    let mode = HudLayoutMode::from_viewport(win.x, win.y);
    let portrait = mode.is_portrait();
    let phone = mode.is_phone_landscape();
    let title_px = if phone {
        21.0
    } else if portrait {
        27.0
    } else {
        40.0
    };
    let edge = if phone { 6.0 } else { 12.0 };
    let ghost = (PANEL_GLASS, COLOR_TEXT_PRIMARY);

    button(
        root,
        VoyageAction::Back,
        i18n.t("voyage.ui.back_village"),
        body_font(FONT_BODY),
        ghost,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(edge + safe.left),
            top: Val::Px(if phone { 6.0 } else { 10.0 } + safe.top),
            padding: UiRect::horizontal(Val::Px(14.0)),
            ..default()
        },
    );

    // Endurance, opposite the way back.
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(edge + safe.right),
            top: Val::Px(if phone { 6.0 } else { 10.0 } + safe.top),
            min_height: Val::Px(MIN_TOUCH_TARGET_PX),
            column_gap: Val::Px(6.0),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(Val::Px(12.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(PANEL_GLASS),
        BorderColor(COLOR_PANEL_BORDER),
        BorderRadius::all(Val::Px(RADIUS_LG)),
    ))
    .with_children(|pill| {
        icon(pill, &deps.vfx.icon_energy, 20.0);
        label(
            pill,
            format!(
                "{}/{}",
                ctx.city.energy,
                ctx.city.max_energy(&ctx.data.balance)
            ),
            body_font(FONT_BODY),
            COLOR_RES_ENERGY,
        );
    });

    // Realm name between the two arrows, under the top row on narrow screens.
    let row_top = safe.top + if portrait { 60.0 } else { 4.0 };
    let row_w = title_row_width(win);
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px((win.x - row_w) * 0.5),
            top: Val::Px(row_top),
            width: Val::Px(row_w),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            ..default()
        },
        PickingBehavior::IGNORE,
    ))
    .with_children(|row| {
        let arrow = |row: &mut ChildBuilder, action: VoyageAction, text: &str, visible: bool| {
            let side = Node {
                width: Val::Px(MIN_TOUCH_TARGET_PX + 4.0),
                height: Val::Px(MIN_TOUCH_TARGET_PX + 4.0),
                flex_shrink: 0.0,
                ..default()
            };
            if visible {
                button(
                    row,
                    action,
                    text,
                    display_font(&deps.fjord, 26.0),
                    (PANEL_GLASS, COLOR_ACCENT_GOLD),
                    side,
                );
            } else {
                row.spawn((side, PickingBehavior::IGNORE));
            }
        };
        arrow(row, VoyageAction::PreviousRealm, "<", ctx.voyage_realm > 0);
        row.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(2.0),
                ..default()
            },
            PickingBehavior::IGNORE,
        ))
        .with_children(|title| {
            carved(
                title,
                i18n.t(&realm.name_key),
                display_font(&deps.fjord, title_px),
                COLOR_ACCENT_GOLD,
            );
            carved(
                title,
                i18n.t(&realm.epithet_key),
                body_font(if phone { FONT_SMALL } else { FONT_BODY }),
                COLOR_TEXT_PRIMARY,
            );
            if !phone {
                spawn_realm_pips(title, ctx);
            }
        });
        arrow(
            row,
            VoyageAction::NextRealm,
            ">",
            ctx.voyage_realm + 1 < ctx.data.voyage.len(),
        );
    });
}

/// One dot per realm: gold once conquered, ringed for the one on screen.
fn spawn_realm_pips(parent: &mut ChildBuilder, ctx: &GameContext) {
    parent
        .spawn(Node {
            column_gap: Val::Px(5.0),
            margin: UiRect::top(Val::Px(4.0)),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            for (idx, realm) in ctx.data.voyage.iter().enumerate() {
                let done = realm
                    .stages
                    .iter()
                    .all(|s| ctx.city.completed_levels.contains(&s.id));
                let color = if done {
                    COLOR_ACCENT_GOLD
                } else if realm_unlocked(ctx, realm) {
                    COLOR_TEXT_PRIMARY
                } else {
                    Color::srgba(0.55, 0.62, 0.74, 0.55)
                };
                let shown = idx == ctx.voyage_realm;
                row.spawn((
                    Node {
                        width: Val::Px(if shown { 18.0 } else { 8.0 }),
                        height: Val::Px(8.0),
                        ..default()
                    },
                    BackgroundColor(color),
                    BorderRadius::all(Val::Px(4.0)),
                ));
            }
        });
}

/// Catmull-Rom point between `p1` and `p2`.
fn spline(p: [Vec2; 4], t: f32) -> Vec2 {
    let [p0, p1, p2, p3] = p;
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (p2 - p0) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3)
}

/// Evenly spaced stepping stones along the segment from node `seg` to the next one.
fn path_dots(centers: &[Vec2], seg: usize, spacing: f32) -> Vec<Vec2> {
    const SAMPLES: usize = 48;
    let at = |i: isize| centers[i.clamp(0, centers.len() as isize - 1) as usize];
    let i = seg as isize;
    let p = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    let mut dots = Vec::new();
    let mut last = p[1];
    let mut travelled = spacing * 0.5;
    for step in 1..=SAMPLES {
        let point = spline(p, step as f32 / SAMPLES as f32);
        travelled += point.distance(last);
        last = point;
        if travelled >= spacing {
            travelled -= spacing;
            dots.push(point);
        }
    }
    dots
}

fn spawn_path(
    root: &mut ChildBuilder,
    ctx: &GameContext,
    deps: &VoyageDeps,
    realm: &VoyageRealmDef,
    layout: &VoyageLayout,
) {
    let d = layout.node_px;
    let count = realm.stages.len().min(VOYAGE_STAGES_PER_REALM);
    let states: Vec<NodeState> = realm
        .stages
        .iter()
        .take(count)
        .map(|s| node_state(ctx, &s.id))
        .collect();
    let scale_of = |idx: usize| {
        if realm.stages[idx].boss_id.is_some() {
            BOSS_SCALE
        } else if states[idx] == NodeState::Current {
            CURRENT_SCALE
        } else {
            1.0
        }
    };
    let dot = (d * 0.13).clamp(7.0, 15.0);
    for (seg, state) in states.iter().enumerate().take(count.saturating_sub(1)) {
        let walked = matches!(state, NodeState::Done(_));
        for point in path_dots(&layout.centers[..count], seg, dot * 1.75) {
            let hidden = [seg, seg + 1]
                .iter()
                .any(|&i| layout.centers[i].distance(point) < d * scale_of(i) * 0.54);
            if hidden {
                continue;
            }
            let (fill, rim) = if walked {
                (Color::srgb(0.98, 0.80, 0.36), Color::srgb(0.38, 0.25, 0.08))
            } else {
                (
                    Color::srgba(0.86, 0.90, 0.96, 0.82),
                    Color::srgba(0.05, 0.08, 0.14, 0.85),
                )
            };
            root.spawn((
                Node {
                    border: UiRect::all(Val::Px((dot * 0.18).max(1.5))),
                    ..centred(point, Vec2::splat(dot))
                },
                BackgroundColor(fill),
                BorderColor(rim),
                BorderRadius::all(Val::Percent(50.0)),
                BoxShadow {
                    color: DROP_SHADOW,
                    x_offset: Val::Px(0.0),
                    y_offset: Val::Px(2.0),
                    spread_radius: Val::Px(0.0),
                    blur_radius: Val::Px(4.0),
                },
                PickingBehavior::IGNORE,
            ));
        }
    }

    for (idx, (stage, &state)) in realm.stages.iter().zip(&states).enumerate() {
        let size = d * scale_of(idx);
        let center = layout.centers[idx];
        let boss = stage.boss_id.as_deref();
        let height = if boss.is_some() {
            size * BOSS_ASPECT
        } else {
            size
        };
        // Soft ground shadow, so the medallion rests on the landscape.
        image_at(
            root,
            &deps.vfx.soft_orb,
            centred(
                center + Vec2::new(0.0, size * 0.28),
                Vec2::new(size * 1.55, size * 1.05),
            ),
            DROP_SHADOW,
        );
        let glow = match (state, boss) {
            (NodeState::Current, _) => Some(GOLD_GLOW),
            (_, Some(_)) => Some(BOSS_GLOW),
            _ => None,
        };
        if let Some(color) = glow {
            let mut glow = root.spawn((
                ImageNode::new(deps.vfx.soft_orb.clone()).with_color(color),
                centred(center, Vec2::splat(size * 1.85)),
                PickingBehavior::IGNORE,
            ));
            if state == NodeState::Current {
                glow.insert(Pulse);
            }
        }
        let medallion = match (boss, state) {
            (Some(_), _) => &deps.art.node_boss,
            (None, NodeState::Done(_)) => &deps.art.node_done,
            (None, NodeState::Current) => &deps.art.node_current,
            (None, NodeState::Locked) => &deps.art.node_locked,
        };
        let mut node = root.spawn((
            Button,
            VoyageAction::Node(idx),
            centred(center, Vec2::new(size, height)),
            BackgroundColor(Color::NONE),
        ));
        if state == NodeState::Current {
            node.insert((Pulse, NoButtonScale));
        }
        node.with_children(|node| {
            let dim = state == NodeState::Locked;
            image_at(
                node,
                medallion,
                absolute(Rect::new(0.0, 0.0, size, height)),
                Color::WHITE,
            );
            if let Some(portrait) = boss.and_then(|id| deps.fjord.boss_portrait(id)) {
                let (cx, cy, share) = BOSS_DISC;
                let disc = size * share;
                let tint = if dim {
                    Color::srgb(0.46, 0.48, 0.58)
                } else {
                    Color::WHITE
                };
                node.spawn((
                    ImageNode::new(portrait).with_color(tint),
                    centred(Vec2::new(size * cx, height * cy), Vec2::splat(disc)),
                    BorderRadius::all(Val::Percent(50.0)),
                    PickingBehavior::IGNORE,
                ));
            } else {
                node.spawn((
                    Node {
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..absolute(Rect::new(0.0, 0.0, size, height))
                    },
                    PickingBehavior::IGNORE,
                ))
                .with_children(|slot| {
                    let color = if dim {
                        COLOR_TEXT_MUTED
                    } else {
                        Color::srgb(1.0, 0.95, 0.80)
                    };
                    carved(
                        slot,
                        &(idx + 1).to_string(),
                        display_font(&deps.fjord, size * 0.38),
                        color,
                    );
                });
            }
        });
        match state {
            NodeState::Done(stars) => {
                let px = (d * 0.34).max(17.0);
                root.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(center.x - px * 2.0),
                        width: Val::Px(px * 4.0),
                        top: Val::Px(center.y + height * 0.5 - px * 0.34),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    PickingBehavior::IGNORE,
                ))
                .with_children(|row| stars_row(row, &deps.art, stars, px));
            }
            NodeState::Locked => {
                padlock(
                    root,
                    center + Vec2::new(0.0, height * 0.46),
                    (d * 0.30).max(16.0),
                );
            }
            NodeState::Current => {}
        }
    }
}

fn spawn_chest_bar(
    root: &mut ChildBuilder,
    ctx: &GameContext,
    deps: &VoyageDeps,
    realm: &VoyageRealmDef,
    layout: &VoyageLayout,
    screen: &VoyageScreen,
) {
    let win = screen.window;
    let safe = screen.safe;
    let phone = HudLayoutMode::from_viewport(win.x, win.y).is_phone_landscape();
    let panel_w = chest_panel_width(screen);
    let panel_h = layout.footer_h - if phone { 8.0 } else { 16.0 };
    let stars = ctx.city.voyage_realm_stars(realm);
    let max = wyrdstone_core::VOYAGE_MAX_REALM_STARS;
    let count_w = 92.0;
    let track_w = panel_w - count_w - 28.0;
    let chest_px = chest_size(
        if phone { 40.0 } else { 58.0 },
        track_w,
        realm.chests.iter().map(|chest| chest.stars),
    );
    root.spawn((
        Node {
            border: UiRect::all(Val::Px(1.0)),
            ..absolute(Rect::new(
                (win.x - panel_w) * 0.5,
                win.y - safe.bottom - panel_h - if phone { 4.0 } else { 10.0 },
                (win.x + panel_w) * 0.5,
                win.y - safe.bottom - if phone { 4.0 } else { 10.0 },
            ))
        },
        BackgroundColor(PANEL_GLASS),
        BorderColor(Color::srgba(0.93, 0.74, 0.29, 0.45)),
        BorderRadius::all(Val::Px(14.0)),
    ))
    .with_children(|panel| {
        panel
            .spawn(Node {
                column_gap: Val::Px(6.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..absolute(Rect::new(0.0, 0.0, count_w, panel_h - 2.0))
            })
            .with_children(|count| {
                icon(count, &deps.art.star, if phone { 24.0 } else { 30.0 });
                label(
                    count,
                    ctx.data.i18n.t_fmt(
                        "voyage.ui.stars",
                        &[("done", stars.to_string()), ("max", max.to_string())],
                    ),
                    display_font(&deps.fjord, if phone { 18.0 } else { 22.0 }),
                    COLOR_TEXT_PRIMARY,
                );
            });
        let bar_y = if phone {
            panel_h * 0.5 - 6.0
        } else {
            panel_h * 0.46
        };
        let bar = |share: f32, color: Color| {
            (
                absolute(Rect::new(
                    count_w,
                    bar_y - 4.0,
                    count_w + (track_w * share).max(1.0),
                    bar_y + 4.0,
                )),
                BackgroundColor(color),
                BorderRadius::all(Val::Px(4.0)),
            )
        };
        panel.spawn(bar(1.0, Color::srgba(0.30, 0.36, 0.48, 0.85)));
        if stars > 0 {
            panel.spawn(bar(stars as f32 / max as f32, COLOR_ACCENT_GOLD));
        }
        for (idx, chest) in realm.chests.iter().enumerate().take(3) {
            let id = wyrdstone_core::voyage_chest_id(&realm.id, idx);
            let claimed = ctx.city.claimed_voyage_chests.contains(&id);
            let ready = !claimed && stars >= chest.stars;
            let x = count_w + track_w * chest.stars as f32 / max as f32;
            let center = Vec2::new(x, bar_y - if phone { 0.0 } else { 6.0 });
            if ready {
                panel.spawn((
                    Pulse,
                    ImageNode::new(deps.vfx.soft_orb.clone()).with_color(GOLD_GLOW),
                    centred(center, Vec2::splat(chest_px * 1.7)),
                    PickingBehavior::IGNORE,
                ));
            }
            let (image, tint) = if claimed {
                (&deps.art.chest_open, Color::srgb(0.66, 0.68, 0.74))
            } else if ready {
                (&deps.art.chests[idx], Color::WHITE)
            } else {
                (&deps.art.chests[idx], Color::srgb(0.62, 0.66, 0.76))
            };
            panel
                .spawn((
                    Button,
                    VoyageAction::Chest(idx),
                    centred(center, Vec2::splat(f32::max(chest_px, MIN_TOUCH_TARGET_PX))),
                    BackgroundColor(Color::NONE),
                ))
                .with_children(|btn| {
                    btn.spawn((
                        ImageNode::new(image.clone()).with_color(tint),
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        PickingBehavior::IGNORE,
                    ));
                });
            // Threshold under its chest.
            panel
                .spawn((
                    Node {
                        column_gap: Val::Px(2.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..absolute(Rect::new(
                            x - 30.0,
                            panel_h - if phone { 19.0 } else { 27.0 },
                            x + 30.0,
                            panel_h - if phone { 3.0 } else { 7.0 },
                        ))
                    },
                    PickingBehavior::IGNORE,
                ))
                .with_children(|row| {
                    label(
                        row,
                        chest.stars.to_string(),
                        body_font(FONT_SMALL),
                        if stars >= chest.stars {
                            COLOR_ACCENT_GOLD
                        } else {
                            COLOR_TEXT_PRIMARY
                        },
                    );
                    icon(row, &deps.art.star, 13.0);
                });
        }
    });
}

fn chest_panel_width(screen: &VoyageScreen) -> f32 {
    (screen.window.x - screen.safe.left - screen.safe.right - 16.0).min(580.0)
}

/// Shrinks the chests until neighbours no longer touch along the track.
fn chest_size(preferred: f32, track_w: f32, thresholds: impl Iterator<Item = u32>) -> f32 {
    let thresholds: Vec<u32> = thresholds.collect();
    thresholds.windows(2).fold(preferred, |size, pair| {
        let gap = track_w * pair[1].saturating_sub(pair[0]) as f32
            / wyrdstone_core::VOYAGE_MAX_REALM_STARS as f32;
        size.min(gap - CHEST_GAP_PX)
    })
}

/// The window without its system insets.
fn safe_size(win: Vec2, safe: SafeAreaInsets) -> Vec2 {
    (win - Vec2::new(safe.left + safe.right, safe.top + safe.bottom)).max(Vec2::ONE)
}

/// Width of the stage card.
fn card_width(win: Vec2, safe: SafeAreaInsets) -> f32 {
    let room = safe_size(win, safe).x;
    if HudLayoutMode::from_viewport(win.x, win.y).is_portrait() {
        (room - 20.0).min(440.0)
    } else {
        (room - 32.0).min(760.0)
    }
}

/// Width of the story panel.
fn story_width(win: Vec2, safe: SafeAreaInsets) -> f32 {
    (safe_size(win, safe).x - 24.0).min(620.0)
}

/// Width of the row that holds the realm name between its arrows.
fn title_row_width(win: Vec2) -> f32 {
    if HudLayoutMode::from_viewport(win.x, win.y).is_portrait() {
        win.x - 16.0
    } else {
        (win.x - 2.0 * 170.0).min(720.0)
    }
}

/// Dimmed full-screen layer above the path, closing with `action`. Its content is centred
/// clear of the system insets.
fn overlay(
    root: &mut ChildBuilder,
    safe: SafeAreaInsets,
    action: VoyageAction,
    build: impl FnOnce(&mut ChildBuilder),
) {
    root.spawn((
        Button,
        NoButtonScale,
        action,
        Node {
            padding: UiRect {
                left: Val::Px(safe.left),
                right: Val::Px(safe.right),
                top: Val::Px(safe.top),
                bottom: Val::Px(safe.bottom),
            },
            ..full_screen()
        },
        BackgroundColor(SCRIM),
        ZIndex(MODAL_Z),
    ))
    .with_children(build);
}

fn spawn_locked_notice(
    root: &mut ChildBuilder,
    ctx: &GameContext,
    layout: &VoyageLayout,
    screen: &VoyageScreen,
) {
    let width = chest_panel_width(screen);
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px((screen.window.x - width) * 0.5),
            width: Val::Px(width),
            bottom: Val::Px(screen.safe.bottom + 6.0),
            min_height: Val::Px(layout.footer_h - 16.0),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            row_gap: Val::Px(4.0),
            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.5)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.04, 0.07, 0.12, 0.94)),
        BorderColor(COLOR_PANEL_BORDER),
        BorderRadius::all(Val::Px(14.0)),
        modal_shadow(),
        ZIndex(MODAL_Z - 1),
    ))
    .with_children(|card| {
        label(
            card,
            ctx.data.i18n.t("voyage.ui.locked_realm_title"),
            body_font(FONT_HEADING),
            COLOR_ACCENT_GOLD,
        );
        label(
            card,
            locked_realm_line(ctx),
            body_font(FONT_BODY),
            COLOR_TEXT_PRIMARY,
        );
    });
}

fn spawn_toast(root: &mut ChildBuilder, text: &str, bottom: f32) {
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Px(bottom),
            justify_content: JustifyContent::Center,
            padding: UiRect::horizontal(Val::Px(12.0)),
            ..default()
        },
        ZIndex(TOAST_Z),
        PickingBehavior::IGNORE,
    ))
    .with_children(|row| {
        row.spawn((
            Node {
                padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BackgroundColor(COLOR_PANEL_DARK),
            BorderColor(COLOR_ACCENT_GOLD),
            BorderRadius::all(Val::Px(RADIUS_MD)),
        ))
        .with_children(|card| {
            label(card, text, body_font(FONT_BODY), COLOR_TEXT_PRIMARY);
        });
    });
}

fn spawn_story(
    root: &mut ChildBuilder,
    ctx: &GameContext,
    deps: &VoyageDeps,
    realm: &VoyageRealmDef,
    story: Story,
    screen: &VoyageScreen,
) {
    let win = screen.window;
    let i18n = &ctx.data.i18n;
    let narrow = win.x < 600.0;
    let short = win.y < 560.0;
    let portrait_px = if short || narrow { 96.0 } else { 150.0 };
    let width = story_width(win, screen.safe);
    let outro = story == Story::Outro;
    overlay(root, screen.safe, VoyageAction::DismissStory, |layer| {
        if outro && !ctx.reduced_motion {
            for i in 0..SPARK_COUNT {
                let size = 8.0 + (i % 4) as f32 * 5.0;
                layer.spawn((
                    Spark {
                        x: ((i * 61 + 13) % 100) as f32,
                        speed: 9.0 + (i % 7) as f32 * 3.0,
                        phase: ((i * 37) % 100) as f32,
                    },
                    ImageNode::new(deps.vfx.soft_orb.clone())
                        .with_color(Color::srgba(1.0, 0.82, 0.36, 0.9)),
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Px(size),
                        height: Val::Px(size),
                        ..default()
                    },
                    PickingBehavior::IGNORE,
                ));
            }
        }
        layer
            .spawn((
                sliced_panel_image(&deps.vfx),
                Node {
                    width: Val::Px(width),
                    flex_direction: if narrow {
                        FlexDirection::Column
                    } else {
                        FlexDirection::Row
                    },
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(18.0),
                    row_gap: Val::Px(10.0),
                    padding: UiRect::all(Val::Px(if short { 14.0 } else { 22.0 })),
                    ..default()
                },
                modal_shadow(),
                PickingBehavior::IGNORE,
            ))
            .with_children(|card| {
                if let Some(portrait) = deps.fjord.portrait(&realm.speaker) {
                    card.spawn((
                        ImageNode::new(portrait),
                        Node {
                            width: Val::Px(portrait_px),
                            height: Val::Px(portrait_px),
                            flex_shrink: 0.0,
                            border: UiRect::all(Val::Px(2.0)),
                            ..default()
                        },
                        BorderColor(COLOR_ACCENT_GOLD),
                        BorderRadius::all(Val::Px(14.0)),
                    ));
                }
                card.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(8.0),
                    flex_shrink: 1.0,
                    min_width: Val::Px(0.0),
                    ..default()
                })
                .with_children(|text| {
                    if outro {
                        label(
                            text,
                            i18n.t("voyage.ui.realm_done"),
                            display_font(&deps.fjord, 24.0),
                            COLOR_ACCENT_GOLD,
                        );
                    }
                    label(
                        text,
                        i18n.t(speaker_name_key(&realm.speaker)),
                        body_font(FONT_SMALL),
                        COLOR_ACCENT_TEAL_TEXT,
                    );
                    let line = if outro {
                        &realm.outro_key
                    } else {
                        &realm.intro_key
                    };
                    label(text, i18n.t(line), body_font(FONT_BODY), COLOR_TEXT_PRIMARY);
                    if !outro {
                        label(
                            text,
                            i18n.t(&realm.mechanic_key),
                            body_font(FONT_SMALL),
                            COLOR_ACCENT_GOLD,
                        );
                    }
                    label(
                        text,
                        i18n.t("voyage.ui.tap_continue"),
                        body_font(FONT_SMALL),
                        COLOR_TEXT_MUTED,
                    );
                });
            });
    });
}

fn reward_pills(parent: &mut ChildBuilder, deps: &VoyageDeps, reward: &ResourceBundle) {
    let vfx = &deps.vfx;
    parent
        .spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            justify_content: JustifyContent::Center,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|row| {
            let parts = [
                (&vfx.icon_wood, reward.wood, COLOR_RES_WOOD),
                (&vfx.icon_stone, reward.stone, COLOR_RES_STONE),
                (&vfx.icon_gold, reward.gold, COLOR_ACCENT_GOLD),
                (&vfx.icon_mead, reward.mead, COLOR_RES_MEAD),
            ];
            for (image, amount, color) in parts.into_iter().filter(|p| p.1 > 0) {
                row.spawn((
                    Node {
                        column_gap: Val::Px(4.0),
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(COLOR_PANEL_DARK),
                    BorderRadius::all(Val::Px(RADIUS_SM)),
                ))
                .with_children(|pill| {
                    icon(pill, image, 18.0);
                    label(pill, amount.to_string(), body_font(FONT_BODY), color);
                });
            }
        });
}

fn spawn_chest_reward(
    root: &mut ChildBuilder,
    ctx: &GameContext,
    deps: &VoyageDeps,
    realm: &VoyageRealmDef,
    chest_id: &str,
    safe: SafeAreaInsets,
) {
    let i18n = &ctx.data.i18n;
    let Some(chest) = realm
        .chests
        .iter()
        .enumerate()
        .find(|(idx, _)| wyrdstone_core::voyage_chest_id(&realm.id, *idx) == chest_id)
        .map(|(_, chest)| chest)
    else {
        return;
    };
    let tools = &chest.tools;
    let tool_count = tools.mjolnir
        + tools.surtr_ember
        + tools.loki_shuffle
        + tools.thor_bolt
        + tools.bifrost_prism
        + tools.drakkar_charge;
    overlay(root, safe, VoyageAction::DismissChest, |layer| {
        layer
            .spawn((
                sliced_panel_image(&deps.vfx),
                Node {
                    width: Val::Px(340.0),
                    max_width: Val::Percent(94.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(8.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    ..default()
                },
                modal_shadow(),
                PickingBehavior::IGNORE,
            ))
            .with_children(|card| {
                label(
                    card,
                    i18n.t("voyage.ui.chest_opened"),
                    display_font(&deps.fjord, 22.0),
                    COLOR_ACCENT_GOLD,
                );
                icon(card, &deps.art.chest_open, 120.0);
                reward_pills(card, deps, &chest.reward);
                if chest.glory > 0 {
                    label(
                        card,
                        i18n.t_fmt(
                            "city.panel.reward.glory",
                            &[("glory", chest.glory.to_string())],
                        ),
                        body_font(FONT_BODY),
                        COLOR_TEXT_PRIMARY,
                    );
                }
                if tool_count > 0 {
                    label(
                        card,
                        i18n.t_fmt("voyage.ui.tools", &[("count", tool_count.to_string())]),
                        body_font(FONT_BODY),
                        COLOR_ACCENT_TEAL_TEXT,
                    );
                }
                label(
                    card,
                    i18n.t("voyage.ui.tap_continue"),
                    body_font(FONT_SMALL),
                    COLOR_TEXT_MUTED,
                );
            });
    });
}

/// Board shape and obstacles of a stage, drawn inside a `box_px` square.
fn spawn_miniature(
    parent: &mut ChildBuilder,
    ctx: &GameContext,
    deps: &VoyageDeps,
    stage_id: &str,
    box_px: f32,
) {
    let Some(level) = voyage_stage_by_id(&ctx.data.voyage, stage_id)
        .and_then(|stage| stage.to_level_def(&ctx.data.balance.voyage).ok())
    else {
        return;
    };
    let cell = (box_px / level.cols.max(level.rows).max(1) as f32).floor();
    let size = Vec2::new(level.cols as f32, level.rows as f32) * cell;
    let runes = &deps.runes;
    parent
        .spawn((
            Node {
                width: Val::Px(size.x + 8.0),
                height: Val::Px(size.y + 8.0),
                flex_shrink: 0.0,
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.05, 0.09, 0.85)),
            BorderColor(Color::srgba(0.93, 0.74, 0.29, 0.45)),
            BorderRadius::all(Val::Px(RADIUS_MD)),
        ))
        .with_children(|board| {
            for row in 0..level.rows {
                for col in 0..level.cols {
                    let at = (col, row);
                    if level.blocked_cells.contains(&at) {
                        continue;
                    }
                    let origin = Vec2::new(col as f32, row as f32) * cell + Vec2::splat(2.5);
                    let rect = Rect::from_corners(origin, origin + Vec2::splat(cell - 1.5));
                    let cursed = level.cursed_cells.iter().any(|c| (c.0, c.1) == at);
                    let portal = level
                        .portals
                        .iter()
                        .any(|(from, to)| *from == at || *to == at);
                    let fill = if cursed {
                        Color::srgb(0.46, 0.20, 0.56)
                    } else {
                        Color::srgb(0.30, 0.40, 0.56)
                    };
                    board
                        .spawn((
                            Node {
                                border: UiRect::all(Val::Px(if portal { 2.0 } else { 0.0 })),
                                ..absolute(rect)
                            },
                            BackgroundColor(fill),
                            BorderColor(Color::srgb(0.40, 0.96, 0.98)),
                            BorderRadius::all(Val::Px(if portal { cell } else { 3.0 })),
                        ))
                        .with_children(|tile| {
                            let mut overlay_image = |image: &Handle<Image>, tint: Color| {
                                image_at(
                                    tile,
                                    image,
                                    Node {
                                        position_type: PositionType::Absolute,
                                        width: Val::Percent(100.0),
                                        height: Val::Percent(100.0),
                                        ..default()
                                    },
                                    tint,
                                );
                            };
                            if let Some(c) = level.crate_cells.iter().find(|c| (c.0, c.1) == at) {
                                let image = if c.2 > 1 {
                                    &runes.crate_layer2
                                } else {
                                    &runes.crate_layer1
                                };
                                overlay_image(image, Color::WHITE);
                            }
                            if level.relic_cells.contains(&at) {
                                overlay_image(&runes.relic_icon, Color::WHITE);
                            }
                            if let Some(c) = level.ice_cells.iter().find(|c| (c.0, c.1) == at) {
                                let image = if c.2 > 1 {
                                    &runes.ice_top_layer2
                                } else {
                                    &runes.ice_top_layer1
                                };
                                overlay_image(image, Color::WHITE);
                            }
                            if level.chained_cells.contains(&at) {
                                overlay_image(&runes.chain_overlay, Color::WHITE);
                            }
                            if level.fog_cells.contains(&at) {
                                overlay_image(
                                    &deps.vfx.soft_orb,
                                    Color::srgba(0.90, 0.94, 1.0, 0.95),
                                );
                            }
                        });
                }
            }
        });
}

/// On a boss stage the score target is the boss's hit points, as the board shows it.
fn objective_line(ctx: &GameContext, objective: &Objective, boss_stage: bool) -> String {
    let i18n = &ctx.data.i18n;
    match objective {
        Objective::ClearIce { target } => {
            i18n.t_fmt("voyage.ui.objective.ice", &[("target", target.to_string())])
        }
        Objective::CollectRune { rune, target } => i18n.t_fmt(
            "voyage.ui.objective.rune",
            &[
                ("rune", i18n.t(rune.i18n_key()).to_string()),
                ("target", target.to_string()),
            ],
        ),
        Objective::ReachScore { target } if boss_stage => {
            i18n.t_fmt("voyage.ui.objective.hp", &[("hp", target.to_string())])
        }
        Objective::ReachScore { target } => i18n.t_fmt(
            "voyage.ui.objective.score",
            &[("target", target.to_string())],
        ),
        Objective::DropRelics { target } => i18n.t_fmt(
            "voyage.ui.objective.relics",
            &[("target", target.to_string())],
        ),
    }
}

fn spawn_card(
    root: &mut ChildBuilder,
    ctx: &GameContext,
    deps: &VoyageDeps,
    realm: &VoyageRealmDef,
    stage_id: &str,
    screen: &VoyageScreen,
) {
    let Some(idx) = realm.stages.iter().position(|s| s.id == stage_id) else {
        return;
    };
    let stage = &realm.stages[idx];
    let i18n = &ctx.data.i18n;
    let win = screen.window;
    let mode = HudLayoutMode::from_viewport(win.x, win.y);
    let portrait = mode.is_portrait();
    let phone = mode.is_phone_landscape();
    let width = card_width(win, screen.safe);
    let room_h = safe_size(win, screen.safe).y;
    let pad = if phone { 12.0 } else { 18.0 };
    let gap = if phone { 5.0 } else { 10.0 };
    let board_px = if portrait {
        (win.y * 0.30).min(width - 2.0 * pad - 40.0)
    } else if phone {
        (room_h - 90.0).min(250.0)
    } else {
        330.0
    };
    let done = ctx.city.completed_levels.contains(stage_id);
    let best = ctx.city.level_stars(stage_id);
    let cost = ctx.data.balance.energy_cost_per_level;
    let has_energy = ctx.city.energy >= cost;
    let can_drink = !has_energy && ctx.city.resources.mead >= ctx.data.balance.mead_refill_cost;
    let reward = if done {
        let pct = u64::from(ctx.data.balance.voyage.replay_reward_pct);
        let share = |v: u32| u32::try_from(u64::from(v) * pct / 100).unwrap_or(u32::MAX);
        ResourceBundle {
            wood: share(stage.reward.wood),
            stone: share(stage.reward.stone),
            gold: share(stage.reward.gold),
            mead: share(stage.reward.mead),
        }
    } else {
        stage.reward
    };
    let boss = stage
        .boss_id
        .as_deref()
        .and_then(|id| ctx.data.boss_by_id(id));

    overlay(root, screen.safe, VoyageAction::CloseCard, |layer| {
        layer
            .spawn((
                // Taps on the card itself must not close it.
                FocusPolicy::Block,
                Interaction::default(),
                sliced_panel_image(&deps.vfx),
                Node {
                    width: Val::Px(width),
                    max_height: Val::Px(room_h - 12.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(gap),
                    padding: UiRect::all(Val::Px(pad)),
                    overflow: Overflow::clip(),
                    overflow_clip_margin: OverflowClipMargin::padding_box(),
                    ..default()
                },
                modal_shadow(),
            ))
            .with_children(|card| {
                card.spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|head| {
                    label(
                        head,
                        i18n.t_fmt(
                            "voyage.ui.stage_title",
                            &[
                                ("realm", i18n.t(&realm.name_key).to_string()),
                                ("n", (idx + 1).to_string()),
                                ("total", realm.stages.len().to_string()),
                            ],
                        ),
                        display_font(&deps.fjord, if phone { 18.0 } else { 22.0 }),
                        COLOR_ACCENT_GOLD,
                    );
                    button(
                        head,
                        VoyageAction::CloseCard,
                        "X",
                        body_font(FONT_HEADING),
                        (COLOR_PANEL_CARD, COLOR_TEXT_PRIMARY),
                        Node {
                            width: Val::Px(MIN_TOUCH_TARGET_PX),
                            flex_shrink: 0.0,
                            ..default()
                        },
                    );
                });
                card.spawn(Node {
                    flex_direction: if portrait {
                        FlexDirection::Column
                    } else {
                        FlexDirection::Row
                    },
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(18.0),
                    row_gap: Val::Px(gap),
                    ..default()
                })
                .with_children(|body| {
                    spawn_miniature(body, ctx, deps, stage_id, board_px);
                    body.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(gap),
                        flex_grow: if portrait { 0.0 } else { 1.0 },
                        width: if portrait {
                            Val::Percent(100.0)
                        } else {
                            Val::Auto
                        },
                        min_width: Val::Px(0.0),
                        ..default()
                    })
                    .with_children(|info| {
                        if let Some(boss) = boss {
                            info.spawn(Node {
                                column_gap: Val::Px(8.0),
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|row| {
                                if let Some(portrait) = deps.fjord.boss_portrait(&boss.id) {
                                    row.spawn((
                                        ImageNode::new(portrait),
                                        Node {
                                            width: Val::Px(if phone { 32.0 } else { 44.0 }),
                                            height: Val::Px(if phone { 32.0 } else { 44.0 }),
                                            ..default()
                                        },
                                        BorderRadius::all(Val::Percent(50.0)),
                                    ));
                                }
                                label(
                                    row,
                                    i18n.t_fmt(
                                        "voyage.ui.boss",
                                        &[("boss", i18n.t(&boss.name_key).to_string())],
                                    ),
                                    body_font(FONT_BODY),
                                    COLOR_ACCENT_CRIMSON_TEXT,
                                );
                            });
                        }
                        for objective in &stage.objectives {
                            info.spawn(Node {
                                column_gap: Val::Px(8.0),
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|row| {
                                if let Objective::CollectRune { rune, .. } = objective {
                                    if let Some(image) = deps.runes.runes.get(rune) {
                                        icon(row, image, 24.0);
                                    }
                                }
                                label(
                                    row,
                                    objective_line(ctx, objective, stage.boss_id.is_some()),
                                    body_font(FONT_BODY),
                                    COLOR_TEXT_PRIMARY,
                                );
                            });
                        }
                        let mut limits =
                            i18n.t_fmt("voyage.ui.moves", &[("moves", stage.moves.to_string())]);
                        if let Some(secs) = stage.time_limit_seconds {
                            limits.push_str("  |  ");
                            limits.push_str(
                                &i18n.t_fmt("voyage.ui.time", &[("secs", secs.to_string())]),
                            );
                        }
                        label(info, limits, body_font(FONT_BODY), COLOR_ACCENT_TEAL_TEXT);
                        info.spawn(Node {
                            column_gap: Val::Px(8.0),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|row| {
                            label(
                                row,
                                i18n.t("voyage.ui.best"),
                                body_font(FONT_SMALL),
                                COLOR_TEXT_MUTED,
                            );
                            stars_row(row, &deps.art, best, if phone { 20.0 } else { 26.0 });
                        });
                        label(
                            info,
                            i18n.t(if done {
                                "voyage.ui.reward_replay"
                            } else {
                                "voyage.ui.reward_first"
                            }),
                            body_font(FONT_SMALL),
                            COLOR_TEXT_MUTED,
                        );
                        reward_pills(info, deps, &reward);
                        let play = i18n.t_fmt("voyage.ui.play", &[("cost", cost.to_string())]);
                        let colors = if has_energy {
                            (COLOR_ACCENT_GOLD, COLOR_TEXT_DARK)
                        } else {
                            (COLOR_BUTTON_DISABLED, COLOR_TEXT_MUTED)
                        };
                        button(
                            info,
                            VoyageAction::Play,
                            &play,
                            display_font(&deps.fjord, if phone { 18.0 } else { 22.0 }),
                            colors,
                            Node {
                                width: Val::Percent(100.0),
                                max_width: Val::Px(320.0),
                                min_height: Val::Px(if phone { 46.0 } else { 56.0 }),
                                flex_shrink: 0.0,
                                ..default()
                            },
                        );
                        if can_drink {
                            let mead = i18n.t_fmt(
                                "city.button.drink_mead",
                                &[
                                    ("energy", ctx.data.balance.mead_refill_energy.to_string()),
                                    ("cost", ctx.data.balance.mead_refill_cost.to_string()),
                                ],
                            );
                            button(
                                info,
                                VoyageAction::DrinkMead,
                                &mead,
                                body_font(FONT_BODY),
                                (COLOR_PANEL_CARD, COLOR_RES_MEAD),
                                Node {
                                    padding: UiRect::horizontal(Val::Px(14.0)),
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                            );
                        }
                    });
                });
            });
    });
}

/// Breathes the current medallion and ready chests, and lets celebration sparks fall.
pub fn animate_voyage(
    time: Res<Time>,
    ctx: Res<GameContext>,
    mut pulses: Query<&mut Transform, (With<Pulse>, Without<ScreenFadeOverlay>)>,
    mut sparks: Query<(&Spark, &mut Node)>,
) {
    if ctx.reduced_motion {
        return;
    }
    let t = time.elapsed_secs();
    let scale = 1.0 + (t * PULSE_SPEED).sin() * PULSE_AMOUNT;
    for mut transform in &mut pulses {
        transform.scale = Vec3::new(scale, scale, 1.0);
    }
    for (spark, mut node) in &mut sparks {
        let y = (spark.phase + t * spark.speed) % 110.0 - 5.0;
        node.left = Val::Percent(spark.x + (t + spark.phase).sin() * 1.5);
        node.top = Val::Percent(y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scroll::two_finger_tests::id_pairs;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::input::touch::{touch_screen_input_system, TouchInput, TouchPhase};
    use TouchPhase::{Canceled, Ended, Moved, Started};

    const SIZES: [(f32, f32); 7] = [
        (1360.0, 860.0),
        (2560.0, 1080.0),
        (390.0, 844.0),
        (412.0, 892.0),
        (844.0, 390.0),
        (360.0, 640.0),
        (1920.0, 1080.0),
    ];

    #[test]
    fn medallions_never_overlap_and_stay_on_the_path_area() {
        for (w, h) in SIZES {
            let layout = compute_layout(Vec2::new(w, h), SafeAreaInsets::default());
            let d = layout.node_px;
            for (i, a) in layout.centers.iter().enumerate() {
                assert!(
                    a.x - d * 0.5 >= 0.0 && a.x + d * 0.5 <= w,
                    "{w}x{h} node {i} leaves the screen sideways"
                );
                assert!(
                    a.y - d * 0.66 >= layout.path.min.y - 1.0
                        && a.y + d * 0.66 <= layout.path.max.y + 1.0,
                    "{w}x{h} node {i} leaves the path area"
                );
                for (j, b) in layout.centers.iter().enumerate().skip(i + 1) {
                    assert!(
                        a.distance(*b) >= d * 1.25,
                        "{w}x{h}: nodes {i} and {j} are {} apart for {d}",
                        a.distance(*b)
                    );
                }
            }
        }
    }

    #[test]
    fn everything_on_screen_clears_the_android_landscape_insets() {
        for (w, h) in [
            (640.0_f32, 360.0_f32),
            (667.0, 375.0),
            (780.0, 360.0),
            (844.0, 390.0),
        ] {
            let win = Vec2::new(w, h);
            let safe = SafeAreaInsets::for_android_viewport(w, h);
            let layout = compute_layout(win, safe);
            let half = layout.node_px * 0.5;
            for (i, c) in layout.centers.iter().enumerate() {
                assert!(
                    c.x - half >= safe.left && c.x + half <= w - safe.right,
                    "{w}x{h}: medallion {i} in a side inset"
                );
                assert!(
                    c.y - half >= safe.top && c.y + half <= h - safe.bottom,
                    "{w}x{h}: medallion {i} in the top or bottom inset"
                );
            }
            // Arrows, chest bar, stage card and story are all centred on the window.
            let widths = [
                title_row_width(win),
                chest_panel_width(&VoyageScreen {
                    window: win,
                    safe,
                    ..default()
                }),
                card_width(win, safe),
                story_width(win, safe),
            ];
            for width in widths {
                let left = (w - width) * 0.5;
                assert!(left >= safe.left.max(safe.right), "{w}x{h}: {width} wide");
            }
        }
    }

    /// A world in which `handle_voyage` can run, on a window of the given size.
    fn voyage_world(ctx: GameContext, win: Vec2) -> World {
        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<Font>>();
        world.init_resource::<Assets<AudioSource>>();
        world.init_resource::<Time>();
        world.init_resource::<ButtonInput<KeyCode>>();
        world.init_resource::<ButtonInput<MouseButton>>();
        world.init_resource::<Touches>();
        world.init_resource::<UiScrollMemory>();
        world.init_resource::<RealmBackdrops>();
        world.init_resource::<NextState<AppState>>();
        world.insert_resource(SafeAreaInsets::default());
        world.insert_resource(ctx);
        world.insert_resource(VoyageScreen {
            window: win,
            ..default()
        });
        world.spawn((
            Window {
                resolution: (win.x, win.y).into(),
                ..default()
            },
            PrimaryWindow,
        ));
        world
            .run_system_once(crate::audio::init_sound_bank)
            .expect("sounds build");
        world
            .run_system_once(crate::fjord_art::init_fjord_textures)
            .expect("paintings decode");
        world
            .run_system_once(crate::vfx_art::init_vfx_textures)
            .expect("effects build");
        world
            .run_system_once(crate::runes_art::init_rune_textures)
            .expect("runes build");
        world
            .run_system_once(init_voyage_textures)
            .expect("voyage paintings decode");
        world
    }

    fn voyage_context() -> GameContext {
        let mut ctx = GameContext::for_tests();
        let hub = ctx.data.buildings[0].id.clone();
        ctx.city.building_tiers.insert(hub, 1);
        ctx.city.energy = 20;
        for story in [Story::Intro, Story::Outro] {
            ctx.city.seen_chapters.insert(story_id("midgard", story));
        }
        ctx.open_voyage();
        ctx
    }

    #[test]
    fn a_release_on_the_open_card_outside_its_buttons_launches_nothing() {
        let win = Vec2::new(640.0, 360.0);
        let mut ctx = voyage_context();
        ctx.voyage_card = Some(wyrdstone_core::voyage_stage_id("midgard", 1));
        let mut world = voyage_world(ctx, win);
        let current = compute_layout(win, SafeAreaInsets::default()).centers[0];
        let grid = (0..8).flat_map(|x| (0..6).map(move |y| Vec2::new(x as f32, y as f32) * 72.0));
        for at in grid.chain([current]) {
            let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
            windows.single_mut(&mut world).set_cursor_position(Some(at));
            let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
            mouse.reset_all();
            mouse.press(MouseButton::Left);
            mouse.release(MouseButton::Left);
            world.run_system_once(handle_voyage).expect("voyage input");
            let ctx = world.resource::<GameContext>();
            assert!(ctx.active_session.is_none(), "a board started at {at}");
            assert_eq!(ctx.city.energy, 20, "Endurance spent at {at}");
            assert!(ctx.voyage_card.is_some(), "the card closed at {at}");
        }
    }

    #[test]
    fn the_screen_is_redrawn_when_endurance_changes() {
        let mut world = voyage_world(voyage_context(), Vec2::new(640.0, 360.0));
        world.run_system_once(handle_voyage).expect("voyage input");
        let mut roots = world.query_filtered::<Entity, With<VoyageRoot>>();
        let first = roots.single(&world);

        world.resource_mut::<GameContext>().city.energy += 1;
        world.run_system_once(handle_voyage).expect("voyage input");
        assert_ne!(roots.single(&world), first);
    }

    #[test]
    fn endurance_coming_back_does_not_swallow_a_tap_on_play() {
        let mut ctx = voyage_context();
        ctx.voyage_card = Some(wyrdstone_core::voyage_stage_id("midgard", 1));
        let mut world = voyage_world(ctx, Vec2::new(640.0, 360.0));
        world.run_system_once(handle_voyage).expect("voyage input");
        let play = |world: &mut World| {
            world
                .query::<(Entity, &VoyageAction)>()
                .iter(world)
                .find(|(_, action)| **action == VoyageAction::Play)
                .map(|(entity, _)| entity)
                .expect("the card has a Play button")
        };
        let button = play(&mut world);

        world.entity_mut(button).insert(Interaction::Pressed);
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        world.run_system_once(handle_voyage).expect("press");
        world.resource_mut::<GameContext>().city.energy += 1;
        world.resource_mut::<ButtonInput<MouseButton>>().clear();
        world.run_system_once(handle_voyage).expect("held");
        assert_eq!(play(&mut world), button, "redrawn under the finger");

        world.entity_mut(button).insert(Interaction::Hovered);
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        world.run_system_once(handle_voyage).expect("release");
        assert!(world.resource::<GameContext>().active_session.is_some());
    }

    /// The open stage card, drawn once, and its Play button.
    fn drawn_card() -> (World, Entity) {
        let mut ctx = voyage_context();
        ctx.voyage_card = Some(wyrdstone_core::voyage_stage_id("midgard", 1));
        let mut world = voyage_world(ctx, Vec2::new(640.0, 360.0));
        world.run_system_once(handle_voyage).expect("voyage input");
        let button = play_button(&mut world);
        (world, button)
    }

    fn play_button(world: &mut World) -> Entity {
        world
            .query::<(Entity, &VoyageAction)>()
            .iter(world)
            .find(|(_, action)| **action == VoyageAction::Play)
            .map(|(entity, _)| entity)
            .expect("the card has a Play button")
    }

    /// One frame of `handle_voyage`, `secs` after the previous one, consuming the mouse edges.
    fn frame(world: &mut World, secs: f32) {
        world
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(secs));
        world.run_system_once(handle_voyage).expect("voyage input");
        world.resource_mut::<ButtonInput<MouseButton>>().clear();
    }

    fn hold(world: &mut World, button: Entity) {
        world.entity_mut(button).insert(Interaction::Pressed);
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
    }

    fn let_go(world: &mut World, button: Entity, on: Interaction) {
        world.entity_mut(button).insert(on);
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
    }

    fn is_drawn(world: &mut World, line: &str) -> bool {
        world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.0 == line)
    }

    const NOTICE_KEY: &str = "voyage.ui.chest_claimed";

    /// Puts a notice on screen and returns its text.
    fn show_notice(world: &mut World) -> String {
        world.resource_mut::<GameContext>().status_notice_key = Some(NOTICE_KEY.into());
        frame(world, 0.0);
        let line = world.resource::<GameContext>().data.i18n.t(NOTICE_KEY);
        let line = line.to_string();
        assert!(is_drawn(world, &line), "the notice is not drawn");
        line
    }

    #[test]
    fn the_voyage_leaves_the_other_tab_warning_to_the_web_build() {
        let (mut world, _) = drawn_card();
        world.resource_mut::<GameContext>().status_notice_key = Some(NOTICE_SAVE_OTHER_TAB.into());

        frame(&mut world, 0.0);

        let ctx = world.resource::<GameContext>();
        assert!(ctx.status_notice_key.is_none(), "the notice stayed pending");
        let line = ctx.data.i18n.t(NOTICE_SAVE_OTHER_TAB).to_string();
        assert!(!is_drawn(&mut world, &line));
    }

    #[test]
    fn a_message_expiring_does_not_swallow_a_tap_on_play() {
        let (mut world, _) = drawn_card();
        let line = show_notice(&mut world);
        let button = play_button(&mut world);

        hold(&mut world, button);
        frame(&mut world, 0.0);
        frame(&mut world, TOAST_SECS + 1.0);
        assert_eq!(play_button(&mut world), button, "redrawn under the finger");

        let_go(&mut world, button, Interaction::Hovered);
        frame(&mut world, 0.0);
        assert!(world.resource::<GameContext>().active_session.is_some());
        assert!(!is_drawn(&mut world, &line), "the message stayed");
    }

    #[test]
    fn a_notice_arriving_during_a_long_hold_is_shown_in_full_after_it() {
        let (mut world, button) = drawn_card();
        hold(&mut world, button);
        frame(&mut world, 0.0);
        world.resource_mut::<GameContext>().status_notice_key = Some(NOTICE_KEY.into());
        frame(&mut world, TOAST_SECS);
        frame(&mut world, TOAST_SECS);
        assert_eq!(play_button(&mut world), button, "redrawn under the finger");

        // Released outside the button: nothing is played and the screen stays open.
        let_go(&mut world, button, Interaction::None);
        frame(&mut world, TOAST_SECS);
        let line = world.resource::<GameContext>().data.i18n.t(NOTICE_KEY);
        let line = line.to_string();
        assert!(world.resource::<GameContext>().active_session.is_none());
        assert!(is_drawn(&mut world, &line), "not drawn after the release");

        frame(&mut world, TOAST_SECS - 0.1);
        assert!(is_drawn(&mut world, &line), "cut short");
        frame(&mut world, 0.2);
        assert!(!is_drawn(&mut world, &line), "never leaves");
    }

    #[test]
    fn a_click_within_one_frame_survives_a_message_expiring_on_it() {
        let (mut world, _) = drawn_card();
        show_notice(&mut world);
        let button = play_button(&mut world);

        hold(&mut world, button);
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        frame(&mut world, TOAST_SECS + 1.0);
        assert_eq!(play_button(&mut world), button, "redrawn before it fired");
        assert!(world.resource::<GameContext>().active_session.is_none());

        world.entity_mut(button).insert(Interaction::Hovered);
        frame(&mut world, 0.0);
        assert!(world.resource::<GameContext>().active_session.is_some());
    }

    #[test]
    fn a_resize_under_a_finger_redraws_at_once_and_later_changes_still_do() {
        let (mut world, button) = drawn_card();
        hold(&mut world, button);
        frame(&mut world, 0.0);

        let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
        windows.single_mut(&mut world).resolution.set(800.0, 480.0);
        frame(&mut world, 0.0);
        let resized = play_button(&mut world);
        assert_ne!(resized, button, "the new size waited for the release");

        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        frame(&mut world, 0.0);
        world.resource_mut::<GameContext>().city.energy += 1;
        frame(&mut world, 0.0);
        assert_ne!(play_button(&mut world), resized, "stuck on the lost press");
    }

    const SWIPE_WIN: Vec2 = Vec2::new(800.0, 480.0);
    /// The realm shown before each swipe: it has one on each side.
    const MIDDLE_REALM: usize = 1;
    const LEFT_THUMB: Vec2 = Vec2::new(60.0, 440.0);
    const RIGHT_THUMB: Vec2 = Vec2::new(740.0, 440.0);
    const SWIPE: Vec2 = Vec2::new(SWIPE_MIN_PX + 10.0, 0.0);
    /// Under the shortest swipe.
    const SHORT: Vec2 = Vec2::new(SWIPE_MIN_PX - 10.0, 0.0);

    /// The map of the middle realm, drawn once, with every story already read.
    fn map_world() -> World {
        let mut ctx = voyage_context();
        for realm in ctx.data.voyage.clone() {
            for story in [Story::Intro, Story::Outro] {
                ctx.city.seen_chapters.insert(story_id(&realm.id, story));
            }
        }
        let mut world = voyage_world(ctx, SWIPE_WIN);
        world.init_resource::<Events<TouchInput>>();
        reopen_map(&mut world);
        world
    }

    /// Opens the map again on the middle realm, every finger lifted: faster than a new world.
    fn reopen_map(world: &mut World) {
        world.resource_mut::<GameContext>().voyage_realm = MIDDLE_REALM;
        world.resource_mut::<Touches>().reset_all();
        world.run_system_once(setup_voyage).expect("the map opens");
        frame(world, 0.0);
        assert_eq!(realm(world), MIDDLE_REALM);
    }

    fn realm(world: &World) -> usize {
        world.resource::<GameContext>().voyage_realm
    }

    /// Feeds the touch events through the real input system, then advances one frame.
    fn fingers(world: &mut World, events: &[(TouchPhase, u64, Vec2)]) {
        for &(phase, id, position) in events {
            world.send_event(TouchInput {
                phase,
                position,
                window: Entity::PLACEHOLDER,
                force: None,
                id,
            });
        }
        world
            .run_system_once(touch_screen_input_system)
            .expect("touch input");
        world.resource_mut::<Events<TouchInput>>().clear();
        frame(world, 0.0);
    }

    /// Collects a mismatch so that every id pair is measured before the test fails.
    fn check_realm(failures: &mut Vec<String>, world: &World, expected: usize, step: String) {
        if realm(world) != expected {
            failures.push(format!(
                "{step}: expected realm {expected}, shown {}",
                realm(world)
            ));
        }
    }

    fn assert_no_failures(failures: &[String]) {
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    #[test]
    fn two_resting_fingers_never_change_the_realm() {
        let mut world = map_world();
        let mut failures = Vec::new();
        for (first, second) in id_pairs() {
            for (a, b) in [(LEFT_THUMB, RIGHT_THUMB), (RIGHT_THUMB, LEFT_THUMB)] {
                for first_lifts in [true, false] {
                    let step = format!("first={first} second={second} {a} lifts={first_lifts}");
                    reopen_map(&mut world);
                    fingers(&mut world, &[(Started, first, a)]);
                    fingers(&mut world, &[(Started, second, b)]);
                    let mut lifts = [(Ended, first, a), (Ended, second, b)];
                    if !first_lifts {
                        lifts.reverse();
                    }
                    for lift in lifts {
                        fingers(&mut world, &[lift]);
                    }
                    check_realm(&mut failures, &world, MIDDLE_REALM, step);
                }
            }
        }
        assert_no_failures(&failures);
    }

    #[test]
    fn a_swipe_belongs_to_its_finger_whatever_another_does() {
        let mut world = map_world();
        let mut failures = Vec::new();
        for (swiper, other) in id_pairs() {
            for other_lands_first in [true, false] {
                let step = format!("swiper={swiper} other={other} first={other_lands_first}");
                reopen_map(&mut world);
                let from = SWIPE_WIN * 0.5;
                let mut landings = [(Started, swiper, from), (Started, other, LEFT_THUMB)];
                if other_lands_first {
                    landings.reverse();
                }
                for landing in landings {
                    fingers(&mut world, &[landing]);
                }
                fingers(&mut world, &[(Moved, swiper, from - SWIPE)]);
                fingers(&mut world, &[(Ended, swiper, from - SWIPE)]);
                let next = MIDDLE_REALM + 1;
                check_realm(&mut failures, &world, next, format!("{step}, swiped"));
                fingers(&mut world, &[(Ended, other, LEFT_THUMB)]);
                check_realm(&mut failures, &world, next, format!("{step}, both lifted"));
            }
        }
        assert_no_failures(&failures);
    }

    #[test]
    fn a_swipe_made_with_two_fingers_turns_one_page() {
        let mut world = map_world();
        let mut failures = Vec::new();
        for (first, second) in id_pairs() {
            for together in [true, false] {
                let step = format!("first={first} second={second} together={together}");
                reopen_map(&mut world);
                let (a, b) = (SWIPE_WIN * 0.5, SWIPE_WIN * 0.5 + Vec2::Y * 90.0);
                fingers(&mut world, &[(Started, first, a), (Started, second, b)]);
                fingers(
                    &mut world,
                    &[(Moved, first, a - SWIPE), (Moved, second, b - SWIPE)],
                );
                let lifts = [(Ended, first, a - SWIPE), (Ended, second, b - SWIPE)];
                if together {
                    fingers(&mut world, &lifts);
                } else {
                    for lift in lifts {
                        fingers(&mut world, &[lift]);
                    }
                }
                check_realm(&mut failures, &world, MIDDLE_REALM + 1, step);
            }
        }
        assert_no_failures(&failures);
    }

    #[test]
    fn a_swipe_past_the_last_realm_is_heard_once_with_two_fingers() {
        let mut world = map_world();
        let last = world.resource::<GameContext>().data.voyage.len() - 1;
        for (first, second) in id_pairs() {
            reopen_map(&mut world);
            world.resource_mut::<GameContext>().voyage_realm = last;
            let (a, b) = (SWIPE_WIN * 0.5, SWIPE_WIN * 0.5 + Vec2::Y * 90.0);
            fingers(&mut world, &[(Started, first, a), (Started, second, b)]);
            fingers(
                &mut world,
                &[(Moved, first, a - SWIPE), (Moved, second, b - SWIPE)],
            );
            fingers(&mut world, &[(Ended, first, a - SWIPE)]);
            let mut roots = world.query_filtered::<Entity, With<VoyageRoot>>();
            let drawn = roots.single(&world);
            fingers(&mut world, &[(Ended, second, b - SWIPE)]);
            assert_eq!(realm(&world), last, "first={first} second={second}");
            assert_eq!(
                roots.single(&world),
                drawn,
                "first={first} second={second}: redrawn for nothing"
            );
        }
    }

    #[test]
    fn a_spent_finger_lifted_and_back_in_one_frame_changes_nothing() {
        let mut world = map_world();
        let from = SWIPE_WIN * 0.5;
        fingers(&mut world, &[(Started, 0, from), (Started, 1, from)]);
        fingers(
            &mut world,
            &[(Moved, 0, from - SWIPE), (Moved, 1, from - SWIPE)],
        );
        fingers(&mut world, &[(Ended, 0, from - SWIPE)]);
        assert_eq!(realm(&world), MIDDLE_REALM + 1);
        fingers(&mut world, &[(Ended, 1, from - SWIPE), (Started, 1, from)]);
        fingers(&mut world, &[]);
        assert_eq!(realm(&world), MIDDLE_REALM + 1);
    }

    #[test]
    fn a_resting_finger_lets_another_swipe_again_and_again() {
        let mut world = map_world();
        for (rest, swiper) in id_pairs() {
            reopen_map(&mut world);
            let from = SWIPE_WIN * 0.5;
            fingers(&mut world, &[(Started, rest, LEFT_THUMB)]);
            for (travel, shown) in [(-SWIPE, 2), (SWIPE, 1), (SWIPE, 0)] {
                fingers(&mut world, &[(Started, swiper, from)]);
                fingers(&mut world, &[(Moved, swiper, from + travel)]);
                fingers(&mut world, &[(Ended, swiper, from + travel)]);
                assert_eq!(realm(&world), shown, "rest={rest} swiper={swiper}");
            }
        }
    }

    #[test]
    fn a_finger_landing_as_another_lifts_never_changes_the_realm() {
        let mut world = map_world();
        let mut failures = Vec::new();
        for (first, second) in id_pairs().into_iter().chain([(0, 0), (7, 7)]) {
            reopen_map(&mut world);
            fingers(&mut world, &[(Started, first, LEFT_THUMB)]);
            fingers(
                &mut world,
                &[(Ended, first, LEFT_THUMB), (Started, second, RIGHT_THUMB)],
            );
            fingers(&mut world, &[(Ended, second, RIGHT_THUMB)]);
            let step = format!("first={first} second={second}");
            check_realm(&mut failures, &world, MIDDLE_REALM, step);
        }
        assert_no_failures(&failures);
    }

    #[test]
    fn one_finger_swipes_as_before() {
        let mut world = map_world();
        let from = SWIPE_WIN * 0.5;
        let cases = [
            (-SWIPE, MIDDLE_REALM + 1),
            (SWIPE, MIDDLE_REALM - 1),
            (-SHORT, MIDDLE_REALM),
            (SHORT, MIDDLE_REALM),
            (SWIPE.yx(), MIDDLE_REALM),
            (SWIPE + SWIPE.yx(), MIDDLE_REALM),
        ];
        for (travel, shown) in cases {
            let to = from + travel;
            reopen_map(&mut world);
            fingers(&mut world, &[(Started, 0, from)]);
            fingers(&mut world, &[(Moved, 0, to)]);
            assert_eq!(realm(&world), MIDDLE_REALM, "{travel}: still down");
            fingers(&mut world, &[(Ended, 0, to)]);
            assert_eq!(realm(&world), shown, "{travel}");

            // The same swipe within a single frame.
            reopen_map(&mut world);
            fingers(
                &mut world,
                &[(Started, 0, from), (Moved, 0, to), (Ended, 0, to)],
            );
            assert_eq!(realm(&world), shown, "{travel}: within one frame");
        }
    }

    #[test]
    fn a_cancelled_swipe_changes_nothing() {
        let mut world = map_world();
        let from = SWIPE_WIN * 0.5;
        fingers(&mut world, &[(Started, 0, from)]);
        fingers(&mut world, &[(Moved, 0, from - SWIPE)]);
        fingers(&mut world, &[(Canceled, 0, from - SWIPE)]);
        fingers(&mut world, &[]);
        assert_eq!(realm(&world), MIDDLE_REALM);
        fingers(&mut world, &[(Started, 0, LEFT_THUMB)]);
        fingers(&mut world, &[(Ended, 0, LEFT_THUMB)]);
        assert_eq!(realm(&world), MIDDLE_REALM);
    }

    #[test]
    fn a_finger_down_before_the_map_opened_never_changes_the_realm() {
        let mut world = map_world();
        let from = SWIPE_WIN * 0.5;
        fingers(&mut world, &[(Started, 0, from)]);
        fingers(&mut world, &[(Moved, 0, from - SWIPE)]);
        world.run_system_once(setup_voyage).expect("the map opens");
        fingers(&mut world, &[]);
        fingers(&mut world, &[(Ended, 0, from - SWIPE)]);
        assert_eq!(realm(&world), MIDDLE_REALM);
    }

    #[test]
    fn a_swipe_over_an_open_card_changes_nothing() {
        let mut world = map_world();
        world.resource_mut::<GameContext>().voyage_card =
            Some(wyrdstone_core::voyage_stage_id("midgard", 1));
        let from = SWIPE_WIN * 0.5;
        fingers(&mut world, &[(Started, 0, from)]);
        fingers(&mut world, &[(Moved, 0, from - SWIPE)]);
        fingers(&mut world, &[(Ended, 0, from - SWIPE)]);
        assert_eq!(realm(&world), MIDDLE_REALM);
    }

    #[test]
    fn the_mouse_swipes_as_before() {
        let mut world = map_world();
        let from = SWIPE_WIN * 0.5;
        for (travel, shown) in [
            (-SWIPE, MIDDLE_REALM + 1),
            (SWIPE, MIDDLE_REALM - 1),
            (SHORT, MIDDLE_REALM),
        ] {
            reopen_map(&mut world);
            let cursor = |world: &mut World, at: Vec2| {
                let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
                windows.single_mut(world).set_cursor_position(Some(at));
            };
            cursor(&mut world, from);
            world
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            frame(&mut world, 0.0);
            cursor(&mut world, from + travel);
            world
                .resource_mut::<ButtonInput<MouseButton>>()
                .release(MouseButton::Left);
            frame(&mut world, 0.0);
            assert_eq!(realm(&world), shown, "{travel}");
        }
    }

    #[test]
    fn a_locked_realm_line_always_names_something() {
        let mut ctx = GameContext::for_tests();
        for realm in 0..ctx.data.voyage.len() {
            ctx.voyage_realm = realm;
            let line = locked_realm_line(&ctx);
            assert!(
                !line.contains("  ") && !line.contains('{'),
                "{realm}: {line}"
            );
        }
    }

    #[test]
    fn a_boss_card_shows_hit_points_where_a_stage_shows_a_score() {
        let ctx = GameContext::for_tests();
        let score = Objective::ReachScore { target: 40800 };
        let hp = objective_line(&ctx, &score, true);
        assert_eq!(
            hp,
            ctx.data
                .i18n
                .t_fmt("voyage.ui.objective.hp", &[("hp", "40800".to_string())])
        );
        assert_ne!(hp, objective_line(&ctx, &score, false));
        let ice = Objective::ClearIce { target: 12 };
        assert_eq!(
            objective_line(&ctx, &ice, true),
            objective_line(&ctx, &ice, false)
        );
    }

    #[test]
    fn at_most_two_realm_paintings_stay_decoded() {
        let mut images = Assets::<Image>::default();
        let mut backdrops = RealmBackdrops::default();
        for (id, _) in REALM_JPGS {
            assert!(backdrops.get(&mut images, id).is_some(), "{id}");
            assert!(images.len() <= MAX_DECODED_BACKDROPS, "{id}");
        }
        assert!(backdrops.get(&mut images, "midgard").is_some());
        assert_eq!(images.len(), MAX_DECODED_BACKDROPS);
        backdrops.release(&mut images);
        assert_eq!(images.len(), 0);
    }

    #[test]
    fn every_realm_has_its_painting_and_speaker_name() {
        let data = wyrdstone_core::GameDataBundle::load_bundled(wyrdstone_core::Language::Fr)
            .expect("bundled data loads");
        for realm in &data.voyage {
            assert!(
                REALM_JPGS.iter().any(|(id, _)| *id == realm.id),
                "{}",
                realm.id
            );
            let key = speaker_name_key(&realm.speaker);
            assert!(key.ends_with(&realm.speaker), "{key}");
            assert_ne!(data.i18n.t(key), key);
        }
    }

    #[test]
    fn covering_a_window_keeps_the_painting_ratio() {
        for (w, h) in SIZES {
            let size = cover_size(w, h);
            assert!(size.x >= w - 0.5 && size.y >= h - 0.5);
            assert!((size.x / size.y - BACKDROP_ASPECT).abs() < 0.001);
        }
    }
}
