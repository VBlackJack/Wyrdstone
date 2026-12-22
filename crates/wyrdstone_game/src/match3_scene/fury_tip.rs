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

//! One-time coaching bubble that points at the Fury button the first time Divine Fury is full.
//!
//! The bubble takes no input: the tap that closes it still reaches the board.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use wyrdstone_core::{LevelOutcome, LevelSession};

use super::{Match3Cleanup, Match3InputState, Match3UiAction};
use crate::state::GameContext;
use crate::theme::*;

/// Widest the bubble grows, in logical pixels.
const BUBBLE_MAX_WIDTH_PX: f32 = 260.0;
/// Space kept between the bubble and the edges of the window.
const SCREEN_MARGIN_PX: f32 = 8.0;
/// Space between the bubble and the button; the arrow sits in it.
const BUTTON_GAP_PX: f32 = 12.0;
/// Side of the square turned into the arrow.
const ARROW_PX: f32 = 14.0;
/// Draws the bubble above the HUD and the board.
const BUBBLE_Z: i32 = 50;

#[derive(Component)]
pub struct FuryTip;

#[derive(Component)]
pub struct FuryTipArrow;

/// The tip belongs to untimed boards with Fury, and only once per save.
fn wants_tip(seen: bool, board_is_still: bool, session: &LevelSession) -> bool {
    !seen
        && board_is_still
        && session.outcome == LevelOutcome::InProgress
        && !session.is_blitz
        && session.can_trigger_fury()
}

/// Top left corner of the bubble, and whether it sits above the button.
fn bubble_position(button: Rect, bubble: Vec2, window: Vec2) -> (Vec2, bool) {
    let max_left = (window.x - bubble.x - SCREEN_MARGIN_PX).max(SCREEN_MARGIN_PX);
    let left = (button.center().x - bubble.x * 0.5).clamp(SCREEN_MARGIN_PX, max_left);
    let above = button.min.y - BUTTON_GAP_PX - bubble.y;
    if above >= SCREEN_MARGIN_PX {
        (Vec2::new(left, above), true)
    } else {
        (Vec2::new(left, button.max.y + BUTTON_GAP_PX), false)
    }
}

fn logical_rect(node: &ComputedNode, transform: &GlobalTransform) -> Rect {
    let scale = node.inverse_scale_factor();
    Rect::from_center_size(
        transform.translation().truncate() * scale,
        node.size() * scale,
    )
}

#[allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "a Bevy system: input, the button it points at and its own two nodes"
)]
pub fn update_fury_tip(
    mut commands: Commands,
    mut ctx: ResMut<GameContext>,
    input_state: Res<Match3InputState>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    buttons: Query<(&Match3UiAction, &ComputedNode, &GlobalTransform)>,
    mut bubbles: Query<
        (Entity, &mut Node, &ComputedNode, &mut Visibility),
        (With<FuryTip>, Without<FuryTipArrow>),
    >,
    mut arrows: Query<&mut Node, With<FuryTipArrow>>,
) {
    let tapped = mouse.get_just_pressed().next().is_some()
        || touches.any_just_pressed()
        || keys.get_just_pressed().next().is_some();
    let still = input_state.is_idle();
    let button = buttons
        .iter()
        .filter(|(action, ..)| matches!(action, Match3UiAction::TriggerFury))
        .map(|(_, node, transform)| logical_rect(node, transform))
        .find(|rect| !rect.is_empty());

    if let Ok((entity, mut node, computed, mut visibility)) = bubbles.get_single_mut() {
        let ready = ctx
            .active_session
            .as_ref()
            .is_some_and(|s| wants_tip(false, still, s));
        let (Some(button), Ok(window), false, true) = (button, windows.get_single(), tapped, ready)
        else {
            commands.entity(entity).despawn_recursive();
            return;
        };
        let size = computed.size() * computed.inverse_scale_factor();
        if size.x <= 0.0 || size.y <= 0.0 {
            return;
        }
        let (at, above) = bubble_position(button, size, window.size());
        node.left = Val::Px(at.x);
        node.top = Val::Px(at.y);
        for mut arrow in &mut arrows {
            let x = (button.center().x - at.x).clamp(ARROW_PX, (size.x - ARROW_PX).max(ARROW_PX));
            arrow.left = Val::Px(x - ARROW_PX * 0.5);
            arrow.top = Val::Px(if above { size.y } else { 0.0 } - ARROW_PX * 0.5);
        }
        *visibility = Visibility::Inherited;
        return;
    }

    let wanted = ctx
        .active_session
        .as_ref()
        .is_some_and(|s| wants_tip(ctx.city.seen_fury_tip, still, s));
    // A waiting redraw would drop the bubble, which is shown only once.
    if !wanted || tapped || button.is_none() || input_state.stale_hud {
        return;
    }
    spawn_bubble(&mut commands, ctx.data.i18n.t("match3.ftue.fury_tip"));
    ctx.city.seen_fury_tip = true;
    ctx.persist();
}

fn spawn_bubble(commands: &mut Commands, text: &str) {
    commands
        .spawn((
            FuryTip,
            Match3Cleanup,
            Node {
                position_type: PositionType::Absolute,
                max_width: Val::Px(BUBBLE_MAX_WIDTH_PX),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(COLOR_PANEL_CARD),
            BorderColor(COLOR_ACCENT_GOLD),
            BorderRadius::all(Val::Px(10.0)),
            GlobalZIndex(BUBBLE_Z),
            // Hidden until its size is known and it can be placed by the button.
            Visibility::Hidden,
        ))
        .with_children(|bubble| {
            bubble.spawn((
                FuryTipArrow,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(ARROW_PX),
                    height: Val::Px(ARROW_PX),
                    ..default()
                },
                Transform::from_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_4)),
                BackgroundColor(COLOR_ACCENT_GOLD),
            ));
            bubble.spawn((
                Text::new(text),
                TextFont {
                    font_size: FONT_BODY,
                    ..default()
                },
                TextColor(COLOR_ACCENT_GOLD),
                TextLayout::new_with_justify(JustifyText::Center),
            ));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Vec2 = Vec2::new(400.0, 800.0);
    const BUBBLE: Vec2 = Vec2::new(200.0, 60.0);

    #[test]
    fn the_tip_waits_for_a_full_gauge_on_a_still_board_and_shows_once() {
        let mut ctx = GameContext::for_tests();
        let level = ctx.data.levels[0].id.clone();
        ctx.start_level(&level).expect("level starts");
        let session = ctx.active_session.as_mut().expect("session");
        session.fury = 0;
        assert!(!wants_tip(false, true, session));
        session.fury = session.fury_max;
        assert!(wants_tip(false, true, session));
        assert!(!wants_tip(false, false, session), "tiles are moving");
        assert!(!wants_tip(true, true, session), "already seen");
    }

    #[test]
    fn the_bubble_sits_above_a_low_button_and_below_a_high_one() {
        let low = Rect::new(100.0, 700.0, 300.0, 760.0);
        let (at, above) = bubble_position(low, BUBBLE, WINDOW);
        assert!(above);
        assert!(at.y + BUBBLE.y < low.min.y);

        let high = Rect::new(100.0, 20.0, 300.0, 70.0);
        let (at, above) = bubble_position(high, BUBBLE, WINDOW);
        assert!(!above);
        assert!(at.y > high.max.y);
    }

    #[test]
    fn the_bubble_stays_inside_the_window_beside_an_edge_button() {
        for button in [
            Rect::new(0.0, 700.0, 60.0, 760.0),
            Rect::new(340.0, 700.0, 400.0, 760.0),
        ] {
            let (at, _) = bubble_position(button, BUBBLE, WINDOW);
            assert!(at.x >= SCREEN_MARGIN_PX);
            assert!(at.x + BUBBLE.x <= WINDOW.x - SCREEN_MARGIN_PX);
        }
    }
}
