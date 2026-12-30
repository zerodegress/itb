use crate::format::format_coords;
use crate::model::{
    ActRequest, AttackKind, BattlePhase, Coord, CoreError, Direction, EnemyKind, GameState,
    GameStatus, Intent, Level, PendingSpawn, Side, SpawnConfig, StepOutcome, Tag, Terrain,
    TileStatus, Unit, UnitKind, UnitStatus, UnitTrait, BOARD_SIZE,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DamageSource {
    Weapon,
    Collision,
    Fire,
    SpawnBlock,
}

fn build_terrain(level: &Level) -> Result<[[Terrain; 6]; 6], CoreError> {
    let mut terrain = [[Terrain::Plain; 6]; 6];
    for (y, row) in level.terrain.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let tile = Terrain::from_char(ch).ok_or_else(|| {
                CoreError::InvalidLevel(format!(
                    "level {} has an invalid terrain character",
                    level.id
                ))
            })?;
            if let Some(column) = terrain.get_mut(x) {
                if let Some(cell) = column.get_mut(y) {
                    *cell = tile;
                }
            }
        }
    }
    Ok(terrain)
}

fn spawns_for_turn(schedule: &[SpawnConfig], turn: u32) -> Vec<PendingSpawn> {
    let mut spawns: Vec<PendingSpawn> = schedule
        .iter()
        .filter(|spawn| spawn.turn == turn)
        .map(|spawn| PendingSpawn {
            turn: spawn.turn,
            id: spawn.effective_id(),
            pos: spawn.pos,
            hp: spawn.hp,
            move_range: spawn.move_range,
            enemy_kind: spawn.enemy_kind,
            base_damage: spawn.base_damage,
            traits: spawn.traits.clone(),
        })
        .collect();
    spawns.sort_by(|left, right| {
        left.pos
            .y
            .cmp(&right.pos.y)
            .then(left.pos.x.cmp(&right.pos.x))
            .then(left.id.cmp(&right.id))
    });
    spawns
}

pub fn new_game(level: &Level) -> Result<GameState, CoreError> {
    level.validate()?;
    let terrain = build_terrain(level)?;
    let mut tile_statuses = BTreeMap::new();
    for config in &level.tile_statuses {
        tile_statuses.insert(config.pos, config.statuses.clone());
    }
    let mut units = Vec::new();
    units.push(Unit {
        id: "mech_a".to_string(),
        side: Side::Mech,
        kind: UnitKind::MechA,
        hp: 3,
        max_hp: 3,
        pos: level.mech_a,
        moved: false,
        acted: false,
        move_origin: None,
        intent: None,
        move_range: 3,
        base_damage: 0,
        enemy_kind: None,
        traits: BTreeSet::new(),
        statuses: BTreeSet::new(),
        submerged: false,
        disabled: false,
    });
    units.push(Unit {
        id: "mech_b".to_string(),
        side: Side::Mech,
        kind: UnitKind::MechB,
        hp: 2,
        max_hp: 2,
        pos: level.mech_b,
        moved: false,
        acted: false,
        move_origin: None,
        intent: None,
        move_range: 2,
        base_damage: 0,
        enemy_kind: None,
        traits: BTreeSet::new(),
        statuses: BTreeSet::new(),
        submerged: false,
        disabled: false,
    });
    let mut intent_schedule = BTreeMap::new();
    for enemy in &level.enemies {
        units.push(Unit {
            id: enemy.id.clone(),
            side: Side::Enemy,
            kind: UnitKind::Enemy,
            hp: enemy.hp,
            max_hp: enemy.hp,
            pos: enemy.pos,
            moved: false,
            acted: false,
            move_origin: None,
            intent: None,
            move_range: enemy.move_range,
            base_damage: enemy.base_damage,
            enemy_kind: enemy.enemy_kind,
            traits: enemy.traits.clone(),
            statuses: enemy.statuses.clone(),
            submerged: false,
            disabled: false,
        });
        if !enemy.intents.is_empty() {
            intent_schedule.insert(enemy.id.clone(), enemy.intents.clone());
        }
    }
    let mut spawn_schedule = level.spawn_schedule.clone();
    spawn_schedule.sort_by(|left, right| {
        left.turn
            .cmp(&right.turn)
            .then(left.pos.y.cmp(&right.pos.y))
            .then(left.pos.x.cmp(&right.pos.x))
            .then(left.effective_id().cmp(&right.effective_id()))
    });
    let active_spawns = spawns_for_turn(&spawn_schedule, 2);
    let deploying = level.deploy_zone.is_some();
    let phase = if deploying {
        BattlePhase::Deploying
    } else {
        BattlePhase::Combat
    };
    let turn = if deploying { 0 } else { 1 };
    let mut state = GameState {
        level_id: level.id.clone(),
        level_name: level.name.clone(),
        turn,
        max_turns: level.max_turns,
        grid_hp: level.grid_hp,
        grid_hp_max: level.grid_hp,
        terrain,
        units,
        status: GameStatus::Playing,
        tags: BTreeSet::new(),
        illegal_commands: 0,
        displaced_by: BTreeMap::new(),
        intent_schedule,
        phase,
        tile_statuses,
        active_spawns,
        spawn_schedule,
        webbed_by: BTreeMap::new(),
        deploy_zone: level.deploy_zone.clone(),
        submerged_mechs: level.submerged_mechs,
        disabled_mechs: level.disabled_mechs,
    };
    if deploying {
        for unit in state.units.iter_mut().filter(|unit| unit.is_enemy()) {
            unit.intent = None;
        }
    } else {
        refresh_intents_for_turn(&mut state, 1);
    }
    Ok(state)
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

fn tile_has_status(state: &GameState, pos: Coord, status: TileStatus) -> bool {
    state
        .tile_statuses
        .get(&pos)
        .map(|statuses| statuses.contains(&status))
        .unwrap_or(false)
}

fn move_distances_for(
    state: &GameState,
    actor: &Unit,
    max_steps: Option<i32>,
) -> [[Option<i32>; 6]; 6] {
    let mut distances = [[None; 6]; 6];
    if !actor.pos.in_bounds() {
        return distances;
    }
    distances[actor.pos.x as usize][actor.pos.y as usize] = Some(0);
    let mut queue = VecDeque::new();
    queue.push_back(actor.pos);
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
            if !can_traverse_for_mech(state, actor, next) {
                continue;
            }
            distances[next.x as usize][next.y as usize] = Some(distance + 1);
            queue.push_back(next);
        }
    }
    distances
}

fn can_traverse_for_mech(state: &GameState, actor: &Unit, pos: Coord) -> bool {
    let Some(terrain) = terrain_at(state, pos) else {
        return false;
    };
    if actor.traits.contains(&UnitTrait::Flying) {
        return true;
    }
    let passable = matches!(
        terrain,
        Terrain::Plain | Terrain::Forest | Terrain::Cracked
    ) || (terrain == Terrain::Water && state.submerged_mechs);
    if !passable {
        return false;
    }
    if let Some(occupant) = unit_at(state, pos) {
        if occupant.is_enemy() {
            return false;
        }
        if occupant.is_mech() && occupant.disabled {
            return false;
        }
    }
    true
}

fn can_land_for_mech(state: &GameState, actor: &Unit, pos: Coord) -> bool {
    let Some(terrain) = terrain_at(state, pos) else {
        return false;
    };
    if actor.traits.contains(&UnitTrait::Flying) {
        matches!(
            terrain,
            Terrain::Plain | Terrain::Forest | Terrain::Cracked | Terrain::Water | Terrain::Chasm
        )
    } else {
        matches!(
            terrain,
            Terrain::Plain | Terrain::Forest | Terrain::Cracked
        ) || (terrain == Terrain::Water && state.submerged_mechs)
    }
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
    if actor.disabled
        || actor.statuses.contains(&UnitStatus::Frozen)
        || actor.statuses.contains(&UnitStatus::Webbed)
    {
        return Ok(Vec::new());
    }
    let max_range = actor.move_range();
    let distances = move_distances_for(state, actor, Some(max_range));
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
            if !can_land_for_mech(state, actor, pos) {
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
        UnitKind::MechA | UnitKind::MechC => {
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
        UnitKind::MechC => "Punch",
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
    if !can_land_for_mech(state, actor, target) {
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
    let distances = move_distances_for(state, actor, None);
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

fn remove_unit(state: &mut GameState, unit_id: &str) {
    state.units.retain(|unit| unit.id != unit_id);
    state.displaced_by.remove(unit_id);
    for displacers in state.displaced_by.values_mut() {
        displacers.remove(unit_id);
    }
}

fn kill_and_remove(
    state: &mut GameState,
    victim_id: &str,
    attacker_id: Option<&str>,
    _source: DamageSource,
) {
    let Some(index) = unit_index(state, victim_id) else {
        return;
    };
    if state.units[index].is_enemy() {
        if let Some(attacker) = attacker_id {
            let chained = state
                .displaced_by
                .get(victim_id)
                .map(|displacers| displacers.iter().any(|displacer| displacer != attacker))
                .unwrap_or(false);
            if chained {
                state.tags.insert(Tag::ChainCombo);
            }
        }
    }
    remove_unit(state, victim_id);
}

fn apply_damage(
    state: &mut GameState,
    victim_id: &str,
    amount: i32,
    source: DamageSource,
    attacker_id: Option<&str>,
) -> bool {
    let Some(index) = unit_index(state, victim_id) else {
        return false;
    };
    if state.units[index].disabled || state.units[index].hp <= 0 {
        return false;
    }
    if state.units[index].statuses.contains(&UnitStatus::Shield) {
        state.units[index].statuses.remove(&UnitStatus::Shield);
        return state.units[index].hp > 0;
    }
    if state.units[index].statuses.contains(&UnitStatus::Frozen) {
        state.units[index].statuses.remove(&UnitStatus::Frozen);
        return state.units[index].hp > 0;
    }
    let mut damage = amount.max(0);
    if source == DamageSource::Weapon {
        if state.units[index].statuses.contains(&UnitStatus::Acid) {
            damage = damage.saturating_mul(2);
        } else if state.units[index].traits.contains(&UnitTrait::Armor) {
            damage = (damage - 1).max(0);
        }
    }
    if damage <= 0 {
        return state.units[index].hp > 0;
    }
    state.units[index].hp = state.units[index].hp.saturating_sub(damage);
    if state.units[index].hp > 0 {
        return true;
    }
    let is_mech = state.units[index].is_mech();
    if state.disabled_mechs && is_mech {
        let unit = &mut state.units[index];
        unit.hp = 0;
        unit.disabled = true;
        unit.statuses.clear();
        unit.acted = true;
        unit.moved = false;
        unit.move_origin = None;
        unit.submerged = false;
        unit.intent = None;
        return false;
    }
    kill_and_remove(state, victim_id, attacker_id, source);
    false
}

fn damage_grid(state: &mut GameState) {
    state.grid_hp = state.grid_hp.saturating_sub(1).max(0);
}

fn enter_terrain_effects(state: &mut GameState, unit_id: &str, attacker_id: Option<&str>) {
    let Some(index) = unit_index(state, unit_id) else {
        return;
    };
    if state.units[index].disabled || state.units[index].hp <= 0 {
        return;
    }
    let pos = state.units[index].pos;
    let flying = state.units[index].traits.contains(&UnitTrait::Flying);
    let Some(terrain) = terrain_at(state, pos) else {
        return;
    };
    let tile_statuses = state
        .tile_statuses
        .get(&pos)
        .cloned()
        .unwrap_or_default();
    if tile_statuses.contains(&TileStatus::Fire) && !flying {
        state.units[index].statuses.insert(UnitStatus::OnFire);
    }
    if tile_statuses.contains(&TileStatus::Acid) {
        state.units[index].statuses.insert(UnitStatus::Acid);
    }
    match terrain {
        Terrain::Water => {
            if flying {
                state.units[index].submerged = false;
                state.units[index].statuses.remove(&UnitStatus::OnFire);
            } else if state.units[index].is_enemy() {
                state.tags.insert(Tag::WaterKill);
                kill_and_remove(state, unit_id, attacker_id, DamageSource::Collision);
                return;
            } else {
                let is_mech = state.units[index].is_mech();
                let can_submerge = is_mech
                    && state.submerged_mechs
                    && !state.units[index].disabled
                    && state.units[index].hp > 0;
                if can_submerge {
                    state.units[index].submerged = true;
                    state.units[index].statuses.remove(&UnitStatus::OnFire);
                } else {
                    remove_unit(state, unit_id);
                    return;
                }
            }
        }
        Terrain::Chasm => {
            if flying {
                state.units[index].submerged = false;
            } else if state.units[index].is_enemy() {
                state.tags.insert(Tag::WaterKill);
                kill_and_remove(state, unit_id, attacker_id, DamageSource::Collision);
                return;
            } else {
                remove_unit(state, unit_id);
                return;
            }
        }
        _ => {
            state.units[index].submerged = false;
        }
    }
}

fn push_unit(
    state: &mut GameState,
    unit_id: &str,
    direction: Direction,
    attacker_id: Option<&str>,
    actor_is_mech: bool,
) {
    let Some(index) = unit_index(state, unit_id) else {
        return;
    };
    if state.units[index].disabled || state.units[index].hp <= 0 {
        return;
    }
    let destination = state.units[index].pos.step(direction);
    if !destination.in_bounds() {
        return;
    }
    if let Some(other_id) = unit_id_at(state, destination) {
        apply_damage(
            state,
            unit_id,
            1,
            DamageSource::Collision,
            attacker_id,
        );
        apply_damage(
            state,
            &other_id,
            1,
            DamageSource::Collision,
            attacker_id,
        );
        return;
    }
    let Some(terrain) = terrain_at(state, destination) else {
        return;
    };
    match terrain {
        Terrain::Plain | Terrain::Forest | Terrain::Cracked | Terrain::Water | Terrain::Chasm => {
            let Some(index) = unit_index(state, unit_id) else {
                return;
            };
            state.units[index].pos = destination;
            if state.units[index].is_enemy()
                && actor_is_mech
                && matches!(
                    terrain,
                    Terrain::Plain | Terrain::Forest | Terrain::Cracked
                )
            {
                if let Some(actor_id) = attacker_id {
                    state
                        .displaced_by
                        .entry(unit_id.to_string())
                        .or_default()
                        .insert(actor_id.to_string());
                }
            }
            enter_terrain_effects(state, unit_id, attacker_id);
        }
        Terrain::Mountain | Terrain::CrackedMountain => {
            apply_damage(
                state,
                unit_id,
                1,
                DamageSource::Collision,
                attacker_id,
            );
        }
        Terrain::Building => {
            damage_grid(state);
            apply_damage(
                state,
                unit_id,
                1,
                DamageSource::Collision,
                attacker_id,
            );
        }
    }
}

fn resolve_attack(
    state: &mut GameState,
    actor_id: &str,
    kind: UnitKind,
    actor_pos: Coord,
    target: Coord,
) {
    match kind {
        UnitKind::MechA | UnitKind::MechC => resolve_punch(state, actor_id, actor_pos, target),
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
        if apply_damage(
            state,
            &victim_id,
            2,
            DamageSource::Weapon,
            Some(actor_id),
        ) {
            push_unit(state, &victim_id, direction, Some(actor_id), true);
        }
    } else if terrain_at(state, target) == Some(Terrain::Building) {
        damage_grid(state);
    }
}

fn resolve_artillery(state: &mut GameState, actor_id: &str, target: Coord) {
    let center_unit = unit_id_at(state, target);
    if let Some(victim_id) = center_unit.as_deref() {
        apply_damage(state, victim_id, 1, DamageSource::Weapon, Some(actor_id));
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
            push_unit(state, &id, direction, Some(actor_id), true);
        }
    }
}

pub fn apply_act(state: &GameState, request: &ActRequest) -> Result<StepOutcome, CoreError> {
    if state.status.is_terminal() {
        return Err(CoreError::GameOver(state.status));
    }
    if state.phase == BattlePhase::Deploying {
        return Err(CoreError::DeploymentRequired);
    }
    let actor = state
        .units
        .iter()
        .find(|unit| unit.id == request.unit_id)
        .ok_or_else(|| CoreError::UnknownUnit(request.unit_id.clone()))?;
    if !actor.is_mech() {
        return Err(CoreError::NotAMech(request.unit_id.clone()));
    }
    if actor.disabled {
        return Err(CoreError::DisabledUnit(request.unit_id.clone()));
    }
    if actor.acted {
        return Err(CoreError::AlreadyActed(request.unit_id.clone()));
    }
    if request.move_to.is_none() && request.attack.is_none() && !request.repair {
        return Err(CoreError::EmptyAction(request.unit_id.clone()));
    }
    if request.repair && request.attack.is_some() {
        return Err(CoreError::InvalidRepair(format!(
            "{} cannot combine repair and attack",
            request.unit_id
        )));
    }
    let reachable = if request.move_to.is_some() {
        if actor.moved {
            return Err(CoreError::AlreadyMoved(request.unit_id.clone()));
        }
        if actor.statuses.contains(&UnitStatus::Frozen) {
            return Err(CoreError::InvalidMove(format!(
                "unit {} is frozen and cannot move",
                request.unit_id
            )));
        }
        if actor.statuses.contains(&UnitStatus::Webbed) {
            return Err(CoreError::InvalidMove(format!(
                "unit {} is webbed and cannot move",
                request.unit_id
            )));
        }
        reachable_tiles(state, &request.unit_id)?
    } else {
        Vec::new()
    };
    if let Some(target) = request.move_to {
        validate_move(state, actor, target, &reachable)?;
    }
    let actor_kind = actor.kind;
    let before_threats = building_threat_count(state);
    let mut next = state.clone();
    if let Some(target) = request.move_to {
        if let Some(index) = unit_index(&next, &request.unit_id) {
            let old_pos = next.units[index].pos;
            next.units[index].pos = target;
            next.units[index].moved = true;
            if next.units[index].move_origin.is_none() {
                next.units[index].move_origin = Some(old_pos);
            }
            enter_terrain_effects(&mut next, &request.unit_id, None);
        }
    }
    if unit_index(&next, &request.unit_id).is_some() {
        if let Some(target) = request.attack {
            let index = unit_index(&next, &request.unit_id).expect("actor exists");
            let actor_after = &next.units[index];
            if tile_has_status(&next, actor_after.pos, TileStatus::Smoke) {
                return Err(CoreError::InvalidAttack(format!(
                    "unit {} cannot attack from smoke",
                    request.unit_id
                )));
            }
            if actor_after.submerged {
                return Err(CoreError::InvalidAttack(format!(
                    "unit {} is submerged and cannot attack",
                    request.unit_id
                )));
            }
            if actor_after.statuses.contains(&UnitStatus::Frozen) {
                return Err(CoreError::InvalidAttack(format!(
                    "unit {} is frozen and cannot attack",
                    request.unit_id
                )));
            }
            let attackable = attackable_from(actor_after.kind, actor_after.pos);
            if !attackable.contains(&target) {
                return Err(CoreError::InvalidAttack(format!(
                    "{target} is not a valid attack tile for {} ({}). Valid attack tiles: {}",
                    request.unit_id,
                    weapon_name(actor_kind),
                    format_coords(&attackable)
                )));
            }
            let actor_pos = next
                .units
                .iter()
                .find(|unit| unit.id == request.unit_id)
                .expect("actor exists")
                .pos;
            resolve_attack(&mut next, &request.unit_id, actor_kind, actor_pos, target);
        } else if request.repair {
            let index = unit_index(&next, &request.unit_id).expect("actor exists");
            let actor_after = &next.units[index];
            if actor_after.submerged {
                return Err(CoreError::InvalidRepair(format!(
                    "unit {} is submerged and cannot repair",
                    request.unit_id
                )));
            }
            if let Some(index) = unit_index(&mut next, &request.unit_id) {
                let unit = &mut next.units[index];
                unit.hp = unit.hp.saturating_add(1).min(unit.max_hp);
                unit.statuses.remove(&UnitStatus::OnFire);
                unit.statuses.remove(&UnitStatus::Acid);
                unit.statuses.remove(&UnitStatus::Frozen);
            }
        }
    }
    if request.attack.is_some() || request.repair {
        if let Some(index) = unit_index(&mut next, &request.unit_id) {
            next.units[index].acted = true;
        }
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

pub fn apply_deploy(
    state: &GameState,
    placements: &BTreeMap<String, Coord>,
) -> Result<StepOutcome, CoreError> {
    if state.status.is_terminal() {
        return Err(CoreError::GameOver(state.status));
    }
    if state.phase != BattlePhase::Deploying {
        return Err(CoreError::NotDeploying);
    }
    let Some(zone) = state.deploy_zone.as_ref() else {
        return Err(CoreError::InvalidDeployment(
            "deploy zone is missing".to_string(),
        ));
    };
    let alive_mech_ids: BTreeSet<String> = state
        .units
        .iter()
        .filter(|unit| unit.is_active_mech())
        .map(|unit| unit.id.clone())
        .collect();
    for id in &alive_mech_ids {
        if !placements.contains_key(id) {
            return Err(CoreError::InvalidDeployment(format!(
                "missing deployment for {id}"
            )));
        }
    }
    for id in placements.keys() {
        if !alive_mech_ids.contains(id) {
            return Err(CoreError::InvalidDeployment(format!(
                "unknown deployment target {id}"
            )));
        }
    }
    let mut used_positions: BTreeSet<Coord> = BTreeSet::new();
    for (id, pos) in placements {
        if !pos.in_bounds() {
            return Err(CoreError::InvalidDeployment(format!(
                "deployment position {pos} for {id} is out of bounds"
            )));
        }
        if !zone.contains(pos) {
            return Err(CoreError::InvalidDeployment(format!(
                "deployment position {pos} for {id} is outside the deploy zone"
            )));
        }
        if !used_positions.insert(*pos) {
            return Err(CoreError::InvalidDeployment(format!(
                "deployment position {pos} is used more than once"
            )));
        }
        if let Some(occupant) = unit_at(state, *pos) {
            if !alive_mech_ids.contains(&occupant.id) {
                return Err(CoreError::InvalidDeployment(format!(
                    "deployment position {pos} for {id} is occupied by {}",
                    occupant.id
                )));
            }
        }
    }
    let mut next = state.clone();
    next.phase = BattlePhase::Combat;
    next.turn = 1;
    for (id, pos) in placements {
        if let Some(index) = unit_index(&mut next, id) {
            let unit = &mut next.units[index];
            unit.pos = *pos;
            unit.moved = false;
            unit.acted = false;
            unit.move_origin = None;
        }
    }
    refresh_intents_for_turn(&mut next, 1);
    next.active_spawns = spawns_for_turn(&next.spawn_schedule, 2);
    let new_tags = next.tags.difference(&state.tags).cloned().collect();
    Ok(StepOutcome {
        state: next,
        new_tags,
    })
}

pub fn apply_undo_move(state: &GameState, unit_id: &str) -> Result<StepOutcome, CoreError> {
    if state.status.is_terminal() {
        return Err(CoreError::GameOver(state.status));
    }
    if state.phase == BattlePhase::Deploying {
        return Err(CoreError::DeploymentRequired);
    }
    let index = state
        .units
        .iter()
        .position(|unit| unit.id == unit_id)
        .ok_or_else(|| CoreError::UnknownUnit(unit_id.to_string()))?;
    let unit = &state.units[index];
    if !unit.is_mech() {
        return Err(CoreError::NotAMech(unit_id.to_string()));
    }
    if unit.disabled {
        return Err(CoreError::DisabledUnit(unit_id.to_string()));
    }
    if unit.acted {
        return Err(CoreError::InvalidUndo(format!(
            "{unit_id} has already acted and cannot undo its move"
        )));
    }
    let Some(origin) = unit.move_origin else {
        return Err(CoreError::InvalidUndo(format!(
            "{unit_id} has not moved this turn"
        )));
    };
    if !unit.moved {
        return Err(CoreError::InvalidUndo(format!(
            "{unit_id} has not moved this turn"
        )));
    }
    if state
        .displaced_by
        .get(unit_id)
        .map(|displacers| !displacers.is_empty())
        .unwrap_or(false)
    {
        return Err(CoreError::InvalidUndo(format!(
            "{unit_id} was forcibly displaced and cannot undo its move"
        )));
    }
    if unit_at(state, origin).is_some() {
        return Err(CoreError::InvalidUndo(format!(
            "origin {origin} for {unit_id} is occupied"
        )));
    }
    let mut next = state.clone();
    let flying = next.units[index].traits.contains(&UnitTrait::Flying);
    let disabled = next.units[index].disabled;
    let submerged = terrain_at(&next, origin) == Some(Terrain::Water)
        && next.submerged_mechs
        && !flying
        && !disabled;
    let unit = &mut next.units[index];
    unit.pos = origin;
    unit.moved = false;
    unit.move_origin = None;
    unit.submerged = submerged;
    let new_tags = next.tags.difference(&state.tags).cloned().collect();
    Ok(StepOutcome {
        state: next,
        new_tags,
    })
}

fn reconcile_webbing(state: &mut GameState) {
    let mut valid_pairs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (target_id, webbers) in &state.webbed_by {
        let Some(target) = state.units.iter().find(|unit| {
            unit.id == *target_id && unit.is_mech() && unit.hp > 0 && !unit.disabled
        }) else {
            continue;
        };
        let mut kept = BTreeSet::new();
        for webber_id in webbers {
            let Some(webber) = state.units.iter().find(|unit| {
                unit.id == *webber_id && unit.is_enemy() && unit.hp > 0 && !unit.disabled
            }) else {
                continue;
            };
            if target.pos.manhattan(webber.pos) == 1 {
                kept.insert(webber_id.clone());
            }
        }
        if !kept.is_empty() {
            valid_pairs.insert(target_id.clone(), kept);
        }
    }
    let valid_targets: BTreeSet<String> = valid_pairs.keys().cloned().collect();
    state.webbed_by = valid_pairs;
    for unit in state.units.iter_mut() {
        if unit.statuses.contains(&UnitStatus::Webbed) && !valid_targets.contains(&unit.id) {
            unit.statuses.remove(&UnitStatus::Webbed);
        }
    }
}

fn static_intent_for(state: &GameState, enemy_id: &str, turn: u32) -> Option<Intent> {
    state
        .intent_schedule
        .get(enemy_id)
        .and_then(|intents| intents.get(turn.saturating_sub(1) as usize))
        .cloned()
}

fn enemy_can_traverse(state: &GameState, actor: &Unit, pos: Coord) -> bool {
    let Some(terrain) = terrain_at(state, pos) else {
        return false;
    };
    if actor.is_flying() {
        return true;
    }
    if !terrain.is_standable() {
        return false;
    }
    if let Some(occupant) = unit_at(state, pos) {
        if occupant.is_mech() {
            return false;
        }
    }
    true
}

fn enemy_move_tiles(state: &GameState, actor: &Unit) -> Vec<Coord> {
    if actor.disabled || actor.statuses.contains(&UnitStatus::Frozen) {
        return Vec::new();
    }
    if actor.statuses.contains(&UnitStatus::Webbed) {
        return if actor.pos.in_bounds() {
            vec![actor.pos]
        } else {
            Vec::new()
        };
    }
    let max_range = actor.move_range.max(0);
    let start = actor.pos;
    let mut distances = [[None; 6]; 6];
    if !start.in_bounds() {
        return Vec::new();
    }
    distances[start.x as usize][start.y as usize] = Some(0);
    let mut queue = VecDeque::new();
    queue.push_back(start);
    while let Some(current) = queue.pop_front() {
        let Some(distance) = distances[current.x as usize][current.y as usize] else {
            continue;
        };
        if distance >= max_range {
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
            if !enemy_can_traverse(state, actor, next) {
                continue;
            }
            distances[next.x as usize][next.y as usize] = Some(distance + 1);
            queue.push_back(next);
        }
    }
    let mut landings = Vec::new();
    for y in 0..BOARD_SIZE {
        for x in 0..BOARD_SIZE {
            let pos = Coord::new(x, y);
            let Some(distance) = distances[x as usize][y as usize] else {
                continue;
            };
            if distance > max_range {
                continue;
            }
            if pos == start {
                landings.push(pos);
                continue;
            }
            if unit_at(state, pos).is_some() {
                continue;
            }
            let terrain = terrain_at(state, pos);
            let valid_landing = if actor.is_flying() {
                matches!(
                    terrain,
                    Some(
                        Terrain::Plain
                            | Terrain::Forest
                            | Terrain::Cracked
                            | Terrain::Water
                            | Terrain::Chasm
                    )
                )
            } else {
                terrain.map(Terrain::is_standable).unwrap_or(false)
            };
            if valid_landing {
                landings.push(pos);
            }
        }
    }
    landings
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct AiScore {
    tier: i32,
    second: i32,
    third: i32,
    fourth: i32,
    fifth: i32,
}

struct AiChoice {
    landing: Coord,
    kind: AttackKind,
    damage: i32,
    dir: Direction,
    target: Option<Coord>,
    push: bool,
}

impl AiChoice {
    fn into_intent(self, order: u32) -> Intent {
        Intent {
            order,
            kind: self.kind,
            damage: self.damage,
            dir: self.dir,
            target: self.target,
            push: self.push,
        }
    }
}

fn nearest_building(state: &GameState, from: Coord) -> Option<i32> {
    let mut best: Option<i32> = None;
    for x in 0..BOARD_SIZE {
        for y in 0..BOARD_SIZE {
            let pos = Coord::new(x, y);
            if terrain_at(state, pos) != Some(Terrain::Building) {
                continue;
            }
            let distance = from.manhattan(pos);
            best = Some(best.map_or(distance, |current| current.min(distance)));
        }
    }
    best
}

fn nearest_active_mech(state: &GameState, from: Coord) -> Option<i32> {
    let mut best: Option<i32> = None;
    for unit in state.units.iter().filter(|unit| unit.is_active_mech()) {
        let distance = from.manhattan(unit.pos);
        best = Some(best.map_or(distance, |current| current.min(distance)));
    }
    best
}

fn score_ai(
    state: &GameState,
    landing: Coord,
    hits_building: bool,
    hits_mech: bool,
    hits_friendly: bool,
) -> AiScore {
    if hits_building {
        AiScore {
            tier: 2,
            second: if hits_friendly { 0 } else { 1 },
            third: 0,
            fourth: 0,
            fifth: 0,
        }
    } else if hits_mech {
        AiScore {
            tier: 1,
            second: if hits_friendly { 0 } else { 1 },
            third: 0,
            fourth: 0,
            fifth: 0,
        }
    } else {
        let third = nearest_building(state, landing)
            .map(|distance| -distance)
            .unwrap_or(-99);
        let fourth = nearest_active_mech(state, landing)
            .map(|distance| -distance)
            .unwrap_or(-99);
        AiScore {
            tier: 0,
            second: if hits_friendly { 1 } else { 0 },
            third,
            fourth,
            fifth: 0,
        }
    }
}

fn melee_hits(state: &GameState, landing: Coord, dir: Direction) -> (bool, bool, bool) {
    let target = landing.step(dir);
    if !target.in_bounds() {
        return (false, false, false);
    }
    if let Some(unit) = unit_at(state, target) {
        if unit.disabled || unit.hp <= 0 {
            return (false, false, false);
        }
        return (false, unit.is_mech(), unit.is_enemy());
    }
    if terrain_at(state, target) == Some(Terrain::Building) {
        return (true, false, false);
    }
    (false, false, false)
}

fn projectile_hits(state: &GameState, landing: Coord, dir: Direction) -> (bool, bool, bool) {
    match trace_ray(state, landing, dir, false) {
        RayHit::Unit { id, .. } => {
            let Some(unit) = state.units.iter().find(|unit| unit.id == id) else {
                return (false, false, false);
            };
            if unit.disabled || unit.hp <= 0 {
                return (false, false, false);
            }
            (false, unit.is_mech(), unit.is_enemy())
        }
        RayHit::Building(_) => (true, false, false),
        RayHit::Mountain(_) | RayHit::Clear => (false, false, false),
    }
}

fn artillery_hits(state: &GameState, target: Coord) -> (bool, bool, bool) {
    if let Some(unit) = unit_at(state, target) {
        if unit.disabled || unit.hp <= 0 {
            return (false, false, false);
        }
        return (false, unit.is_mech(), unit.is_enemy());
    }
    if terrain_at(state, target) == Some(Terrain::Building) {
        return (true, false, false);
    }
    (false, false, false)
}

fn choose_ai_action(state: &GameState, enemy_id: &str) -> Option<AiChoice> {
    let actor = state.units.iter().find(|unit| unit.id == enemy_id)?;
    if !actor.is_active_enemy() || actor.statuses.contains(&UnitStatus::Frozen) {
        return None;
    }
    let enemy_kind = actor.enemy_kind?;
    let base_damage = actor.base_damage;
    let landings = enemy_move_tiles(state, actor);
    if landings.is_empty() {
        return None;
    }
    let mut best: Option<(AiScore, AiChoice)> = None;
    for landing in landings {
        let mut hypothetical = state.clone();
        if let Some(index) = hypothetical
            .units
            .iter()
            .position(|unit| unit.id == enemy_id)
        {
            hypothetical.units[index].pos = landing;
        }
        match enemy_kind {
            EnemyKind::ArtilleryBug => {
                for y in 0..BOARD_SIZE {
                    for x in 0..BOARD_SIZE {
                        let target = Coord::new(x, y);
                        if target == landing {
                            continue;
                        }
                        let dx = target.x - landing.x;
                        let dy = target.y - landing.y;
                        let dir = if dx == 0 {
                            Direction::from_delta(0, dy.signum()).unwrap_or(Direction::North)
                        } else if dy == 0 {
                            Direction::from_delta(dx.signum(), 0).unwrap_or(Direction::North)
                        } else {
                            Direction::North
                        };
                        let (hits_building, hits_mech, hits_friendly) =
                            artillery_hits(&hypothetical, target);
                        let score = score_ai(
                            &hypothetical,
                            landing,
                            hits_building,
                            hits_mech,
                            hits_friendly,
                        );
                        let choice = AiChoice {
                            landing,
                            kind: AttackKind::Artillery,
                            damage: base_damage,
                            dir,
                            target: Some(target),
                            push: true,
                        };
                        if best
                            .as_ref()
                            .map(|(best_score, _)| score > *best_score)
                            .unwrap_or(true)
                        {
                            best = Some((score, choice));
                        }
                    }
                }
            }
            EnemyKind::MeleeBug | EnemyKind::Spitter | EnemyKind::Webber => {
                let kind = if enemy_kind == EnemyKind::Spitter {
                    AttackKind::Projectile
                } else {
                    AttackKind::Melee
                };
                for dir in Direction::ALL {
                    let (hits_building, hits_mech, hits_friendly) = if kind == AttackKind::Melee {
                        melee_hits(&hypothetical, landing, dir)
                    } else {
                        projectile_hits(&hypothetical, landing, dir)
                    };
                    let score = score_ai(
                        &hypothetical,
                        landing,
                        hits_building,
                        hits_mech,
                        hits_friendly,
                    );
                    let choice = AiChoice {
                        landing,
                        kind,
                        damage: base_damage,
                        dir,
                        target: None,
                        push: false,
                    };
                    if best
                        .as_ref()
                        .map(|(best_score, _)| score > *best_score)
                        .unwrap_or(true)
                    {
                        best = Some((score, choice));
                    }
                }
            }
        }
    }
    best.map(|(_, choice)| choice)
}

fn refresh_intents_for_turn(state: &mut GameState, turn: u32) {
    let enemy_ids: Vec<String> = state
        .units
        .iter()
        .filter(|unit| unit.is_enemy())
        .map(|unit| unit.id.clone())
        .collect();
    let mut ai_ids = Vec::new();
    let mut static_order_max: Option<u32> = None;
    for id in &enemy_ids {
        let Some(index) = unit_index(state, id) else {
            continue;
        };
        let preset = static_intent_for(state, id, turn);
        if let Some(preset) = preset {
            let unit = &state.units[index];
            let usable = unit.hp > 0
                && !unit.disabled
                && !unit.statuses.contains(&UnitStatus::Frozen)
                && !tile_has_status(state, unit.pos, TileStatus::Smoke);
            if usable {
                static_order_max = Some(
                    static_order_max.map_or(preset.order, |current| current.max(preset.order)),
                );
                state.units[index].intent = Some(preset);
            } else {
                state.units[index].intent = None;
            }
        } else {
            state.units[index].intent = None;
            let unit = &state.units[index];
            if unit.hp > 0
                && !unit.disabled
                && !unit.statuses.contains(&UnitStatus::Frozen)
                && unit.enemy_kind.is_some()
            {
                ai_ids.push(id.clone());
            }
        }
    }
    let mut next_order = static_order_max
        .map(|maximum| maximum.saturating_add(1))
        .unwrap_or(1);
    for id in ai_ids {
        let Some(choice) = choose_ai_action(state, &id) else {
            continue;
        };
        let Some(old_pos) = unit_index(state, &id).map(|index| state.units[index].pos) else {
            continue;
        };
        if choice.landing != old_pos {
            let Some(index) = unit_index(state, &id) else {
                continue;
            };
            state.units[index].pos = choice.landing;
            enter_terrain_effects(state, &id, None);
            reconcile_webbing(state);
        }
        let Some(index) = unit_index(state, &id) else {
            continue;
        };
        if state.units[index].disabled || state.units[index].hp <= 0 {
            continue;
        }
        if tile_has_status(state, state.units[index].pos, TileStatus::Smoke) {
            state.units[index].intent = None;
            continue;
        }
        let intent = choice.into_intent(next_order);
        state.units[index].intent = Some(intent);
        next_order = next_order.saturating_add(1);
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
                Terrain::Mountain | Terrain::CrackedMountain => {
                    return RayHit::Mountain(cursor)
                }
                Terrain::Plain
                | Terrain::Water
                | Terrain::Forest
                | Terrain::Cracked
                | Terrain::Chasm => {}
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
            matches!(
                trace_ray(state, unit.pos, intent.dir, false),
                RayHit::Building(_)
            )
        }
        AttackKind::Artillery => {
            let Some(target) = intent.target else {
                return false;
            };
            target.in_bounds()
                && unit_at(state, target).is_none()
                && terrain_at(state, target) == Some(Terrain::Building)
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
        apply_damage(
            state,
            &victim_id,
            intent.damage,
            DamageSource::Weapon,
            None,
        );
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
            if mech
                && matches!(
                    trace_ray(state, origin, intent.dir, true),
                    RayHit::Building(_)
                )
            {
                state.tags.insert(Tag::BodyBlock);
            }
            if enemy {
                state.tags.insert(Tag::FriendlyFire);
            }
            apply_damage(state, &id, intent.damage, DamageSource::Weapon, None);
        }
        RayHit::Building(_) => damage_grid(state),
        RayHit::Mountain(_) | RayHit::Clear => {}
    }
}

fn resolve_enemy_artillery(
    state: &mut GameState,
    _actor_id: &str,
    origin: Coord,
    intent: &Intent,
) {
    let target = intent.target.unwrap_or_else(|| origin.step(intent.dir));
    if !target.in_bounds() {
        return;
    }
    if let Some(victim_id) = unit_id_at(state, target) {
        apply_damage(
            state,
            &victim_id,
            intent.damage,
            DamageSource::Weapon,
            None,
        );
    } else if terrain_at(state, target) == Some(Terrain::Building) {
        damage_grid(state);
    }
    if intent.push {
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
                push_unit(state, &id, direction, None, false);
            }
        }
    }
}

pub fn apply_end(state: &GameState) -> Result<StepOutcome, CoreError> {
    if state.status.is_terminal() {
        return Err(CoreError::GameOver(state.status));
    }
    if state.phase == BattlePhase::Deploying {
        return Err(CoreError::DeploymentRequired);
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
        let Some(index) = unit_index(&next, &enemy_id) else {
            continue;
        };
        {
            let enemy = &next.units[index];
            if enemy.hp <= 0 || enemy.disabled {
                continue;
            }
            if enemy.statuses.contains(&UnitStatus::Frozen) {
                continue;
            }
            if tile_has_status(&next, enemy.pos, TileStatus::Smoke) {
                continue;
            }
        }
        let Some(intent) = next.units[index].intent.clone() else {
            continue;
        };
        let origin = next.units[index].pos;
        match intent.kind {
            AttackKind::Melee => resolve_enemy_melee(&mut next, origin, &intent),
            AttackKind::Projectile => resolve_enemy_projectile(&mut next, origin, &intent),
            AttackKind::Artillery => {
                resolve_enemy_artillery(&mut next, &enemy_id, origin, &intent)
            }
        }
    }
    let any_active_mech = next.units.iter().any(|unit| unit.is_active_mech());
    let any_alive_enemy = next.units.iter().any(|unit| unit.is_active_enemy());
    let future_spawn = !next.active_spawns.is_empty()
        || next
            .spawn_schedule
            .iter()
            .any(|spawn| spawn.turn > next.turn);
    if next.grid_hp <= 0 || !any_active_mech {
        next.status = GameStatus::Lose;
    } else if next.turn >= next.max_turns || (!any_alive_enemy && !future_spawn) {
        next.status = GameStatus::Win;
        if next.illegal_commands == 0 {
            next.tags.insert(Tag::CleanHands);
        }
    } else {
        next.turn = next.turn.saturating_add(1);
        let pending = std::mem::take(&mut next.active_spawns);
        let mut pending_sorted = pending;
        pending_sorted.sort_by(|left, right| {
            left.pos
                .y
                .cmp(&right.pos.y)
                .then(left.pos.x.cmp(&right.pos.x))
                .then(left.id.cmp(&right.id))
        });
        for spawn in pending_sorted {
            let standable = matches!(
                terrain_at(&next, spawn.pos),
                Some(Terrain::Plain | Terrain::Forest | Terrain::Cracked)
            );
            if !standable {
                continue;
            }
            if let Some(occupant_id) = unit_id_at(&next, spawn.pos) {
                let occupant_is_mech = next
                    .units
                    .iter()
                    .find(|unit| unit.id == occupant_id)
                    .map(|unit| unit.is_mech())
                    .unwrap_or(false);
                if occupant_is_mech {
                    next.tags.insert(Tag::SpawnBlock);
                }
                apply_damage(
                    &mut next,
                    &occupant_id,
                    1,
                    DamageSource::SpawnBlock,
                    None,
                );
                continue;
            }
            next.units.push(Unit {
                id: spawn.id.clone(),
                side: Side::Enemy,
                kind: UnitKind::Enemy,
                hp: spawn.hp,
                max_hp: spawn.hp,
                pos: spawn.pos,
                moved: false,
                acted: false,
                move_origin: None,
                intent: None,
                move_range: spawn.move_range,
                base_damage: spawn.base_damage,
                enemy_kind: Some(spawn.enemy_kind),
                traits: spawn.traits.clone(),
                statuses: BTreeSet::new(),
                submerged: false,
                disabled: false,
            });
        }
        let fire_indices: Vec<usize> = next
            .units
            .iter()
            .enumerate()
            .filter(|(_, unit)| {
                !unit.disabled
                    && unit.hp > 0
                    && !unit.traits.contains(&UnitTrait::Flying)
                    && next
                        .tile_statuses
                        .get(&unit.pos)
                        .map(|statuses| statuses.contains(&TileStatus::Fire))
                        .unwrap_or(false)
            })
            .map(|(index, _)| index)
            .collect();
        for index in fire_indices {
            next.units[index].statuses.insert(UnitStatus::OnFire);
        }
        let burning_ids: Vec<String> = next
            .units
            .iter()
            .filter(|unit| {
                !unit.disabled && unit.hp > 0 && unit.statuses.contains(&UnitStatus::OnFire)
            })
            .map(|unit| unit.id.clone())
            .collect();
        for id in burning_ids {
            if unit_index(&next, &id).is_some() {
                apply_damage(&mut next, &id, 1, DamageSource::Fire, None);
            }
        }
        reconcile_webbing(&mut next);
        let new_turn = next.turn;
        refresh_intents_for_turn(&mut next, new_turn);
        let preview = spawns_for_turn(&next.spawn_schedule, new_turn.saturating_add(1));
        next.active_spawns = preview;
        for unit in next.units.iter_mut().filter(|unit| unit.is_mech()) {
            unit.moved = false;
            unit.acted = false;
            unit.move_origin = None;
        }
        next.displaced_by.clear();
        reconcile_webbing(&mut next);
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
