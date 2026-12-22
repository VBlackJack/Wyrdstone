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

//! Rules that must never lose player progress or pay it twice.

use rand::rngs::StdRng;
use rand::SeedableRng;
use wyrdstone_core::{
    daily_day_from_level_id, weekly_week_from_level_id, CityBonuses, CityState, DailyBountyKind,
    GameDataBundle, GauntletRun, Language, LevelDef, LevelOutcome, LevelSession, PatronGod,
    WarDraught, WEEKLY_MEDAL_THRESHOLDS,
};

fn data() -> GameDataBundle {
    GameDataBundle::load_bundled(Language::En).expect("data")
}

fn weekly_session(data: &GameDataBundle) -> LevelSession {
    let mut session = LevelSession::start_full(
        LevelDef::weekly_challenge(3_000),
        None,
        CityBonuses::default(),
        PatronGod::Thor,
        None,
        &mut StdRng::seed_from_u64(11),
    );
    session.apply_session_tuning(&data.balance.session);
    session
}

/// Sets the score as if the runes had been cleared, then closes the turn.
fn score_and_finalize(session: &mut LevelSession, data: &GameDataBundle, score: u32) {
    session.score = score;
    for objective in &mut session.objectives {
        objective.done = score.min(objective.target);
    }
    session.finalize_turn(&data.balance);
}

#[test]
fn weekly_runs_past_bronze_and_stops_at_gold() {
    let data = data();
    let mut session = weekly_session(&data);
    score_and_finalize(&mut session, &data, WEEKLY_MEDAL_THRESHOLDS[0]);
    assert_eq!(session.outcome, LevelOutcome::InProgress);
    score_and_finalize(&mut session, &data, WEEKLY_MEDAL_THRESHOLDS[2]);
    assert_eq!(session.outcome, LevelOutcome::Victory);
    assert_eq!(session.earned_stars(), 3);
}

#[test]
fn weekly_out_of_moves_is_a_win_from_bronze_with_medal_stars() {
    let data = data();
    for (score, outcome, stars) in [
        (WEEKLY_MEDAL_THRESHOLDS[0] - 1, LevelOutcome::Defeat, 0),
        (WEEKLY_MEDAL_THRESHOLDS[0], LevelOutcome::Victory, 1),
        (WEEKLY_MEDAL_THRESHOLDS[1], LevelOutcome::Victory, 2),
    ] {
        let mut session = weekly_session(&data);
        session.moves_left = 0;
        score_and_finalize(&mut session, &data, score);
        assert_eq!((session.outcome, session.earned_stars()), (outcome, stars));
    }
}

#[test]
fn weekly_can_be_banked_from_bronze_without_a_move_bonus() {
    let data = data();
    let mut session = weekly_session(&data);
    assert!(!session.bank_weekly_run());
    session.score = WEEKLY_MEDAL_THRESHOLDS[0];
    assert!(session.bank_weekly_run());
    assert_eq!(session.outcome, LevelOutcome::Victory);
    assert_eq!(session.moves_left, 0);
    assert_eq!(session.score, WEEKLY_MEDAL_THRESHOLDS[0]);
}

#[test]
fn gauntlet_never_offers_last_stand() {
    let data = data();
    let run = GauntletRun::new(&data.bosses);
    let boss = data
        .boss_by_id(run.current_boss_id().expect("boss"))
        .expect("def");
    let mut session = LevelSession::start_gauntlet_stage(
        &run,
        boss,
        &data.balance,
        None,
        CityBonuses::default(),
        PatronGod::Thor,
        &mut StdRng::seed_from_u64(5),
    );
    session.outcome = LevelOutcome::Defeat;
    assert!(!session.can_use_last_stand());
}

#[test]
fn blitz_left_to_run_out_is_not_a_victory() {
    let data = data();
    let mut session = LevelSession::start_valhalla_blitz_with(
        None,
        CityBonuses::default(),
        PatronGod::Thor,
        &data.balance,
        &mut StdRng::seed_from_u64(6),
    );
    session.tick_timer(10_000.0);
    assert_eq!(session.outcome, LevelOutcome::Defeat);
}

#[test]
fn cycling_and_upgrading_amulets_never_duplicates_a_slot() {
    let data = data();
    let mut city = CityState::new(&data.balance);
    city.realm_era = 1;
    for amulet in data.amulets.iter().take(2) {
        city.crafted_amulets.insert(amulet.id.clone());
        city.amulet_tiers.insert(amulet.id.clone(), 1);
    }
    let (first, second) = (data.amulets[0].clone(), data.amulets[1].clone());
    city.equipped_amulet = Some(first.id.clone());
    city.equipped_amulet_secondary = Some(second.id.clone());
    city.resources.wood = 100_000;
    city.resources.stone = 100_000;
    city.resources.gold = 100_000;
    city.resources.mead = 100_000;

    city.try_upgrade_amulet(&second, &data.balance)
        .expect("upgrade");
    assert_eq!(city.equipped_amulet, Some(first.id.clone()));
    assert_eq!(city.equipped_amulet_secondary, Some(second.id.clone()));

    city.cycle_primary_amulet(&data.amulets);
    assert_eq!(city.equipped_amulet, Some(first.id.clone()));
    assert!(city.secondary_amulet_effect(&data.amulets).is_some());

    city.try_craft_amulet(&second, &data.balance)
        .expect("equip as primary");
    assert_eq!(city.equipped_amulet, Some(second.id));
    assert_eq!(city.equipped_amulet_secondary, Some(first.id));
}

#[test]
fn a_brewed_draught_is_never_overwritten() {
    let data = data();
    let mut city = CityState::new(&data.balance);
    city.resources.gold = 100_000;
    city.resources.mead = 100_000;
    city.resources.wood = 100_000;
    city.resources.stone = 100_000;
    city.try_brew_war_draught(WarDraught::MeadOfPoetry)
        .expect("brew");
    let paid = city.resources;
    assert_eq!(
        city.try_brew_war_draught(WarDraught::SurtrBrew),
        Err("city.panel.shop.draught_busy")
    );
    assert_eq!(city.resources, paid);
    assert_eq!(city.active_war_draught, Some(WarDraught::MeadOfPoetry));
}

#[test]
fn day_rollover_pays_completed_bounties_once() {
    let data = data();
    let mut city = CityState::new(&data.balance);
    city.daily_bounties.ensure_for_day(100);
    let bounty = city.daily_bounties.bounties[0].clone();
    city.daily_bounties.bounties[0].progress = bounty.target;
    let before = city.resources;

    let paid = city.ensure_daily_bounties(101);

    assert_eq!(paid, bounty.reward);
    assert_eq!(city.resources.gold, before.gold + bounty.reward.gold);
    assert_eq!(city.daily_bounties.day_index, 101);
    assert!(city.ensure_daily_bounties(101).is_zero());
}

#[test]
fn a_clock_set_back_keeps_bounties_and_weekly_record() {
    let data = data();
    let mut city = CityState::new(&data.balance);
    city.daily_bounties.ensure_for_day(100);
    city.daily_bounties
        .record_progress(city.daily_bounties.bounties[0].kind, 1);
    city.daily_bounties
        .record_progress(DailyBountyKind::WinBoards, 1);
    let board = city.daily_bounties.clone();
    assert!(city.ensure_daily_bounties(99).is_zero());
    assert_eq!(city.daily_bounties, board);

    city.weekly_challenge.ensure_for_week(50);
    city.weekly_challenge.best_score = 9_000;
    city.weekly_challenge.ensure_for_week(49);
    assert_eq!(city.weekly_challenge.best_score, 9_000);
    let base = city.resources;
    let (_, new_best, bonus, _) = city.record_weekly_challenge_run(49, 40_000, &Default::default());
    assert!(!new_best);
    assert!(bonus.is_zero());
    assert_eq!(city.resources, base);
    assert_eq!(city.weekly_challenge.week_index, 50);
    assert_eq!(city.weekly_challenge.best_score, 9_000);
}

#[test]
fn an_older_daily_never_moves_the_stored_day_back() {
    let data = data();
    let mut city = CityState::new(&data.balance);
    let none = Default::default();
    city.record_daily_victory(10, &none, &data.balance);
    city.record_daily_victory(11, &none, &data.balance);
    assert_eq!(city.record_daily_victory(10, &none, &data.balance), 2);
    assert_eq!(city.stats.last_daily_day_index, 11);
    assert_eq!(city.record_daily_victory(12, &none, &data.balance), 3);
}

#[test]
fn level_ids_carry_their_day_and_week() {
    assert_eq!(daily_day_from_level_id("daily_20500"), Some(20_500));
    assert_eq!(weekly_week_from_level_id("weekly_2928"), Some(2_928));
    assert_eq!(daily_day_from_level_id("weekly_2928"), None);
}

#[test]
fn a_bounty_day_far_in_the_future_is_reset_without_paying_twice() {
    let mut city = CityState::new(&data().balance);
    city.daily_bounties.ensure_for_day(100);
    city.daily_bounties.bounties[0].progress = city.daily_bounties.bounties[0].target;
    assert!(!city.ensure_daily_bounties(400).is_zero());
    city.daily_bounties.bounties[0].progress = city.daily_bounties.bounties[0].target;
    city.try_claim_bounty(0).expect("claim on the future day");

    // Back to the real clock: the board follows it, without the day already paid.
    assert!(city.ensure_daily_bounties(100).is_zero());
    assert_eq!(city.daily_bounties.day_index, 100);
    assert!(city.daily_bounties.bounties[0].claimed);

    city.daily_bounties.ensure_for_day(400);
    assert!(city.daily_bounties.bounties[0].claimed);
    city.daily_bounties.ensure_for_day(101);
    assert!(city.daily_bounties.bounties.iter().all(|b| !b.claimed));
}

#[test]
fn a_challenge_week_far_in_the_future_is_reset_without_paying_twice() {
    let mut city = CityState::new(&data().balance);
    let score = wyrdstone_core::WEEKLY_MEDAL_THRESHOLDS[0];
    let base = wyrdstone_core::ResourceBundle::default();
    city.record_weekly_challenge_run(50, score, &base);
    city.weekly_challenge.ensure_for_week(90);
    city.record_weekly_challenge_run(90, score, &base);
    let paid = city.resources;

    for week in [50, 90] {
        city.weekly_challenge.ensure_for_week(week);
        assert_eq!(city.weekly_challenge.week_index, week);
        assert_eq!(city.weekly_challenge.claimed_medal, 1);
        city.record_weekly_challenge_run(week, score, &base);
    }
    assert_eq!(city.resources, paid);
}

#[test]
fn a_claim_day_far_in_the_future_thaws_the_next_day() {
    let data = data();
    let mut city = CityState::new(&data.balance);
    let rewards = wyrdstone_core::ResourceBundle::default();
    city.try_claim_login_tribute_with(400, &data.balance)
        .expect("tribute");
    city.record_daily_victory(400, &rewards, &data.balance);

    city.settle_claim_days(100);
    assert!(!city.is_login_tribute_available(100));
    assert!(!city.is_daily_available(100));
    assert!(city.is_login_tribute_available(101));
    assert!(city.is_daily_available(101));
    // The day already paid stays paid.
    assert!(!city.is_login_tribute_available(400));
    assert!(!city.is_daily_available(400));
}

#[test]
fn rolling_the_clock_back_never_pays_a_day_twice() {
    let data = data();
    let mut city = CityState::new(&data.balance);
    let rewards = wyrdstone_core::ResourceBundle::default();
    for day in 100..=102 {
        city.try_claim_login_tribute_with(day, &data.balance)
            .expect("tribute");
        city.record_daily_victory(day, &rewards, &data.balance);
    }

    // One day back is tolerated: nothing moves.
    city.settle_claim_days(101);
    assert_eq!(city.last_login_claim_day, Some(102));
    assert_eq!(city.stats.last_daily_day_index, 102);

    for today in [101, 100, 99, 100, 101, 102] {
        city.settle_claim_days(today);
        assert!(!city.is_login_tribute_available(today), "tribute {today}");
        assert!(!city.is_daily_available(today), "trial {today}");
    }
    assert!(city.is_login_tribute_available(103));
    assert!(city.is_daily_available(103));
}

/// Claim on day D, one look at a clock years behind, then the right clock again.
#[test]
fn a_clock_briefly_far_behind_costs_no_streak_and_no_progress() {
    const D: u64 = 20_000;
    const BEHIND: u64 = 18_000;
    let data = data();
    let mut city = CityState::new(&data.balance);
    let rewards = wyrdstone_core::ResourceBundle::default();
    for day in D - 4..=D {
        city.try_claim_login_tribute_with(day, &data.balance)
            .expect("tribute");
        city.record_daily_victory(day, &rewards, &data.balance);
    }
    city.ensure_daily_bounties(D);
    city.daily_bounties.bounties[0].progress = 1;
    let board = city.daily_bounties.bounties.clone();
    city.weekly_challenge.ensure_for_week(2_857);
    city.record_weekly_challenge_run(2_857, WEEKLY_MEDAL_THRESHOLDS[0], &rewards);

    city.settle_claim_days(BEHIND);
    city.ensure_daily_bounties(BEHIND);
    city.weekly_challenge.ensure_for_week(2_571);

    let mut same_day = city.clone();
    same_day.settle_claim_days(D);
    same_day.ensure_daily_bounties(D);
    assert_eq!(same_day.daily_bounties.bounties, board);
    assert!(!same_day.is_login_tribute_available(D));
    assert!(!same_day.is_daily_available(D));

    city.settle_claim_days(D + 1);
    city.ensure_daily_bounties(D + 1);
    city.weekly_challenge.ensure_for_week(2_857);
    assert_eq!(city.weekly_challenge.best_score, WEEKLY_MEDAL_THRESHOLDS[0]);
    assert_eq!(city.weekly_challenge.claimed_medal, 1);
    assert_eq!(city.next_login_tribute_day(D + 1), 6);
    let (day, ..) = city
        .try_claim_login_tribute_with(D + 1, &data.balance)
        .expect("tribute");
    assert_eq!(day, 6);
    assert_eq!(city.record_daily_victory(D + 1, &rewards, &data.balance), 6);
}

#[test]
fn a_second_clock_incident_still_keeps_the_bounty_progress() {
    let data = data();
    let mut city = CityState::new(&data.balance);
    city.ensure_daily_bounties(20_000);
    city.ensure_daily_bounties(18_000);
    city.ensure_daily_bounties(20_001);
    city.daily_bounties.bounties[0].progress = 1;
    let board = city.daily_bounties.bounties.clone();

    city.ensure_daily_bounties(18_000);
    city.ensure_daily_bounties(20_001);

    assert_eq!(city.daily_bounties.bounties, board);
}

#[test]
fn the_board_set_aside_is_sanitized_like_the_current_one() {
    let data = data();
    let mut city = CityState::new(&data.balance);
    city.ensure_daily_bounties(20_000);
    city.daily_bounties.bounties[0].progress = 1;
    city.ensure_daily_bounties(18_000);
    let board = city.daily_bounties.set_aside.as_mut().expect("set aside");
    board.bounties[0].target = 0;
    board.bounties[0].progress = 9;
    board.bounties.push(board.bounties[0].clone());

    city.daily_bounties.sanitize();

    let board = city.daily_bounties.set_aside.expect("set aside");
    assert_eq!(board.bounties.len(), 3);
    assert_eq!(
        (board.bounties[0].target, board.bounties[0].progress),
        (1, 1)
    );
}
