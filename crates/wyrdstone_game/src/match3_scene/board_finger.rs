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

//! Which finger plays the board when several touch the screen.

use bevy::prelude::*;
use wyrdstone_core::CellPos;

/// The finger that plays the board.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoardFinger {
    pub id: u64,
    /// Where it landed, which tells it from a later finger given the same id.
    pub landed_at: Vec2,
    /// The board cell it landed on, if any.
    pub cell: Option<CellPos>,
}

/// What happened this frame to the finger that plays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FingerStep {
    /// A finger landed and now plays.
    Landed {
        finger: BoardFinger,
        /// Another finger was still down and loses the board.
        replaces_held: bool,
    },
    /// The same finger is still down.
    Held {
        finger: BoardFinger,
        at: Vec2,
        /// It lifted and landed again while the board was not listening.
        unheard: bool,
    },
    /// The finger that played is gone.
    Lifted {
        /// It was cancelled or is still down elsewhere: what it aimed at must not be struck.
        aim_lost: bool,
    },
}

/// True while any finger is down, or went down or up this frame.
pub fn touch_in_play(touches: &Touches) -> bool {
    touches.iter().next().is_some()
        || touches.any_just_pressed()
        || touches.any_just_released()
        || touches.any_just_canceled()
}

/// Follows the finger that plays from one frame to the next, `None` when no finger plays.
///
/// A finger that lands on a rune takes the board. One that lands elsewhere takes it only when no
/// finger holds it, and one that lands on the HUD never does.
pub fn follow_finger(
    current: Option<BoardFinger>,
    touches: &Touches,
    on_hud: impl Fn(Vec2) -> bool,
    cell_at: impl Fn(Vec2) -> Option<CellPos>,
    playable: impl Fn(CellPos) -> bool,
) -> Option<FingerStep> {
    let held = current.and_then(|finger| {
        touches
            .get_pressed(finger.id)
            .filter(|_| !touches.just_pressed(finger.id))
            .map(|touch| (finger, touch))
    });
    // One landing a frame, a rune first, then the smallest id so that hash order never decides.
    let landing = touches
        .iter_just_pressed()
        .filter(|touch| !on_hud(touch.start_position()))
        .map(|touch| {
            let finger = BoardFinger {
                id: touch.id(),
                landed_at: touch.start_position(),
                cell: cell_at(touch.start_position()),
            };
            (!finger.cell.is_some_and(&playable), finger)
        })
        .filter(|&(off_rune, _)| held.is_none() || !off_rune)
        .min_by_key(|&(off_rune, finger)| (off_rune, finger.id));
    if let Some((_, finger)) = landing {
        return Some(FingerStep::Landed {
            finger,
            replaces_held: held.is_some(),
        });
    }
    if let Some((finger, touch)) = held {
        let at = touch.position();
        if touch.start_position() == finger.landed_at {
            return Some(FingerStep::Held {
                finger,
                at,
                unheard: false,
            });
        }
        if !on_hud(touch.start_position()) {
            // It owns no drag: the board never saw this landing.
            let finger = BoardFinger {
                landed_at: touch.start_position(),
                cell: None,
                ..finger
            };
            return Some(FingerStep::Held {
                finger,
                at,
                unheard: true,
            });
        }
    }
    // Not "nothing was released": a tap within one frame is only seen gone a frame later.
    current.map(|finger| FingerStep::Lifted {
        aim_lost: !touches.just_released(finger.id)
            && (touches.get_pressed(finger.id).is_some() || touches.just_canceled(finger.id)),
    })
}
