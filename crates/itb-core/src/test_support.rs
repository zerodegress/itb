use crate::engine::{apply_act, apply_end, new_game};
use crate::levels::parse_level;
use crate::model::{ActRequest, Coord, CoreError, GameState, StepOutcome, Unit};
use serde_json::{json, Value};

pub(crate) fn intent(order: u32, kind: &str, damage: i32, dir: &str) -> Value {
    json!({"order": order, "kind": kind, "damage": damage, "dir": dir})
}

pub(crate) fn enemy(id: &str, hp: i32, pos: (i32, i32), intents: Value) -> Value {
    json!({
        "id": id,
        "hp": hp,
        "pos": {"x": pos.0, "y": pos.1},
        "intents": intents,
    })
}

pub(crate) fn empty_rows() -> [&'static str; 6] {
    ["......", "......", "......", "......", "......", "......"]
}

pub(crate) fn game_full(
    terrain: [&str; 6],
    mech_a: (i32, i32),
    mech_b: (i32, i32),
    enemies: Vec<Value>,
    max_turns: u32,
    grid_hp: i32,
) -> GameState {
    let json = json!({
        "id": "test_level",
        "name": "Test Level",
        "max_turns": max_turns,
        "grid_hp": grid_hp,
        "terrain": terrain,
        "mech_a": {"x": mech_a.0, "y": mech_a.1},
        "mech_b": {"x": mech_b.0, "y": mech_b.1},
        "enemies": enemies,
    })
    .to_string();
    let level = parse_level(&json).expect("test level should parse");
    new_game(&level).expect("test game should build")
}

pub(crate) fn game(
    terrain: [&str; 6],
    mech_a: (i32, i32),
    mech_b: (i32, i32),
    enemies: Vec<Value>,
) -> GameState {
    game_full(terrain, mech_a, mech_b, enemies, 1, 5)
}

pub(crate) fn find_unit<'a>(state: &'a GameState, id: &str) -> &'a Unit {
    state
        .units
        .iter()
        .find(|unit| unit.id == id)
        .expect("unit should exist")
}

pub(crate) fn find_unit_mut<'a>(state: &'a mut GameState, id: &str) -> &'a mut Unit {
    state
        .units
        .iter_mut()
        .find(|unit| unit.id == id)
        .expect("unit should exist")
}

pub(crate) fn has_unit(state: &GameState, id: &str) -> bool {
    state.units.iter().any(|unit| unit.id == id)
}

pub(crate) fn act(
    state: &GameState,
    unit_id: &str,
    move_to: Option<Coord>,
    attack: Option<Coord>,
) -> Result<StepOutcome, CoreError> {
    let request = ActRequest {
        unit_id: unit_id.to_string(),
        move_to,
        attack,
    };
    apply_act(state, &request)
}

pub(crate) fn act_ok(
    state: &GameState,
    unit_id: &str,
    move_to: Option<Coord>,
    attack: Option<Coord>,
) -> StepOutcome {
    act(state, unit_id, move_to, attack).expect("act should succeed")
}

pub(crate) fn end_ok(state: &GameState) -> StepOutcome {
    apply_end(state).expect("end should succeed")
}
