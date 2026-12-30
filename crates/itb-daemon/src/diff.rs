use itb_core::{
    building_threat_count, building_threat_ids, Coord, EnemyKind, GameState, Side, Terrain,
    TileStatus, UnitKind, UnitStatus, BOARD_SIZE,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diff {
    pub grid_hp_before: i32,
    pub grid_hp_after: i32,
    pub damage: Vec<DamageEntry>,
    pub displacements: Vec<DisplacementEntry>,
    pub deaths: Vec<DeathEntry>,
    pub threat_building_before: u32,
    pub threat_building_after: u32,
    pub threat_ids_before: Vec<String>,
    pub threat_ids_after: Vec<String>,
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terrain_changes: Vec<TerrainChange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unit_status_changes: Vec<UnitStatusChange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tile_status_changes: Vec<TileStatusChange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spawned_units: Vec<SpawnedUnitEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageEntry {
    pub unit_id: String,
    pub side: Side,
    pub hp_before: i32,
    pub hp_after: i32,
    pub damage: i32,
    pub killed: bool,
    pub from: Coord,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<Coord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplacementEntry {
    pub unit_id: String,
    pub side: Side,
    pub from: Coord,
    pub to: Coord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeathEntry {
    pub unit_id: String,
    pub side: Side,
    pub pos: Coord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerrainChange {
    pub pos: Coord,
    pub before: Terrain,
    pub after: Terrain,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitStatusChange {
    pub unit_id: String,
    pub before: Vec<UnitStatus>,
    pub after: Vec<UnitStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TileStatusChange {
    pub pos: Coord,
    pub before: Vec<TileStatus>,
    pub after: Vec<TileStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpawnedUnitEntry {
    pub unit_id: String,
    pub side: Side,
    pub pos: Coord,
    pub kind: UnitKind,
    pub enemy_kind: Option<EnemyKind>,
}

pub fn compute_diff(before: &GameState, after: &GameState, new_tags: &[String]) -> Diff {
    let mut damage = Vec::new();
    for unit in &before.units {
        match after.units.iter().find(|candidate| candidate.id == unit.id) {
            Some(survivor) => {
                if survivor.hp < unit.hp {
                    damage.push(DamageEntry {
                        unit_id: unit.id.clone(),
                        side: unit.side,
                        hp_before: unit.hp,
                        hp_after: survivor.hp,
                        damage: unit.hp - survivor.hp,
                        killed: false,
                        from: unit.pos,
                        to: Some(survivor.pos),
                    });
                }
            }
            None => {
                damage.push(DamageEntry {
                    unit_id: unit.id.clone(),
                    side: unit.side,
                    hp_before: unit.hp,
                    hp_after: 0,
                    damage: unit.hp,
                    killed: true,
                    from: unit.pos,
                    to: None,
                });
            }
        }
    }
    let mut displacements = Vec::new();
    for unit in &before.units {
        if let Some(survivor) = after.units.iter().find(|candidate| candidate.id == unit.id) {
            if survivor.pos != unit.pos {
                displacements.push(DisplacementEntry {
                    unit_id: unit.id.clone(),
                    side: unit.side,
                    from: unit.pos,
                    to: survivor.pos,
                });
            }
        }
    }
    displacements.sort_by(|left, right| left.unit_id.cmp(&right.unit_id));
    let mut deaths = Vec::new();
    for unit in &before.units {
        if !after.units.iter().any(|candidate| candidate.id == unit.id) {
            deaths.push(DeathEntry {
                unit_id: unit.id.clone(),
                side: unit.side,
                pos: unit.pos,
            });
        }
    }
    deaths.sort_by(|left, right| left.unit_id.cmp(&right.unit_id));
    let mut terrain_changes = Vec::new();
    for y in 0..BOARD_SIZE {
        for x in 0..BOARD_SIZE {
            let before_tile = before.terrain[x as usize][y as usize];
            let after_tile = after.terrain[x as usize][y as usize];
            if before_tile != after_tile {
                terrain_changes.push(TerrainChange {
                    pos: Coord::new(x as i32, y as i32),
                    before: before_tile,
                    after: after_tile,
                });
            }
        }
    }
    let mut unit_status_changes = Vec::new();
    for unit in &before.units {
        let Some(survivor) = after
            .units
            .iter()
            .find(|candidate| candidate.id == unit.id)
        else {
            continue;
        };
        if unit.statuses != survivor.statuses {
            unit_status_changes.push(UnitStatusChange {
                unit_id: unit.id.clone(),
                before: unit.statuses.iter().copied().collect(),
                after: survivor.statuses.iter().copied().collect(),
            });
        }
    }
    unit_status_changes.sort_by(|left, right| left.unit_id.cmp(&right.unit_id));
    let mut tile_positions: Vec<Coord> = before
        .tile_statuses
        .keys()
        .chain(after.tile_statuses.keys())
        .copied()
        .collect();
    tile_positions.sort_by(|left, right| left.y.cmp(&right.y).then(left.x.cmp(&right.x)));
    tile_positions.dedup();
    let mut tile_status_changes = Vec::new();
    for pos in tile_positions {
        let before_statuses: Vec<TileStatus> = before
            .tile_statuses
            .get(&pos)
            .map(|statuses| statuses.iter().copied().collect())
            .unwrap_or_default();
        let after_statuses: Vec<TileStatus> = after
            .tile_statuses
            .get(&pos)
            .map(|statuses| statuses.iter().copied().collect())
            .unwrap_or_default();
        if before_statuses != after_statuses {
            tile_status_changes.push(TileStatusChange {
                pos,
                before: before_statuses,
                after: after_statuses,
            });
        }
    }
    let mut spawned_units = Vec::new();
    for unit in &after.units {
        if before
            .units
            .iter()
            .any(|candidate| candidate.id == unit.id)
        {
            continue;
        }
        spawned_units.push(SpawnedUnitEntry {
            unit_id: unit.id.clone(),
            side: unit.side,
            pos: unit.pos,
            kind: unit.kind,
            enemy_kind: unit.enemy_kind,
        });
    }
    spawned_units.sort_by(|left, right| left.unit_id.cmp(&right.unit_id));
    Diff {
        grid_hp_before: before.grid_hp,
        grid_hp_after: after.grid_hp,
        damage,
        displacements,
        deaths,
        threat_building_before: building_threat_count(before),
        threat_building_after: building_threat_count(after),
        threat_ids_before: building_threat_ids(before),
        threat_ids_after: building_threat_ids(after),
        tags: new_tags.to_vec(),
        terrain_changes,
        unit_status_changes,
        tile_status_changes,
        spawned_units,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use itb_core::{apply_act, builtin_level, new_game, ActRequest, Tag};
    use std::collections::BTreeSet;

    fn initial_state() -> GameState {
        let level = builtin_level("01_water_kill")
            .expect("level loads")
            .expect("level exists");
        new_game(&level).expect("state builds")
    }

    #[test]
    fn water_kill_diff_reports_damage_death_and_displacement() {
        let before = initial_state();
        let request = ActRequest {
            unit_id: "mech_a".to_string(),
            move_to: Some(Coord::new(2, 1)),
            attack: Some(Coord::new(2, 2)),
            repair: false,
        };
        let outcome = apply_act(&before, &request).expect("act succeeds");
        let tags = vec![Tag::WaterKill.as_str().to_string()];
        let diff = compute_diff(&before, &outcome.state, &tags);
        assert_eq!(diff.grid_hp_before, 3);
        assert_eq!(diff.grid_hp_after, 3);
        assert_eq!(diff.damage.len(), 1);
        let entry = &diff.damage[0];
        assert_eq!(entry.unit_id, "bug_1");
        assert_eq!(entry.side, Side::Enemy);
        assert_eq!(entry.hp_before, 3);
        assert_eq!(entry.hp_after, 0);
        assert_eq!(entry.damage, 3);
        assert!(entry.killed);
        assert_eq!(entry.from, Coord::new(2, 2));
        assert_eq!(entry.to, None);
        assert_eq!(diff.displacements.len(), 1);
        let moved = &diff.displacements[0];
        assert_eq!(moved.unit_id, "mech_a");
        assert_eq!(moved.side, Side::Mech);
        assert_eq!(moved.from, Coord::new(2, 0));
        assert_eq!(moved.to, Coord::new(2, 1));
        assert_eq!(diff.deaths.len(), 1);
        let death = &diff.deaths[0];
        assert_eq!(death.unit_id, "bug_1");
        assert_eq!(death.side, Side::Enemy);
        assert_eq!(death.pos, Coord::new(2, 2));
        assert_eq!(diff.threat_building_before, 1);
        assert_eq!(diff.threat_building_after, 0);
        assert_eq!(diff.threat_ids_before, vec!["bug_1".to_string()]);
        assert!(diff.threat_ids_after.is_empty());
        assert_eq!(diff.tags, vec!["WATER_KILL".to_string()]);
        let serialized = serde_json::to_value(&diff).expect("diff serializes");
        assert!(serialized["damage"][0].get("to").is_none());
        assert_eq!(
            serialized["damage"][0]["from"],
            serde_json::json!({"x": 2, "y": 2})
        );
        assert_eq!(serialized["grid_hp_before"], serde_json::json!(3));
        assert!(serialized.get("terrain_changes").is_none());
        assert!(serialized.get("unit_status_changes").is_none());
        assert!(serialized.get("tile_status_changes").is_none());
        assert!(serialized.get("spawned_units").is_none());
    }

    #[test]
    fn diff_orders_damage_and_displacements_and_reports_deaths() {
        let before = initial_state();
        let mut after = before.clone();
        after.grid_hp = 2;
        after.units.retain(|unit| unit.id != "mech_b");
        for unit in after.units.iter_mut() {
            match unit.id.as_str() {
                "mech_a" => {
                    unit.hp = 2;
                    unit.pos = Coord::new(2, 1);
                }
                "bug_1" => {
                    unit.hp = 2;
                    unit.pos = Coord::new(3, 2);
                }
                _ => {}
            }
        }
        let diff = compute_diff(&before, &after, &[]);
        assert_eq!(diff.grid_hp_before, 3);
        assert_eq!(diff.grid_hp_after, 2);
        let damage_ids: Vec<&str> = diff
            .damage
            .iter()
            .map(|entry| entry.unit_id.as_str())
            .collect();
        assert_eq!(damage_ids, vec!["mech_a", "mech_b", "bug_1"]);
        assert_eq!(diff.damage[0].hp_before, 3);
        assert_eq!(diff.damage[0].hp_after, 2);
        assert_eq!(diff.damage[0].damage, 1);
        assert!(!diff.damage[0].killed);
        assert_eq!(diff.damage[0].to, Some(Coord::new(2, 1)));
        assert_eq!(diff.damage[1].hp_before, 2);
        assert_eq!(diff.damage[1].hp_after, 0);
        assert_eq!(diff.damage[1].damage, 2);
        assert!(diff.damage[1].killed);
        assert_eq!(diff.damage[1].to, None);
        let displacement_ids: Vec<&str> = diff
            .displacements
            .iter()
            .map(|entry| entry.unit_id.as_str())
            .collect();
        assert_eq!(displacement_ids, vec!["bug_1", "mech_a"]);
        assert_eq!(diff.deaths.len(), 1);
        assert_eq!(diff.deaths[0].unit_id, "mech_b");
        assert_eq!(diff.deaths[0].side, Side::Mech);
        assert_eq!(diff.deaths[0].pos, Coord::new(5, 5));
        assert_eq!(diff.threat_building_before, 1);
        assert_eq!(diff.threat_building_after, 0);
        assert!(diff.tags.is_empty());
    }

    #[test]
    fn new_change_fields_are_sorted_and_serialized() {
        let mut before = initial_state();
        before
            .units
            .iter_mut()
            .find(|unit| unit.id == "mech_a")
            .expect("mech_a present")
            .statuses
            .insert(UnitStatus::Shield);
        before
            .tile_statuses
            .insert(Coord::new(1, 1), BTreeSet::from([TileStatus::Smoke]));
        let mut after = before.clone();
        after.terrain[2][0] = Terrain::Forest;
        after.terrain[5][0] = Terrain::Chasm;
        after.terrain[0][1] = Terrain::Cracked;
        after.terrain[3][2] = Terrain::Water;
        let mech_a = after
            .units
            .iter_mut()
            .find(|unit| unit.id == "mech_a")
            .expect("mech_a present");
        mech_a.statuses.remove(&UnitStatus::Shield);
        mech_a.statuses.insert(UnitStatus::OnFire);
        let mech_b = after
            .units
            .iter_mut()
            .find(|unit| unit.id == "mech_b")
            .expect("mech_b present");
        mech_b.statuses.insert(UnitStatus::Acid);
        after.tile_statuses.remove(&Coord::new(1, 1));
        after.tile_statuses.insert(
            Coord::new(2, 0),
            BTreeSet::from([TileStatus::Fire, TileStatus::Acid]),
        );
        after
            .tile_statuses
            .insert(Coord::new(0, 2), BTreeSet::from([TileStatus::Smoke]));
        let mut spawned_enemy = after
            .units
            .iter()
            .find(|unit| unit.id == "bug_1")
            .expect("bug_1 present")
            .clone();
        spawned_enemy.id = "spawn_a".to_string();
        spawned_enemy.pos = Coord::new(4, 4);
        spawned_enemy.enemy_kind = Some(EnemyKind::Webber);
        after.units.push(spawned_enemy);
        let mut spawned_mech = after
            .units
            .iter()
            .find(|unit| unit.id == "mech_b")
            .expect("mech_b present")
            .clone();
        spawned_mech.id = "spawn_b".to_string();
        spawned_mech.kind = UnitKind::MechC;
        spawned_mech.pos = Coord::new(5, 5);
        spawned_mech.enemy_kind = None;
        after.units.push(spawned_mech);

        let diff = compute_diff(&before, &after, &[]);
        let terrain_positions: Vec<Coord> = diff
            .terrain_changes
            .iter()
            .map(|change| change.pos)
            .collect();
        assert_eq!(
            terrain_positions,
            vec![
                Coord::new(2, 0),
                Coord::new(5, 0),
                Coord::new(0, 1),
                Coord::new(3, 2)
            ]
        );
        assert_eq!(diff.terrain_changes[0].before, Terrain::Plain);
        assert_eq!(diff.terrain_changes[0].after, Terrain::Forest);
        assert_eq!(diff.terrain_changes[1].after, Terrain::Chasm);
        assert_eq!(diff.terrain_changes[2].after, Terrain::Cracked);
        assert_eq!(diff.terrain_changes[3].after, Terrain::Water);

        assert_eq!(diff.unit_status_changes.len(), 2);
        assert_eq!(diff.unit_status_changes[0].unit_id, "mech_a");
        assert_eq!(diff.unit_status_changes[0].before, vec![UnitStatus::Shield]);
        assert_eq!(diff.unit_status_changes[0].after, vec![UnitStatus::OnFire]);
        assert_eq!(diff.unit_status_changes[1].unit_id, "mech_b");
        assert!(diff.unit_status_changes[1].before.is_empty());
        assert_eq!(diff.unit_status_changes[1].after, vec![UnitStatus::Acid]);

        let tile_positions: Vec<Coord> = diff
            .tile_status_changes
            .iter()
            .map(|change| change.pos)
            .collect();
        assert_eq!(
            tile_positions,
            vec![Coord::new(2, 0), Coord::new(1, 1), Coord::new(0, 2)]
        );
        assert!(diff.tile_status_changes[0].before.is_empty());
        assert_eq!(
            diff.tile_status_changes[0].after,
            vec![TileStatus::Fire, TileStatus::Acid]
        );
        assert_eq!(diff.tile_status_changes[1].before, vec![TileStatus::Smoke]);
        assert!(diff.tile_status_changes[1].after.is_empty());
        assert!(diff.tile_status_changes[2].before.is_empty());
        assert_eq!(diff.tile_status_changes[2].after, vec![TileStatus::Smoke]);

        assert_eq!(diff.spawned_units.len(), 2);
        assert_eq!(diff.spawned_units[0].unit_id, "spawn_a");
        assert_eq!(diff.spawned_units[0].side, Side::Enemy);
        assert_eq!(diff.spawned_units[0].pos, Coord::new(4, 4));
        assert_eq!(diff.spawned_units[0].kind, UnitKind::Enemy);
        assert_eq!(diff.spawned_units[0].enemy_kind, Some(EnemyKind::Webber));
        assert_eq!(diff.spawned_units[1].unit_id, "spawn_b");
        assert_eq!(diff.spawned_units[1].side, Side::Mech);
        assert_eq!(diff.spawned_units[1].pos, Coord::new(5, 5));
        assert_eq!(diff.spawned_units[1].kind, UnitKind::MechC);
        assert_eq!(diff.spawned_units[1].enemy_kind, None);

        let serialized = serde_json::to_value(&diff).expect("diff serializes");
        assert_eq!(
            serialized["terrain_changes"][0]["pos"],
            serde_json::json!({"x": 2, "y": 0})
        );
        assert_eq!(
            serialized["terrain_changes"][0]["before"],
            serde_json::json!("plain")
        );
        assert_eq!(
            serialized["terrain_changes"][0]["after"],
            serde_json::json!("forest")
        );
        assert_eq!(
            serialized["terrain_changes"][3]["after"],
            serde_json::json!("water")
        );
        assert_eq!(
            serialized["unit_status_changes"][0]["before"],
            serde_json::json!(["SHIELD"])
        );
        assert_eq!(
            serialized["unit_status_changes"][0]["after"],
            serde_json::json!(["ON_FIRE"])
        );
        assert_eq!(
            serialized["unit_status_changes"][1]["after"],
            serde_json::json!(["ACID"])
        );
        assert_eq!(
            serialized["tile_status_changes"][0]["before"],
            serde_json::json!([])
        );
        assert_eq!(
            serialized["tile_status_changes"][0]["after"],
            serde_json::json!(["FIRE", "ACID"])
        );
        assert_eq!(
            serialized["tile_status_changes"][1]["after"],
            serde_json::json!([])
        );
        assert_eq!(
            serialized["spawned_units"][0]["side"],
            serde_json::json!("enemy")
        );
        assert_eq!(
            serialized["spawned_units"][0]["kind"],
            serde_json::json!("enemy")
        );
        assert_eq!(
            serialized["spawned_units"][0]["enemy_kind"],
            serde_json::json!("webber")
        );
        assert_eq!(
            serialized["spawned_units"][1]["side"],
            serde_json::json!("mech")
        );
        assert_eq!(
            serialized["spawned_units"][1]["kind"],
            serde_json::json!("mech_c")
        );
        assert_eq!(
            serialized["spawned_units"][1]["enemy_kind"],
            serde_json::json!(null)
        );
        assert_eq!(serialized["grid_hp_before"], serde_json::json!(3));
        assert_eq!(serialized["tags"], serde_json::json!([]));
        assert!(serialized["damage"]
            .as_array()
            .expect("damage")
            .is_empty());
    }

    #[test]
    fn unchanged_states_omit_new_diff_keys_and_keep_old_schema() {
        let before = initial_state();
        let diff = compute_diff(&before, &before, &[]);
        let serialized = serde_json::to_value(&diff).expect("diff serializes");
        let object = serialized.as_object().expect("diff object");
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            vec![
                "damage",
                "deaths",
                "displacements",
                "grid_hp_after",
                "grid_hp_before",
                "tags",
                "threat_building_after",
                "threat_building_before",
                "threat_ids_after",
                "threat_ids_before",
            ]
        );
        for key in [
            "terrain_changes",
            "unit_status_changes",
            "tile_status_changes",
            "spawned_units",
        ] {
            assert!(serialized.get(key).is_none());
        }
        assert_eq!(serialized["tags"], serde_json::json!([]));
        assert_eq!(serialized["damage"], serde_json::json!([]));
        let roundtripped: Diff = serde_json::from_value(serialized).expect("old schema deserializes");
        assert!(roundtripped.terrain_changes.is_empty());
        assert!(roundtripped.unit_status_changes.is_empty());
        assert!(roundtripped.tile_status_changes.is_empty());
        assert!(roundtripped.spawned_units.is_empty());
    }
}
