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

//! Shared Nordic UI styling helpers: elevation shadows, display typography, and state fade transitions.

use crate::fjord_art::FjordTextures;
use crate::state::GameContext;
use crate::theme::*;
use crate::vfx_art::VfxTextures;
use bevy::math::Vec4Swizzles;
use bevy::prelude::*;
use bevy::render::{Render, RenderApp, RenderSet};
use bevy::ui::box_shadow::{queue_shadows, ExtractedBoxShadows};
use bevy::ui::widget::NodeImageMode;

/// Marker placed on buttons that must not receive hover/press scale animation
/// (such as fullscreen modal backdrops, disabled buttons, or nested child buttons).
#[derive(Component)]
pub struct NoButtonScale;

const FADE_DURATION_SECS: f32 = 0.24;

/// Seconds a hub-level notice toast stays on screen before it is cleared.
pub const NOTICE_TOAST_DURATION_SECS: f32 = 4.5;
const NOTICE_TOAST_BOTTOM_PX: f32 = 28.0;
const NOTICE_TOAST_MAX_WIDTH_PX: f32 = 560.0;
const NOTICE_TOAST_Z_INDEX: i32 = 80;

/// Marker on a notice toast root so screens can find and despawn it.
#[derive(Component)]
pub struct NoticeToast;

/// Remaining lifetime in seconds of a notice toast that ticks itself down (Title screen).
#[derive(Component)]
pub struct ToastLife(pub f32);

/// Spawns an absolutely positioned notice toast near the bottom of its parent.
///
/// The toast does not take part in the flex layout and never intercepts pointer input.
pub fn spawn_notice_toast(
    parent: &mut ChildBuilder,
    text: &str,
    life_secs: Option<f32>,
    bottom_offset_px: f32,
) {
    let mut cmd = parent.spawn((
        NoticeToast,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Px(NOTICE_TOAST_BOTTOM_PX + bottom_offset_px),
            padding: UiRect::axes(Val::Px(12.0), Val::Px(0.0)),
            justify_content: JustifyContent::Center,
            ..default()
        },
        ZIndex(NOTICE_TOAST_Z_INDEX),
        PickingBehavior::IGNORE,
    ));
    if let Some(life) = life_secs {
        cmd.insert(ToastLife(life));
    }
    cmd.with_children(|row| {
        row.spawn((
            Node {
                max_width: Val::Px(NOTICE_TOAST_MAX_WIDTH_PX),
                padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.5)),
                ..default()
            },
            BackgroundColor(COLOR_PANEL_DARK),
            BorderColor(COLOR_ACCENT_GOLD),
            BorderRadius::all(Val::Px(8.0)),
            PickingBehavior::IGNORE,
        ))
        .with_children(|card| {
            card.spawn((
                Text::new(text),
                TextFont {
                    font_size: FONT_BODY,
                    ..default()
                },
                TextColor(COLOR_TEXT_PRIMARY),
                PickingBehavior::IGNORE,
            ));
        });
    });
}

/// Backdrop image scaled to cover its parent without distortion, cropping the overflow.
#[derive(Component)]
pub struct CoverImage {
    /// Width divided by height of the source painting.
    pub aspect: f32,
}

/// Smallest size of the given aspect ratio that covers `area`.
fn cover_size(area: Vec2, aspect: f32) -> Vec2 {
    if area.x > area.y * aspect {
        Vec2::new(area.x, area.x / aspect)
    } else {
        Vec2::new(area.y * aspect, area.y)
    }
}

/// Spawns a centred cover-fit backdrop behind the later siblings. The parent must clip overflow.
pub fn spawn_cover_image(parent: &mut ChildBuilder, image: Handle<Image>, aspect: f32) {
    parent.spawn((
        CoverImage { aspect },
        ImageNode::new(image),
        Node {
            position_type: PositionType::Absolute,
            ..default()
        },
        PickingBehavior::IGNORE,
    ));
}

/// Re-fits every cover backdrop when its parent changes size.
pub fn fit_cover_images(
    parents: Query<&ComputedNode>,
    mut backdrops: Query<(&CoverImage, &Parent, &mut Node)>,
) {
    for (cover, parent, mut node) in &mut backdrops {
        let Ok(computed) = parents.get(parent.get()) else {
            continue;
        };
        let area = computed.size() * computed.inverse_scale_factor();
        if area.x <= 0.0 || area.y <= 0.0 || cover.aspect <= 0.0 {
            continue;
        }
        let size = cover_size(area, cover.aspect);
        let (width, height) = (Val::Px(size.x), Val::Px(size.y));
        if node.width != width || node.height != height {
            node.width = width;
            node.height = height;
            node.left = Val::Px((area.x - size.x) * 0.5);
            node.top = Val::Px((area.y - size.y) * 0.5);
        }
    }
}

/// Below this inspector height (a landscape phone) only the tabs stay pinned.
const SHORT_PANEL_PX: f32 = 420.0;

#[derive(Component)]
pub struct InspectorHeader;
#[derive(Component)]
pub struct InspectorTitle;
#[derive(Component)]
pub struct InspectorClose;
#[derive(Component)]
pub struct InspectorTabs;
#[derive(Component)]
pub struct InspectorBody;
#[derive(Component)]
pub struct InspectorActions;
#[derive(Component)]
pub struct InspectorScrollHint;

/// On a short panel, moves the title and the action strip into the scroll body and the Close
/// button next to the tabs, so the body keeps a usable height.
#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Bevy system parameters"
)]
pub fn compact_short_inspector(
    mut commands: Commands,
    panels: Query<&ComputedNode>,
    header: Query<(Entity, &Parent), With<InspectorHeader>>,
    title: Query<Entity, With<InspectorTitle>>,
    close: Query<Entity, With<InspectorClose>>,
    tabs: Query<Entity, With<InspectorTabs>>,
    body: Query<Entity, With<InspectorBody>>,
    actions: Query<Entity, With<InspectorActions>>,
    hint: Query<Entity, With<InspectorScrollHint>>,
) {
    let Ok((header, panel)) = header.get_single() else {
        return;
    };
    let Ok(panel) = panels.get(panel.get()) else {
        return;
    };
    let height = panel.size().y * panel.inverse_scale_factor();
    if height <= 0.0 || height >= SHORT_PANEL_PX {
        return;
    }
    let (Ok(title), Ok(close), Ok(tabs), Ok(body), Ok(actions)) = (
        title.get_single(),
        close.get_single(),
        tabs.get_single(),
        body.get_single(),
        actions.get_single(),
    ) else {
        return;
    };
    commands.entity(body).insert_children(0, &[title, actions]);
    commands.entity(tabs).add_child(close);
    commands.entity(header).despawn_recursive();
    if let Ok(hint) = hint.get_single() {
        commands.entity(hint).despawn_recursive();
    }
}

/// Returns a 9-slice sculpted Nordic obsidian/bronze panel `ImageNode`.
pub fn sliced_panel_image(vfx: &VfxTextures) -> ImageNode {
    ImageNode::new(vfx.panel_frame_9slice.clone()).with_mode(NodeImageMode::Sliced(TextureSlicer {
        border: BorderRect::square(18.0),
        center_scale_mode: SliceScaleMode::Stretch,
        sides_scale_mode: SliceScaleMode::Stretch,
        ..default()
    }))
}

/// Returns a 9-slice sculpted forged gold primary button `ImageNode`.
pub fn sliced_gold_button_image(vfx: &VfxTextures) -> ImageNode {
    ImageNode::new(vfx.button_gold_9slice.clone()).with_mode(NodeImageMode::Sliced(TextureSlicer {
        border: BorderRect::square(16.0),
        center_scale_mode: SliceScaleMode::Stretch,
        sides_scale_mode: SliceScaleMode::Stretch,
        ..default()
    }))
}

/// Elevation shadow for top-level HUD bars and main drawers.
pub fn panel_shadow() -> BoxShadow {
    BoxShadow {
        color: Color::srgba(0.01, 0.02, 0.05, 0.62),
        x_offset: Val::Px(0.0),
        y_offset: Val::Px(6.0),
        spread_radius: Val::Px(1.0),
        blur_radius: Val::Px(14.0),
    }
}

/// Crisp drop shadow for interactive buttons and building pins.
pub fn button_shadow() -> BoxShadow {
    BoxShadow {
        color: Color::srgba(0.01, 0.02, 0.05, 0.56),
        x_offset: Val::Px(0.0),
        y_offset: Val::Px(4.0),
        spread_radius: Val::Px(0.0),
        blur_radius: Val::Px(8.0),
    }
}

/// Deep dramatic shadow for centered modals and victory/defeat cards.
pub fn modal_shadow() -> BoxShadow {
    BoxShadow {
        color: Color::srgba(0.0, 0.01, 0.03, 0.78),
        x_offset: Val::Px(0.0),
        y_offset: Val::Px(12.0),
        spread_radius: Val::Px(2.0),
        blur_radius: Val::Px(26.0),
    }
}

/// Warm golden glow shadow for ready harvests, active quests, and primary CTAs.
pub fn gold_glow_shadow() -> BoxShadow {
    BoxShadow {
        color: Color::srgba(0.95, 0.76, 0.28, 0.42),
        x_offset: Val::Px(0.0),
        y_offset: Val::Px(0.0),
        spread_radius: Val::Px(2.0),
        blur_radius: Val::Px(16.0),
    }
}

/// Builds a `TextFont` using the bundled carved Norse serif display font.
pub fn display_font(fjord_art: &FjordTextures, font_size: f32) -> TextFont {
    TextFont {
        font: fjord_art.display_font.clone(),
        font_size,
        ..default()
    }
}

/// Full-screen fade-in overlay spawned briefly on screen transitions so state switches feel cinematic.
#[derive(Component)]
pub struct ScreenFadeOverlay {
    pub elapsed: f32,
    pub duration: f32,
}

/// Spawns a quick fade-from-dark overlay on top of the UI hierarchy.
pub fn spawn_screen_fade(mut commands: Commands) {
    commands.spawn((
        ScreenFadeOverlay {
            elapsed: 0.0,
            duration: FADE_DURATION_SECS,
        },
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(Color::srgba(0.03, 0.05, 0.09, 0.92)),
        ZIndex(999),
        PickingBehavior::IGNORE,
    ));
}

/// Ticks and despawns active screen fade overlays.
pub fn tick_screen_fades(
    mut commands: Commands,
    time: Res<Time>,
    mut fades: Query<(Entity, &mut ScreenFadeOverlay, &mut BackgroundColor)>,
) {
    let dt = time.delta_secs();
    for (entity, mut fade, mut bg) in &mut fades {
        fade.elapsed += dt;
        if fade.elapsed >= fade.duration {
            commands.entity(entity).try_despawn();
            continue;
        }
        let t = (fade.elapsed / fade.duration).clamp(0.0, 1.0);
        let alpha = (1.0 - t) * (1.0 - t) * 0.92;
        bg.0 = Color::srgba(0.03, 0.05, 0.09, alpha);
    }
}

/// Stores a button's original border color while highlighted under reduced motion.
#[derive(Component)]
pub struct SavedBorderColor(pub Color);

/// Smooth tactile hover/press feedback applied globally across eligible UI buttons.
///
/// Uses gentle scale interpolation normally, and switches to high-visibility border highlighting
/// when `ctx.reduced_motion` is enabled.
#[allow(clippy::type_complexity)]
pub fn animate_button_feedback(
    mut commands: Commands,
    time: Res<Time>,
    ctx: Res<GameContext>,
    mut buttons: Query<
        (
            Entity,
            &Interaction,
            &mut Transform,
            Option<&mut BorderColor>,
            Option<&SavedBorderColor>,
        ),
        (With<Button>, Without<NoButtonScale>),
    >,
) {
    if ctx.reduced_motion {
        for (entity, interaction, mut tf, border_opt, saved_opt) in &mut buttons {
            if (tf.scale.x - 1.0).abs() > 0.001 {
                tf.scale = Vec3::ONE;
            }
            if let Some(mut border) = border_opt {
                match *interaction {
                    Interaction::Hovered | Interaction::Pressed => {
                        if saved_opt.is_none() {
                            commands.entity(entity).insert(SavedBorderColor(border.0));
                        }
                        if border.0 != COLOR_ACCENT_GOLD_HOVER {
                            border.0 = COLOR_ACCENT_GOLD_HOVER;
                        }
                    }
                    Interaction::None => {
                        if let Some(saved) = saved_opt {
                            border.0 = saved.0;
                            commands.entity(entity).remove::<SavedBorderColor>();
                        }
                    }
                }
            }
        }
        return;
    }
    let blend = (time.delta_secs() * 18.0).clamp(0.0, 1.0);
    for (entity, interaction, mut tf, border_opt, saved_opt) in &mut buttons {
        if let (Some(mut border), Some(saved)) = (border_opt, saved_opt) {
            border.0 = saved.0;
            commands.entity(entity).remove::<SavedBorderColor>();
        }
        let target = match *interaction {
            Interaction::Pressed => 0.96,
            Interaction::Hovered => 1.035,
            Interaction::None => 1.0,
        };
        let next = tf.scale.x + (target - tf.scale.x) * blend;
        tf.scale = Vec3::splat(next);
    }
}

const SHADOW_QUAD_POSITIONS: [Vec3; 4] = [
    Vec3::new(-0.5, -0.5, 0.0),
    Vec3::new(0.5, -0.5, 0.0),
    Vec3::new(0.5, 0.5, 0.0),
    Vec3::new(-0.5, 0.5, 0.0),
];

/// Returns `true` when Bevy 0.15's `box_shadow::prepare_shadows` would cull or enter an
/// infinite loop on a completely clipped or degenerate `BoxShadow` quad.
fn box_shadow_is_fully_clipped(bounds: Vec2, transform: Mat4, clip: Option<Rect>) -> bool {
    if !bounds.is_finite() || bounds.x <= 0.0 || bounds.y <= 0.0 {
        return true;
    }
    let rect_size = bounds.extend(1.0);
    let positions =
        SHADOW_QUAD_POSITIONS.map(|pos| (transform * (pos * rect_size).extend(1.0)).xyz());
    let positions_diff = if let Some(clip) = clip {
        [
            Vec2::new(
                f32::max(clip.min.x - positions[0].x, 0.0),
                f32::max(clip.min.y - positions[0].y, 0.0),
            ),
            Vec2::new(
                f32::min(clip.max.x - positions[1].x, 0.0),
                f32::max(clip.min.y - positions[1].y, 0.0),
            ),
            Vec2::new(
                f32::min(clip.max.x - positions[2].x, 0.0),
                f32::min(clip.max.y - positions[2].y, 0.0),
            ),
            Vec2::new(
                f32::max(clip.min.x - positions[3].x, 0.0),
                f32::min(clip.max.y - positions[3].y, 0.0),
            ),
        ]
    } else {
        [Vec2::ZERO; 4]
    };
    let transformed_rect_size = transform.transform_vector3(rect_size);
    if !transformed_rect_size.is_finite() {
        return true;
    }
    transform.x_axis[1] == 0.0
        && (positions_diff[0].x - positions_diff[1].x >= transformed_rect_size.x
            || positions_diff[1].y - positions_diff[2].y >= transformed_rect_size.y)
}

fn prune_clipped_box_shadows(mut extracted_shadows: ResMut<ExtractedBoxShadows>) {
    let clipped_entities: Vec<Entity> = extracted_shadows
        .box_shadows
        .iter()
        .filter_map(|(&entity, shadow)| {
            box_shadow_is_fully_clipped(shadow.bounds, shadow.transform, shadow.clip)
                .then_some(entity)
        })
        .collect();
    for entity in clipped_entities {
        extracted_shadows.box_shadows.remove(entity);
    }
}

/// Registers a render-world guard that strips completely clipped `BoxShadow` quads before
/// `queue_shadows` runs, avoiding Bevy 0.15's infinite loop in `prepare_shadows`.
pub fn install_box_shadow_cull_guard(app: &mut App) {
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app.add_systems(
            Render,
            prune_clipped_box_shadows
                .in_set(RenderSet::Queue)
                .before(queue_shadows),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{box_shadow_is_fully_clipped, cover_size};
    use bevy::math::{Mat4, Rect, Vec2, Vec3};

    #[test]
    fn cover_size_fills_the_area_and_keeps_the_ratio() {
        for area in [Vec2::new(390.0, 844.0), Vec2::new(2560.0, 1080.0)] {
            for aspect in [0.5625, 16.0 / 9.0] {
                let size = cover_size(area, aspect);
                assert!(size.x >= area.x - 0.01 && size.y >= area.y - 0.01);
                assert!((size.x / size.y - aspect).abs() < 0.001);
            }
        }
    }

    #[test]
    fn unclipped_shadow_is_retained() {
        let tf = Mat4::from_translation(Vec3::new(100.0, 100.0, 0.0));
        assert!(!box_shadow_is_fully_clipped(
            Vec2::new(80.0, 40.0),
            tf,
            None
        ));
    }

    #[test]
    fn partially_clipped_shadow_is_retained() {
        let tf = Mat4::from_translation(Vec3::new(100.0, 100.0, 0.0));
        let clip = Rect::new(80.0, 80.0, 160.0, 120.0);
        assert!(!box_shadow_is_fully_clipped(
            Vec2::new(80.0, 40.0),
            tf,
            Some(clip)
        ));
    }

    #[test]
    fn fully_clipped_shadow_is_pruned_horizontally_and_vertically() {
        let tf = Mat4::from_translation(Vec3::new(100.0, 100.0, 0.0));
        let clip_x = Rect::new(200.0, 0.0, 400.0, 400.0);
        assert!(box_shadow_is_fully_clipped(
            Vec2::new(80.0, 40.0),
            tf,
            Some(clip_x)
        ));

        let clip_y = Rect::new(0.0, 200.0, 400.0, 400.0);
        assert!(box_shadow_is_fully_clipped(
            Vec2::new(80.0, 40.0),
            tf,
            Some(clip_y)
        ));
    }

    #[test]
    fn zero_or_non_finite_shadow_is_pruned() {
        let tf = Mat4::IDENTITY;
        assert!(box_shadow_is_fully_clipped(Vec2::ZERO, tf, None));
        assert!(box_shadow_is_fully_clipped(
            Vec2::new(f32::NAN, 20.0),
            tf,
            None
        ));
    }
}
