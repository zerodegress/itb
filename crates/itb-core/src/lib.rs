pub mod engine;
pub mod format;
pub mod levels;
pub mod model;

#[cfg(test)]
mod test_support;

pub use engine::{
    apply_act, apply_deploy, apply_deploy_with_opening, apply_end, apply_end_with_resolution,
    apply_undo_move, attackable_tiles, building_threat_count, building_threat_ids, new_game,
    reachable_tiles,
};
pub use format::{format_compact_state, format_coords};
pub use levels::{builtin_level, builtin_level_ids, builtin_levels, parse_level};
pub use model::{
    ActRequest, AttackKind, BattlePhase, BuildingHpConfig, Coord, CoreError, DeployOutcome,
    Direction, EndEnemyOutcome, EndOutcome, EndResolution, EndSpawnOutcome, EndStep,
    EnemyConfig, EnemyKind, GameState, GameStatus, HazardEvent, Intent, Level, MechConfig,
    OpeningEnemy, OpeningPlacement, OpeningReport, OpeningSkipReason, OpeningStep,
    OpeningStepOutcome, PendingSpawn, Side, SpawnConfig, SpawnSkipReason, StepOutcome, Tag,
    Terrain, TideAxis, TileStatus, TileStatusConfig, Unit, UnitKind, UnitStatus, UnitTrait,
    WeaponKind, BOARD_SIZE, END_RESOLUTION_VERSION, OPENING_REPORT_VERSION,
};
