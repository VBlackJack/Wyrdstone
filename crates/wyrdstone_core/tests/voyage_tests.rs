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

//! Great Voyage campaign: data shape, progression, rewards and board validation.

use rand::rngs::StdRng;
use rand::SeedableRng;
use std::collections::HashSet;
use wyrdstone_core::validate::validate_bundle;
use wyrdstone_core::{
    voyage_stages, CityState, GameDataBundle, Language, LevelSession, Objective, PatronGod,
    PlayMode, ResourceBundle, VOYAGE_REALM_IDS,
};

const BOSS_STAGES: [(&str, &str); 4] = [
    ("voyage_jotunheim_6", "boss_fenrir"),
    ("voyage_muspelheim_6", "boss_surtr"),
    ("voyage_helheim_6", "boss_hel"),
    ("voyage_asgard_6", "boss_jormungandr"),
];
const SEEDS_PER_BOARD: u64 = 5;

fn data() -> GameDataBundle {
    GameDataBundle::load_bundled(Language::En).expect("bundled data")
}

fn opened_city(data: &GameDataBundle) -> CityState {
    let mut city = CityState::new(&data.balance);
    city.building_tiers.insert("great_hall".to_string(), 1);
    city
}

fn stage_id(data: &GameDataBundle, index: usize) -> String {
    voyage_stages(&data.voyage)
        .nth(index)
        .expect("stage")
        .1
        .id
        .clone()
}

fn win(city: &mut CityState, data: &GameDataBundle, id: &str, stars: u8) {
    city.record_voyage_victory(
        &data.voyage,
        id,
        stars,
        &ResourceBundle::default(),
        &data.balance,
    )
    .expect("known stage");
}

#[test]
fn campaign_holds_nine_realms_of_six_distinct_boards() {
    let data = data();
    let ids: Vec<&str> = data.voyage.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, VOYAGE_REALM_IDS);
    let mut shapes = HashSet::new();
    for (_, stage) in voyage_stages(&data.voyage) {
        let level = stage.to_level_def(&data.balance.voyage).expect("drawing");
        assert_eq!(level.building_id, "voyage");
        assert!((6..=9).contains(&level.cols), "{}", stage.id);
        assert!((7..=9).contains(&level.rows), "{}", stage.id);
        assert!((14..=34).contains(&stage.moves), "{}", stage.id);
        let mut blocked = level.blocked_cells.clone();
        blocked.sort_unstable();
        assert!(
            shapes.insert((level.cols, level.rows, blocked)),
            "{} repeats a shape",
            stage.id
        );
    }
    assert_eq!(shapes.len(), 54);
}

#[test]
fn no_stage_asks_for_more_ice_than_it_draws() {
    let data = data();
    for (_, stage) in voyage_stages(&data.voyage) {
        let level = stage.to_level_def(&data.balance.voyage).expect("drawing");
        for objective in &stage.objectives {
            if let Objective::ClearIce { target } = objective {
                assert!(*target as usize <= level.ice_cells.len(), "{}", stage.id);
            }
        }
    }
}

#[test]
fn boss_stages_start_their_boss_with_the_stage_tuning() {
    let data = data();
    let found: Vec<(&str, &str)> = voyage_stages(&data.voyage)
        .filter_map(|(_, s)| s.boss_id.as_deref().map(|boss| (s.id.as_str(), boss)))
        .collect();
    assert_eq!(found, BOSS_STAGES);

    for (_, stage) in voyage_stages(&data.voyage) {
        for seed in 0..SEEDS_PER_BOARD {
            let mut rng = StdRng::seed_from_u64(seed);
            let session = LevelSession::start_voyage(
                stage,
                &data.bosses,
                &data.balance,
                None,
                Default::default(),
                PatronGod::default(),
                &mut rng,
            )
            .expect("session");
            assert!(session.board.has_valid_moves(), "{}", stage.id);
            assert!(!session.board.has_pending_matches(), "{}", stage.id);
            assert_eq!(session.moves_left, stage.moves, "{}", stage.id);
            match (&session.boss, stage.boss_id.as_deref()) {
                (Some(boss), Some(id)) => {
                    assert_eq!(boss.def.id, id);
                    assert_eq!(boss.def.max_moves, stage.moves);
                    assert_eq!(
                        stage.objectives,
                        [Objective::ReachScore { target: boss.hp }]
                    );
                }
                (None, None) => {}
                _ => panic!("{}: boss mismatch", stage.id),
            }
        }
    }
}

#[test]
fn voyage_opens_with_the_first_building_and_unlocks_one_stage_at_a_time() {
    let data = data();
    let mut city = CityState::new(&data.balance);
    let (first, second, third) = (stage_id(&data, 0), stage_id(&data, 1), stage_id(&data, 2));
    assert!(!city.is_mode_unlocked(PlayMode::Voyage));
    assert!(!city.is_voyage_stage_unlocked(&data.voyage, &first));
    assert!(city.voyage_next_stage(&data.voyage).is_none());

    city.building_tiers.insert("meadery".to_string(), 1);
    assert!(city.is_voyage_stage_unlocked(&data.voyage, &first));
    assert!(!city.is_voyage_stage_unlocked(&data.voyage, &second));

    win(&mut city, &data, &first, 2);
    assert!(city.is_voyage_stage_unlocked(&data.voyage, &second));
    assert!(!city.is_voyage_stage_unlocked(&data.voyage, &third));
    assert_eq!(
        city.voyage_next_stage(&data.voyage).map(|s| s.id.as_str()),
        Some(second.as_str())
    );

    // Progress keeps the voyage open and survives sanitizing.
    city.building_tiers.clear();
    city.sanitize(&data.buildings, &data.balance);
    assert!(city.is_voyage_stage_unlocked(&data.voyage, &second));
    assert_eq!(city.level_stars(&first), 2);
}

#[test]
fn victories_pay_in_full_once_then_a_share_plus_new_stars() {
    let data = data();
    let tuning = data.balance.voyage;
    let mut city = opened_city(&data);
    let id = stage_id(&data, 0);
    let spoils = ResourceBundle {
        wood: 100,
        stone: 80,
        gold: 60,
        mead: 40,
    };
    let start = city.resources;

    let first = city
        .record_voyage_victory(&data.voyage, &id, 1, &spoils, &data.balance)
        .expect("victory");
    let mut expected = spoils;
    expected.add(&tuning.new_star_reward);
    assert!(first.first_clear);
    assert_eq!(first.rewards, expected);
    assert_eq!(
        first.glory,
        data.balance.victory_glory + tuning.new_star_glory
    );
    assert_eq!(city.resources.wood, start.wood + expected.wood);

    let replay = city
        .record_voyage_victory(&data.voyage, &id, 3, &spoils, &data.balance)
        .expect("victory");
    let share = |n: u32| n * tuning.replay_reward_pct / 100;
    assert!(!replay.first_clear);
    assert_eq!(replay.best_stars, 3);
    assert_eq!(
        replay.rewards.wood,
        share(spoils.wood) + 2 * tuning.new_star_reward.wood
    );

    let again = city
        .record_voyage_victory(&data.voyage, &id, 2, &spoils, &data.balance)
        .expect("victory");
    assert_eq!(again.best_stars, 3);
    assert_eq!(again.rewards.gold, share(spoils.gold));
    assert_eq!(city.stats.total_victories, 3);
    assert_eq!(city.stats.win_streak, 3);
    assert!(city.defeated_bosses.is_empty());
    assert!(city
        .record_voyage_victory(&data.voyage, "voyage_nowhere_1", 3, &spoils, &data.balance)
        .is_none());
}

#[test]
fn realm_completion_and_chests_are_granted_once() {
    let data = data();
    let mut city = opened_city(&data);
    let realm = &data.voyage[0];
    let (chest_id, chest_stars) = (
        format!("{}_chest_1", realm.id),
        realm.chests.first().expect("chest").stars,
    );
    assert!(city.claimable_voyage_chests(&data.voyage).is_empty());
    assert!(city
        .try_claim_voyage_chest(&data.voyage, &chest_id)
        .is_none());

    let mut completed = 0;
    for stage in &realm.stages {
        let outcome = city
            .record_voyage_victory(
                &data.voyage,
                &stage.id,
                3,
                &ResourceBundle::default(),
                &data.balance,
            )
            .expect("victory");
        completed += u32::from(outcome.realm_completed);
    }
    assert_eq!(completed, 1);
    assert!(chest_stars <= city.voyage_realm_stars(realm));
    assert_eq!(city.voyage_total_stars(&data.voyage), 18);
    assert_eq!(city.claimable_voyage_chests(&data.voyage).len(), 3);

    let gold = city.resources.gold;
    let chest = city
        .try_claim_voyage_chest(&data.voyage, &chest_id)
        .expect("claim");
    assert_eq!(city.resources.gold, gold + chest.reward.gold);
    assert!(city
        .try_claim_voyage_chest(&data.voyage, &chest_id)
        .is_none());
    assert_eq!(city.claimable_voyage_chests(&data.voyage).len(), 2);

    let json = serde_json::to_string(&city).expect("save");
    let loaded: CityState = serde_json::from_str(&json).expect("load");
    assert_eq!(loaded.claimed_voyage_chests, city.claimed_voyage_chests);
    let mut old: serde_json::Value = serde_json::from_str(&json).expect("value");
    old.as_object_mut()
        .expect("object")
        .remove("claimed_voyage_chests");
    let old: CityState = serde_json::from_value(old).expect("older save");
    assert!(old.claimed_voyage_chests.is_empty());
}

/// Breaks the data with `edit` and expects the validator to complain about `needle`.
fn assert_refused(needle: &str, edit: impl FnOnce(&mut GameDataBundle)) {
    let mut broken = data();
    edit(&mut broken);
    let report = validate_bundle(&broken).expect_err("must be refused");
    assert!(report.contains(needle), "'{needle}' not in:\n{report}");
}

/// Redraws the first stage with `rows`, keeping one objective.
fn redraw(data: &mut GameDataBundle, rows: &[&str], objective: Objective) {
    let stage = &mut data.voyage[0].stages[0];
    stage.rows = rows.iter().map(|r| r.to_string()).collect();
    stage.objectives = vec![objective];
}

const SCORE: Objective = Objective::ReachScore { target: 100 };

#[test]
fn obstacles_on_blocked_cells_are_refused() {
    assert_refused("ice (0, 0) on a blocked cell", |d| {
        let level = &mut d.levels[0];
        level.blocked_cells = vec![(0, 0)];
        level.ice_cells = vec![(0, 0, 1)];
    });
    assert_refused("relic (0, 0) on a blocked cell", |d| {
        let level = &mut d.levels[0];
        level.blocked_cells = vec![(0, 0)];
        level.relic_cells = vec![(0, 0)];
    });
}

#[test]
fn a_relic_on_a_crate_is_refused() {
    assert_refused("relic (2, 0) on a crate", |d| {
        let level = &mut d.levels[0];
        level.relic_cells = vec![(2, 0)];
        level.crate_cells = vec![(2, 0, 1)];
    });
}

#[test]
fn ice_no_match_can_reach_is_refused() {
    assert_refused("ice (0, 0) belongs to no run", |d| {
        redraw(
            d,
            &[".1 . # .", ". . # .", "# # # .", ". . . ."],
            Objective::ClearIce { target: 1 },
        );
    });
}

#[test]
fn unreachable_relic_targets_are_refused() {
    assert_refused("exceeds 0 relics able to exit", |d| {
        redraw(
            d,
            &["R . . .", "# . . .", ". . # #", ". # . ."],
            Objective::DropRelics { target: 1 },
        );
    });
}

#[test]
fn broken_portals_are_refused() {
    let rows = ["R . . .", ". . . .", ". . . .", ". # . ."];
    assert_refused("portal source (0, 3) is a relic exit", |d| {
        redraw(d, &rows, Objective::DropRelics { target: 1 });
        d.voyage[0].stages[0].portals = vec![((0, 3), (3, 0))];
    });
    assert_refused("portal destination (1, 3) is blocked", |d| {
        redraw(d, &rows, SCORE);
        d.voyage[0].stages[0].portals = vec![((0, 0), (1, 3))];
    });
    assert_refused("portal source (7, 7) is blocked or out of bounds", |d| {
        redraw(d, &rows, SCORE);
        d.voyage[0].stages[0].portals = vec![((7, 7), (0, 0))];
    });
}

#[test]
fn bad_stage_drawings_are_refused() {
    assert_refused("unknown base symbol", |d| {
        redraw(d, &["? . .", ". . .", ". . ."], SCORE);
    });
    assert_refused("expected 3 tokens", |d| {
        redraw(d, &[". . .", ". .", ". . ."], SCORE);
    });
}

#[test]
fn unknown_bosses_are_refused() {
    assert_refused("unknown boss id 'boss_nobody'", |d| {
        d.voyage[3].stages[5].boss_id = Some("boss_nobody".to_string());
    });
}

#[test]
fn wrong_realm_or_stage_ids_are_refused() {
    assert_refused("realms must be", |d| d.voyage.swap(0, 1));
    assert_refused("should be 'voyage_midgard_1'", |d| {
        d.voyage[0].stages[0].id = "voyage_midgard_9".to_string();
    });
}

#[test]
fn missing_voyage_locale_keys_are_refused() {
    assert_refused("missing Fr locale key 'voyage.midgard.nothing'", |d| {
        d.voyage[0].intro_key = "voyage.midgard.nothing".to_string();
    });
}

#[test]
fn chest_thresholds_must_increase_and_stay_reachable() {
    assert_refused("chest thresholds", |d| d.voyage[0].chests[1].stars = 6);
    assert_refused("chest thresholds", |d| d.voyage[0].chests[2].stars = 19);
}
