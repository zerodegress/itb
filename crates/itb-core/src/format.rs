use crate::engine::{trace_ray, RayHit};
use crate::model::{
    AttackKind, BattlePhase, Coord, GameState, HazardEvent, Intent, Terrain, TileStatus, Unit,
    UnitKind, BOARD_SIZE,
};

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

fn format_terrain_line(state: &GameState) -> String {
    let mut parts = Vec::new();
    for (label, terrain) in [
        ("Water", Terrain::Water),
        ("Mountain", Terrain::Mountain),
        ("Building", Terrain::Building),
        ("Forest", Terrain::Forest),
        ("Cracked", Terrain::Cracked),
        ("CrackedMountain", Terrain::CrackedMountain),
        ("Chasm", Terrain::Chasm),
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

fn format_buildings_hp_line(state: &GameState) -> Option<String> {
    let mut entries = Vec::new();
    for x in 0..BOARD_SIZE {
        for y in 0..BOARD_SIZE {
            let pos = Coord::new(x, y);
            if let Some(hp) = state.building_hp.get(&pos) {
                if *hp != 1 {
                    entries.push(format!("{pos}={hp}"));
                }
            }
        }
    }
    if entries.is_empty() {
        None
    } else {
        Some(format!("BUILDINGS_HP: {}", entries.join(", ")))
    }
}

fn format_tile_status_line(state: &GameState) -> Option<String> {
    let mut parts = Vec::new();
    for (label, status) in [
        ("Smoke", TileStatus::Smoke),
        ("Fire", TileStatus::Fire),
        ("Acid", TileStatus::Acid),
    ] {
        let mut coords = Vec::new();
        for x in 0..BOARD_SIZE {
            for y in 0..BOARD_SIZE {
                let pos = Coord::new(x, y);
                if state
                    .tile_statuses
                    .get(&pos)
                    .map(|statuses| statuses.contains(&status))
                    .unwrap_or(false)
                {
                    coords.push(pos.to_string());
                }
            }
        }
        if !coords.is_empty() {
            parts.push(format!("{label}={}", coords.join(",")));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("TILE STATUS: {}", parts.join(" | ")))
    }
}

fn format_deploy_zone_line(state: &GameState) -> Option<String> {
    if state.phase != BattlePhase::Deploying {
        return None;
    }
    state
        .deploy_zone
        .as_ref()
        .map(|zone| format!("DEPLOY ZONE: {}", format_coords(zone)))
}

fn format_active_burrows_line(state: &GameState) -> Option<String> {
    if state.active_spawns.is_empty() {
        return None;
    }
    let burrows = state
        .active_spawns
        .iter()
        .map(|spawn| format!("{}:{}", spawn.pos, spawn.enemy_kind.as_str()))
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!("ACTIVE BURROWS: {burrows}"))
}

fn format_hazard_preview_line(state: &GameState) -> Option<String> {
    if state.pending_hazards.is_empty() {
        return None;
    }
    let mut entries = Vec::new();
    for hazard in &state.pending_hazards {
        match hazard {
            HazardEvent::Airstrike {
                turn,
                damage,
                lethal,
                ..
            } => {
                let coords = hazard
                    .affected_tiles()
                    .iter()
                    .map(|coord| coord.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                let mut entry = format!("turn {turn} Airstrike[{coords}] Dmg={damage}");
                if *lethal {
                    entry.push_str(" LETHAL");
                }
                entries.push(entry);
            }
            HazardEvent::TidalWave { turn, axis, index } => entries.push(format!(
                "turn {turn} TidalWave[{} {index}]",
                axis.as_str()
            )),
        }
    }
    Some(format!("HAZARD PREVIEW: {}", entries.join("; ")))
}

fn format_unit_suffixes(unit: &Unit, include_submerged: bool) -> String {
    let mut suffix = String::new();
    if include_submerged && unit.submerged {
        suffix.push_str(" [SUBMERGED]");
    }
    if !unit.traits.is_empty() {
        let traits = unit
            .traits
            .iter()
            .map(|trait_kind| trait_kind.as_str())
            .collect::<Vec<_>>()
            .join(",");
        suffix.push_str(&format!(" [Traits: {traits}]"));
    }
    if !unit.statuses.is_empty() {
        let statuses = unit
            .statuses
            .iter()
            .map(|status| status.as_str())
            .collect::<Vec<_>>()
            .join(",");
        suffix.push_str(&format!(" [Status: {statuses}]"));
    }
    suffix
}

fn describe_intent(state: &GameState, unit: &Unit, intent: &Intent) -> (String, &'static str) {
    let direction = intent.dir;
    let origin = crate::engine::intent_effective_origin(state, unit, intent);
    let moved = origin != unit.pos;
    if !intent.attack {
        let text = if moved {
            format!("Move to {} (no attack)", origin)
        } else {
            "Hold (no attack)".to_string()
        };
        return (text, "SAFE");
    }
    let prefix = if moved {
        format!("Move to {} then ", origin)
    } else {
        String::new()
    };
    match intent.kind {
        AttackKind::Melee => {
            let target = origin.step(direction);
            if !target.in_bounds() {
                return (format!("{prefix}{} (off-board)", direction.as_str()), "SAFE");
            }
            if let Some(other) = state.units.iter().find(|other| other.pos == target) {
                let label = if other.is_mech() {
                    "THREAT: MECH!"
                } else if other.is_enemy() {
                    "THREAT: FRIENDLY!"
                } else {
                    "SAFE"
                };
                return (format!("{prefix}{} to {}", direction.as_str(), target), label);
            }
            let label =
                if state.terrain[target.x as usize][target.y as usize] == Terrain::Building {
                    "THREAT: BUILDING!"
                } else {
                    "SAFE"
                };
            (format!("{prefix}{} to {}", direction.as_str(), target), label)
        }
        AttackKind::Projectile => match trace_ray(state, origin, direction, false) {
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
                    format!("{prefix}{} hitting {} at {}", direction.as_str(), id, pos),
                    label,
                )
            }
            RayHit::Building(pos) => (
                format!("{prefix}{} hitting Building{}", direction.as_str(), pos),
                "THREAT: BUILDING!",
            ),
            RayHit::Mountain(pos) => (
                format!("{prefix}{} blocked by Mountain{}", direction.as_str(), pos),
                "SAFE",
            ),
            RayHit::Clear => (format!("{prefix}{} (clear)", direction.as_str()), "SAFE"),
        },
        AttackKind::Artillery => {
            let Some(target) = intent.target else {
                return (format!("{prefix}Artillery (no target)"), "SAFE");
            };
            if !target.in_bounds() {
                return (format!("{prefix}Artillery target (off-board)"), "SAFE");
            }
            let mut description = format!("{prefix}Artillery target {target}");
            if intent.push {
                description.push_str(" (push)");
            }
            if let Some(other) = state.units.iter().find(|other| other.pos == target) {
                let label = if other.is_active_mech() {
                    "THREAT: MECH!"
                } else if other.is_enemy() {
                    "THREAT: FRIENDLY!"
                } else {
                    "SAFE"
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
    let enemy_kind = unit
        .enemy_kind
        .map(|kind| format!(" EnemyKind={}", kind.as_str()))
        .unwrap_or_default();
    let mut line = format!(
        "{}. {} ({}, {}, Dmg={}) at {}{} -> Intent: {} [{}]",
        order,
        unit.id,
        kind_label,
        hp_display(unit.hp, unit.max_hp),
        damage,
        unit.pos,
        enemy_kind,
        description,
        label
    );
    line.push_str(&format_unit_suffixes(unit, false));
    line
}

pub fn format_compact_state(state: &GameState, event_seq: u64) -> String {
    let mut lines: Vec<String> = Vec::new();
    let phase_suffix = if state.phase == BattlePhase::Deploying {
        " | PHASE: DEPLOYING"
    } else {
        ""
    };
    lines.push(format!(
        "[TURN {}/{} | GRID_HP: {}/{} | STATUS: {}{}]",
        state.turn,
        state.max_turns,
        state.grid_hp,
        state.grid_hp_max,
        state.status.as_str(),
        phase_suffix
    ));
    lines.push(format_terrain_line(state));
    if let Some(line) = format_buildings_hp_line(state) {
        lines.push(line);
    }
    if let Some(line) = format_tile_status_line(state) {
        lines.push(line);
    }
    if let Some(line) = format_deploy_zone_line(state) {
        lines.push(line);
    }
    if let Some(line) = format_active_burrows_line(state) {
        lines.push(line);
    }
    if let Some(line) = format_hazard_preview_line(state) {
        lines.push(line);
    }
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
            let marker = if unit.disabled {
                "DISABLED"
            } else if state.phase == BattlePhase::Deploying {
                "DEPLOYING"
            } else if unit.acted {
                "ACTED"
            } else if unit.moved {
                "MOVED"
            } else {
                "READY"
            };
            let mut line = format!(
                "- {} ({}, {}, Move={}) at {} [{}]",
                unit.id,
                unit.effective_weapon().as_str(),
                hp_display(unit.hp, unit.max_hp),
                unit.move_range(),
                unit.pos,
                marker
            );
            line.push_str(&format_unit_suffixes(unit, true));
            lines.push(line);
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
