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

//! Resizing the Divine Fury gauge.

use rand::rngs::StdRng;
use rand::SeedableRng;
use wyrdstone_core::{GameDataBundle, Language, LevelSession, FURY_CHARGE_MAX};

fn session() -> (GameDataBundle, LevelSession) {
    let data = GameDataBundle::load_bundled(Language::En).expect("bundled data must parse");
    let level = data.levels[0].clone();
    let session = LevelSession::start(level, &mut StdRng::seed_from_u64(1));
    (data, session)
}

#[test]
fn resizing_the_gauge_keeps_the_charged_share() {
    let (data, mut session) = session();
    assert_eq!(session.fury_max, FURY_CHARGE_MAX);
    session.fury = 30;
    session.set_fury_cost(data.balance.puzzle_fury_cost);
    assert_eq!((session.fury, session.fury_max), (75, 250));

    session.fury = session.fury_max;
    session.set_fury_cost(data.balance.puzzle_fury_cost);
    assert_eq!((session.fury, session.fury_max), (250, 250));
}

#[test]
fn a_bigger_gauge_is_ready_only_when_full() {
    let (data, mut session) = session();
    session.set_fury_cost(data.balance.puzzle_fury_cost);
    session.fury = FURY_CHARGE_MAX;
    assert!(!session.can_trigger_fury());
    session.fury = session.fury_max - 1;
    assert!(!session.can_trigger_fury());
    session.fury = session.fury_max;
    assert!(session.can_trigger_fury());
}
