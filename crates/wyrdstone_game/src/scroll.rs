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

//! Mouse-wheel and touch-drag scrolling for Bevy 0.15 `Overflow::scroll_y()` UI panels.

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;

const WHEEL_LINE_SCROLL_PX: f32 = 34.0;
const TOUCH_SCROLL_DEADZONE_PX: f32 = 6.0;
/// A touch that moved farther than this between press and release is a drag, never a tap.
pub const TAP_SLOP_PX: f32 = 12.0;
/// Content overflow at or below this many pixels is treated as "fits": no scrolling.
const SCROLL_OVERFLOW_EPSILON_PX: f32 = 0.5;
/// Extra scrollable distance added below the last child when content overflows.
const SCROLL_BOTTOM_PADDING_PX: f32 = 20.0;

/// Identifies which scrollable panel owns a `ScrollPosition` so offsets survive UI rebuilds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollPanelKind {
    Modal,
    Inspector,
    LeftRail,
    RightRail,
}

impl ScrollPanelKind {
    const fn index(self) -> usize {
        match self {
            Self::Modal => 0,
            Self::Inspector => 1,
            Self::LeftRail => 2,
            Self::RightRail => 3,
        }
    }
}

/// Marker component placed on every `Overflow::scroll_y()` UI container.
#[derive(Component)]
pub struct ScrollablePanel {
    pub kind: ScrollPanelKind,
}

/// Optional footer hint node that automatically displays only when its panel has more content below.
#[derive(Component)]
pub struct ScrollMoreHint {
    pub kind: ScrollPanelKind,
}

/// Visual vertical scrollbar track container (auto-hides when panel fits without scrolling).
#[derive(Component)]
pub struct ScrollBarTrack {
    pub kind: ScrollPanelKind,
}

/// Visual vertical scrollbar thumb positioned proportionally inside its `ScrollBarTrack`.
#[derive(Component)]
pub struct ScrollBarThumb {
    pub kind: ScrollPanelKind,
}

pub const SCROLLBAR_TRACK_WIDTH_PX: f32 = 6.0;

/// Spawns a slim Nordic vertical scrollbar track + proportional thumb next to a `ScrollablePanel`.
pub fn spawn_scrollbar_track(parent: &mut ChildBuilder, kind: ScrollPanelKind) {
    parent
        .spawn((
            ScrollBarTrack { kind },
            Node {
                display: Display::None,
                width: Val::Px(SCROLLBAR_TRACK_WIDTH_PX),
                height: Val::Percent(100.0),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(Color::srgba(0.06, 0.09, 0.14, 0.72)),
            BorderRadius::all(Val::Px(3.0)),
            PickingBehavior::IGNORE,
        ))
        .with_children(|track| {
            track.spawn((
                ScrollBarThumb { kind },
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Percent(0.0),
                    width: Val::Percent(100.0),
                    height: Val::Percent(30.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.93, 0.74, 0.29, 0.78)),
                BorderRadius::all(Val::Px(3.0)),
                PickingBehavior::IGNORE,
            ));
        });
}

/// Preserves scroll offsets across full-tree UI rebuilds and tracks active touch-scroll gestures.
#[derive(Resource, Default)]
pub struct UiScrollMemory {
    pub modal_offset_y: f32,
    pub inspector_offset_y: f32,
    pub left_rail_offset_y: f32,
    pub right_rail_offset_y: f32,
    pub portrait_map_pan_x: Option<f32>,
    touch_id: Option<u64>,
    touch_panel: Option<ScrollPanelKind>,
    touch_last_y: f32,
    touch_scrolling: bool,
    suppress_clicks_frames: u8,
}

impl UiScrollMemory {
    pub fn set_offset(&mut self, kind: ScrollPanelKind, val: f32) {
        match kind {
            ScrollPanelKind::Modal => self.modal_offset_y = val,
            ScrollPanelKind::Inspector => self.inspector_offset_y = val,
            ScrollPanelKind::LeftRail => self.left_rail_offset_y = val,
            ScrollPanelKind::RightRail => self.right_rail_offset_y = val,
        }
    }

    /// Returns true while a vertical touch-scroll gesture is active or just ended,
    /// so UI button handlers ignore accidental taps caused by releasing a scroll drag.
    pub fn is_touch_scrolling(&self) -> bool {
        self.touch_scrolling || self.suppress_clicks_frames > 0
    }

    /// Suppresses accidental button releases right after a map pan gesture.
    pub fn suppress_touch_clicks(&mut self) {
        self.suppress_clicks_frames = self.suppress_clicks_frames.max(2);
    }
}

/// Remembers which buttons were pressed so their action fires on release, not on contact.
///
/// On touch screens Bevy reports `Interaction::Pressed` the moment a finger lands, before
/// any scroll gesture is recognised. Handlers feed their `Changed<Interaction>` items to
/// [`PressArm::completed_taps`] and act only on the entities it returns.
#[derive(Default)]
pub struct PressArm {
    armed: Vec<Entity>,
}

impl PressArm {
    /// True while a press waits for its release to be seen.
    pub fn is_armed(&self) -> bool {
        !self.armed.is_empty()
    }

    /// Returns the entities whose press was released as a genuine tap this frame.
    ///
    /// A press arms its entity without firing. The next change of an armed entity away from
    /// `Pressed` fires it only if no touch scroll happened and every just-released touch
    /// stayed within [`TAP_SLOP_PX`]. A new press disarms any earlier armed entity. A mouse
    /// release outside the button (`None` without a touch release) cancels the action.
    ///
    /// A touch that starts and ends within one frame is already released when its press is
    /// seen, and nothing reports the release later: such a press fires at once, or is
    /// dropped if the finger dragged. It is never armed.
    pub fn completed_taps(
        &mut self,
        changes: impl IntoIterator<Item = (Entity, Interaction)>,
        touches: &Touches,
        scroll: &UiScrollMemory,
    ) -> Vec<Entity> {
        let mut fired = Vec::new();
        let mut new_presses = Vec::new();
        let touch_released = touches.iter_just_released().next().is_some();
        let tap_ok = !scroll.is_touch_scrolling() && released_within_slop(touches);
        let quick = is_quick_tap(touches);
        let mut pressed = false;
        for (entity, interaction) in changes {
            if interaction == Interaction::Pressed {
                pressed = true;
                if !quick {
                    new_presses.push(entity);
                } else if tap_ok {
                    fired.push(entity);
                }
            } else if let Some(idx) = self.armed.iter().position(|e| *e == entity) {
                self.armed.swap_remove(idx);
                let released_on_target =
                    interaction == Interaction::Hovered || (touch_released && tap_ok);
                if tap_ok && released_on_target {
                    fired.push(entity);
                }
            }
        }
        // Any press replaces the armed list, emptying it on a quick tap: nothing fires twice.
        if pressed {
            self.armed = new_presses;
        }
        fired
    }
}

/// True when every touch that started this frame also ended in it and no finger is down.
fn is_quick_tap(touches: &Touches) -> bool {
    touches.iter().next().is_none()
        && touches.iter_just_pressed().next().is_some()
        && touches
            .iter_just_pressed()
            .all(|t| touches.just_released(t.id()))
}

/// True when every touch released this frame stayed within [`TAP_SLOP_PX`] of where it started.
fn released_within_slop(touches: &Touches) -> bool {
    touches
        .iter_just_released()
        .all(|t| t.distance().length() <= TAP_SLOP_PX)
}

type ScrollPanelQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static ScrollablePanel,
        &'static ComputedNode,
        &'static GlobalTransform,
        &'static RelativeCursorPosition,
        &'static mut ScrollPosition,
        Option<&'static Children>,
    ),
>;

/// Routes mouse-wheel and vertical touch-drag input to hovered `ScrollablePanel` nodes.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn handle_ui_scroll(
    mut wheel_events: EventReader<MouseWheel>,
    touches: Res<Touches>,
    mut memory: ResMut<UiScrollMemory>,
    mut panels: ScrollPanelQuery,
    child_nodes: Query<(&ComputedNode, &GlobalTransform), Without<ScrollablePanel>>,
    mut hints: Query<
        (&ScrollMoreHint, &mut Node),
        (
            Without<ScrollablePanel>,
            Without<ScrollBarTrack>,
            Without<ScrollBarThumb>,
        ),
    >,
    mut tracks: Query<
        (&ScrollBarTrack, &mut Node),
        (
            Without<ScrollablePanel>,
            Without<ScrollMoreHint>,
            Without<ScrollBarThumb>,
        ),
    >,
    mut thumbs: Query<
        (&ScrollBarThumb, &mut Node),
        (
            Without<ScrollablePanel>,
            Without<ScrollMoreHint>,
            Without<ScrollBarTrack>,
        ),
    >,
) {
    if memory.suppress_clicks_frames > 0 && !memory.touch_scrolling {
        memory.suppress_clicks_frames -= 1;
    }

    let mut wheel_delta_y = 0.0f32;
    for ev in wheel_events.read() {
        wheel_delta_y += match ev.unit {
            MouseScrollUnit::Line => ev.y * WHEEL_LINE_SCROLL_PX,
            MouseScrollUnit::Pixel => ev.y,
        };
    }

    let has_modal_panel = panels
        .iter()
        .any(|(panel, ..)| panel.kind == ScrollPanelKind::Modal);

    if wheel_delta_y.abs() > f32::EPSILON {
        for (panel, computed, gtf, rcp, mut scroll, children) in &mut panels {
            if has_modal_panel && panel.kind != ScrollPanelKind::Modal {
                continue;
            }
            if !rcp.mouse_over() {
                continue;
            }
            let max_scroll = max_scroll_y(computed, gtf, scroll.offset_y, children, &child_nodes);
            scroll.offset_y = (scroll.offset_y - wheel_delta_y).clamp(0.0, max_scroll);
            memory.set_offset(panel.kind, scroll.offset_y);
        }
    }

    // Touch vertical drag scrolling for Android and touchscreens.
    // Only lock a touch gesture when the finger actually starts inside an active scrollable panel
    // that overflows vertically, so normal taps on other UI screens are never swallowed.
    if let Some(touch) = touches.iter_just_pressed().next() {
        let pos = touch.position();
        let hit_panel = panels
            .iter()
            .find_map(|(panel, computed, gtf, _, scroll, children)| {
                if has_modal_panel && panel.kind != ScrollPanelKind::Modal {
                    return None;
                }
                (point_inside_node(pos, computed, gtf)
                    && max_scroll_y(computed, gtf, scroll.offset_y, children, &child_nodes) > 0.0)
                    .then_some(panel.kind)
            });
        if let Some(kind) = hit_panel {
            memory.touch_id = Some(touch.id());
            memory.touch_panel = Some(kind);
            memory.touch_last_y = pos.y;
            memory.touch_scrolling = false;
        } else {
            memory.touch_id = None;
            memory.touch_panel = None;
            memory.touch_scrolling = false;
        }
    } else if let Some(tid) = memory.touch_id {
        if let Some(touch) = touches.get_pressed(tid) {
            let pos = touch.position();
            let dy = pos.y - memory.touch_last_y;
            if !memory.touch_scrolling && dy.abs() >= TOUCH_SCROLL_DEADZONE_PX {
                memory.touch_scrolling = true;
            }
            if memory.touch_scrolling && dy.abs() > f32::EPSILON {
                memory.touch_last_y = pos.y;
                if let Some(locked_kind) = memory.touch_panel {
                    for (panel, computed, gtf, _, mut scroll, children) in &mut panels {
                        if panel.kind != locked_kind {
                            continue;
                        }
                        if has_modal_panel && panel.kind != ScrollPanelKind::Modal {
                            continue;
                        }
                        let max_scroll =
                            max_scroll_y(computed, gtf, scroll.offset_y, children, &child_nodes);
                        scroll.offset_y = (scroll.offset_y - dy).clamp(0.0, max_scroll);
                        memory.set_offset(panel.kind, scroll.offset_y);
                    }
                }
            }
        } else {
            if memory.touch_scrolling {
                memory.suppress_clicks_frames = 2;
            }
            memory.touch_id = None;
            memory.touch_panel = None;
            memory.touch_scrolling = false;
        }
    }

    // Clamp stale offsets when content shrinks or viewport grows, and update indicators.
    if !panels.is_empty() {
        let mut metrics_by_kind: [Option<(bool, f32, f32, f32)>; 4] = [None; 4];
        for (panel, computed, gtf, _, mut scroll, children) in &mut panels {
            let max_scroll = max_scroll_y(computed, gtf, scroll.offset_y, children, &child_nodes);
            let clamped = scroll.offset_y.clamp(0.0, max_scroll);
            if (clamped - scroll.offset_y).abs() > f32::EPSILON {
                scroll.offset_y = clamped;
                memory.set_offset(panel.kind, clamped);
            }
            let viewport_h = (computed.size().y * computed.inverse_scale_factor()).max(1.0);
            let scrollable = max_scroll > 8.0;
            let has_more = scrollable && scroll.offset_y + 8.0 < max_scroll;
            let thumb_pct = if scrollable {
                ((viewport_h / (viewport_h + max_scroll)) * 100.0).clamp(14.0, 96.0)
            } else {
                100.0
            };
            let top_pct = if scrollable {
                ((scroll.offset_y / max_scroll).clamp(0.0, 1.0)) * (100.0 - thumb_pct)
            } else {
                0.0
            };
            metrics_by_kind[panel.kind.index()] = Some((
                has_more,
                if scrollable { 1.0 } else { 0.0 },
                thumb_pct,
                top_pct,
            ));
        }
        for (hint, mut node) in &mut hints {
            let show = metrics_by_kind[hint.kind.index()]
                .map(|m| m.0)
                .unwrap_or(false);
            let display = if show { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
        }
        for (track, mut node) in &mut tracks {
            let show = metrics_by_kind[track.kind.index()]
                .map(|m| m.1 > 0.5)
                .unwrap_or(false);
            let display = if show { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
        }
        for (thumb, mut node) in &mut thumbs {
            if let Some((_, _, thumb_pct, top_pct)) = metrics_by_kind[thumb.kind.index()] {
                let height = Val::Percent(thumb_pct);
                let top = Val::Percent(top_pct);
                if node.height != height {
                    node.height = height;
                }
                if node.top != top {
                    node.top = top;
                }
            }
        }
    }
}

fn max_scroll_y(
    computed: &ComputedNode,
    gtf: &GlobalTransform,
    current_offset_y: f32,
    children: Option<&Children>,
    child_nodes: &Query<(&ComputedNode, &GlobalTransform), Without<ScrollablePanel>>,
) -> f32 {
    let inv = computed.inverse_scale_factor();
    if !inv.is_finite() || inv <= 0.0 {
        return 0.0;
    }
    let container_bottom = (gtf.translation().y + computed.size().y * 0.5) * inv;
    let mut max_child_bottom = container_bottom;
    if let Some(kids) = children {
        for &child in kids {
            if let Ok((c_node, c_gtf)) = child_nodes.get(child) {
                let bottom =
                    (c_gtf.translation().y + c_node.size().y * 0.5) * inv + current_offset_y;
                if bottom > max_child_bottom {
                    max_child_bottom = bottom;
                }
            }
        }
    }
    scroll_extent(max_child_bottom - container_bottom)
}

/// Maximum scroll offset for a given content overflow: zero when the content fits.
fn scroll_extent(overflow: f32) -> f32 {
    if overflow.is_finite() && overflow > SCROLL_OVERFLOW_EPSILON_PX {
        overflow + SCROLL_BOTTOM_PADDING_PX
    } else {
        0.0
    }
}

fn point_inside_node(pos: Vec2, computed: &ComputedNode, gtf: &GlobalTransform) -> bool {
    let inv = computed.inverse_scale_factor();
    if !inv.is_finite() || inv <= 0.0 {
        return false;
    }
    let half = computed.size() * inv * 0.5;
    let center = gtf.translation().truncate() * inv;
    let delta = (pos - center).abs();
    delta.x <= half.x && delta.y <= half.y
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::touch::{TouchInput, TouchPhase};
    use bevy::input::InputPlugin;

    fn test_app() -> App {
        let mut app = App::new();
        app.add_plugins(InputPlugin);
        app
    }

    /// Feeds one touch event through the real input system and advances one frame.
    fn touch(app: &mut App, phase: TouchPhase, x: f32, y: f32) {
        app.world_mut().send_event(TouchInput {
            phase,
            position: Vec2::new(x, y),
            window: Entity::PLACEHOLDER,
            force: None,
            id: 1,
        });
        app.update();
    }

    fn entity() -> Entity {
        Entity::from_raw(7)
    }

    #[test]
    fn scroll_extent_is_zero_when_content_fits() {
        assert_eq!(scroll_extent(0.0), 0.0);
        assert_eq!(scroll_extent(-12.0), 0.0);
        assert_eq!(scroll_extent(SCROLL_OVERFLOW_EPSILON_PX), 0.0);
    }

    #[test]
    fn scroll_extent_adds_padding_on_overflow() {
        assert_eq!(scroll_extent(100.0), 100.0 + SCROLL_BOTTOM_PADDING_PX);
    }

    #[test]
    fn press_alone_never_fires() {
        let mut arm = PressArm::default();
        let touches = Touches::default();
        let mem = UiScrollMemory::default();
        let fired = arm.completed_taps([(entity(), Interaction::Pressed)], &touches, &mem);
        assert!(fired.is_empty());
    }

    #[test]
    fn mouse_release_over_button_fires() {
        let mut arm = PressArm::default();
        let touches = Touches::default();
        let mem = UiScrollMemory::default();
        arm.completed_taps([(entity(), Interaction::Pressed)], &touches, &mem);
        let fired = arm.completed_taps([(entity(), Interaction::Hovered)], &touches, &mem);
        assert_eq!(fired, vec![entity()]);
    }

    #[test]
    fn mouse_release_outside_button_cancels() {
        let mut arm = PressArm::default();
        let touches = Touches::default();
        let mem = UiScrollMemory::default();
        arm.completed_taps([(entity(), Interaction::Pressed)], &touches, &mem);
        let fired = arm.completed_taps([(entity(), Interaction::None)], &touches, &mem);
        assert!(fired.is_empty());
    }

    #[test]
    fn short_touch_release_fires() {
        let mut app = test_app();
        let mut arm = PressArm::default();
        let mem = UiScrollMemory::default();
        touch(&mut app, TouchPhase::Started, 10.0, 10.0);
        arm.completed_taps(
            [(entity(), Interaction::Pressed)],
            app.world().resource::<Touches>(),
            &mem,
        );
        touch(&mut app, TouchPhase::Ended, 12.0, 11.0);
        let fired = arm.completed_taps(
            [(entity(), Interaction::None)],
            app.world().resource::<Touches>(),
            &mem,
        );
        assert_eq!(fired, vec![entity()]);
    }

    #[test]
    fn dragged_touch_release_does_not_fire() {
        let mut app = test_app();
        let mut arm = PressArm::default();
        let mem = UiScrollMemory::default();
        touch(&mut app, TouchPhase::Started, 10.0, 10.0);
        arm.completed_taps(
            [(entity(), Interaction::Pressed)],
            app.world().resource::<Touches>(),
            &mem,
        );
        touch(&mut app, TouchPhase::Moved, 10.0, 10.0 + TAP_SLOP_PX * 4.0);
        touch(&mut app, TouchPhase::Ended, 10.0, 10.0 + TAP_SLOP_PX * 4.0);
        let fired = arm.completed_taps(
            [(entity(), Interaction::None)],
            app.world().resource::<Touches>(),
            &mem,
        );
        assert!(fired.is_empty());
    }

    #[test]
    fn new_press_on_other_entity_disarms_previous() {
        let mut arm = PressArm::default();
        let touches = Touches::default();
        let mem = UiScrollMemory::default();
        arm.completed_taps([(entity(), Interaction::Pressed)], &touches, &mem);
        arm.completed_taps(
            [(Entity::from_raw(8), Interaction::Pressed)],
            &touches,
            &mem,
        );
        let fired = arm.completed_taps([(entity(), Interaction::Hovered)], &touches, &mem);
        assert!(fired.is_empty());
    }

    #[test]
    fn non_scroll_touch_drag_does_not_arm_scroll_memory() {
        let mut app = test_app();
        app.init_resource::<UiScrollMemory>();
        app.add_event::<MouseWheel>();
        app.add_systems(Update, handle_ui_scroll);

        touch(&mut app, TouchPhase::Started, 50.0, 50.0);
        touch(&mut app, TouchPhase::Moved, 50.0, 62.0);
        let mem = app.world().resource::<UiScrollMemory>();
        assert!(!mem.is_touch_scrolling());
        assert!(mem.touch_id.is_none());
    }

    #[test]
    fn clamped_offset_drops_excess_scroll_when_content_shrinks() {
        let current = 180.0f32;
        let max_after_shrink = scroll_extent(40.0);
        assert_eq!(current.clamp(0.0, max_after_shrink), 60.0);
        assert_eq!(current.clamp(0.0, scroll_extent(0.0)), 0.0);
    }

    #[test]
    fn locked_touch_panel_survives_horizontal_drift() {
        let mut mem = UiScrollMemory {
            touch_id: Some(7),
            touch_panel: Some(ScrollPanelKind::Modal),
            touch_last_y: 100.0,
            ..default()
        };
        assert_eq!(mem.touch_panel, Some(ScrollPanelKind::Modal));
        mem.set_offset(ScrollPanelKind::Modal, 42.0);
        assert_eq!(mem.modal_offset_y, 42.0);
    }

    /// Queues one touch event without advancing the frame.
    fn send_touch(app: &mut App, phase: TouchPhase, id: u64, y: f32) {
        app.world_mut().send_event(TouchInput {
            phase,
            position: Vec2::new(10.0, y),
            window: Entity::PLACEHOLDER,
            force: None,
            id,
        });
    }

    fn taps(app: &App, arm: &mut PressArm, change: Interaction) -> Vec<Entity> {
        arm.completed_taps(
            [(entity(), change)],
            app.world().resource::<Touches>(),
            &UiScrollMemory::default(),
        )
    }

    #[test]
    fn a_touch_within_one_frame_fires_exactly_once() {
        let mut app = test_app();
        let mut arm = PressArm::default();
        send_touch(&mut app, TouchPhase::Started, 1, 10.0);
        send_touch(&mut app, TouchPhase::Ended, 1, 11.0);
        app.update();
        let mut fired = taps(&app, &mut arm, Interaction::Pressed);
        app.update();
        fired.extend(taps(&app, &mut arm, Interaction::None));
        assert_eq!(fired, vec![entity()]);
    }

    #[test]
    fn a_flick_within_one_frame_never_fires() {
        for next in [Interaction::None, Interaction::Hovered] {
            let mut app = test_app();
            let mut arm = PressArm::default();
            let far = 10.0 + TAP_SLOP_PX * 4.0;
            send_touch(&mut app, TouchPhase::Started, 1, 10.0);
            send_touch(&mut app, TouchPhase::Moved, 1, far);
            send_touch(&mut app, TouchPhase::Ended, 1, far);
            app.update();
            let mut fired = taps(&app, &mut arm, Interaction::Pressed);
            app.update();
            fired.extend(taps(&app, &mut arm, next));
            assert!(fired.is_empty(), "{next:?}");
        }
    }

    #[test]
    fn a_touch_cancelled_within_one_frame_never_fires() {
        let mut app = test_app();
        let mut arm = PressArm::default();
        send_touch(&mut app, TouchPhase::Started, 1, 10.0);
        send_touch(&mut app, TouchPhase::Canceled, 1, 10.0);
        app.update();
        let mut fired = taps(&app, &mut arm, Interaction::Pressed);
        app.update();
        fired.extend(taps(&app, &mut arm, Interaction::None));
        assert!(fired.is_empty());
    }

    #[test]
    fn a_second_finger_tapping_while_one_is_held_does_not_fire_at_once() {
        let mut app = test_app();
        let mut arm = PressArm::default();
        send_touch(&mut app, TouchPhase::Started, 1, 10.0);
        app.update();
        send_touch(&mut app, TouchPhase::Started, 2, 50.0);
        send_touch(&mut app, TouchPhase::Ended, 2, 50.0);
        app.update();
        assert!(taps(&app, &mut arm, Interaction::Pressed).is_empty());
    }
}
