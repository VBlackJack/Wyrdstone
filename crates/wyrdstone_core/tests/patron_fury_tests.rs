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

//! Freya's Divine Fury: how many runes it takes and which ones.

use rand::rngs::StdRng;
use rand::SeedableRng;
use wyrdstone_core::{
    Board, Cell, CellPos, GameDataBundle, Language, LevelSession, Objective, PatronGod, RuneType,
    SessionTuning, FURY_CHARGE_MAX,
};

const COLS: usize = 6;
const ROWS: usize = 4;

/// A board of fire runes, the most frequent colour, with a few stone runes in the last row.
fn fire_cells() -> Vec<Cell> {
    (0..COLS * ROWS)
        .map(|i| {
            Cell::playable(if i / COLS == ROWS - 1 {
                RuneType::Stone
            } else {
                RuneType::Fire
            })
        })
        .collect()
}

fn index(pos: CellPos) -> usize {
    pos.row * COLS + pos.col
}

fn cast(cells: Vec<Cell>, max: usize) -> Vec<CellPos> {
    let data = GameDataBundle::load_bundled(Language::En).expect("bundled data must load");
    let level = data
        .level_by_id("great_hall_1")
        .expect("first level")
        .clone();
    let mut rng = StdRng::seed_from_u64(3);
    let mut session = LevelSession::start_full(
        level,
        None,
        Default::default(),
        PatronGod::Freya,
        None,
        &mut rng,
    );
    session.board = Board::from_cells(COLS, ROWS, RuneType::ALL.len(), cells);
    session.objectives[0].objective = Objective::DropRelics { target: 1 };
    session.fury = FURY_CHARGE_MAX;
    let tuning = SessionTuning {
        freya_fury_max_runes: max,
        ..SessionTuning::default()
    };
    let (clear, _) = session.trigger_patron_fury_detailed_with(&tuning, &mut rng);
    clear.expect("freya clears runes").cells
}

#[test]
fn freya_takes_at_most_the_tuned_number_of_runes_of_the_main_colour() {
    let cells = cast(fire_cells(), 5);
    assert_eq!(cells.len(), 5);
    assert!(cells.iter().all(|p| p.row < ROWS - 1));
    assert_eq!(cells, cast(fire_cells(), 5), "the spread is deterministic");
    assert!(cells.iter().any(|p| p.row == 0) && cells.iter().any(|p| p.row == ROWS - 2));
    assert_eq!(cast(fire_cells(), COLS * ROWS).len(), COLS * (ROWS - 1));
}

#[test]
fn freya_takes_iced_runes_then_those_holding_a_relic_up() {
    let iced = [CellPos::new(1, 0), CellPos::new(4, 2)];
    let relic = CellPos::new(3, 0);
    let mut board = fire_cells();
    for pos in iced {
        board[index(pos)].ice_layers = 1;
    }
    board[index(relic)].relic = true;
    board[index(relic)].rune = None;

    let cells = cast(board, 4);

    assert!(iced.iter().all(|p| cells.contains(p)), "{cells:?}");
    let below = cells.iter().filter(|p| p.col == relic.col).count();
    assert_eq!(below, 2, "{cells:?}");
}
