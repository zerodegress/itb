use crate::model::{Coord, CoreError, Level, Terrain};
use std::collections::BTreeSet;

const LEVEL_SOURCES: [(&str, &str); 5] = [
    (
        "01_water_kill",
        include_str!("../levels/01_water_kill.json"),
    ),
    (
        "02_friendly_fire",
        include_str!("../levels/02_friendly_fire.json"),
    ),
    (
        "03_artillery_split",
        include_str!("../levels/03_artillery_split.json"),
    ),
    (
        "04_body_block",
        include_str!("../levels/04_body_block.json"),
    ),
    (
        "05_chain_combo",
        include_str!("../levels/05_chain_combo.json"),
    ),
];

pub fn parse_level(json: &str) -> Result<Level, CoreError> {
    let level: Level =
        serde_json::from_str(json).map_err(|error| CoreError::Parse(error.to_string()))?;
    level.validate()?;
    Ok(level)
}

pub fn builtin_levels() -> Result<Vec<Level>, CoreError> {
    LEVEL_SOURCES
        .iter()
        .map(|(id, source)| parse_builtin_level(id, source))
        .collect()
}

fn parse_builtin_level(id: &str, source: &str) -> Result<Level, CoreError> {
    parse_level(source).map_err(|error| match error {
        CoreError::Parse(message) => {
            CoreError::Parse(format!("builtin level {id}: {message}"))
        }
        CoreError::InvalidLevel(message) => {
            CoreError::InvalidLevel(format!("builtin level {id}: {message}"))
        }
        other => other,
    })
}

pub fn builtin_level(id: &str) -> Result<Option<Level>, CoreError> {
    match LEVEL_SOURCES.iter().find(|(level_id, _)| *level_id == id) {
        Some((level_id, source)) => parse_builtin_level(level_id, source).map(Some),
        None => Ok(None),
    }
}

pub fn builtin_level_ids() -> &'static [&'static str] {
    &[
        "01_water_kill",
        "02_friendly_fire",
        "03_artillery_split",
        "04_body_block",
        "05_chain_combo",
    ]
}

impl Level {
    pub fn validate(&self) -> Result<(), CoreError> {
        let invalid = |message: String| {
            CoreError::InvalidLevel(format!("level {}: {message}", self.id))
        };
        if self.id.trim().is_empty() {
            return Err(invalid("id must not be empty".to_string()));
        }
        if self.max_turns < 1 {
            return Err(invalid("max_turns must be at least 1".to_string()));
        }
        if self.grid_hp < 1 {
            return Err(invalid("grid_hp must be at least 1".to_string()));
        }
        if self.terrain.len() != 6 {
            return Err(invalid(format!(
                "terrain must contain exactly 6 rows, found {}",
                self.terrain.len()
            )));
        }
        let mut grid = [[Terrain::Plain; 6]; 6];
        for (y, row) in self.terrain.iter().enumerate() {
            let chars: Vec<char> = row.chars().collect();
            if chars.len() != 6 {
                return Err(invalid(format!(
                    "terrain row {y} must contain exactly 6 tiles, found {}",
                    chars.len()
                )));
            }
            for (x, ch) in chars.into_iter().enumerate() {
                let Some(tile) = Terrain::from_char(ch) else {
                    return Err(invalid(format!(
                        "terrain row {y} has invalid tile {ch} at column {x}"
                    )));
                };
                grid[x][y] = tile;
            }
        }
        let terrain_at = |pos: Coord| -> Option<Terrain> {
            if !pos.in_bounds() {
                return None;
            }
            grid.get(pos.x as usize)
                .and_then(|column| column.get(pos.y as usize))
                .copied()
        };
        for (label, pos) in [("mech_a", self.mech_a), ("mech_b", self.mech_b)] {
            if !pos.in_bounds() {
                return Err(invalid(format!("{label} position {pos} is out of bounds")));
            }
            if terrain_at(pos) != Some(Terrain::Plain) {
                return Err(invalid(format!(
                    "{label} position {pos} must be on plain terrain"
                )));
            }
        }
        if self.mech_a == self.mech_b {
            return Err(invalid(format!(
                "mech_a and mech_b positions must differ, both are {}",
                self.mech_a
            )));
        }
        if self.enemies.is_empty() {
            return Err(invalid("at least one enemy is required".to_string()));
        }
        let mut occupied: Vec<(Coord, String)> = vec![
            (self.mech_a, "mech_a".to_string()),
            (self.mech_b, "mech_b".to_string()),
        ];
        let mut ids: BTreeSet<&str> = BTreeSet::new();
        for (enemy_index, enemy) in self.enemies.iter().enumerate() {
            if enemy.id.trim().is_empty() {
                return Err(invalid(format!("enemy #{enemy_index} id must not be empty")));
            }
            if enemy.id == "mech_a" || enemy.id == "mech_b" {
                return Err(invalid(format!(
                    "enemy id {} is reserved for a mech",
                    enemy.id
                )));
            }
            if !ids.insert(enemy.id.as_str()) {
                return Err(invalid(format!("duplicate enemy id {}", enemy.id)));
            }
            if enemy.hp < 1 {
                return Err(invalid(format!(
                    "enemy {} hp must be at least 1, found {}",
                    enemy.id, enemy.hp
                )));
            }
            if !enemy.pos.in_bounds() {
                return Err(invalid(format!(
                    "enemy {} position {} is out of bounds",
                    enemy.id, enemy.pos
                )));
            }
            if terrain_at(enemy.pos) != Some(Terrain::Plain) {
                return Err(invalid(format!(
                    "enemy {} position {} must be on plain terrain",
                    enemy.id, enemy.pos
                )));
            }
            if let Some((_, other)) = occupied.iter().find(|(pos, _)| *pos == enemy.pos) {
                return Err(invalid(format!(
                    "enemy {} position {} is already occupied by {}",
                    enemy.id, enemy.pos, other
                )));
            }
            occupied.push((enemy.pos, enemy.id.clone()));
            if enemy.intents.len() != self.max_turns as usize {
                return Err(invalid(format!(
                    "enemy {} must define exactly {} intents, found {}",
                    enemy.id,
                    self.max_turns,
                    enemy.intents.len()
                )));
            }
        }
        let max_turns = usize::try_from(self.max_turns)
            .map_err(|_| invalid("max_turns is too large".to_string()))?;
        let mut orders_per_turn: Vec<BTreeSet<u32>> =
            (0..max_turns).map(|_| BTreeSet::new()).collect();
        for enemy in &self.enemies {
            for (turn_index, intent) in enemy.intents.iter().enumerate() {
                if intent.order < 1 {
                    return Err(invalid(format!(
                        "enemy {} intent for turn {} has order {}, must be at least 1",
                        enemy.id,
                        turn_index + 1,
                        intent.order
                    )));
                }
                if intent.damage < 1 {
                    return Err(invalid(format!(
                        "enemy {} intent for turn {} has damage {}, must be at least 1",
                        enemy.id,
                        turn_index + 1,
                        intent.damage
                    )));
                }
                if let Some(slot) = orders_per_turn.get_mut(turn_index) {
                    if !slot.insert(intent.order) {
                        return Err(invalid(format!(
                            "duplicate intent order {} on turn {} (enemy {})",
                            intent.order,
                            turn_index + 1,
                            enemy.id
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::{builtin_level, builtin_level_ids, builtin_levels, parse_level};
    use crate::model::{Coord, CoreError};
    use serde_json::{json, Value};

    fn base_level() -> Value {
        json!({
            "id": "test",
            "name": "Test",
            "max_turns": 1,
            "grid_hp": 3,
            "terrain": ["......", "......", "......", "......", "......", "......"],
            "mech_a": {"x": 0, "y": 0},
            "mech_b": {"x": 5, "y": 5},
            "enemies": [{
                "id": "bug_1",
                "hp": 2,
                "pos": {"x": 2, "y": 2},
                "intents": [{"order": 1, "kind": "melee", "damage": 1, "dir": "north"}]
            }]
        })
    }

    fn expect_invalid(level: &Value, needle: &str) {
        match parse_level(&level.to_string()) {
            Err(CoreError::InvalidLevel(message)) => {
                assert!(
                    message.contains(needle),
                    "message {message} should contain {needle}"
                );
            }
            other => panic!("expected invalid level containing {needle}, got {other:?}"),
        }
    }

    #[test]
    fn parse_level_accepts_valid_json() {
        let level = parse_level(&base_level().to_string()).expect("valid level parses");
        assert_eq!(level.id, "test");
        assert_eq!(level.name, "Test");
        assert_eq!(level.max_turns, 1);
        assert_eq!(level.grid_hp, 3);
        assert_eq!(level.terrain.len(), 6);
        assert_eq!(level.mech_a, Coord::new(0, 0));
        assert_eq!(level.mech_b, Coord::new(5, 5));
        assert_eq!(level.enemies.len(), 1);
        assert_eq!(level.enemies[0].id, "bug_1");
        assert_eq!(level.enemies[0].hp, 2);
        assert_eq!(level.enemies[0].intents.len(), 1);
        assert_eq!(level.enemies[0].intents[0].order, 1);
    }

    #[test]
    fn parse_level_reports_json_errors() {
        assert!(matches!(parse_level("{"), Err(CoreError::Parse(_))));
        assert!(matches!(parse_level("{}"), Err(CoreError::Parse(_))));
        let mut bad_kind = base_level();
        bad_kind["enemies"][0]["intents"][0]["kind"] = json!("laser");
        assert!(matches!(
            parse_level(&bad_kind.to_string()),
            Err(CoreError::Parse(_))
        ));
        let mut bad_dir = base_level();
        bad_dir["enemies"][0]["intents"][0]["dir"] = json!("up");
        assert!(matches!(
            parse_level(&bad_dir.to_string()),
            Err(CoreError::Parse(_))
        ));
    }

    #[test]
    fn validate_rejects_bad_metadata_and_terrain() {
        let mut level = base_level();
        level["id"] = json!("");
        expect_invalid(&level, "id must not be empty");
        let mut level = base_level();
        level["max_turns"] = json!(0);
        expect_invalid(&level, "max_turns must be at least 1");
        let mut level = base_level();
        level["grid_hp"] = json!(0);
        expect_invalid(&level, "grid_hp must be at least 1");
        let mut level = base_level();
        level["terrain"] = json!(["......", "......", "......", "......", "......"]);
        expect_invalid(&level, "exactly 6 rows");
        let mut level = base_level();
        level["terrain"][2] = json!(".....");
        expect_invalid(&level, "terrain row 2 must contain exactly 6 tiles");
        let mut level = base_level();
        level["terrain"][1] = json!("...X..");
        expect_invalid(&level, "invalid tile X at column 3");
    }

    #[test]
    fn validate_rejects_bad_mech_positions() {
        let mut level = base_level();
        level["mech_a"] = json!({"x": 6, "y": 0});
        expect_invalid(&level, "mech_a position (6,0) is out of bounds");
        let mut level = base_level();
        level["mech_b"] = json!({"x": 0, "y": -1});
        expect_invalid(&level, "mech_b position (0,-1) is out of bounds");
        let mut level = base_level();
        level["mech_b"] = json!({"x": 0, "y": 0});
        expect_invalid(&level, "must differ");
        let mut level = base_level();
        level["terrain"][0] = json!("B.....");
        expect_invalid(&level, "mech_a position (0,0) must be on plain terrain");
        let mut level = base_level();
        level["terrain"][5] = json!(".....M");
        expect_invalid(&level, "mech_b position (5,5) must be on plain terrain");
    }

    #[test]
    fn validate_rejects_bad_enemies() {
        let mut level = base_level();
        level["enemies"] = json!([]);
        expect_invalid(&level, "at least one enemy is required");
        let mut level = base_level();
        level["enemies"][0]["id"] = json!("");
        expect_invalid(&level, "id must not be empty");
        let mut level = base_level();
        level["enemies"][0]["id"] = json!("mech_a");
        expect_invalid(&level, "reserved for a mech");
        let mut level = base_level();
        let mut second = level["enemies"][0].clone();
        second["pos"] = json!({"x": 3, "y": 3});
        second["intents"][0]["order"] = json!(2);
        level["enemies"]
            .as_array_mut()
            .expect("enemies array")
            .push(second);
        expect_invalid(&level, "duplicate enemy id bug_1");
        let mut level = base_level();
        level["enemies"][0]["hp"] = json!(0);
        expect_invalid(&level, "hp must be at least 1");
        let mut level = base_level();
        level["enemies"][0]["pos"] = json!({"x": -1, "y": 0});
        expect_invalid(&level, "position (-1,0) is out of bounds");
        let mut level = base_level();
        level["terrain"][2] = json!("..W...");
        expect_invalid(&level, "position (2,2) must be on plain terrain");
        let mut level = base_level();
        level["enemies"][0]["pos"] = json!({"x": 0, "y": 0});
        expect_invalid(&level, "already occupied by mech_a");
        let mut level = base_level();
        level["enemies"][0]["pos"] = json!({"x": 5, "y": 5});
        expect_invalid(&level, "already occupied by mech_b");
        let mut level = base_level();
        let mut second = level["enemies"][0].clone();
        second["id"] = json!("bug_2");
        second["intents"][0]["order"] = json!(2);
        level["enemies"]
            .as_array_mut()
            .expect("enemies array")
            .push(second);
        expect_invalid(&level, "position (2,2) is already occupied by bug_1");
    }

    #[test]
    fn validate_rejects_bad_intents() {
        let mut level = base_level();
        level["max_turns"] = json!(2);
        expect_invalid(&level, "must define exactly 2 intents");
        let mut level = base_level();
        level["enemies"][0]["intents"][0]["order"] = json!(0);
        expect_invalid(&level, "order 0, must be at least 1");
        let mut level = base_level();
        level["enemies"][0]["intents"][0]["damage"] = json!(0);
        expect_invalid(&level, "damage 0, must be at least 1");
        let mut level = base_level();
        let mut second = level["enemies"][0].clone();
        second["id"] = json!("bug_2");
        second["pos"] = json!({"x": 3, "y": 3});
        level["enemies"]
            .as_array_mut()
            .expect("enemies array")
            .push(second);
        expect_invalid(&level, "duplicate intent order 1 on turn 1");
    }

    #[test]
    fn validate_allows_orders_to_change_between_turns() {
        let level = json!({
            "id": "test",
            "name": "Test",
            "max_turns": 2,
            "grid_hp": 3,
            "terrain": ["......", "......", "......", "......", "......", "......"],
            "mech_a": {"x": 0, "y": 0},
            "mech_b": {"x": 5, "y": 5},
            "enemies": [
                {
                    "id": "bug_1",
                    "hp": 2,
                    "pos": {"x": 2, "y": 2},
                    "intents": [
                        {"order": 1, "kind": "melee", "damage": 1, "dir": "north"},
                        {"order": 2, "kind": "melee", "damage": 1, "dir": "north"}
                    ]
                },
                {
                    "id": "bug_2",
                    "hp": 2,
                    "pos": {"x": 3, "y": 3},
                    "intents": [
                        {"order": 2, "kind": "projectile", "damage": 1, "dir": "south"},
                        {"order": 1, "kind": "projectile", "damage": 1, "dir": "south"}
                    ]
                }
            ]
        });
        let parsed =
            parse_level(&level.to_string()).expect("orders may swap between turns");
        assert_eq!(parsed.enemies.len(), 2);
        assert_eq!(parsed.max_turns, 2);
    }

    #[test]
    fn builtin_levels_load_in_order_and_validate() {
        assert_eq!(
            builtin_level_ids(),
            &[
                "01_water_kill",
                "02_friendly_fire",
                "03_artillery_split",
                "04_body_block",
                "05_chain_combo",
            ]
        );
        let levels = builtin_levels().expect("builtin levels load");
        assert_eq!(levels.len(), 5);
        for (level, id) in levels.iter().zip(builtin_level_ids().iter()) {
            assert_eq!(level.id.as_str(), *id);
            let single = builtin_level(id)
                .expect("lookup succeeds")
                .expect("level present");
            assert_eq!(&single, level);
        }
        assert!(builtin_level("99_missing")
            .expect("lookup succeeds")
            .is_none());
    }
}
