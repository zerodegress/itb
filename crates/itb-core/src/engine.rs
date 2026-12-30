use crate::format::format_coords;
use crate::model::{
    ActRequest, AttackKind, Coord, CoreError, Direction, GameState, GameStatus, Intent, Level, Side,
    StepOutcome, Tag, Terrain, Unit, UnitKind, BOARD_SIZE,
};
use std::collections::{BTreeMap, VecDeque};

pub fn new_game(level: &Level) -> Result<GameState, CoreError> {
    level.validate()?;
    let mut terrain = [[Terrain::Plain; 6]; 6];
    for (y, row) in level.terrain.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let tile = Terrain::from_char(ch).ok_or_else(|| {
                CoreError::InvalidLevel(format!("level {} has an invalid terrain character", level.id))
            })?;
            if let Some(column) = terrain.get_mut(x) {
                if let Some(cell) = column.get_mut(y) {
                    *cell = tile;
                }
            }
        }
    }
    let mut units = Vec::new();
    units.push(Unit {
        id: "mech_a".to_string(),
        side: Side::Mech,
        kind: UnitKind::MechA,
        hp: 3,
        max_hp: 3,
        pos: level.mech_a,
        acted: false,
        intent: None,
    });
    units.push(Unit {
        id: "mech_b".to_string(),
        side: Side::Mech,
        kind: UnitKind::MechB,
        hp: 2,
        max_hp: 2,
        pos: level.mech_b,
        acted: false,
        intent: None,
    });
    let mut intent_schedule = BTreeMap::new();
    for enemy in &level.enemies {
        let first_intent = enemy.intents.first().cloned().ok_or_else(|| {
            CoreError::InvalidLevel(format!("level {} enemy {} has no intents", level.id, enemy.id))
        })?;
        units.push(Unit {
            id: enemy.id.clone(),
            side: Side::Enemy,
            kind: UnitKind::Enemy,
            hp: enemy.hp,
            max_hp: enemy.hp,
            pos: enemy.pos,
            acted: false,
            intent: Some(first_intent),
        });
        intent_schedule.insert(enemy.id.clone(), enemy.intents.clone());
    }
    Ok(GameState {
        level_id: level.id.clone(),
        level_name: level.name.clone(),
        turn: 1,
        max_turns: level.max_turns,
        grid_hp: level.grid_hp,
        grid_hp_max: level.grid_hp,
        terrain,
        units,
        status: GameStatus::Playing,
        tags: std::collections::BTreeSet::new(),
        illegal_commands: 0,
        displaced_by: BTreeMap::new(),
        intent_schedule,
    })
}

fn unit_at(state: &GameState, pos: Coord) -> Option<&Unit> {
    state.units.iter().find(|unit| unit.pos == pos)
}

fn unit_id_at(state: &GameState, pos: Coord) -> Option<String> {
    unit_at(state, pos).map(|unit| unit.id.clone())
}

fn unit_index(state: &GameState, unit_id: &str) -> Option<usize> {
    state.units.iter().position(|unit| unit.id == unit_id)
}

fn terrain_at(state: &GameState, pos: Coord) -> Option<Terrain> {
    if !pos.in_bounds() {
        return None;
    }
    state
        .terrain
        .get(pos.x as usize)
        .and_then(|column| column.get(pos.y as usize))
        .copied()
}

fn move_distances(
    state: &GameState,
    start: Coord,
    max_steps: Option<i32>,
) -> [[Option<i32>; 6]; 6] {
    let mut distances = [[None; 6]; 6];
    if !start.in_bounds() {
        return distances;
    }
    distances[start.x as usize][start.y as usize] = Some(0);
    let mut queue = VecDeque::new();
    queue.push_back(start);
    while let Some(current) = queue.pop_front() {
        let Some(distance) = distances[current.x as usize][current.y as usize] else {
            continue;
        };
        if matches!(max_steps, Some(limit) if distance >= limit) {
            continue;
        }
        for direction in Direction::ALL {
            let next = current.step(direction);
            if !next.in_bounds() {
                continue;
            }
            if distances[next.x as usize][next.y as usize].is_some() {
                continue;
            }
            if terrain_at(state, next) != Some(Terrain::Plain) {
                continue;
            }
            if let Some(unit) = unit_at(state, next) {
                if unit.is_enemy() {
                    continue;
                }
            }
            distances[next.x as usize][next.y as usize] = Some(distance + 1);
            queue.push_back(next);
        }
    }
    distances
}

pub fn reachable_tiles(state: &GameState, unit_id: &str) -> Result<Vec<Coord>, CoreError> {
    let actor = state
        .units
        .iter()
        .find(|unit| unit.id == unit_id)
        .ok_or_else(|| CoreError::UnknownUnit(unit_id.to_string()))?;
    if !actor.is_mech() {
        return Err(CoreError::NotAMech(unit_id.to_string()));
    }
    let max_range = actor.move_range();
    let distances = move_distances(state, actor.pos, Some(max_range));
    let mut tiles = Vec::new();
    for x in 0..BOARD_SIZE {
        for y in 0..BOARD_SIZE {
            let pos = Coord::new(x, y);
            if pos == actor.pos {
                continue;
            }
            if !matches!(distances[x as usize][y as usize], Some(distance) if distance <= max_range) {
                continue;
            }
            if unit_at(state, pos).is_some() {
                continue;
            }
            if terrain_at(state, pos) != Some(Terrain::Plain) {
                continue;
            }
            tiles.push(pos);
        }
    }
    tiles.sort();
    Ok(tiles)
}

fn attackable_from(kind: UnitKind, pos: Coord) -> Vec<Coord> {
    let mut tiles = Vec::new();
    match kind {
        UnitKind::MechA => {
            for direction in Direction::ALL {
                let target = pos.step(direction);
                if target.in_bounds() {
                    tiles.push(target);
                }
            }
        }
        UnitKind::MechB => {
            for direction in Direction::ALL {
                let (dx, dy) = direction.delta();
                for distance in 2..=4 {
                    let target = Coord::new(
                        pos.x.saturating_add(dx * distance),
                        pos.y.saturating_add(dy * distance),
                    );
                    if target.in_bounds() {
                        tiles.push(target);
                    }
                }
            }
        }
        UnitKind::Enemy => {}
    }
    tiles.sort();
    tiles.dedup();
    tiles
}

pub fn attackable_tiles(state: &GameState, unit_id: &str) -> Result<Vec<Coord>, CoreError> {
    let actor = state
        .units
        .iter()
        .find(|unit| unit.id == unit_id)
        .ok_or_else(|| CoreError::UnknownUnit(unit_id.to_string()))?;
    if !actor.is_mech() {
        return Err(CoreError::NotAMech(unit_id.to_string()));
    }
    Ok(attackable_from(actor.kind, actor.pos))
}

fn weapon_name(kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::MechA => "Punch",
        UnitKind::MechB => "Artillery",
        UnitKind::Enemy => "Enemy",
    }
}

fn validate_move(
    state: &GameState,
    actor: &Unit,
    target: Coord,
    reachable: &[Coord],
) -> Result<(), CoreError> {
    let suffix = format!(" Valid reachable tiles: {}", format_coords(reachable));
    if !target.in_bounds() {
        return Err(CoreError::InvalidMove(format!(
            "{target} is outside the board for {}.{suffix}",
            actor.id
        )));
    }
    if let Some(occupant) = unit_at(state, target) {
        return Err(CoreError::InvalidMove(format!(
            "{target} is not a valid landing tile for {} (occupied by {}).{suffix}",
            actor.id, occupant.id
        )));
    }
    if terrain_at(state, target) != Some(Terrain::Plain) {
        let tile = match terrain_at(state, target) {
            Some(terrain) => terrain.as_char(),
            None => '?',
        };
        return Err(CoreError::InvalidMove(format!(
            "{target} is not a valid landing tile for {} (impassable terrain {tile}).{suffix}",
            actor.id
        )));
    }
    if reachable.contains(&target) {
        return Ok(());
    }
    let max_range = actor.move_range();
    let distances = move_distances(state, actor.pos, None);
    let distance = distances
        .get(target.x as usize)
        .and_then(|column| column.get(target.y as usize))
        .copied()
        .flatten();
    match distance {
        Some(steps) if steps > max_range => Err(CoreError::InvalidMove(format!(
            "{target} is out of move range for {} (max {max_range}).{suffix}",
            actor.id
        ))),
        Some(_) => Err(CoreError::InvalidMove(format!(
            "{target} is not a valid landing tile for {}.{suffix}",
            actor.id
        ))),
        None => Err(CoreError::InvalidMove(format!(
            "{target} is unreachable for {}.{suffix}",
            actor.id
        ))),
    }
}

pub fn apply_act(state: &GameState, request: &ActRequest) -> Result<StepOutcome, CoreError> {
    if state.status.is_terminal() {
        return Err(CoreError::GameOver(state.status));
    }
    let actor = state
        .units
        .iter()
        .find(|unit| unit.id == request.unit_id)
        .ok_or_else(|| CoreError::UnknownUnit(request.unit_id.clone()))?;
    if !actor.is_mech() {
        return Err(CoreError::NotAMech(request.unit_id.clone()));
    }
    if actor.acted {
        return Err(CoreError::AlreadyActed(request.unit_id.clone()));
    }
    if request.move_to.is_none() && request.attack.is_none() {
        return Err(CoreError::EmptyAction(request.unit_id.clone()));
    }
    let reachable = reachable_tiles(state, &request.unit_id)?;
    let mut post_pos = actor.pos;
    if let Some(target) = request.move_to {
        validate_move(state, actor, target, &reachable)?;
        post_pos = target;
    }
    let attackable = attackable_from(actor.kind, post_pos);
    if let Some(target) = request.attack {
        if !attackable.contains(&target) {
            return Err(CoreError::InvalidAttack(format!(
                "{target} is not a valid attack tile for {} ({}). Valid attack tiles: {}",
                actor.id,
                weapon_name(actor.kind),
                format_coords(&attackable)
            )));
        }
    }
    let before_threats = building_threat_count(state);
    let actor_kind = actor.kind;
    let mut next = state.clone();
    if let Some(target) = request.move_to {
        if let Some(unit) = next.units.iter_mut().find(|unit| unit.id == request.unit_id) {
            unit.pos = target;
        }
    }
    if let Some(target) = request.attack {
        resolve_attack(&mut next, &request.unit_id, actor_kind, post_pos, target);
    }
    if let Some(unit) = next.units.iter_mut().find(|unit| unit.id == request.unit_id) {
        unit.acted = true;
    }
    let after_threats = building_threat_count(&next);
    if before_threats.saturating_sub(after_threats) >= 2 {
        next.tags.insert(Tag::MultiSave);
    }
    let new_tags = next.tags.difference(&state.tags).cloned().collect();
    Ok(StepOutcome {
        state: next,
        new_tags,
    })
}

fn damage_grid(state: &mut GameState) {
    state.grid_hp = state.grid_hp.saturating_sub(1).max(0);
}

fn resolve_attack(
    state: &mut GameState,
    actor_id: &str,
    kind: UnitKind,
    actor_pos: Coord,
    target: Coord,
) {
    match kind {
        UnitKind::MechA => resolve_punch(state, actor_id, actor_pos, target),
        UnitKind::MechB => resolve_artillery(state, actor_id, target),
        UnitKind::Enemy => {}
    }
}

fn resolve_punch(state: &mut GameState, actor_id: &str, actor_pos: Coord, target: Coord) {
    let direction = Direction::from_delta(target.x - actor_pos.x, target.y - actor_pos.y);
    let Some(direction) = direction else {
        return;
    };
    if let Some(victim_id) = unit_id_at(state, target) {
        if damage_in_act(state, &victim_id, 2, actor_id) {
            push_unit(state, &victim_id, direction, actor_id, true);
        }
    } else if terrain_at(state, target) == Some(Terrain::Building) {
        damage_grid(state);
    }
}

fn resolve_artillery(state: &mut GameState, actor_id: &str, target: Coord) {
    let center_unit = unit_id_at(state, target);
    if let Some(victim_id) = center_unit.as_deref() {
        damage_in_act(state, victim_id, 1, actor_id);
    } else if terrain_at(state, target) == Some(Terrain::Building) {
        damage_grid(state);
    }
    let mut neighbors: Vec<(Direction, String)> = Vec::new();
    for direction in Direction::ALL {
        let neighbor = target.step(direction);
        if !neighbor.in_bounds() {
            continue;
        }
        if let Some(id) = unit_id_at(state, neighbor) {
            neighbors.push((direction, id));
        }
    }
    for (direction, id) in neighbors {
        if unit_index(state, &id).is_some() {
            push_unit(state, &id, direction, actor_id, true);
        }
    }
}

fn damage_in_act(state: &mut GameState, victim_id: &str, amount: i32, actor_id: &str) -> bool {
    let Some(index) = unit_index(state, victim_id) else {
        return false;
    };
    state.units[index].hp = state.units[index].hp.saturating_sub(amount.max(0));
    if state.units[index].hp > 0 {
        return true;
    }
    kill_in_act(state, victim_id, actor_id);
    false
}

fn kill_in_act(state: &mut GameState, victim_id: &str, actor_id: &str) {
    let Some(index) = unit_index(state, victim_id) else {
        return;
    };
    if state.units[index].is_enemy() {
        let chained = state
            .displaced_by
            .get(victim_id)
            .map(|displacers| displacers.iter().any(|displacer| displacer != actor_id))
            .unwrap_or(false);
        if chained {
            state.tags.insert(Tag::ChainCombo);
        }
    }
    remove_unit(state, victim_id);
}

fn remove_unit(state: &mut GameState, unit_id: &str) {
    state.units.retain(|unit| unit.id != unit_id);
    state.displaced_by.remove(unit_id);
    for displacers in state.displaced_by.values_mut() {
        displacers.remove(unit_id);
    }
}

fn push_unit(
    state: &mut GameState,
    unit_id: &str,
    direction: Direction,
    actor_id: &str,
    actor_is_mech: bool,
) {
    let Some(index) = unit_index(state, unit_id) else {
        return;
    };
    let destination = state.units[index].pos.step(direction);
    if !destination.in_bounds() {
        return;
    }
    if let Some(other_id) = unit_id_at(state, destination) {
        damage_in_act(state, unit_id, 1, actor_id);
        damage_in_act(state, &other_id, 1, actor_id);
        return;
    }
    let Some(terrain) = terrain_at(state, destination) else {
        return;
    };
    match terrain {
        Terrain::Plain => {
            let Some(index) = unit_index(state, unit_id) else {
                return;
            };
            state.units[index].pos = destination;
            if state.units[index].is_enemy() && actor_is_mech {
                state
                    .displaced_by
                    .entry(unit_id.to_string())
                    .or_default()
                    .insert(actor_id.to_string());
            }
        }
        Terrain::Water => {
            let is_enemy = state
                .units
                .get(index)
                .map(|unit| unit.is_enemy())
                .unwrap_or(false);
            if is_enemy {
                state.tags.insert(Tag::WaterKill);
            }
            kill_in_act(state, unit_id, actor_id);
        }
        Terrain::Mountain => {
            damage_in_act(state, unit_id, 1, actor_id);
        }
        Terrain::Building => {
            damage_grid(state);
            damage_in_act(state, unit_id, 1, actor_id);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RayHit {
    Unit {
        id: String,
        pos: Coord,
        mech: bool,
        enemy: bool,
    },
    Building(Coord),
    Mountain(Coord),
    Clear,
}

pub(crate) fn trace_ray(
    state: &GameState,
    origin: Coord,
    direction: Direction,
    ignore_mechs: bool,
) -> RayHit {
    let mut cursor = origin.step(direction);
    while cursor.in_bounds() {
        if let Some(unit) = unit_at(state, cursor) {
            if !(ignore_mechs && unit.is_mech()) {
                return RayHit::Unit {
                    id: unit.id.clone(),
                    pos: cursor,
                    mech: unit.is_mech(),
                    enemy: unit.is_enemy(),
                };
            }
        } else if let Some(terrain) = terrain_at(state, cursor) {
            match terrain {
                Terrain::Building => return RayHit::Building(cursor),
                Terrain::Mountain => return RayHit::Mountain(cursor),
                Terrain::Plain | Terrain::Water => {}
            }
        }
        cursor = cursor.step(direction);
    }
    RayHit::Clear
}

fn intent_threatens_building(state: &GameState, unit: &Unit, intent: &Intent) -> bool {
    match intent.kind {
        AttackKind::Melee => {
            let target = unit.pos.step(intent.dir);
            target.in_bounds()
                && unit_at(state, target).is_none()
                && terrain_at(state, target) == Some(Terrain::Building)
        }
        AttackKind::Projectile => {
            matches!(trace_ray(state, unit.pos, intent.dir, false), RayHit::Building(_))
        }
    }
}

pub fn building_threat_ids(state: &GameState) -> Vec<String> {
    let mut threats: Vec<(u32, usize, String)> = Vec::new();
    for (index, unit) in state.units.iter().enumerate() {
        if !unit.is_enemy() {
            continue;
        }
        let Some(intent) = unit.intent.as_ref() else {
            continue;
        };
        if intent_threatens_building(state, unit, intent) {
            threats.push((intent.order, index, unit.id.clone()));
        }
    }
    threats.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    threats.into_iter().map(|(_, _, id)| id).collect()
}

pub fn building_threat_count(state: &GameState) -> u32 {
    building_threat_ids(state).len() as u32
}

fn damage_in_end(state: &mut GameState, victim_id: &str, amount: i32) {
    let Some(index) = unit_index(state, victim_id) else {
        return;
    };
    state.units[index].hp = state.units[index].hp.saturating_sub(amount.max(0));
    if state.units[index].hp <= 0 {
        remove_unit(state, victim_id);
    }
}

fn resolve_enemy_melee(state: &mut GameState, origin: Coord, intent: &Intent) {
    let target = origin.step(intent.dir);
    if !target.in_bounds() {
        return;
    }
    if let Some(victim_id) = unit_id_at(state, target) {
        let victim_is_enemy = state
            .units
            .iter()
            .any(|unit| unit.id == victim_id && unit.is_enemy());
        if victim_is_enemy {
            state.tags.insert(Tag::FriendlyFire);
        }
        damage_in_end(state, &victim_id, intent.damage);
        return;
    }
    if terrain_at(state, target) == Some(Terrain::Building) {
        damage_grid(state);
    }
}

fn resolve_enemy_projectile(state: &mut GameState, origin: Coord, intent: &Intent) {
    match trace_ray(state, origin, intent.dir, false) {
        RayHit::Unit {
            id, mech, enemy, ..
        } => {
            if mech && matches!(trace_ray(state, origin, intent.dir, true), RayHit::Building(_)) {
                state.tags.insert(Tag::BodyBlock);
            }
            if enemy {
                state.tags.insert(Tag::FriendlyFire);
            }
            damage_in_end(state, &id, intent.damage);
        }
        RayHit::Building(_) => damage_grid(state),
        RayHit::Mountain(_) | RayHit::Clear => {}
    }
}

pub fn apply_end(state: &GameState) -> Result<StepOutcome, CoreError> {
    if state.status.is_terminal() {
        return Err(CoreError::GameOver(state.status));
    }
    let mut next = state.clone();
    let mut order: Vec<(u32, usize, String)> = next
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
                unit.id.clone(),
            )
        })
        .collect();
    order.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    for (_, _, enemy_id) in order {
        let Some(enemy) = next.units.iter().find(|unit| unit.id == enemy_id) else {
            continue;
        };
        let Some(intent) = enemy.intent.clone() else {
            continue;
        };
        let origin = enemy.pos;
        match intent.kind {
            AttackKind::Melee => resolve_enemy_melee(&mut next, origin, &intent),
            AttackKind::Projectile => resolve_enemy_projectile(&mut next, origin, &intent),
        }
    }
    let any_mech = next.units.iter().any(|unit| unit.is_mech());
    let any_enemy = next.units.iter().any(|unit| unit.is_enemy());
    if next.grid_hp <= 0 || !any_mech {
        next.status = GameStatus::Lose;
    } else if !any_enemy || next.turn >= next.max_turns {
        next.status = GameStatus::Win;
        if next.illegal_commands == 0 {
            next.tags.insert(Tag::CleanHands);
        }
    } else {
        next.turn = next.turn.saturating_add(1);
        let schedule = next.intent_schedule.clone();
        for unit in next.units.iter_mut() {
            if unit.is_mech() {
                unit.acted = false;
            }
        }
        next.displaced_by.clear();
        let turn_index = next.turn.saturating_sub(1) as usize;
        for unit in next.units.iter_mut() {
            if unit.is_enemy() {
                unit.intent = schedule
                    .get(&unit.id)
                    .and_then(|intents| intents.get(turn_index))
                    .cloned();
            }
        }
    }
    let new_tags = next.tags.difference(&state.tags).cloned().collect();
    Ok(StepOutcome {
        state: next,
        new_tags,
    })
}

#[cfg(test)]
#[path = "engine_move_tests.rs"]
mod move_tests;

#[cfg(test)]
#[path = "engine_end_tests.rs"]
mod end_tests;
