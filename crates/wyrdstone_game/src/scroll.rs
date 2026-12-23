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
/// [`PressArm::completed_taps`], on every frame, and act only on the entities it returns.
///
/// The armed buttons have one owner, the finger or the mouse that pressed them. Bevy resets
/// pressed buttons when any finger lifts and presses them again when any finger lands, so
/// for a finger the arm follows the finger itself rather than the `Interaction` values.
#[derive(Default)]
pub struct PressArm {
    armed: Vec<Entity>,
    /// The touch that pressed the armed buttons, `None` for the mouse.
    finger: Option<u64>,
    /// The other touches already down when that press began.
    earlier: Vec<u64>,
}

impl PressArm {
    /// True while a press waits for its release to be seen.
    pub fn is_armed(&self) -> bool {
        !self.armed.is_empty()
    }

    /// Returns the entities whose press was released as a genuine tap this frame.
    ///
    /// A press arms its entity without firing, and a new press replaces the arm. A release
    /// fires only if no touch scroll happened and every just-released touch stayed within
    /// [`TAP_SLOP_PX`].
    ///
    /// A finger press fires when that finger lifts. It is dropped if the touch is cancelled,
    /// or if a finger that landed after it lifts first. A mouse press fires when the button
    /// reports `Hovered`, and `None` (released outside) cancels it.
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
        let changes: Vec<(Entity, Interaction)> = changes.into_iter().collect();
        let tap_ok = !scroll.is_touch_scrolling() && released_within_slop(touches);
        let mut fired = match self.finger {
            _ if self.armed.is_empty() => Vec::new(),
            Some(id) => self.follow_finger(id, &changes, touches, tap_ok),
            None => self.follow_mouse(&changes, tap_ok),
        };
        self.take_presses(&changes, touches, tap_ok, &mut fired);
        fired
    }

    /// Advances an arm owned by touch `id`.
    fn follow_finger(
        &mut self,
        id: u64,
        changes: &[(Entity, Interaction)],
        touches: &Touches,
        tap_ok: bool,
    ) -> Vec<Entity> {
        if touches.just_released(id) {
            let mut released = std::mem::take(&mut self.armed);
            released.retain(|armed| tap_ok && changes.iter().any(|(e, _)| e == armed));
            return released;
        }
        let held = touches.get_pressed(id).is_some() && !touches.just_pressed(id);
        let overtaken = touches
            .iter_just_released()
            .any(|t| !self.earlier.contains(&t.id()));
        if held && !overtaken {
            self.earlier.retain(|&other| {
                touches.get_pressed(other).is_some() && !touches.just_pressed(other)
            });
        } else {
            self.armed.clear();
        }
        Vec::new()
    }

    /// Advances an arm owned by the mouse.
    fn follow_mouse(&mut self, changes: &[(Entity, Interaction)], tap_ok: bool) -> Vec<Entity> {
        let mut fired = Vec::new();
        for &(entity, interaction) in changes {
            if interaction == Interaction::Pressed {
                continue;
            }
            if let Some(idx) = self.armed.iter().position(|e| *e == entity) {
                self.armed.swap_remove(idx);
                if tap_ok && interaction == Interaction::Hovered {
                    fired.push(entity);
                }
            }
        }
        fired
    }

    /// Gives the arm to whoever pressed the entities reported `Pressed` this frame.
    fn take_presses(
        &mut self,
        changes: &[(Entity, Interaction)],
        touches: &Touches,
        tap_ok: bool,
        fired: &mut Vec<Entity>,
    ) {
        let pressed: Vec<Entity> = changes
            .iter()
            .filter(|(_, interaction)| *interaction == Interaction::Pressed)
            .map(|(entity, _)| *entity)
            .collect();
        if pressed.is_empty() {
            return;
        }
        if touches.iter_just_pressed().next().is_none() {
            self.armed = pressed;
            self.finger = None;
            return;
        }
        // Bevy takes the first touch in iteration order as the cursor, not the first to land.
        match touches.iter().next().map(|t| t.id()) {
            Some(id) if touches.just_pressed(id) => {
                self.armed = pressed;
                self.finger = Some(id);
                self.earlier = touches
                    .iter()
                    .map(|t| t.id())
                    .filter(|&o| o != id)
                    .collect();
            }
            // Another finger landed and Bevy pressed the node under a resting one again.
            Some(_) => {}
            None => {
                self.armed.clear();
                if tap_ok && is_quick_tap(touches) {
                    for entity in pressed {
                        if !fired.contains(&entity) {
                            fired.push(entity);
                        }
                    }
                }
            }
        }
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

pub(crate) fn point_inside_node(pos: Vec2, computed: &ComputedNode, gtf: &GlobalTransform) -> bool {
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

/// Taps measured through the real `ui_focus_system`, with one or two fingers.
#[cfg(test)]
pub(crate) mod two_finger_tests {
    use super::*;
    use bevy::input::mouse::MouseButtonInput;
    use bevy::input::touch::{TouchInput, TouchPhase};
    use bevy::input::{ButtonState, InputPlugin};
    use bevy::reflect::ReflectMut;
    use bevy::render::view::ViewVisibility;
    use bevy::ui::{ui_focus_system, UiStack};
    use bevy::window::PrimaryWindow;

    const BUTTON_SIZE: Vec2 = Vec2::new(200.0, 80.0);
    const ON_A: Vec2 = Vec2::new(200.0, 200.0);
    const ON_B: Vec2 = Vec2::new(600.0, 200.0);
    const EMPTY: Vec2 = Vec2::new(400.0, 500.0);
    const PANEL_SIZE: Vec2 = Vec2::new(300.0, 200.0);
    /// Still inside A from its centre, but farther than a tap may travel.
    const DRAGGED_ON_A: Vec2 = Vec2::new(ON_A.x + TAP_SLOP_PX * 4.0, ON_A.y);
    /// (first finger, second finger): the ids decide which one Bevy takes as the cursor.
    const FIXED_ID_PAIRS: [(u64, u64); 7] =
        [(1, 2), (2, 1), (0, 1), (1, 0), (5, 9), (9, 5), (100, 3)];
    /// The fixed pairs and one probed pair for each of the two cursor orders.
    const ID_PAIR_COUNT: usize = FIXED_ID_PAIRS.len() + 2;
    /// First id tried for the probed pairs, clear of the ids the tests name.
    const PROBE_ID_BASE: u64 = 1_000;
    /// Pairs tried for one cursor order before giving up.
    const PROBE_LIMIT: u64 = 256;
    const IDLE_FRAMES: usize = 2;

    #[derive(Resource, Default)]
    struct Taps {
        arm: PressArm,
        fired: Vec<Entity>,
    }

    /// Written like the game's button handlers.
    fn collect_taps(
        buttons: Query<(Entity, &Interaction), Changed<Interaction>>,
        touches: Res<Touches>,
        scroll: Res<UiScrollMemory>,
        mut taps: ResMut<Taps>,
    ) {
        let tapped = taps.arm.completed_taps(
            buttons.iter().map(|(entity, i)| (entity, *i)),
            &touches,
            &scroll,
        );
        for (entity, _) in &buttons {
            if tapped.contains(&entity) {
                taps.fired.push(entity);
            }
        }
    }

    struct Ui {
        app: App,
        window: Entity,
        a: Entity,
    }

    /// Gives a node the place and size that the absent UI layout would.
    pub(crate) fn lay_out(world: &mut World, entity: Entity, centre: Vec2, size: Vec2) {
        let mut laid = world.entity_mut(entity);
        laid.insert(GlobalTransform::from_translation(centre.extend(0.0)));
        let mut node = laid.get_mut::<ComputedNode>().expect("a node");
        let ReflectMut::Struct(fields) = node.reflect_mut() else {
            panic!("ComputedNode is a struct");
        };
        fields.field_mut("size").expect("a size").apply(&size);
        fields
            .field_mut("inverse_scale_factor")
            .expect("a scale factor")
            .apply(&1.0f32);
    }

    fn spawn_button(app: &mut App, centre: Vec2) -> Entity {
        let entity = app.world_mut().spawn(Button).id();
        app.world_mut()
            .get_mut::<ViewVisibility>(entity)
            .expect("a view visibility")
            .set();
        lay_out(app.world_mut(), entity, centre, BUTTON_SIZE);
        entity
    }

    impl Ui {
        fn new() -> Self {
            let mut app = App::new();
            app.add_plugins(InputPlugin)
                .init_resource::<UiScrollMemory>()
                .init_resource::<Taps>()
                .add_systems(PreUpdate, ui_focus_system.after(bevy::input::InputSystem))
                .add_systems(Update, (handle_ui_scroll, collect_taps).chain());
            let window = app
                .world_mut()
                .spawn((Window::default(), PrimaryWindow))
                .id();
            app.world_mut().spawn(Camera::default());
            let a = spawn_button(&mut app, ON_A);
            let b = spawn_button(&mut app, ON_B);
            app.insert_resource(UiStack {
                uinodes: vec![a, b],
            });
            app.update();
            Self { app, window, a }
        }

        /// Sends all the events, then advances one frame.
        fn frame(&mut self, events: &[(TouchPhase, u64, Vec2)]) {
            for &(phase, id, position) in events {
                self.app.world_mut().send_event(TouchInput {
                    phase,
                    position,
                    window: self.window,
                    force: None,
                    id,
                });
            }
            self.app.update();
        }

        fn idle(&mut self) {
            for _ in 0..IDLE_FRAMES {
                self.frame(&[]);
            }
        }

        fn move_cursor(&mut self, position: Vec2) {
            self.app
                .world_mut()
                .get_mut::<Window>(self.window)
                .expect("a window")
                .set_cursor_position(Some(position));
        }

        fn mouse(&mut self, state: ButtonState) {
            self.app.world_mut().send_event(MouseButtonInput {
                button: MouseButton::Left,
                state,
                window: self.window,
            });
            self.app.update();
        }

        fn interaction_of_a(&self) -> Interaction {
            *self
                .app
                .world()
                .get::<Interaction>(self.a)
                .expect("an interaction")
        }

        fn fired(&self) -> &[Entity] {
            &self.app.world().resource::<Taps>().fired
        }

        fn is_armed(&self) -> bool {
            self.app.world().resource::<Taps>().arm.is_armed()
        }
    }

    /// Whether Bevy takes the first of two fingers as the cursor. It keeps its touches in a
    /// hash map whose keys are drawn once per process, so only the running process can tell.
    fn first_finger_leads((first, second): (u64, u64)) -> bool {
        let mut ui = Ui::new();
        ui.frame(&[(TouchPhase::Started, first, EMPTY)]);
        ui.frame(&[(TouchPhase::Started, second, ON_A)]);
        let cursor = ui.app.world().resource::<Touches>().iter().next();
        cursor.expect("two fingers down").id() == first
    }

    fn probed_pair(first_leads: bool) -> (u64, u64) {
        (0..PROBE_LIMIT)
            .map(|step| PROBE_ID_BASE + 2 * step)
            .map(|id| (id, id + 1))
            .find(|&pair| first_finger_leads(pair) == first_leads)
            .expect("a pair with this cursor order")
    }

    /// The id pairs of the two finger tests. Both cursor orders are among them in every
    /// process, which no fixed list can promise.
    pub(crate) fn id_pairs() -> [(u64, u64); ID_PAIR_COUNT] {
        let mut pairs = [(0, 0); ID_PAIR_COUNT];
        let (fixed, probed) = pairs.split_at_mut(FIXED_ID_PAIRS.len());
        fixed.copy_from_slice(&FIXED_ID_PAIRS);
        probed.copy_from_slice(&[probed_pair(true), probed_pair(false)]);
        pairs
    }

    /// Records a mismatch so that every id pair is measured before the test fails.
    fn check(failures: &mut Vec<String>, ui: &Ui, expected: &[Entity], step: String) {
        if ui.fired() != expected {
            failures.push(format!(
                "{step}: expected {expected:?}, fired {:?}",
                ui.fired()
            ));
        }
    }

    fn assert_no_failures(failures: &[String]) {
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    fn held_on_a(ui: &mut Ui, id: u64) {
        ui.frame(&[(TouchPhase::Started, id, ON_A)]);
        assert_eq!(
            ui.interaction_of_a(),
            Interaction::Pressed,
            "A after finger {id} lands"
        );
        assert!(ui.is_armed(), "armed by finger {id}");
    }

    fn a_held_thumb_and_another_finger_elsewhere(within_one_frame: bool) {
        let mut failures = Vec::new();
        for (thumb, other) in id_pairs() {
            let ids = format!("thumb={thumb} other={other}");
            let mut ui = Ui::new();
            held_on_a(&mut ui, thumb);
            let lands = (TouchPhase::Started, other, EMPTY);
            let lifts = (TouchPhase::Ended, other, EMPTY);
            if within_one_frame {
                ui.frame(&[lands, lifts]);
            } else {
                ui.frame(&[lands]);
                ui.frame(&[]);
                ui.frame(&[lifts]);
            }
            // A finger that lifts inside another press turns that press into no tap at all.
            if ui.is_armed() {
                failures.push(format!("{ids}: still armed after the other finger"));
            }
            ui.idle();
            check(&mut failures, &ui, &[], format!("{ids}, thumb still down"));
            ui.frame(&[(TouchPhase::Ended, thumb, ON_A)]);
            ui.idle();
            check(&mut failures, &ui, &[], format!("{ids}, thumb lifted"));
        }
        assert_no_failures(&failures);
    }

    #[test]
    fn a_held_button_ignores_another_finger_tapping_elsewhere() {
        a_held_thumb_and_another_finger_elsewhere(false);
    }

    #[test]
    fn a_held_button_ignores_a_one_frame_tap_elsewhere() {
        a_held_thumb_and_another_finger_elsewhere(true);
    }

    /// The first finger leaves the empty area in the frame the second one lands on A.
    fn a_press_replacing_a_finger_elsewhere(pairs: &[(u64, u64)]) {
        let mut failures = Vec::new();
        for &(first, second) in pairs {
            let ids = format!("first={first} second={second}");
            let mut ui = Ui::new();
            let a = ui.a;
            ui.frame(&[(TouchPhase::Started, first, EMPTY)]);
            ui.frame(&[
                (TouchPhase::Ended, first, EMPTY),
                (TouchPhase::Started, second, ON_A),
            ]);
            assert_eq!(
                ui.interaction_of_a(),
                Interaction::Pressed,
                "{ids}: A after the swap"
            );
            for held in 1..=3 {
                ui.frame(&[]);
                check(&mut failures, &ui, &[], format!("{ids}, held frame {held}"));
            }
            ui.frame(&[(TouchPhase::Ended, second, ON_A)]);
            ui.idle();
            check(&mut failures, &ui, &[a], format!("{ids}, lifted"));
        }
        assert_no_failures(&failures);
    }

    #[test]
    fn a_press_taken_as_another_finger_lifts_fires_on_release() {
        a_press_replacing_a_finger_elsewhere(&id_pairs());
    }

    #[test]
    fn a_press_reusing_a_lifted_id_fires_on_release() {
        a_press_replacing_a_finger_elsewhere(&[(0, 0), (1, 1), (2, 2), (9, 9)]);
    }

    #[test]
    fn a_tap_landing_as_another_lifts_also_fires() {
        let mut failures = Vec::new();
        for (first, second) in id_pairs() {
            let ids = format!("first={first} second={second}");
            let mut ui = Ui::new();
            let a = ui.a;
            held_on_a(&mut ui, first);
            ui.frame(&[
                (TouchPhase::Ended, first, ON_A),
                (TouchPhase::Started, second, ON_A),
            ]);
            check(&mut failures, &ui, &[a], format!("{ids}, first lifted"));
            ui.frame(&[]);
            ui.frame(&[(TouchPhase::Ended, second, ON_A)]);
            ui.idle();
            check(&mut failures, &ui, &[a, a], format!("{ids}, second lifted"));
        }
        assert_no_failures(&failures);
    }

    #[test]
    fn a_single_finger_tap_fires_on_release() {
        let mut ui = Ui::new();
        let a = ui.a;
        held_on_a(&mut ui, 1);
        ui.idle();
        assert!(ui.fired().is_empty(), "finger 1 still down");
        ui.frame(&[(TouchPhase::Ended, 1, ON_A)]);
        assert_eq!(ui.fired(), [a], "finger 1 lifted");
        ui.idle();
        assert_eq!(ui.fired(), [a], "after finger 1");
    }

    #[test]
    fn a_mouse_click_fires_on_release() {
        let mut ui = Ui::new();
        let a = ui.a;
        ui.move_cursor(ON_A);
        ui.mouse(ButtonState::Pressed);
        assert_eq!(ui.interaction_of_a(), Interaction::Pressed);
        ui.idle();
        assert!(ui.fired().is_empty(), "button still down");
        ui.mouse(ButtonState::Released);
        assert_eq!(ui.fired(), [a], "button released");
        ui.idle();
        assert_eq!(ui.fired(), [a], "after the click");
    }

    #[test]
    fn a_mouse_released_outside_never_fires() {
        let mut ui = Ui::new();
        ui.move_cursor(ON_A);
        ui.mouse(ButtonState::Pressed);
        assert_eq!(ui.interaction_of_a(), Interaction::Pressed);
        ui.move_cursor(EMPTY);
        ui.frame(&[]);
        ui.mouse(ButtonState::Released);
        ui.idle();
        assert!(ui.fired().is_empty());
        assert!(!ui.is_armed());
    }

    #[test]
    fn a_one_frame_touch_fires_once_through_focus() {
        let mut ui = Ui::new();
        let a = ui.a;
        ui.frame(&[(TouchPhase::Started, 1, ON_A), (TouchPhase::Ended, 1, ON_A)]);
        ui.idle();
        assert_eq!(ui.fired(), [a]);
    }

    #[test]
    fn a_drag_from_a_button_never_fires() {
        let mut ui = Ui::new();
        held_on_a(&mut ui, 1);
        ui.frame(&[(TouchPhase::Moved, 1, DRAGGED_ON_A)]);
        ui.frame(&[(TouchPhase::Ended, 1, DRAGGED_ON_A)]);
        ui.idle();
        assert!(ui.fired().is_empty());
        assert!(!ui.is_armed());
    }

    #[test]
    fn a_cancelled_touch_never_fires() {
        let mut ui = Ui::new();
        held_on_a(&mut ui, 1);
        ui.frame(&[(TouchPhase::Canceled, 1, ON_A)]);
        ui.idle();
        assert!(ui.fired().is_empty());
        assert!(!ui.is_armed());
    }

    #[test]
    fn a_cancelled_touch_is_forgotten_while_another_finger_stays() {
        let mut failures = Vec::new();
        for (thumb, other) in id_pairs() {
            let ids = format!("thumb={thumb} other={other}");
            let mut ui = Ui::new();
            held_on_a(&mut ui, thumb);
            ui.frame(&[(TouchPhase::Started, other, EMPTY)]);
            ui.frame(&[(TouchPhase::Canceled, thumb, ON_A)]);
            ui.idle();
            if ui.is_armed() {
                failures.push(format!(
                    "{ids}: still armed, A is {:?}",
                    ui.interaction_of_a()
                ));
            }
            check(&mut failures, &ui, &[], format!("{ids}, other still down"));
            ui.frame(&[(TouchPhase::Ended, other, EMPTY)]);
            ui.idle();
            check(&mut failures, &ui, &[], format!("{ids}, other lifted"));
        }
        assert_no_failures(&failures);
    }

    #[test]
    fn repeated_taps_elsewhere_never_fire_a_held_button() {
        let mut failures = Vec::new();
        let mut pressed_again = false;
        for (thumb, other) in id_pairs() {
            let ids = format!("thumb={thumb} other={other}");
            let mut ui = Ui::new();
            held_on_a(&mut ui, thumb);
            for tap in 1..=3 {
                ui.frame(&[(TouchPhase::Started, other, EMPTY)]);
                pressed_again |= tap > 1 && ui.interaction_of_a() == Interaction::Pressed;
                check(&mut failures, &ui, &[], format!("{ids}, tap {tap} lands"));
                ui.frame(&[(TouchPhase::Ended, other, EMPTY)]);
                check(&mut failures, &ui, &[], format!("{ids}, tap {tap} lifts"));
            }
            ui.frame(&[(TouchPhase::Ended, thumb, ON_A)]);
            ui.idle();
            check(&mut failures, &ui, &[], format!("{ids}, thumb lifted"));
        }
        assert!(pressed_again, "no pair had A pressed again by a landing");
        assert_no_failures(&failures);
    }

    #[test]
    fn a_swipe_elsewhere_drops_a_held_button() {
        let mut failures = Vec::new();
        let swiped = EMPTY + Vec2::X * TAP_SLOP_PX * 4.0;
        for (thumb, other) in id_pairs() {
            let ids = format!("thumb={thumb} other={other}");
            let mut ui = Ui::new();
            held_on_a(&mut ui, thumb);
            ui.frame(&[(TouchPhase::Started, other, EMPTY)]);
            ui.frame(&[(TouchPhase::Moved, other, swiped)]);
            ui.frame(&[(TouchPhase::Ended, other, swiped)]);
            ui.idle();
            check(&mut failures, &ui, &[], format!("{ids}, swiped"));
            ui.frame(&[(TouchPhase::Ended, thumb, ON_A)]);
            ui.idle();
            check(&mut failures, &ui, &[], format!("{ids}, thumb lifted"));
        }
        assert_no_failures(&failures);
    }

    #[test]
    fn rolling_taps_fire_the_button_lifted_first() {
        let mut failures = Vec::new();
        for (thumb, other) in id_pairs() {
            let ids = format!("thumb={thumb} other={other}");
            let mut ui = Ui::new();
            let a = ui.a;
            held_on_a(&mut ui, thumb);
            ui.frame(&[(TouchPhase::Started, other, EMPTY)]);
            ui.idle();
            ui.frame(&[(TouchPhase::Ended, thumb, ON_A)]);
            ui.idle();
            check(&mut failures, &ui, &[a], format!("{ids}, thumb lifted"));
            ui.frame(&[(TouchPhase::Ended, other, EMPTY)]);
            ui.idle();
            check(&mut failures, &ui, &[a], format!("{ids}, both lifted"));
        }
        assert_no_failures(&failures);
    }

    #[test]
    fn a_finger_resting_first_may_lift_under_a_held_button() {
        let mut failures = Vec::new();
        let mut measured = 0;
        for (rest, thumb) in id_pairs() {
            let ids = format!("rest={rest} thumb={thumb}");
            let mut ui = Ui::new();
            let a = ui.a;
            ui.frame(&[(TouchPhase::Started, rest, EMPTY)]);
            ui.frame(&[(TouchPhase::Started, thumb, ON_A)]);
            // Bevy presses A only when it takes the thumb as the cursor.
            if ui.interaction_of_a() != Interaction::Pressed {
                continue;
            }
            measured += 1;
            ui.frame(&[(TouchPhase::Ended, rest, EMPTY)]);
            ui.idle();
            check(&mut failures, &ui, &[], format!("{ids}, rest lifted"));
            if !ui.is_armed() {
                failures.push(format!("{ids}: disarmed by the resting finger"));
            }
            ui.frame(&[(TouchPhase::Ended, thumb, ON_A)]);
            ui.idle();
            check(&mut failures, &ui, &[a], format!("{ids}, thumb lifted"));
        }
        assert!(measured > 0, "no pair pressed A");
        assert_no_failures(&failures);
    }

    #[test]
    fn a_resting_finger_that_returns_drops_a_held_button() {
        let mut failures = Vec::new();
        let mut measured = 0;
        for (rest, thumb) in id_pairs() {
            let ids = format!("rest={rest} thumb={thumb}");
            let mut ui = Ui::new();
            ui.frame(&[(TouchPhase::Started, rest, EMPTY)]);
            ui.frame(&[(TouchPhase::Started, thumb, ON_A)]);
            // Bevy presses A only when it takes the thumb as the cursor.
            if ui.interaction_of_a() != Interaction::Pressed {
                continue;
            }
            measured += 1;
            ui.frame(&[(TouchPhase::Ended, rest, EMPTY)]);
            ui.idle();
            if !ui.is_armed() {
                failures.push(format!("{ids}: disarmed by the resting finger"));
            }
            // The same id lands again: it is now a finger that came after the press.
            ui.frame(&[(TouchPhase::Started, rest, EMPTY)]);
            ui.frame(&[(TouchPhase::Ended, rest, EMPTY)]);
            if ui.is_armed() {
                failures.push(format!("{ids}: still armed after the second lift"));
            }
            ui.frame(&[(TouchPhase::Ended, thumb, ON_A)]);
            ui.idle();
            check(&mut failures, &ui, &[], format!("{ids}, thumb lifted"));
        }
        assert!(measured > 0, "no pair pressed A");
        assert_no_failures(&failures);
    }

    #[test]
    fn a_short_scroll_from_a_button_never_fires() {
        let mut ui = Ui::new();
        let panel = ui
            .app
            .world_mut()
            .spawn((
                ScrollablePanel {
                    kind: ScrollPanelKind::Modal,
                },
                Node::default(),
                RelativeCursorPosition::default(),
            ))
            .id();
        lay_out(ui.app.world_mut(), panel, ON_A, PANEL_SIZE);
        let content = ui
            .app
            .world_mut()
            .spawn(Node::default())
            .set_parent(panel)
            .id();
        let below = ON_A + Vec2::Y * PANEL_SIZE.y * 0.5;
        lay_out(ui.app.world_mut(), content, below, PANEL_SIZE * 2.0);
        // Far enough to scroll, not far enough to count as a drag.
        let travel = (TOUCH_SCROLL_DEADZONE_PX + TAP_SLOP_PX) * 0.5;
        let scrolled = ON_A - Vec2::Y * travel;

        held_on_a(&mut ui, 1);
        ui.frame(&[(TouchPhase::Moved, 1, scrolled)]);
        ui.frame(&[(TouchPhase::Ended, 1, scrolled)]);
        ui.idle();

        let offset = ui
            .app
            .world()
            .get::<ScrollPosition>(panel)
            .expect("a scroll position")
            .offset_y;
        assert!(offset > 0.0, "the panel did not scroll");
        assert!(ui.fired().is_empty(), "fired {:?}", ui.fired());
        assert!(!ui.is_armed());
    }

    #[test]
    fn the_id_pairs_cover_both_cursor_orders() {
        let (mut first_leads, mut second_leads) = (false, false);
        for (first, second) in id_pairs() {
            let mut ui = Ui::new();
            ui.frame(&[(TouchPhase::Started, first, EMPTY)]);
            ui.frame(&[(TouchPhase::Started, second, ON_A)]);
            let cursor = ui.app.world().resource::<Touches>().iter().next();
            let cursor = cursor.expect("two fingers down").id();
            first_leads |= cursor == first;
            second_leads |= cursor == second;
        }
        assert!(first_leads, "no pair takes the first finger as the cursor");
        assert!(
            second_leads,
            "no pair takes the second finger as the cursor"
        );
    }

    #[test]
    fn a_node_is_hit_in_logical_pixels_on_a_dense_screen() {
        // A phone scale factor: the layout is in physical pixels, touches are logical.
        const INVERSE_SCALE: f32 = 1.0 / 2.625;
        const PHYSICAL_CENTRE: Vec2 = Vec2::new(525.0, 1050.0);
        const PHYSICAL_SIZE: Vec2 = Vec2::new(210.0, 126.0);
        const LOGICAL_CENTRE: Vec2 = Vec2::new(200.0, 400.0);
        const LOGICAL_HALF: Vec2 = Vec2::new(40.0, 24.0);
        const BESIDE_EDGE: f32 = 0.5;

        let mut world = World::new();
        let entity = world.spawn(Button).id();
        lay_out(&mut world, entity, PHYSICAL_CENTRE, PHYSICAL_SIZE);
        let mut node = world.get_mut::<ComputedNode>(entity).expect("a node");
        let ReflectMut::Struct(fields) = node.reflect_mut() else {
            panic!("ComputedNode is a struct");
        };
        fields
            .field_mut("inverse_scale_factor")
            .expect("a scale factor")
            .apply(&INVERSE_SCALE);
        let node = world.get::<ComputedNode>(entity).expect("a node");
        let transform = world.get::<GlobalTransform>(entity).expect("a place");

        for side in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
            let edge = LOGICAL_CENTRE + side * LOGICAL_HALF;
            let inside = edge - side * BESIDE_EDGE;
            let outside = edge + side * BESIDE_EDGE;
            assert!(point_inside_node(inside, node, transform), "{inside}");
            assert!(!point_inside_node(outside, node, transform), "{outside}");
        }
    }
}
