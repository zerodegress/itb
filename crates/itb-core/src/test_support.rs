use crate::engine::{
    apply_act, apply_deploy, apply_deploy_with_opening, apply_end, apply_undo_move, new_game,
};
use crate::levels::parse_level;
use crate::model::{ActRequest, Coord, CoreError, DeployOutcome, GameState, StepOutcome, Unit};
use serde_json::{json, Value};
use std::collections::BTreeMap;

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

pub(crate) fn ai_enemy(
    id: &str,
    hp: i32,
    pos: (i32, i32),
    kind: &str,
    base_damage: i32,
    move_range: i32,
) -> Value {
    json!({
        "id": id,
        "hp": hp,
        "pos": {"x": pos.0, "y": pos.1},
        "enemy_kind": kind,
        "base_damage": base_damage,
        "move_range": move_range,
    })
}

pub(crate) fn empty_rows() -> [&'static str; 6] {
    ["......", "......", "......", "......", "......", "......"]
}

pub(crate) fn level_value(
    terrain: [&str; 6],
    mech_a: (i32, i32),
    mech_b: (i32, i32),
    enemies: Vec<Value>,
    max_turns: u32,
    grid_hp: i32,
) -> Value {
    json!({
        "id": "test_level",
        "name": "Test Level",
        "max_turns": max_turns,
        "grid_hp": grid_hp,
        "terrain": terrain,
        "mech_a": {"x": mech_a.0, "y": mech_a.1},
        "mech_b": {"x": mech_b.0, "y": mech_b.1},
        "enemies": enemies,
    })
}

pub(crate) fn game_from_level(level: Value) -> GameState {
    let level = parse_level(&level.to_string()).expect("test level should parse");
    new_game(&level).expect("test game should build")
}

pub(crate) fn game_full(
    terrain: [&str; 6],
    mech_a: (i32, i32),
    mech_b: (i32, i32),
    enemies: Vec<Value>,
    max_turns: u32,
    grid_hp: i32,
) -> GameState {
    game_from_level(level_value(
        terrain, mech_a, mech_b, enemies, max_turns, grid_hp,
    ))
}

pub(crate) fn game(
    terrain: [&str; 6],
    mech_a: (i32, i32),
    mech_b: (i32, i32),
    enemies: Vec<Value>,
) -> GameState {
    game_full(terrain, mech_a, mech_b, enemies, 1, 5)
}

pub(crate) fn custom_game_full(
    terrain: [&str; 6],
    mechs: Vec<Value>,
    enemies: Vec<Value>,
    max_turns: u32,
    grid_hp: i32,
) -> GameState {
    let level = json!({
        "id": "test_level",
        "name": "Test Level",
        "max_turns": max_turns,
        "grid_hp": grid_hp,
        "terrain": terrain,
        "mechs": mechs,
        "enemies": enemies,
    });
    game_from_level(level)
}

pub(crate) fn custom_game(
    terrain: [&str; 6],
    mechs: Vec<Value>,
    enemies: Vec<Value>,
) -> GameState {
    custom_game_full(terrain, mechs, enemies, 1, 5)
}

pub(crate) fn mech_json(id: &str, pos: (i32, i32), weapon: &str) -> Value {
    json!({
        "id": id,
        "pos": {"x": pos.0, "y": pos.1},
        "weapon": weapon,
    })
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

pub(crate) fn act_full(
    state: &GameState,
    unit_id: &str,
    move_to: Option<Coord>,
    attack: Option<Coord>,
    repair: bool,
) -> Result<StepOutcome, CoreError> {
    let request = ActRequest {
        unit_id: unit_id.to_string(),
        move_to,
        attack,
        repair,
    };
    apply_act(state, &request)
}

pub(crate) fn act(
    state: &GameState,
    unit_id: &str,
    move_to: Option<Coord>,
    attack: Option<Coord>,
) -> Result<StepOutcome, CoreError> {
    act_full(state, unit_id, move_to, attack, false)
}

pub(crate) fn act_ok(
    state: &GameState,
    unit_id: &str,
    move_to: Option<Coord>,
    attack: Option<Coord>,
) -> StepOutcome {
    act(state, unit_id, move_to, attack).expect("act should succeed")
}

pub(crate) fn placement_map(placements: &[(&str, (i32, i32))]) -> BTreeMap<String, Coord> {
    placements
        .iter()
        .map(|(id, (x, y))| (id.to_string(), Coord::new(*x, *y)))
        .collect()
}

pub(crate) fn deploy(
    state: &GameState,
    placements: &[(&str, (i32, i32))],
) -> Result<StepOutcome, CoreError> {
    apply_deploy(state, &placement_map(placements))
}

pub(crate) fn deploy_ok(
    state: &GameState,
    placements: &[(&str, (i32, i32))],
) -> StepOutcome {
    deploy(state, placements).expect("deploy should succeed")
}

pub(crate) fn deploy_with_opening(
    state: &GameState,
    placements: &[(&str, (i32, i32))],
) -> Result<DeployOutcome, CoreError> {
    apply_deploy_with_opening(state, &placement_map(placements))
}

pub(crate) fn deploy_with_opening_ok(
    state: &GameState,
    placements: &[(&str, (i32, i32))],
) -> DeployOutcome {
    deploy_with_opening(state, placements).expect("deploy should succeed")
}

pub(crate) fn undo(state: &GameState, unit_id: &str) -> Result<StepOutcome, CoreError> {
    apply_undo_move(state, unit_id)
}

pub(crate) fn end_ok(state: &GameState) -> StepOutcome {
    apply_end(state).expect("end should succeed")
}
