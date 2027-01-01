use crate::format::format_coords;
use crate::model::{
    ActRequest, AttackKind, BattlePhase, Coord, CoreError, DeployOutcome, Direction, EndEnemyOutcome,
    EndOutcome, EndResolution, EndSpawnOutcome, EndStep, EnemyKind, GameState, GameStatus,
    HazardEvent, Intent, Level, OpeningEnemy, OpeningPlacement, OpeningReport, OpeningSkipReason,
    OpeningStep, OpeningStepOutcome, PendingSpawn, Side, SpawnConfig, SpawnSkipReason, StepOutcome,
    Tag, Terrain, TileStatus, Unit, UnitKind, UnitStatus, UnitTrait, WeaponKind, BOARD_SIZE,
    END_RESOLUTION_VERSION, OPENING_REPORT_VERSION,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DamageSource {
    Weapon,
    Collision,
    Fire,
    SpawnBlock,
    Hazard,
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

fn pending_hazards_for(hazards: &[HazardEvent], turn: u32) -> Vec<HazardEvent> {
    let next_turn = turn.saturating_add(1);
    hazards
        .iter()
        .filter(|hazard| {
            let hazard_turn = hazard.turn();
            hazard_turn == turn || hazard_turn == next_turn
        })
        .cloned()
        .collect()
}

pub fn new_game(level: &Level) -> Result<GameState, CoreError> {
    level.validate()?;
    let terrain = build_terrain(level)?;
    let mut building_hp = BTreeMap::new();
    for x in 0..BOARD_SIZE {
        for y in 0..BOARD_SIZE {
            if terrain[x as usize][y as usize] == Terrain::Building {
                building_hp.insert(Coord::new(x, y), 1);
            }
        }
    }
    for config in &level.building_hp {
        building_hp.insert(config.pos, config.hp);
    }
    let mut units = Vec::new();
    for mech in level.effective_mechs() {
        let kind = mech.effective_kind();
        let effective_weapon = mech.effective_weapon();
        let default_weapon = WeaponKind::default_for_kind(kind);
        let weapon = if effective_weapon == default_weapon
            && matches!(effective_weapon, WeaponKind::Punch | WeaponKind::Artillery)
        {
            None
        } else {
            Some(effective_weapon)
        };
        let hp = mech.effective_hp();
        units.push(Unit {
            id: mech.id.clone(),
            side: Side::Mech,
            kind,
            hp,
            max_hp: hp,
            pos: mech.pos,
            moved: false,
            acted: false,
            move_origin: None,
            intent: None,
            weapon,
            move_range: mech.effective_move_range(),
            base_damage: 0,
            enemy_kind: None,
            traits: mech.traits.clone(),
            statuses: BTreeSet::new(),
            submerged: false,
            disabled: false,
        });
    }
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
            weapon: None,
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
    let mut hazards = level.hazards.clone();
    hazards.sort_by(|left, right| left.turn().cmp(&right.turn()));
    let deploying = level.deploy_zone.is_some();
    let active_spawns = if deploying {
        Vec::new()
    } else {
        spawns_for_turn(&spawn_schedule, 2)
    };
    let pending_hazards = if deploying {
        Vec::new()
    } else {
        pending_hazards_for(&hazards, 1)
    };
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
        tile_statuses: BTreeMap::new(),
        active_spawns,
        spawn_schedule,
        building_hp,
        hazards,
        pending_hazards,
        webbed_by: BTreeMap::new(),
        deploy_zone: level.deploy_zone.clone(),
        submerged_mechs: level.submerged_mechs,
        disabled_mechs: level.disabled_mechs,
    };
    for config in &level.tile_statuses {
        for status in &config.statuses {
            add_tile_status(&mut state, config.pos, *status);
        }
    }
    if deploying {
        for unit in state.units.iter_mut().filter(|unit| unit.is_enemy()) {
            unit.intent = None;
        }
    } else {
        refresh_intents_for_turn(&mut state, 1);
        execute_enemy_start_phase(&mut state, |_, _, _| {});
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
    if actor.traits.contains(&UnitTrait::Flying) || actor.traits.contains(&UnitTrait::Leap) {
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

fn orthogonal_direction(origin: Coord, target: Coord) -> Option<Direction> {
    let dx = target.x - origin.x;
    let dy = target.y - origin.y;
    if dx == 0 && dy == 0 {
        return None;
    }
    if dx != 0 && dy != 0 {
        return None;
    }
    if dx == 0 {
        Direction::from_delta(0, dy.signum())
    } else {
        Direction::from_delta(dx.signum(), 0)
    }
}

fn ray_tiles_from(pos: Coord) -> Vec<Coord> {
    let mut tiles = Vec::new();
    for direction in Direction::ALL {
        let mut cursor = pos.step(direction);
        while cursor.in_bounds() {
            tiles.push(cursor);
            cursor = cursor.step(direction);
        }
    }
    tiles.sort();
    tiles.dedup();
    tiles
}

fn attackable_from(
    state: &GameState,
    weapon: WeaponKind,
    pos: Coord,
    actor_id: &str,
) -> Vec<Coord> {
    let mut tiles = Vec::new();
    match weapon {
        WeaponKind::Punch => {
            for direction in Direction::ALL {
                let target = pos.step(direction);
                if target.in_bounds() {
                    tiles.push(target);
                }
            }
        }
        WeaponKind::Artillery => {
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
        WeaponKind::Cannon | WeaponKind::Grapple | WeaponKind::Laser => {
            tiles = ray_tiles_from(pos);
        }
        WeaponKind::Swap => {
            for unit in &state.units {
                if unit.id == actor_id || unit.pos == pos {
                    continue;
                }
                if unit.hp <= 0 || unit.disabled {
                    continue;
                }
                let aligned = unit.pos.x == pos.x || unit.pos.y == pos.y;
                if aligned || pos.manhattan(unit.pos) <= 3 {
                    tiles.push(unit.pos);
                }
            }
        }
        WeaponKind::SmokePulse => {
            tiles.push(pos);
            for direction in Direction::ALL {
                let (dx, dy) = direction.delta();
                for distance in 1..=2 {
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
    Ok(attackable_from(
        state,
        actor.effective_weapon(),
        actor.pos,
        &actor.id,
    ))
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

fn hit_building(state: &mut GameState, pos: Coord, hits: i32) {
    if terrain_at(state, pos) != Some(Terrain::Building) {
        return;
    }
    let hits = hits.max(0);
    state.grid_hp = state.grid_hp.saturating_sub(hits).max(0);
    let remaining = {
        let hp = state.building_hp.entry(pos).or_insert(1);
        *hp = hp.saturating_sub(hits);
        *hp
    };
    if remaining <= 0 {
        set_terrain(state, pos, Terrain::Plain);
    }
}

fn damage_mountain(state: &mut GameState, pos: Coord, hits: i32) {
    for _ in 0..hits.max(0) {
        let Some(terrain) = terrain_at(state, pos) else {
            break;
        };
        let next = match terrain {
            Terrain::Mountain => Terrain::CrackedMountain,
            Terrain::CrackedMountain => Terrain::Plain,
            _ => break,
        };
        state.terrain[pos.x as usize][pos.y as usize] = next;
    }
}

fn add_tile_status(state: &mut GameState, pos: Coord, status: TileStatus) {
    if !pos.in_bounds() {
        return;
    }
    if status == TileStatus::Fire {
        if terrain_at(state, pos) == Some(Terrain::Water) {
            return;
        }
        if terrain_at(state, pos) == Some(Terrain::Forest) {
            set_terrain(state, pos, Terrain::Plain);
        }
    }
    state
        .tile_statuses
        .entry(pos)
        .or_default()
        .insert(status);
    if status == TileStatus::Smoke {
        for unit in state.units.iter_mut() {
            if unit.pos == pos && unit.is_enemy() {
                unit.intent = None;
            }
        }
    }
}

fn set_terrain(state: &mut GameState, pos: Coord, terrain: Terrain) {
    if !pos.in_bounds() {
        return;
    }
    state.terrain[pos.x as usize][pos.y as usize] = terrain;
    if terrain == Terrain::Water {
        let remove_entry = if let Some(statuses) = state.tile_statuses.get_mut(&pos) {
            statuses.remove(&TileStatus::Fire);
            statuses.is_empty()
        } else {
            false
        };
        if remove_entry {
            state.tile_statuses.remove(&pos);
        }
    }
    if terrain != Terrain::Building {
        state.building_hp.remove(&pos);
    }
}

fn ignite_forest(state: &mut GameState, pos: Coord) {
    if terrain_at(state, pos) != Some(Terrain::Forest) {
        return;
    }
    set_terrain(state, pos, Terrain::Plain);
    add_tile_status(state, pos, TileStatus::Fire);
}

fn collapse_cracked(state: &mut GameState, pos: Coord, attacker_id: Option<&str>) {
    if terrain_at(state, pos) != Some(Terrain::Cracked) {
        return;
    }
    set_terrain(state, pos, Terrain::Chasm);
    let Some(occupant_id) = unit_id_at(state, pos) else {
        return;
    };
    let flying = state
        .units
        .iter()
        .find(|unit| unit.id == occupant_id)
        .map(|unit| unit.is_flying())
        .unwrap_or(false);
    if flying {
        return;
    }
    let is_enemy = state
        .units
        .iter()
        .find(|unit| unit.id == occupant_id)
        .map(|unit| unit.is_enemy())
        .unwrap_or(false);
    if is_enemy {
        state.tags.insert(Tag::WaterKill);
    }
    kill_and_remove(state, &occupant_id, attacker_id, DamageSource::Collision);
}

fn hit_terrain_from_weapon(state: &mut GameState, pos: Coord, attacker_id: Option<&str>) {
    match terrain_at(state, pos) {
        Some(Terrain::Building) => hit_building(state, pos, 1),
        Some(Terrain::Mountain | Terrain::CrackedMountain) => damage_mountain(state, pos, 1),
        Some(Terrain::Forest) => ignite_forest(state, pos),
        Some(Terrain::Cracked) => collapse_cracked(state, pos, attacker_id),
        _ => {}
    }
}

fn resolve_airstrike(state: &mut GameState, tiles: &[Coord], damage: i32, lethal: bool) {
    for &pos in tiles {
        let victim_ids: Vec<String> = state
            .units
            .iter()
            .filter(|unit| unit.pos == pos && !unit.disabled && unit.hp > 0)
            .map(|unit| unit.id.clone())
            .collect();
        for victim_id in victim_ids {
            let Some(index) = unit_index(state, &victim_id) else {
                continue;
            };
            if state.units[index].disabled || state.units[index].hp <= 0 {
                continue;
            }
            if lethal {
                kill_and_remove(state, &victim_id, None, DamageSource::Hazard);
            } else if damage > 0 {
                apply_damage(
                    state,
                    &victim_id,
                    damage,
                    DamageSource::Hazard,
                    None,
                );
            }
        }
        let hits = damage.max(1);
        match terrain_at(state, pos) {
            Some(Terrain::Building) => {
                if lethal {
                    let remaining = state.building_hp.get(&pos).copied().unwrap_or(1).max(1);
                    hit_building(state, pos, remaining);
                } else {
                    hit_building(state, pos, hits);
                }
            }
            Some(Terrain::Mountain | Terrain::CrackedMountain) => {
                damage_mountain(state, pos, hits);
            }
            Some(Terrain::Forest) => {
                if lethal || damage > 0 {
                    ignite_forest(state, pos);
                }
            }
            Some(Terrain::Cracked) => collapse_cracked(state, pos, None),
            _ => {}
        }
    }
}

fn resolve_tidal_wave(state: &mut GameState, tiles: &[Coord]) {
    for &pos in tiles {
        set_terrain(state, pos, Terrain::Water);
        let occupant_ids: Vec<String> = state
            .units
            .iter()
            .filter(|unit| unit.pos == pos)
            .map(|unit| unit.id.clone())
            .collect();
        for unit_id in occupant_ids {
            let Some(index) = unit_index(state, &unit_id) else {
                continue;
            };
            if state.units[index].disabled || state.units[index].hp <= 0 {
                remove_unit(state, &unit_id);
                continue;
            }
            let flying = state.units[index].traits.contains(&UnitTrait::Flying);
            if flying {
                state.units[index].submerged = false;
                state.units[index].statuses.remove(&UnitStatus::OnFire);
            } else if state.units[index].is_enemy() {
                state.tags.insert(Tag::WaterKill);
                kill_and_remove(state, &unit_id, None, DamageSource::Hazard);
            } else {
                let is_mech = state.units[index].is_mech();
                let active = state.units[index].hp > 0 && !state.units[index].disabled;
                if is_mech && state.submerged_mechs && active {
                    state.units[index].submerged = true;
                    state.units[index].statuses.remove(&UnitStatus::OnFire);
                } else {
                    remove_unit(state, &unit_id);
                }
            }
        }
    }
}

fn resolve_hazard(state: &mut GameState, hazard: &HazardEvent) {
    let tiles = hazard.affected_tiles();
    match hazard {
        HazardEvent::Airstrike {
            damage, lethal, ..
        } => resolve_airstrike(state, &tiles, *damage, *lethal),
        HazardEvent::TidalWave { .. } => resolve_tidal_wave(state, &tiles),
    }
}

fn enter_terrain_effects(state: &mut GameState, unit_id: &str, attacker_id: Option<&str>) {
    let Some(index) = unit_index(state, unit_id) else {
        return;
    };
    if state.units[index].disabled || state.units[index].hp <= 0 {
        let pos = state.units[index].pos;
        if matches!(terrain_at(state, pos), Some(Terrain::Water | Terrain::Chasm)) {
            remove_unit(state, unit_id);
        }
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
        reconcile_webbing(state);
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
            if actor_is_mech {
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
            hit_building(state, destination, 1);
            apply_damage(
                state,
                unit_id,
                1,
                DamageSource::Collision,
                attacker_id,
            );
        }
    }
    reconcile_webbing(state);
}

fn resolve_attack(
    state: &mut GameState,
    actor_id: &str,
    weapon: WeaponKind,
    actor_pos: Coord,
    target: Coord,
) {
    match weapon {
        WeaponKind::Punch => resolve_punch(state, actor_id, actor_pos, target),
        WeaponKind::Cannon => resolve_cannon(state, actor_id, actor_pos, target),
        WeaponKind::Artillery => resolve_artillery(state, actor_id, target),
        WeaponKind::Grapple => resolve_grapple(state, actor_id, actor_pos, target),
        WeaponKind::Swap => resolve_swap(state, actor_id, target),
        WeaponKind::Laser => resolve_laser(state, actor_id, actor_pos, target),
        WeaponKind::SmokePulse => resolve_smoke_pulse(state, actor_id, actor_pos, target),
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
    } else {
        hit_terrain_from_weapon(state, target, Some(actor_id));
    }
}

fn resolve_cannon(state: &mut GameState, actor_id: &str, actor_pos: Coord, target: Coord) {
    let Some(direction) = orthogonal_direction(actor_pos, target) else {
        return;
    };
    match trace_ray(state, actor_pos, direction, false) {
        RayHit::Unit { id, .. } => {
            if apply_damage(state, &id, 1, DamageSource::Weapon, Some(actor_id)) {
                push_unit(state, &id, direction, Some(actor_id), true);
            }
        }
        RayHit::Building(pos) => hit_building(state, pos, 1),
        RayHit::Mountain(pos) => damage_mountain(state, pos, 1),
        RayHit::Clear => {}
    }
}

fn resolve_grapple(state: &mut GameState, actor_id: &str, actor_pos: Coord, target: Coord) {
    let Some(direction) = orthogonal_direction(actor_pos, target) else {
        return;
    };
    match trace_ray(state, actor_pos, direction, false) {
        RayHit::Unit { id, .. } => {
            let destination = actor_pos.step(direction);
            let Some(victim_index) = unit_index(state, &id) else {
                return;
            };
            if state.units[victim_index].disabled {
                reconcile_webbing(state);
                return;
            }
            let destination_free = unit_at(state, destination).is_none();
            if state.units[victim_index].pos != destination && destination_free {
                state.units[victim_index].pos = destination;
                state
                    .displaced_by
                    .entry(id.clone())
                    .or_default()
                    .insert(actor_id.to_string());
                enter_terrain_effects(state, &id, Some(actor_id));
            }
            reconcile_webbing(state);
        }
        RayHit::Building(blocker) | RayHit::Mountain(blocker) => {
            let (dx, dy) = direction.delta();
            let Some(opposite) = Direction::from_delta(-dx, -dy) else {
                return;
            };
            let destination = blocker.step(opposite);
            let old_pos = actor_pos;
            let Some(index) = unit_index(state, actor_id) else {
                return;
            };
            state.units[index].pos = destination;
            enter_terrain_effects(state, actor_id, Some(actor_id));
            if let Some(index) = unit_index(state, actor_id) {
                state.units[index].moved = true;
                if state.units[index].move_origin.is_none() {
                    state.units[index].move_origin = Some(old_pos);
                }
            }
            reconcile_webbing(state);
        }
        RayHit::Clear => {}
    }
}

fn resolve_swap(state: &mut GameState, actor_id: &str, target: Coord) {
    let Some(target_id) = unit_id_at(state, target) else {
        return;
    };
    if target_id == actor_id {
        return;
    }
    let target_disabled = state
        .units
        .iter()
        .find(|unit| unit.id == target_id)
        .map(|unit| unit.disabled || unit.hp <= 0)
        .unwrap_or(true);
    if target_disabled {
        return;
    }
    let Some(actor_index) = unit_index(state, actor_id) else {
        return;
    };
    let Some(target_index) = unit_index(state, &target_id) else {
        return;
    };
    let actor_old = state.units[actor_index].pos;
    let target_old = state.units[target_index].pos;
    state.units[actor_index].pos = target_old;
    state.units[target_index].pos = actor_old;
    state
        .displaced_by
        .entry(target_id.clone())
        .or_default()
        .insert(actor_id.to_string());
    state.units[actor_index].moved = true;
    if state.units[actor_index].move_origin.is_none() {
        state.units[actor_index].move_origin = Some(actor_old);
    }
    state.units[actor_index].acted = true;
    enter_terrain_effects(state, actor_id, Some(actor_id));
    if unit_index(state, &target_id).is_some() {
        enter_terrain_effects(state, &target_id, Some(actor_id));
    }
    reconcile_webbing(state);
}

fn resolve_laser(state: &mut GameState, actor_id: &str, actor_pos: Coord, target: Coord) {
    let Some(direction) = orthogonal_direction(actor_pos, target) else {
        return;
    };
    let mut cursor = actor_pos.step(direction);
    while cursor.in_bounds() {
        if let Some(victim_id) = unit_id_at(state, cursor) {
            let disabled = state
                .units
                .iter()
                .find(|unit| unit.id == victim_id)
                .map(|unit| unit.disabled)
                .unwrap_or(true);
            if !disabled {
                apply_damage(state, &victim_id, 2, DamageSource::Weapon, Some(actor_id));
            }
            cursor = cursor.step(direction);
            continue;
        }
        match terrain_at(state, cursor) {
            Some(Terrain::Building) => hit_building(state, cursor, 1),
            Some(Terrain::Mountain | Terrain::CrackedMountain) => {
                damage_mountain(state, cursor, 1);
                break;
            }
            Some(Terrain::Forest) => ignite_forest(state, cursor),
            Some(Terrain::Cracked) => collapse_cracked(state, cursor, Some(actor_id)),
            _ => {}
        }
        cursor = cursor.step(direction);
    }
    reconcile_webbing(state);
}

fn resolve_smoke_pulse(state: &mut GameState, actor_id: &str, actor_pos: Coord, target: Coord) {
    if target != actor_pos {
        let Some(direction) = orthogonal_direction(actor_pos, target) else {
            return;
        };
        add_tile_status(state, target, TileStatus::Smoke);
        if let Some(unit_id) = unit_id_at(state, target) {
            if unit_id != actor_id {
                push_unit(state, &unit_id, direction, Some(actor_id), true);
            }
        }
    } else {
        add_tile_status(state, actor_pos, TileStatus::Smoke);
        for direction in Direction::ALL {
            let neighbor = actor_pos.step(direction);
            if neighbor.in_bounds() {
                add_tile_status(state, neighbor, TileStatus::Smoke);
            }
        }
        let mut neighbors: Vec<(Direction, String)> = Vec::new();
        for direction in Direction::ALL {
            let neighbor = actor_pos.step(direction);
            if !neighbor.in_bounds() {
                continue;
            }
            if let Some(unit_id) = unit_id_at(state, neighbor) {
                if unit_id != actor_id {
                    neighbors.push((direction, unit_id));
                }
            }
        }
        for (direction, unit_id) in neighbors {
            if unit_index(state, &unit_id).is_some() {
                push_unit(state, &unit_id, direction, Some(actor_id), true);
            }
        }
    }
    reconcile_webbing(state);
}

fn resolve_artillery(state: &mut GameState, actor_id: &str, target: Coord) {
    let center_unit = unit_id_at(state, target);
    if let Some(victim_id) = center_unit.as_deref() {
        apply_damage(state, victim_id, 1, DamageSource::Weapon, Some(actor_id));
    } else {
        hit_terrain_from_weapon(state, target, Some(actor_id));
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
            let weapon = actor_after.effective_weapon();
            let actor_pos = actor_after.pos;
            let attackable = attackable_from(&next, weapon, actor_pos, &request.unit_id);
            if !attackable.contains(&target) {
                return Err(CoreError::InvalidAttack(format!(
                    "{target} is not a valid attack tile for {} ({}). Valid attack tiles: {}",
                    request.unit_id,
                    weapon.as_str(),
                    format_coords(&attackable)
                )));
            }
            resolve_attack(&mut next, &request.unit_id, weapon, actor_pos, target);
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
    reconcile_webbing(&mut next);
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

pub fn apply_deploy_with_opening(
    state: &GameState,
    placements: &BTreeMap<String, Coord>,
) -> Result<DeployOutcome, CoreError> {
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
    let initial_enemies: Vec<OpeningEnemy> = state
        .units
        .iter()
        .filter(|unit| unit.is_enemy())
        .map(|unit| OpeningEnemy {
            unit_id: unit.id.clone(),
            enemy_kind: unit.enemy_kind,
            pos: unit.pos,
            hp: unit.hp,
            max_hp: unit.max_hp,
        })
        .collect();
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
    next.active_spawns.clear();
    next.pending_hazards.clear();
    refresh_intents_for_turn(&mut next, 1);
    let state_before_opening = next.clone();
    let placements_report: Vec<OpeningPlacement> = state_before_opening
        .units
        .iter()
        .filter(|unit| unit.is_mech() && placements.contains_key(&unit.id))
        .map(|unit| OpeningPlacement {
            unit_id: unit.id.clone(),
            pos: unit.pos,
            unit: unit.clone(),
        })
        .collect();
    let mut steps = Vec::new();
    execute_enemy_start_phase(&mut next, |actor_id, after_state, activation| {
        let intent = match &activation {
            EnemyStartActivation::Resolved { intent, .. } => Some(intent.clone()),
            EnemyStartActivation::Skipped { intent, .. } => intent.clone(),
        };
        let outcome = match activation {
            EnemyStartActivation::Resolved { .. } => OpeningStepOutcome::Resolved {
                state_after: after_state.clone(),
            },
            EnemyStartActivation::Skipped { reason, .. } => {
                OpeningStepOutcome::Skipped { reason }
            }
        };
        steps.push(OpeningStep {
            actor_id: actor_id.to_string(),
            intent,
            outcome,
        });
    });
    let any_active_mech = next.units.iter().any(|unit| unit.is_active_mech());
    if next.grid_hp <= 0 || !any_active_mech {
        next.status = GameStatus::Lose;
    }
    let state_after_opening = next.clone();
    let final_status = next.status;
    if final_status == GameStatus::Playing {
        next.active_spawns = spawns_for_turn(&next.spawn_schedule, 2);
        next.pending_hazards = pending_hazards_for(&next.hazards, 1);
    }
    let new_tags = next.tags.difference(&state.tags).cloned().collect();
    let outcome = StepOutcome {
        state: next,
        new_tags,
    };
    let opening = OpeningReport {
        version: OPENING_REPORT_VERSION,
        initial_enemies,
        placements: placements_report,
        state_before_opening,
        state_after_opening,
        steps,
        final_status,
    };
    Ok(DeployOutcome { outcome, opening })
}

pub fn apply_deploy(
    state: &GameState,
    placements: &BTreeMap<String, Coord>,
) -> Result<StepOutcome, CoreError> {
    apply_deploy_with_opening(state, placements).map(|deployed| deployed.outcome)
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
    if actor.is_flying() || actor.traits.contains(&UnitTrait::Leap) {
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
    attack: bool,
}

impl AiChoice {
    fn into_intent(self, order: u32, current: Coord) -> Intent {
        Intent {
            order,
            kind: self.kind,
            damage: self.damage,
            dir: self.dir,
            target: self.target,
            push: self.push,
            move_to: if self.landing == current { None } else { Some(self.landing) },
            attack: self.attack,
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
    aim: Option<Coord>,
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
            second: if hits_friendly { 0 } else { 1 },
            third,
            fourth,
            fifth: aim
                .map(|tile| -nearest_target_distance(state, tile))
                .unwrap_or(-99),
        }
    }
}

fn nearest_target_distance(state: &GameState, from: Coord) -> i32 {
    let building = nearest_building(state, from).unwrap_or(99);
    let mech = nearest_active_mech(state, from).unwrap_or(99);
    building.min(mech)
}

fn projectile_aim_tile(state: &GameState, landing: Coord, dir: Direction) -> Option<Coord> {
    match trace_ray(state, landing, dir, false) {
        RayHit::Unit { pos, .. } | RayHit::Building(pos) | RayHit::Mountain(pos) => Some(pos),
        RayHit::Clear => {
            let mut cur = landing;
            loop {
                let next = cur.step(dir);
                if !next.in_bounds() {
                    return if cur == landing { None } else { Some(cur) };
                }
                cur = next;
            }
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
                            Some(target),
                        );
                        let choice = AiChoice {
                            landing,
                            kind: AttackKind::Artillery,
                            damage: base_damage,
                            dir,
                            target: Some(target),
                            push: true,
                            attack: hits_building || hits_mech,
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
                    let aim = if kind == AttackKind::Melee {
                        let target = landing.step(dir);
                        if target.in_bounds() { Some(target) } else { None }
                    } else {
                        projectile_aim_tile(&hypothetical, landing, dir)
                    };
                    let score = score_ai(
                        &hypothetical,
                        landing,
                        hits_building,
                        hits_mech,
                        hits_friendly,
                        aim,
                    );
                    let choice = AiChoice {
                        landing,
                        kind,
                        damage: base_damage,
                        dir,
                        target: None,
                        push: false,
                        attack: hits_building || hits_mech,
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
        let Some(index) = unit_index(state, &id) else {
            continue;
        };
        let old_pos = state.units[index].pos;
        if state.units[index].disabled || state.units[index].hp <= 0 {
            continue;
        }
        if tile_has_status(state, old_pos, TileStatus::Smoke) {
            state.units[index].intent = None;
            continue;
        }
        let intent = choice.into_intent(next_order, old_pos);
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

pub(crate) fn intent_effective_origin(state: &GameState, unit: &Unit, intent: &Intent) -> Coord {
    let anchor = unit.pos;
    let Some(dest) = intent.move_to.filter(|pos| pos.in_bounds()) else {
        return anchor;
    };
    if dest == anchor || unit.disabled || unit.hp <= 0 {
        return anchor;
    }
    if unit.statuses.contains(&UnitStatus::Frozen)
        || unit.statuses.contains(&UnitStatus::Webbed)
    {
        return anchor;
    }
    if enemy_move_tiles(state, unit).contains(&dest) {
        dest
    } else {
        anchor
    }
}

fn intent_threatens_building(state: &GameState, unit: &Unit, intent: &Intent) -> bool {
    if !intent.attack {
        return false;
    }
    let origin = intent_effective_origin(state, unit, intent);
    match intent.kind {
        AttackKind::Melee => {
            let target = origin.step(intent.dir);
            target.in_bounds()
                && unit_at(state, target).is_none()
                && terrain_at(state, target) == Some(Terrain::Building)
        }
        AttackKind::Projectile => {
            matches!(
                trace_ray(state, origin, intent.dir, false),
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
        hit_building(state, target, 1);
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
        RayHit::Building(pos) => hit_building(state, pos, 1),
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
    } else {
        hit_terrain_from_weapon(state, target, None);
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

enum EnemyActivation {
    Resolved {
        intent: Intent,
    },
    Skipped {
        reason: OpeningSkipReason,
        intent: Option<Intent>,
    },
}

enum EnemyStartActivation {
    Resolved {
        intent: Intent,
        moved: bool,
        webbed_target: Option<String>,
    },
    Skipped {
        reason: OpeningSkipReason,
        intent: Option<Intent>,
    },
}

fn enemy_activation_order(state: &GameState) -> Vec<(u32, usize, String)> {
    let mut order: Vec<(u32, usize, String)> = state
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
    order
}

fn enemy_skip_reason(state: &GameState, enemy: &Unit) -> Option<OpeningSkipReason> {
    if enemy.hp <= 0 {
        return Some(OpeningSkipReason::Dead);
    }
    if enemy.disabled {
        return Some(OpeningSkipReason::Disabled);
    }
    if enemy.statuses.contains(&UnitStatus::Frozen) {
        return Some(OpeningSkipReason::Frozen);
    }
    if tile_has_status(state, enemy.pos, TileStatus::Smoke) {
        return Some(OpeningSkipReason::Smoke);
    }
    if enemy.intent.is_none() {
        return Some(OpeningSkipReason::NoIntent);
    }
    None
}

fn execute_enemy_phase<F>(state: &mut GameState, mut on_step: F)
where
    F: FnMut(&str, &GameState, EnemyActivation),
{
    for (_, _, enemy_id) in enemy_activation_order(state) {
        let Some(index) = unit_index(state, &enemy_id) else {
            on_step(
                &enemy_id,
                state,
                EnemyActivation::Skipped {
                    reason: OpeningSkipReason::Dead,
                    intent: None,
                },
            );
            continue;
        };
        let intent = state.units[index].intent.clone();
        if let Some(reason) = enemy_skip_reason(state, &state.units[index]) {
            on_step(
                &enemy_id,
                state,
                EnemyActivation::Skipped { reason, intent },
            );
            continue;
        }
        let Some(intent) = intent else {
            continue;
        };
        let origin = state.units[index].pos;
        if intent.attack {
            match intent.kind {
                AttackKind::Melee => resolve_enemy_melee(state, origin, &intent),
                AttackKind::Projectile => resolve_enemy_projectile(state, origin, &intent),
                AttackKind::Artillery => {
                    resolve_enemy_artillery(state, &enemy_id, origin, &intent)
                }
            }
        }
        reconcile_webbing(state);
        on_step(&enemy_id, state, EnemyActivation::Resolved { intent });
    }
}

fn execute_enemy_start_phase<F>(state: &mut GameState, mut on_step: F)
where
    F: FnMut(&str, &GameState, EnemyStartActivation),
{
    for (_, _, enemy_id) in enemy_activation_order(state) {
        let Some(index) = unit_index(state, &enemy_id) else {
            on_step(
                &enemy_id,
                state,
                EnemyStartActivation::Skipped {
                    reason: OpeningSkipReason::Dead,
                    intent: None,
                },
            );
            continue;
        };
        let intent = state.units[index].intent.clone();
        if let Some(reason) = enemy_skip_reason(state, &state.units[index]) {
            on_step(
                &enemy_id,
                state,
                EnemyStartActivation::Skipped { reason, intent },
            );
            continue;
        }
        let Some(mut intent) = intent else {
            continue;
        };
        let dest = intent_effective_origin(state, &state.units[index], &intent);
        let mut moved = false;
        if dest != state.units[index].pos {
            state.units[index].pos = dest;
            moved = true;
            enter_terrain_effects(state, &enemy_id, None);
            reconcile_webbing(state);
        }
        let Some(index) = unit_index(state, &enemy_id) else {
            on_step(
                &enemy_id,
                state,
                EnemyStartActivation::Skipped {
                    reason: OpeningSkipReason::Dead,
                    intent: Some(intent),
                },
            );
            continue;
        };
        if let Some(reason) = enemy_skip_reason(state, &state.units[index]) {
            if let Some(unit_intent) = state.units[index].intent.as_mut() {
                unit_intent.move_to = None;
            }
            intent.move_to = None;
            on_step(
                &enemy_id,
                state,
                EnemyStartActivation::Skipped {
                    reason,
                    intent: Some(intent),
                },
            );
            continue;
        }
        if let Some(unit_intent) = state.units[index].intent.as_mut() {
            unit_intent.move_to = None;
        }
        intent.move_to = None;
        let mut webbed_target = None;
        if state.units[index].enemy_kind == Some(EnemyKind::Webber)
            && intent.kind == AttackKind::Melee
            && intent.attack
        {
            let target_pos = state.units[index].pos.step(intent.dir);
            if let Some(target) = state
                .units
                .iter()
                .find(|unit| unit.pos == target_pos && unit.is_active_mech())
            {
                let mech_id = target.id.clone();
                if let Some(mech_index) = unit_index(state, &mech_id) {
                    state.units[mech_index].statuses.insert(UnitStatus::Webbed);
                }
                state
                    .webbed_by
                    .entry(mech_id.clone())
                    .or_default()
                    .insert(enemy_id.clone());
                webbed_target = Some(mech_id);
            }
        }
        reconcile_webbing(state);
        on_step(
            &enemy_id,
            state,
            EnemyStartActivation::Resolved {
                intent,
                moved,
                webbed_target,
            },
        );
    }
    reconcile_webbing(state);
}

pub fn apply_end(state: &GameState) -> Result<StepOutcome, CoreError> {
    apply_end_with_resolution(state).map(|end| end.outcome)
}

pub fn apply_end_with_resolution(state: &GameState) -> Result<EndOutcome, CoreError> {
    if state.status.is_terminal() {
        return Err(CoreError::GameOver(state.status));
    }
    if state.phase == BattlePhase::Deploying {
        return Err(CoreError::DeploymentRequired);
    }
    let mut next = state.clone();
    let mut steps = Vec::new();
    let current_turn = next.turn;
    let current_hazards: Vec<HazardEvent> = next
        .hazards
        .iter()
        .filter(|hazard| hazard.turn() == current_turn)
        .cloned()
        .collect();
    for hazard in &current_hazards {
        resolve_hazard(&mut next, hazard);
        steps.push(EndStep::Hazard {
            hazard: hazard.clone(),
            state_after: next.clone(),
        });
    }
    execute_enemy_phase(&mut next, |actor_id, after_state, activation| {
        let (intent, outcome) = match activation {
            EnemyActivation::Resolved { intent } => (
                Some(intent),
                EndEnemyOutcome::Resolved {
                    state_after: after_state.clone(),
                },
            ),
            EnemyActivation::Skipped { reason, intent } => {
                (intent, EndEnemyOutcome::Skipped { reason })
            }
        };
        steps.push(EndStep::Enemy {
            actor_id: actor_id.to_string(),
            intent,
            outcome,
        });
    });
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
                steps.push(EndStep::Spawn {
                    spawn: spawn.clone(),
                    outcome: EndSpawnOutcome::Skipped {
                        reason: SpawnSkipReason::NotStandable,
                    },
                });
                continue;
            }
            if let Some(occupant_id) = unit_id_at(&next, spawn.pos) {
                let occupant_id = occupant_id.to_string();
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
                steps.push(EndStep::Spawn {
                    spawn: spawn.clone(),
                    outcome: EndSpawnOutcome::Blocked {
                        occupant_id,
                        state_after: next.clone(),
                    },
                });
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
                weapon: None,
                move_range: spawn.move_range,
                base_damage: spawn.base_damage,
                enemy_kind: Some(spawn.enemy_kind),
                traits: spawn.traits.clone(),
                statuses: BTreeSet::new(),
                submerged: false,
                disabled: false,
            });
            steps.push(EndStep::Spawn {
                spawn: spawn.clone(),
                outcome: EndSpawnOutcome::Spawned {
                    state_after: next.clone(),
                },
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
        for index in &fire_indices {
            next.units[*index].statuses.insert(UnitStatus::OnFire);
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
        if !fire_indices.is_empty() {
            steps.push(EndStep::Burn {
                state_after: next.clone(),
            });
        }
        reconcile_webbing(&mut next);
        let new_turn = next.turn;
        for unit in next.units.iter_mut().filter(|unit| unit.is_mech()) {
            unit.moved = false;
            unit.acted = false;
            unit.move_origin = None;
        }
        next.displaced_by.clear();
        let preview = spawns_for_turn(&next.spawn_schedule, new_turn.saturating_add(1));
        next.active_spawns = preview;
        let pending = pending_hazards_for(&next.hazards, new_turn);
        next.pending_hazards = pending;
        refresh_intents_for_turn(&mut next, new_turn);
        let mut start_state_before = next.clone();
        execute_enemy_start_phase(&mut next, |actor_id, after_state, activation| {
            if let EnemyStartActivation::Resolved {
                intent,
                moved,
                webbed_target,
            } = activation
            {
                if moved || webbed_target.is_some() || after_state != &start_state_before {
                    steps.push(EndStep::Start {
                        actor_id: actor_id.to_string(),
                        intent: Some(intent),
                        state_after: after_state.clone(),
                    });
                }
                start_state_before = after_state.clone();
            }
        });
        reconcile_webbing(&mut next);
    }
    reconcile_webbing(&mut next);
    let new_tags = next.tags.difference(&state.tags).cloned().collect();
    Ok(EndOutcome {
        outcome: StepOutcome {
            state: next,
            new_tags,
        },
        resolution: EndResolution {
            version: END_RESOLUTION_VERSION,
            steps,
        },
    })
}

#[cfg(test)]
#[path = "engine_move_tests.rs"]
mod move_tests;

#[cfg(test)]
#[path = "engine_end_tests.rs"]
mod end_tests;
