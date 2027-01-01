use crate::model::{Coord, CoreError, HazardEvent, Level, Terrain, UnitKind};
use std::collections::BTreeSet;

const LEVEL_SOURCES: [(&str, &str); 10] = [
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
    (
        "06_spawn_block",
        include_str!("../levels/06_spawn_block.json"),
    ),
    (
        "07_web_and_smoke",
        include_str!("../levels/07_web_and_smoke.json"),
    ),
    (
        "08_fire_acid_chain",
        include_str!("../levels/08_fire_acid_chain.json"),
    ),
    (
        "09_three_mech_defense",
        include_str!("../levels/09_three_mech_defense.json"),
    ),
    (
        "10_swarm_siege",
        include_str!("../levels/10_swarm_siege.json"),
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
        "06_spawn_block",
        "07_web_and_smoke",
        "08_fire_acid_chain",
        "09_three_mech_defense",
        "10_swarm_siege",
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
        if self.mechs.is_empty() {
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
        } else {
            if self.mechs.len() < 2 || self.mechs.len() > 3 {
                return Err(invalid(format!(
                    "mechs must contain 2 to 3 entries, found {}",
                    self.mechs.len()
                )));
            }
            let mut seen_ids: BTreeSet<&str> = BTreeSet::new();
            let mut seen_positions: Vec<(Coord, &str)> = Vec::new();
            for (index, mech) in self.mechs.iter().enumerate() {
                if mech.id.trim().is_empty() {
                    return Err(invalid(format!("{index} mech id must not be empty")));
                }
                if !seen_ids.insert(mech.id.as_str()) {
                    return Err(invalid(format!("duplicate mech id {}", mech.id)));
                }
                if mech.kind == Some(UnitKind::Enemy) {
                    return Err(invalid(format!(
                        "mech {} kind must be a mech kind",
                        mech.id
                    )));
                }
                if !mech.pos.in_bounds() {
                    return Err(invalid(format!(
                        "mech {} position {} is out of bounds",
                        mech.id, mech.pos
                    )));
                }
                if terrain_at(mech.pos) != Some(Terrain::Plain) {
                    return Err(invalid(format!(
                        "mech {} position {} must be on plain terrain",
                        mech.id, mech.pos
                    )));
                }
                if mech.hp < 0 {
                    return Err(invalid(format!(
                        "mech {} hp must be at least 0, found {}",
                        mech.id, mech.hp
                    )));
                }
                if mech.move_range < 0 {
                    return Err(invalid(format!(
                        "mech {} move_range must be at least 0, found {}",
                        mech.id, mech.move_range
                    )));
                }
                if let Some((_, other)) = seen_positions.iter().find(|(pos, _)| *pos == mech.pos) {
                    return Err(invalid(format!(
                        "mech {} and {other} positions must differ, both are {}",
                        mech.id, mech.pos
                    )));
                }
                seen_positions.push((mech.pos, mech.id.as_str()));
            }
        }
        if self.enemies.is_empty() {
            return Err(invalid("at least one enemy is required".to_string()));
        }
        let effective_mechs = self.effective_mechs();
        let mech_ids: Vec<String> = effective_mechs.iter().map(|mech| mech.id.clone()).collect();
        let mut occupied: Vec<(Coord, String)> = effective_mechs
            .iter()
            .map(|mech| (mech.pos, mech.id.clone()))
            .collect();
        let mut ids: BTreeSet<&str> = BTreeSet::new();
        for (enemy_index, enemy) in self.enemies.iter().enumerate() {
            if enemy.id.trim().is_empty() {
                return Err(invalid(format!("enemy #{enemy_index} id must not be empty")));
            }
            if mech_ids.iter().any(|mech_id| *mech_id == enemy.id) {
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
            if enemy.intents.is_empty() {
                if enemy.enemy_kind.is_none() || enemy.base_damage < 1 || enemy.move_range < 0 {
                    return Err(invalid(format!(
                        "enemy {} must define {} intents or AI behavior (enemy_kind, base_damage >= 1, move_range >= 0)",
                        enemy.id, self.max_turns
                    )));
                }
            } else if enemy.intents.len() > self.max_turns as usize {
                return Err(invalid(format!(
                    "enemy {} must define at most {} intents, found {}",
                    enemy.id,
                    self.max_turns,
                    enemy.intents.len()
                )));
            } else if enemy.intents.len() < self.max_turns as usize
                && (enemy.enemy_kind.is_none() || enemy.base_damage < 1 || enemy.move_range < 0)
            {
                return Err(invalid(format!(
                    "enemy {} must define exactly {} intents or AI behavior (enemy_kind, base_damage >= 1, move_range >= 0)",
                    enemy.id, self.max_turns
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
        if let Some(zone) = &self.deploy_zone {
            if zone.is_empty() {
                return Err(invalid("deploy_zone must not be empty".to_string()));
            }
            if zone.len() < mech_ids.len() {
                return Err(invalid(format!(
                    "deploy_zone must contain at least {} positions, found {}",
                    mech_ids.len(),
                    zone.len()
                )));
            }
            let mut zone_seen: BTreeSet<Coord> = BTreeSet::new();
            for &pos in zone {
                if !pos.in_bounds() {
                    return Err(invalid(format!(
                        "deploy_zone position {pos} is out of bounds"
                    )));
                }
                if terrain_at(pos) != Some(Terrain::Plain) {
                    return Err(invalid(format!(
                        "deploy_zone position {pos} must be on plain terrain"
                    )));
                }
                if !zone_seen.insert(pos) {
                    return Err(invalid(format!(
                        "duplicate deploy_zone position {pos}"
                    )));
                }
                if let Some(enemy) = self.enemies.iter().find(|enemy| enemy.pos == pos) {
                    return Err(invalid(format!(
                        "deploy_zone position {pos} overlaps enemy {}",
                        enemy.id
                    )));
                }
            }
        }
        let mut known_ids: BTreeSet<String> = mech_ids.iter().cloned().collect();
        known_ids.extend(self.enemies.iter().map(|enemy| enemy.id.clone()));
        let mut spawn_slots: BTreeSet<(u32, Coord)> = BTreeSet::new();
        let mut spawn_ids: BTreeSet<String> = BTreeSet::new();
        for spawn in &self.spawn_schedule {
            let effective_id = spawn.effective_id();
            if !spawn.id.is_empty() && spawn.id.trim().is_empty() {
                return Err(invalid(format!(
                    "spawn {effective_id} id must not be empty"
                )));
            }
            if spawn.turn < 2 || spawn.turn > self.max_turns {
                return Err(invalid(format!(
                    "spawn {effective_id} turn {} must be between 2 and {}",
                    spawn.turn, self.max_turns
                )));
            }
            if !spawn.pos.in_bounds() {
                return Err(invalid(format!(
                    "spawn {effective_id} position {} is out of bounds",
                    spawn.pos
                )));
            }
            if !terrain_at(spawn.pos).map(Terrain::is_standable).unwrap_or(false) {
                return Err(invalid(format!(
                    "spawn {effective_id} position {} must be on standable terrain (plain, forest, or cracked)",
                    spawn.pos
                )));
            }
            if !spawn_slots.insert((spawn.turn, spawn.pos)) {
                return Err(invalid(format!(
                    "duplicate spawn position {} on turn {}",
                    spawn.pos, spawn.turn
                )));
            }
            if spawn.hp < 1 {
                return Err(invalid(format!(
                    "spawn {effective_id} hp must be at least 1, found {}",
                    spawn.hp
                )));
            }
            if spawn.base_damage < 1 {
                return Err(invalid(format!(
                    "spawn {effective_id} base_damage must be at least 1, found {}",
                    spawn.base_damage
                )));
            }
            if spawn.move_range < 0 {
                return Err(invalid(format!(
                    "spawn {effective_id} move_range must be at least 0, found {}",
                    spawn.move_range
                )));
            }
            if known_ids.contains(&effective_id) {
                return Err(invalid(format!(
                    "spawn id {effective_id} conflicts with an existing unit"
                )));
            }
            if !spawn_ids.insert(effective_id.clone()) {
                return Err(invalid(format!("duplicate spawn id {effective_id}")));
            }
        }
        let mut tile_status_positions: BTreeSet<Coord> = BTreeSet::new();
        for config in &self.tile_statuses {
            if !config.pos.in_bounds() {
                return Err(invalid(format!(
                    "tile statuses position {} is out of bounds",
                    config.pos
                )));
            }
            if !tile_status_positions.insert(config.pos) {
                return Err(invalid(format!(
                    "duplicate tile statuses position {}",
                    config.pos
                )));
            }
            if config.statuses.is_empty() {
                return Err(invalid(format!(
                    "tile statuses at {} must not be empty",
                    config.pos
                )));
            }
            if config
                .statuses
                .contains(&crate::model::TileStatus::Fire)
                && terrain_at(config.pos) == Some(Terrain::Water)
            {
                return Err(invalid(format!(
                    "tile statuses at {} cannot contain Fire on Water",
                    config.pos
                )));
            }
        }
        let mut building_hp_positions: BTreeSet<Coord> = BTreeSet::new();
        for config in &self.building_hp {
            if !config.pos.in_bounds() {
                return Err(invalid(format!(
                    "building_hp position {} is out of bounds",
                    config.pos
                )));
            }
            if terrain_at(config.pos) != Some(Terrain::Building) {
                return Err(invalid(format!(
                    "building_hp position {} must be on Building terrain",
                    config.pos
                )));
            }
            if config.hp < 1 {
                return Err(invalid(format!(
                    "building_hp at {} hp must be at least 1, found {}",
                    config.pos, config.hp
                )));
            }
            if !building_hp_positions.insert(config.pos) {
                return Err(invalid(format!(
                    "duplicate building_hp position {}",
                    config.pos
                )));
            }
        }
        for hazard in &self.hazards {
            let turn = hazard.turn();
            if turn < 1 || turn > self.max_turns {
                return Err(invalid(format!(
                    "hazard turn {turn} must be between 1 and {}",
                    self.max_turns
                )));
            }
            match hazard {
                HazardEvent::Airstrike {
                    targets,
                    damage,
                    lethal,
                    ..
                } => {
                    if targets.is_empty() {
                        return Err(invalid(
                            "Airstrike targets must not be empty".to_string()
                        ));
                    }
                    for target in targets {
                        if !target.in_bounds() {
                            return Err(invalid(format!(
                                "Airstrike target {target} is out of bounds"
                            )));
                        }
                    }
                    if *damage < 1 && !*lethal {
                        return Err(invalid(format!(
                            "Airstrike damage must be at least 1 or lethal must be true, found {damage}"
                        )));
                    }
                }
                HazardEvent::TidalWave { index, .. } => {
                    if *index >= 6 {
                        return Err(invalid(format!(
                            "TidalWave index {index} must be less than 6"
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

    fn ai_base_level() -> Value {
        let mut level = base_level();
        level["max_turns"] = json!(2);
        level["enemies"][0]["intents"] = json!([]);
        level["enemies"][0]["enemy_kind"] = json!("melee_bug");
        level["enemies"][0]["base_damage"] = json!(1);
        level["enemies"][0]["move_range"] = json!(1);
        level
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
        assert!(level.deploy_zone.is_none());
        assert!(level.spawn_schedule.is_empty());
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
    fn validate_ai_enemies_require_behavior_fields() {
        let mut level = base_level();
        level["enemies"][0]["intents"] = json!([]);
        expect_invalid(&level, "intents or AI behavior");
        let mut level = base_level();
        level["enemies"][0]["intents"] = json!([]);
        level["enemies"][0]["enemy_kind"] = json!("melee_bug");
        expect_invalid(&level, "intents or AI behavior");
        let mut level = base_level();
        level["enemies"][0]["intents"] = json!([]);
        level["enemies"][0]["enemy_kind"] = json!("melee_bug");
        level["enemies"][0]["base_damage"] = json!(1);
        level["enemies"][0]["move_range"] = json!(-1);
        expect_invalid(&level, "intents or AI behavior");
        let parsed = parse_level(&ai_base_level().to_string()).expect("AI enemy valid");
        assert!(parsed.enemies[0].intents.is_empty());
        assert_eq!(parsed.enemies[0].enemy_kind, Some(crate::model::EnemyKind::MeleeBug));
    }

    #[test]
    fn validate_allows_partial_intents_with_ai_behavior() {
        let mut level = base_level();
        level["max_turns"] = json!(2);
        level["enemies"][0]["enemy_kind"] = json!("melee_bug");
        level["enemies"][0]["base_damage"] = json!(1);
        level["enemies"][0]["move_range"] = json!(3);
        let parsed = parse_level(&level.to_string()).expect("partial intents with AI behavior valid");
        assert_eq!(parsed.enemies[0].intents.len(), 1);
        let mut too_many = base_level();
        too_many["enemies"][0]["intents"] = json!([
            {"order": 1, "kind": "melee", "damage": 1, "dir": "north"},
            {"order": 2, "kind": "melee", "damage": 1, "dir": "north"}
        ]);
        expect_invalid(&too_many, "must define at most 1 intents");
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
    fn validate_deploy_zone_rules() {
        let mut level = base_level();
        level["deploy_zone"] = json!([]);
        expect_invalid(&level, "deploy_zone must not be empty");
        let mut level = base_level();
        level["deploy_zone"] = json!([{"x": 1, "y": 1}]);
        expect_invalid(&level, "at least 2 positions");
        let mut level = base_level();
        level["deploy_zone"] = json!([{"x": 1, "y": 1}, {"x": 6, "y": 1}]);
        expect_invalid(&level, "out of bounds");
        let mut level = base_level();
        level["terrain"][1] = json!(".W....");
        level["deploy_zone"] = json!([{"x": 1, "y": 1}, {"x": 2, "y": 1}]);
        expect_invalid(&level, "must be on plain terrain");
        let mut level = base_level();
        level["deploy_zone"] = json!([{"x": 1, "y": 1}, {"x": 1, "y": 1}]);
        expect_invalid(&level, "duplicate deploy_zone position");
        let mut level = base_level();
        level["deploy_zone"] = json!([{"x": 1, "y": 1}, {"x": 2, "y": 2}]);
        expect_invalid(&level, "overlaps enemy bug_1");
        let mut level = base_level();
        level["deploy_zone"] = json!([
            {"x": 1, "y": 1},
            {"x": 2, "y": 1},
            {"x": 3, "y": 1}
        ]);
        let parsed = parse_level(&level.to_string()).expect("deploy zone valid");
        assert_eq!(parsed.deploy_zone.as_ref().map(Vec::len), Some(3));
    }

    #[test]
    fn validate_spawn_schedule_rules() {
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([{
            "turn": 2,
            "pos": {"x": 3, "y": 1}
        }]);
        let parsed = parse_level(&level.to_string()).expect("default spawn valid");
        assert_eq!(parsed.spawn_schedule.len(), 1);
        assert_eq!(parsed.spawn_schedule[0].effective_id(), "spawn_t2_3_1");
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([{"turn": 1, "pos": {"x": 3, "y": 1}}]);
        expect_invalid(&level, "turn 1 must be between 2 and 2");
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([{"turn": 3, "pos": {"x": 3, "y": 1}}]);
        expect_invalid(&level, "turn 3 must be between 2 and 2");
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 6, "y": 1}}]);
        expect_invalid(&level, "out of bounds");
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 3, "y": 1}}]);
        level["terrain"][1] = json!("...W..");
        expect_invalid(&level, "standable terrain");
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([
            {"turn": 2, "pos": {"x": 3, "y": 1}},
            {"turn": 2, "pos": {"x": 3, "y": 1}}
        ]);
        expect_invalid(&level, "duplicate spawn position");
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([
            {"turn": 2, "pos": {"x": 3, "y": 1}, "id": "dup"},
            {"turn": 2, "pos": {"x": 4, "y": 1}, "id": "dup"}
        ]);
        expect_invalid(&level, "duplicate spawn id dup");
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 3, "y": 1}, "id": "mech_a"}]);
        expect_invalid(&level, "conflicts with an existing unit");
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 3, "y": 1}, "id": "bug_1"}]);
        expect_invalid(&level, "conflicts with an existing unit");
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 3, "y": 1}, "id": " "}]);
        expect_invalid(&level, "id must not be empty");
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 3, "y": 1}, "hp": 0}]);
        expect_invalid(&level, "hp must be at least 1");
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 3, "y": 1}, "base_damage": 0}]);
        expect_invalid(&level, "base_damage must be at least 1");
        let mut level = ai_base_level();
        level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 3, "y": 1}, "move_range": -1}]);
        expect_invalid(&level, "move_range must be at least 0");
        let mut level = ai_base_level();
        level["terrain"][1] = json!("...F..");
        level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 3, "y": 1}}]);
        let forest = parse_level(&level.to_string()).expect("forest spawn valid");
        assert_eq!(forest.spawn_schedule.len(), 1);
        let mut level = ai_base_level();
        level["terrain"][1] = json!("...R..");
        level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 3, "y": 1}}]);
        let cracked = parse_level(&level.to_string()).expect("cracked spawn valid");
        assert_eq!(cracked.spawn_schedule.len(), 1);
    }

    #[test]
    fn validate_tile_statuses_rules() {
        let mut level = base_level();
        level["tile_statuses"] = json!([{
            "pos": {"x": 1, "y": 1},
            "statuses": ["Smoke", "smoke"]
        }]);
        let parsed = parse_level(&level.to_string()).expect("smoke tile valid");
        assert_eq!(parsed.tile_statuses.len(), 1);
        let mut level = base_level();
        level["tile_statuses"] = json!([{"pos": {"x": 1, "y": 1}, "statuses": []}]);
        expect_invalid(&level, "must not be empty");
        let mut level = base_level();
        level["tile_statuses"] = json!([
            {"pos": {"x": 1, "y": 1}, "statuses": ["Smoke"]},
            {"pos": {"x": 1, "y": 1}, "statuses": ["Acid"]}
        ]);
        expect_invalid(&level, "duplicate tile statuses position");
        let mut level = base_level();
        level["tile_statuses"] = json!([{"pos": {"x": -1, "y": 1}, "statuses": ["Smoke"]}]);
        expect_invalid(&level, "out of bounds");
        let mut level = base_level();
        level["terrain"][1] = json!(".W....");
        level["tile_statuses"] = json!([{"pos": {"x": 1, "y": 1}, "statuses": ["Fire"]}]);
        expect_invalid(&level, "cannot contain Fire on Water");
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
                "06_spawn_block",
                "07_web_and_smoke",
                "08_fire_acid_chain",
                "09_three_mech_defense",
                "10_swarm_siege",
            ]
        );
        let levels = builtin_levels().expect("builtin levels load");
        assert_eq!(levels.len(), 10);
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

    #[test]
    fn validate_custom_mechs_inference_defaults_and_optional_legacy_positions() {
        let mut level = base_level();
        level.as_object_mut().unwrap().remove("mech_a");
        level.as_object_mut().unwrap().remove("mech_b");
        level["mechs"] = json!([
            {"id": "puncher", "pos": {"x": 0, "y": 0}},
            {"id": "tank_c", "pos": {"x": 5, "y": 5}, "traits": ["Armor"]}
        ]);
        let parsed = parse_level(&level.to_string()).expect("two custom mechs valid");
        let effective = parsed.effective_mechs();
        assert_eq!(effective.len(), 2);
        assert_eq!(effective[0].effective_kind(), crate::model::UnitKind::MechA);
        assert_eq!(effective[0].effective_weapon(), crate::model::WeaponKind::Punch);
        assert_eq!((effective[0].effective_hp(), effective[0].effective_move_range()), (3, 3));
        assert_eq!(effective[1].effective_kind(), crate::model::UnitKind::MechC);
        assert_eq!(effective[1].effective_weapon(), crate::model::WeaponKind::Cannon);
        assert_eq!((effective[1].effective_hp(), effective[1].effective_move_range()), (3, 3));
        assert!(effective[1].traits.contains(&crate::model::UnitTrait::Armor));

        level["mechs"] = json!([
            {"id": "puncher", "pos": {"x": 0, "y": 0}, "weapon": "Laser"},
            {"id": "tank_c", "pos": {"x": 5, "y": 5}},
            {"id": "guard_b", "pos": {"x": 4, "y": 5}, "traits": ["Flying"]}
        ]);
        let parsed = parse_level(&level.to_string()).expect("three custom mechs valid");
        let effective = parsed.effective_mechs();
        assert_eq!(effective.len(), 3);
        assert_eq!(effective[0].effective_weapon(), crate::model::WeaponKind::Laser);
        assert_eq!(effective[2].effective_kind(), crate::model::UnitKind::MechB);
        assert_eq!(effective[2].effective_weapon(), crate::model::WeaponKind::Artillery);
        assert_eq!((effective[2].effective_hp(), effective[2].effective_move_range()), (2, 3));
        assert!(effective[2].traits.contains(&crate::model::UnitTrait::Flying));
    }

    #[test]
    fn validate_rejects_bad_custom_mechs() {
        let two = json!([
            {"id": "puncher", "pos": {"x": 0, "y": 0}},
            {"id": "tank_c", "pos": {"x": 5, "y": 5}}
        ]);
        let mut level = base_level();
        level["mechs"] = json!([{"id": "alone", "pos": {"x": 0, "y": 0}}]);
        expect_invalid(&level, "2 to 3 entries");
        let mut level = base_level();
        level["mechs"] = json!([
            {"id": "a", "pos": {"x": 0, "y": 0}},
            {"id": "b", "pos": {"x": 5, "y": 5}},
            {"id": "c", "pos": {"x": 4, "y": 5}},
            {"id": "d", "pos": {"x": 3, "y": 5}}
        ]);
        expect_invalid(&level, "2 to 3 entries");
        let mut level = base_level();
        level["mechs"] = json!([
            {"id": " ", "pos": {"x": 0, "y": 0}},
            {"id": "tank_c", "pos": {"x": 5, "y": 5}}
        ]);
        expect_invalid(&level, "id must not be empty");
        let mut level = base_level();
        level["mechs"] = json!([
            {"id": "dup", "pos": {"x": 0, "y": 0}},
            {"id": "dup", "pos": {"x": 5, "y": 5}}
        ]);
        expect_invalid(&level, "duplicate mech id dup");
        let mut level = base_level();
        level["mechs"] = json!([
            {"id": "puncher", "pos": {"x": 0, "y": 0}, "kind": "enemy"},
            {"id": "tank_c", "pos": {"x": 5, "y": 5}}
        ]);
        expect_invalid(&level, "kind must be a mech kind");
        let mut level = base_level();
        level["mechs"] = json!([
            {"id": "puncher", "pos": {"x": 6, "y": 0}},
            {"id": "tank_c", "pos": {"x": 5, "y": 5}}
        ]);
        expect_invalid(&level, "out of bounds");
        let mut level = base_level();
        level["terrain"][0] = json!("W.....");
        level["mechs"] = two.clone();
        expect_invalid(&level, "must be on plain terrain");
        let mut level = base_level();
        level["mechs"] = json!([
            {"id": "puncher", "pos": {"x": 0, "y": 0}},
            {"id": "tank_c", "pos": {"x": 0, "y": 0}}
        ]);
        expect_invalid(&level, "must differ");
        let mut level = base_level();
        level["mechs"] = json!([
            {"id": "bug_1", "pos": {"x": 0, "y": 0}},
            {"id": "tank_c", "pos": {"x": 5, "y": 5}}
        ]);
        expect_invalid(&level, "reserved for a mech");
        let mut level = base_level();
        level["mechs"] = json!([
            {"id": "puncher", "pos": {"x": 0, "y": 0}, "hp": -1},
            {"id": "tank_c", "pos": {"x": 5, "y": 5}}
        ]);
        expect_invalid(&level, "hp must be at least 0");
        let mut level = base_level();
        level["mechs"] = json!([
            {"id": "puncher", "pos": {"x": 0, "y": 0}, "move_range": -1},
            {"id": "tank_c", "pos": {"x": 5, "y": 5}}
        ]);
        expect_invalid(&level, "move_range must be at least 0");
    }

    #[test]
    fn validate_custom_mech_deploy_zone_and_spawn_conflicts() {
        let three = json!([
            {"id": "puncher", "pos": {"x": 0, "y": 0}},
            {"id": "tank_c", "pos": {"x": 5, "y": 5}},
            {"id": "guard_b", "pos": {"x": 4, "y": 5}}
        ]);
        let mut level = base_level();
        level["mechs"] = three.clone();
        level["deploy_zone"] = json!([{"x": 1, "y": 0}, {"x": 2, "y": 0}]);
        expect_invalid(&level, "at least 3 positions");
        let mut level = base_level();
        level["mechs"] = three;
        level["deploy_zone"] = json!([
            {"x": 1, "y": 0},
            {"x": 2, "y": 0},
            {"x": 3, "y": 0}
        ]);
        let parsed = parse_level(&level.to_string()).expect("three mech deploy zone valid");
        assert_eq!(parsed.deploy_zone.as_ref().map(Vec::len), Some(3));

        let mut level = ai_base_level();
        level["mechs"] = json!([
            {"id": "puncher", "pos": {"x": 0, "y": 0}},
            {"id": "tank_c", "pos": {"x": 5, "y": 5}}
        ]);
        level["spawn_schedule"] = json!([{
            "turn": 2,
            "pos": {"x": 3, "y": 1},
            "id": "puncher"
        }]);
        expect_invalid(&level, "conflicts with an existing unit");
    }

    #[test]
    fn validate_building_hp_rules() {
        let mut level = base_level();
        level["terrain"][1] = json!(".B....");
        level["building_hp"] = json!([{"pos": {"x": 1, "y": 1}, "hp": 3}]);
        let parsed = parse_level(&level.to_string()).expect("building hp config valid");
        assert_eq!(parsed.building_hp.len(), 1);
        assert_eq!(parsed.building_hp[0].hp, 3);

        let mut level = base_level();
        level["terrain"][1] = json!(".B....");
        level["building_hp"] = json!([{"pos": {"x": 6, "y": 1}, "hp": 1}]);
        expect_invalid(&level, "building_hp position (6,1) is out of bounds");
        let mut level = base_level();
        level["building_hp"] = json!([{"pos": {"x": 1, "y": 1}, "hp": 1}]);
        expect_invalid(&level, "must be on Building terrain");
        let mut level = base_level();
        level["terrain"][1] = json!(".B....");
        level["building_hp"] = json!([{"pos": {"x": 1, "y": 1}, "hp": 0}]);
        expect_invalid(&level, "hp must be at least 1");
        let mut level = base_level();
        level["terrain"][1] = json!(".B....");
        level["building_hp"] = json!([
            {"pos": {"x": 1, "y": 1}, "hp": 1},
            {"pos": {"x": 1, "y": 1}, "hp": 2}
        ]);
        expect_invalid(&level, "duplicate building_hp position (1,1)");
    }

    #[test]
    fn validate_hazards_rules() {
        let mut level = base_level();
        level["hazards"] = json!([
            {"kind": "airstrike", "turn": 1, "targets": [{"x": 1, "y": 1}]}
        ]);
        let parsed = parse_level(&level.to_string()).expect("airstrike valid");
        assert_eq!(parsed.hazards.len(), 1);
        match &parsed.hazards[0] {
            crate::model::HazardEvent::Airstrike {
                turn,
                targets,
                damage,
                lethal,
            } => {
                assert_eq!(*turn, 1);
                assert_eq!(targets.len(), 1);
                assert_eq!(*damage, 1);
                assert!(!*lethal);
            }
            other => panic!("unexpected hazard {other:?}"),
        }
        for hazard in [
            json!({"kind": "airstrike", "turn": 1, "targets": [{"x": 0, "y": 0}], "lethal": true}),
            json!({"kind": "tidal_wave", "turn": 1, "axis": "row", "index": 0}),
            json!({"kind": "tidal_wave", "turn": 1, "axis": "Column", "index": 5}),
        ] {
            let mut level = base_level();
            level["hazards"] = json!([hazard]);
            parse_level(&level.to_string()).expect("hazard variant valid");
        }

        for turn in [0, 2] {
            let mut level = base_level();
            level["hazards"] = json!([
                {"kind": "airstrike", "turn": turn, "targets": [{"x": 1, "y": 1}]}
            ]);
            expect_invalid(&level, "must be between 1 and 1");
        }
        let mut level = base_level();
        level["hazards"] = json!([
            {"kind": "airstrike", "turn": 1, "targets": []}
        ]);
        expect_invalid(&level, "targets must not be empty");
        let mut level = base_level();
        level["hazards"] = json!([
            {"kind": "airstrike", "turn": 1, "targets": [{"x": 6, "y": 1}]}
        ]);
        expect_invalid(&level, "is out of bounds");
        let mut level = base_level();
        level["hazards"] = json!([
            {"kind": "airstrike", "turn": 1, "targets": [{"x": 1, "y": 1}], "damage": 0}
        ]);
        expect_invalid(&level, "damage must be at least 1 or lethal must be true");
        let mut level = base_level();
        level["hazards"] = json!([
            {"kind": "tidal_wave", "turn": 1, "axis": "row", "index": 6}
        ]);
        expect_invalid(&level, "TidalWave index 6 must be less than 6");
    }
}
