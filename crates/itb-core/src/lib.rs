pub mod engine;
pub mod format;
pub mod levels;
pub mod model;

#[cfg(test)]
mod test_support;

pub use engine::{
    apply_act, apply_end, attackable_tiles, building_threat_count, building_threat_ids, new_game,
    reachable_tiles,
};
pub use format::{format_compact_state, format_coords};
pub use levels::{builtin_level, builtin_level_ids, builtin_levels, parse_level};
pub use model::{
    ActRequest, AttackKind, Coord, CoreError, Direction, EnemyConfig, GameState, GameStatus, Intent,
    Level, Side, StepOutcome, Tag, Terrain, Unit, UnitKind, BOARD_SIZE,
};
