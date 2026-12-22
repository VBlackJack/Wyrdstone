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

//! Expedition waves that keep growing without ever asking for more than their moves can give.

use rand::rngs::StdRng;
use rand::SeedableRng;
use wyrdstone_core::{
    ExpeditionOath, ExpeditionRelic, ExpeditionRun, GameDataBundle, Language, LevelDef,
    LevelSession, Objective, PatronGod, SaveData,
};

const LAST_CHECKED_WAVE: u32 = 100;

fn data() -> GameDataBundle {
    GameDataBundle::load_bundled(Language::En).expect("bundled data must parse")
}

fn rune_target(level: &LevelDef) -> Option<u32> {
    level.objectives.iter().find_map(|o| match o {
        Objective::CollectRune { target, .. } => Some(*target),
        _ => None,
    })
}

fn wave(data: &GameDataBundle, run: &ExpeditionRun) -> LevelDef {
    run.generate_wave_level_v2(&data.balance.expedition, &mut StdRng::seed_from_u64(5))
}

#[test]
fn rune_targets_grow_but_never_outrun_the_moves_of_the_wave() {
    let data = data();
    let tuning = &data.balance.expedition;
    let budgets = [
        ExpeditionRun::new(),
        ExpeditionRun {
            active_oath: Some(ExpeditionOath::IronVow),
            ..ExpeditionRun::new()
        },
        ExpeditionRun {
            extra_moves: tuning.moves_cap,
            relics: vec![ExpeditionRelic::BifrostCompass],
            ..ExpeditionRun::new()
        },
    ];
    for mut run in budgets {
        let mut previous = 0;
        for w in 1..=LAST_CHECKED_WAVE {
            run.wave = w;
            let level = wave(&data, &run);
            let Some(target) = rune_target(&level) else {
                continue;
            };
            let most = level.max_moves * tuning.rune_target_per_move_max;
            let grown = tuning.rune_target_base + w * tuning.rune_target_per_wave;
            assert_eq!(target, grown.min(most), "wave {w}");
            assert!(target >= previous, "wave {w}");
            previous = target;
        }
    }
}

#[test]
fn a_run_saved_at_wave_40_keeps_its_state_and_stays_playable() {
    let data = data();
    let run = ExpeditionRun {
        wave: 41,
        extra_moves: 9,
        score_bonus_pct: 150,
        starting_boosters: 3,
        fury_headstart: 50,
        relics: vec![ExpeditionRelic::MimirScroll],
        ..ExpeditionRun::new()
    };
    let mut save = SaveData::new_game(&data.balance, Language::En);
    save.city.stats.best_expedition_wave = 40;
    save.active_expedition = Some(run.clone());

    let loaded = SaveData::from_json_validated(&save.to_json().expect("save")).expect("load");

    assert_eq!(loaded.city.stats.best_expedition_wave, 40);
    let loaded = loaded.active_expedition.expect("run");
    assert_eq!(
        (
            loaded.wave,
            loaded.extra_moves,
            loaded.score_bonus_pct,
            loaded.starting_boosters,
            loaded.fury_headstart,
            loaded.relics.clone(),
        ),
        (41, 9, 150, 3, 50, run.relics),
    );
    let level = wave(&data, &loaded);
    let target = rune_target(&level).expect("wave 41 collects runes");
    assert!(target <= level.max_moves * data.balance.expedition.rune_target_per_move_max);
    let session = LevelSession::start_expedition_wave_full(
        &loaded,
        &data.balance,
        &data.bosses,
        None,
        Default::default(),
        PatronGod::Thor,
        &mut StdRng::seed_from_u64(5),
    );
    assert!(session.board.has_valid_moves());
}
