use crate::engine::{trace_ray, RayHit};
use crate::model::{AttackKind, Coord, GameState, Intent, Terrain, Unit, UnitKind, BOARD_SIZE};

pub fn format_coords(coords: &[Coord]) -> String {
    if coords.is_empty() {
        return "(none)".to_string();
    }
    coords
        .iter()
        .map(|coord| coord.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn hp_display(hp: i32, max_hp: i32) -> String {
    if hp == max_hp {
        format!("HP={hp}")
    } else {
        format!("HP={hp}/{max_hp}")
    }
}

fn mech_rank(kind: UnitKind) -> u8 {
    match kind {
        UnitKind::MechA => 0,
        UnitKind::MechB => 1,
        UnitKind::MechC => 2,
        UnitKind::Enemy => 3,
    }
}

fn mech_weapon(kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::MechA => "Punch",
        UnitKind::MechB => "Artillery",
        UnitKind::MechC => "Punch",
        UnitKind::Enemy => "Unknown",
    }
}

fn format_terrain_line(state: &GameState) -> String {
    let mut parts = Vec::new();
    for (label, terrain) in [
        ("Water", Terrain::Water),
        ("Mountain", Terrain::Mountain),
        ("Building", Terrain::Building),
    ] {
        let mut coords = Vec::new();
        for x in 0..BOARD_SIZE {
            for y in 0..BOARD_SIZE {
                if state.terrain[x as usize][y as usize] == terrain {
                    coords.push(Coord::new(x, y));
                }
            }
        }
        if !coords.is_empty() {
            let list = coords
                .iter()
                .map(|coord| coord.to_string())
                .collect::<Vec<_>>()
                .join(",");
            parts.push(format!("{label}={list}"));
        }
    }
    if parts.is_empty() {
        "TERRAIN: none".to_string()
    } else {
        format!("TERRAIN: {}", parts.join(" | "))
    }
}

fn describe_intent(state: &GameState, unit: &Unit, intent: &Intent) -> (String, &'static str) {
    let direction = intent.dir;
    match intent.kind {
        AttackKind::Melee => {
            let target = unit.pos.step(direction);
            if !target.in_bounds() {
                return (format!("{} (off-board)", direction.as_str()), "SAFE");
            }
            if let Some(other) = state.units.iter().find(|other| other.pos == target) {
                let label = if other.is_mech() {
                    "THREAT: MECH!"
                } else if other.is_enemy() {
                    "THREAT: FRIENDLY!"
                } else {
                    "SAFE"
                };
                return (format!("{} to {}", direction.as_str(), target), label);
            }
            let label =
                if state.terrain[target.x as usize][target.y as usize] == Terrain::Building {
                    "THREAT: BUILDING!"
                } else {
                    "SAFE"
                };
            (format!("{} to {}", direction.as_str(), target), label)
        }
        AttackKind::Projectile => match trace_ray(state, unit.pos, direction, false) {
            RayHit::Unit {
                id, pos, mech, enemy,
            } => {
                let label = if mech {
                    "THREAT: MECH!"
                } else if enemy {
                    "THREAT: FRIENDLY!"
                } else {
                    "SAFE"
                };
                (
                    format!("{} hitting {} at {}", direction.as_str(), id, pos),
                    label,
                )
            }
            RayHit::Building(pos) => (
                format!("{} hitting Building{}", direction.as_str(), pos),
                "THREAT: BUILDING!",
            ),
            RayHit::Mountain(pos) => (
                format!("{} blocked by Mountain{}", direction.as_str(), pos),
                "SAFE",
            ),
            RayHit::Clear => (format!("{} (clear)", direction.as_str()), "SAFE"),
        },
        AttackKind::Artillery => {
            let target = intent.target.unwrap_or_else(|| unit.pos.step(direction));
            if !target.in_bounds() {
                return ("Artillery target (off-board)".to_string(), "SAFE");
            }
            let mut description = format!("Artillery target {target}");
            if intent.push {
                description.push_str(" (push)");
            }
            if let Some(other) = state.units.iter().find(|other| other.pos == target) {
                let label = if other.is_mech() {
                    "THREAT: MECH!"
                } else {
                    "THREAT: FRIENDLY!"
                };
                return (description, label);
            }
            let label = if state.terrain[target.x as usize][target.y as usize]
                == Terrain::Building
            {
                "THREAT: BUILDING!"
            } else {
                "SAFE"
            };
            (description, label)
        }
    }
}

fn format_enemy_line(state: &GameState, unit: &Unit) -> String {
    let (order, kind_label, damage) = match unit.intent.as_ref() {
        Some(intent) => (intent.order, intent.kind.as_str(), intent.damage),
        None => (0, AttackKind::Melee.as_str(), 0),
    };
    let (description, label) = match unit.intent.as_ref() {
        Some(intent) => describe_intent(state, unit, intent),
        None => ("none".to_string(), "SAFE"),
    };
    format!(
        "{}. {} ({}, {}, Dmg={}) at {} -> Intent: {} [{}]",
        order,
        unit.id,
        kind_label,
        hp_display(unit.hp, unit.max_hp),
        damage,
        unit.pos,
        description,
        label
    )
}

pub fn format_compact_state(state: &GameState, event_seq: u64) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "[TURN {}/{} | GRID_HP: {}/{} | STATUS: {}]",
        state.turn,
        state.max_turns,
        state.grid_hp,
        state.grid_hp_max,
        state.status.as_str()
    ));
    lines.push(format_terrain_line(state));
    lines.push("MECHS:".to_string());
    let mut mechs: Vec<(u8, usize, &Unit)> = state
        .units
        .iter()
        .enumerate()
        .filter(|(_, unit)| unit.is_mech())
        .map(|(index, unit)| (mech_rank(unit.kind), index, unit))
        .collect();
    mechs.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    if mechs.is_empty() {
        lines.push("- none".to_string());
    } else {
        for (_, _, unit) in mechs {
            let marker = if unit.acted {
                "ACTED"
            } else if unit.moved {
                "MOVED"
            } else {
                "READY"
            };
            lines.push(format!(
                "- {} ({}, {}, Move={}) at {} [{}]",
                unit.id,
                mech_weapon(unit.kind),
                hp_display(unit.hp, unit.max_hp),
                unit.move_range(),
                unit.pos,
                marker
            ));
        }
    }
    lines.push("ENEMIES (resolve in order):".to_string());
    let mut enemies: Vec<(u32, usize, &Unit)> = state
        .units
        .iter()
        .enumerate()
        .filter(|(_, unit)| unit.is_enemy())
        .map(|(index, unit)| {
            (
                unit.intent
                    .as_ref()
                    .map(|intent| intent.order)
                    .unwrap_or(u32::MAX),
                index,
                unit,
            )
        })
        .collect();
    enemies.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    if enemies.is_empty() {
        lines.push("- none".to_string());
    } else {
        for (_, _, unit) in enemies {
            lines.push(format_enemy_line(state, unit));
        }
    }
    lines.push(format!("[event_seq={event_seq}]"));
    lines.join("\n")
}

#[cfg(test)]
#[path = "format_tests.rs"]
mod tests;
