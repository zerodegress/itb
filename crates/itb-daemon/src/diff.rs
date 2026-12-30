use itb_core::{building_threat_count, building_threat_ids, Coord, GameState, Side};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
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
}

#[derive(Debug, Clone, Serialize)]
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

#[derive(Debug, Clone, Serialize)]
pub struct DisplacementEntry {
    pub unit_id: String,
    pub side: Side,
    pub from: Coord,
    pub to: Coord,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeathEntry {
    pub unit_id: String,
    pub side: Side,
    pub pos: Coord,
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use itb_core::{apply_act, builtin_level, new_game, ActRequest, Tag};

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
}
