use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub const BOARD_SIZE: i32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Coord {
    pub x: i32,
    pub y: i32,
}

impl Coord {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub fn in_bounds(self) -> bool {
        (0..BOARD_SIZE).contains(&self.x) && (0..BOARD_SIZE).contains(&self.y)
    }

    pub fn manhattan(self, other: Coord) -> i32 {
        let dx = (self.x as i64 - other.x as i64).abs();
        let dy = (self.y as i64 - other.y as i64).abs();
        dx.saturating_add(dy).min(i32::MAX as i64) as i32
    }

    pub fn step(self, dir: Direction) -> Coord {
        let (dx, dy) = dir.delta();
        Coord::new(self.x.saturating_add(dx), self.y.saturating_add(dy))
    }

    pub fn parse(text: &str) -> Option<Coord> {
        let (x, y) = text.trim().split_once(',')?;
        Some(Coord::new(parse_decimal(x.trim())?, parse_decimal(y.trim())?))
    }
}

fn parse_decimal(text: &str) -> Option<i32> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<i32>().ok()
}

impl fmt::Display for Coord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({},{})", self.x, self.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    North,
    East,
    South,
    West,
}

impl Direction {
    pub const ALL: [Direction; 4] = [
        Direction::North,
        Direction::East,
        Direction::South,
        Direction::West,
    ];

    pub const fn delta(self) -> (i32, i32) {
        match self {
            Direction::North => (0, -1),
            Direction::East => (1, 0),
            Direction::South => (0, 1),
            Direction::West => (-1, 0),
        }
    }

    pub fn from_delta(dx: i32, dy: i32) -> Option<Direction> {
        match (dx, dy) {
            (0, -1) => Some(Direction::North),
            (1, 0) => Some(Direction::East),
            (0, 1) => Some(Direction::South),
            (-1, 0) => Some(Direction::West),
            _ => None,
        }
    }

    pub fn from_code(code: &str) -> Option<Direction> {
        match code.trim().to_ascii_lowercase().as_str() {
            "n" | "north" => Some(Direction::North),
            "e" | "east" => Some(Direction::East),
            "s" | "south" => Some(Direction::South),
            "w" | "west" => Some(Direction::West),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Direction::North => "North",
            Direction::East => "East",
            Direction::South => "South",
            Direction::West => "West",
        }
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Terrain {
    Plain,
    Building,
    Water,
    Mountain,
}

impl Terrain {
    pub fn from_char(c: char) -> Option<Terrain> {
        match c {
            '.' => Some(Terrain::Plain),
            'B' => Some(Terrain::Building),
            'W' => Some(Terrain::Water),
            'M' => Some(Terrain::Mountain),
            _ => None,
        }
    }

    pub fn as_char(self) -> char {
        match self {
            Terrain::Plain => '.',
            Terrain::Building => 'B',
            Terrain::Water => 'W',
            Terrain::Mountain => 'M',
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Mech,
    Enemy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitKind {
    MechA,
    MechB,
    Enemy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttackKind {
    Melee,
    Projectile,
}

impl AttackKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AttackKind::Melee => "Melee",
            AttackKind::Projectile => "Projectile",
        }
    }
}

impl fmt::Display for AttackKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GameStatus {
    Playing,
    Win,
    Lose,
    CircuitBroken,
}

impl GameStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            GameStatus::Playing => "PLAYING",
            GameStatus::Win => "WIN",
            GameStatus::Lose => "LOSE",
            GameStatus::CircuitBroken => "CIRCUIT_BROKEN",
        }
    }

    pub fn is_terminal(self) -> bool {
        !matches!(self, GameStatus::Playing)
    }
}

impl fmt::Display for GameStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Tag {
    WaterKill,
    FriendlyFire,
    MultiSave,
    BodyBlock,
    ChainCombo,
    CleanHands,
}

impl Tag {
    pub fn as_str(self) -> &'static str {
        match self {
            Tag::WaterKill => "WATER_KILL",
            Tag::FriendlyFire => "FRIENDLY_FIRE",
            Tag::MultiSave => "MULTI_SAVE",
            Tag::BodyBlock => "BODY_BLOCK",
            Tag::ChainCombo => "CHAIN_COMBO",
            Tag::CleanHands => "CLEAN_HANDS",
        }
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Intent {
    pub order: u32,
    pub kind: AttackKind,
    pub damage: i32,
    pub dir: Direction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit {
    pub id: String,
    pub side: Side,
    pub kind: UnitKind,
    pub hp: i32,
    pub max_hp: i32,
    pub pos: Coord,
    pub acted: bool,
    pub intent: Option<Intent>,
}

impl Unit {
    pub fn is_mech(&self) -> bool {
        self.side == Side::Mech
    }

    pub fn is_enemy(&self) -> bool {
        self.side == Side::Enemy
    }

    pub fn move_range(&self) -> i32 {
        match self.kind {
            UnitKind::MechA => 3,
            UnitKind::MechB => 2,
            UnitKind::Enemy => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameState {
    pub level_id: String,
    pub level_name: String,
    pub turn: u32,
    pub max_turns: u32,
    pub grid_hp: i32,
    pub grid_hp_max: i32,
    pub terrain: [[Terrain; 6]; 6],
    pub units: Vec<Unit>,
    pub status: GameStatus,
    pub tags: BTreeSet<Tag>,
    pub illegal_commands: u32,
    pub displaced_by: BTreeMap<String, BTreeSet<String>>,
    pub intent_schedule: BTreeMap<String, Vec<Intent>>,
}

impl GameState {
    pub fn record_illegal(&mut self) {
        self.illegal_commands = self.illegal_commands.saturating_add(1);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnemyConfig {
    pub id: String,
    pub hp: i32,
    pub pos: Coord,
    pub intents: Vec<Intent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Level {
    pub id: String,
    pub name: String,
    pub max_turns: u32,
    pub grid_hp: i32,
    pub terrain: Vec<String>,
    pub mech_a: Coord,
    pub mech_b: Coord,
    pub enemies: Vec<EnemyConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActRequest {
    pub unit_id: String,
    #[serde(rename = "move", default, skip_serializing_if = "Option::is_none")]
    pub move_to: Option<Coord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<Coord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepOutcome {
    pub state: GameState,
    pub new_tags: Vec<Tag>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CoreError {
    #[error("failed to parse level JSON: {0}")]
    Parse(String),
    #[error("invalid level: {0}")]
    InvalidLevel(String),
    #[error("unknown unit: {0}")]
    UnknownUnit(String),
    #[error("unit {0} is not a mech")]
    NotAMech(String),
    #[error("unit {0} has already acted this turn")]
    AlreadyActed(String),
    #[error("no move or attack specified for {0}")]
    EmptyAction(String),
    #[error("game is already over ({0})")]
    GameOver(GameStatus),
    #[error("{0}")]
    InvalidMove(String),
    #[error("{0}")]
    InvalidAttack(String),
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn coord_parse_display_and_geometry() {
        assert_eq!(Coord::parse("1,2"), Some(Coord::new(1, 2)));
        assert_eq!(Coord::parse(" 1 , 2 "), Some(Coord::new(1, 2)));
        assert_eq!(Coord::parse("-1,0"), Some(Coord::new(-1, 0)));
        assert_eq!(Coord::parse("1"), None);
        assert_eq!(Coord::parse("1,2,3"), None);
        assert_eq!(Coord::parse("+1,2"), None);
        assert_eq!(Coord::parse("1,,2"), None);
        assert_eq!(Coord::parse("a,b"), None);
        assert_eq!(Coord::parse(""), None);
        assert_eq!(Coord::parse("99999999999,0"), None);
        assert_eq!(Coord::new(1, 2).to_string(), "(1,2)");
        assert!(Coord::new(0, 0).in_bounds());
        assert!(Coord::new(5, 5).in_bounds());
        assert!(!Coord::new(-1, 0).in_bounds());
        assert!(!Coord::new(0, 6).in_bounds());
        assert_eq!(Coord::new(1, 1).manhattan(Coord::new(4, 5)), 7);
        assert_eq!(Coord::new(2, 2).step(Direction::North), Coord::new(2, 1));
        assert_eq!(Coord::new(0, 0).step(Direction::West), Coord::new(-1, 0));
        assert!(!Coord::new(0, 0).step(Direction::North).in_bounds());
        assert_eq!(Coord::new(1, 2), serde_json::from_value(json!({"x": 1, "y": 2})).unwrap());
    }

    #[test]
    fn direction_codes_deltas_and_serde() {
        for (dir, code, delta, text) in [
            (Direction::North, "N", (0, -1), "North"),
            (Direction::East, "E", (1, 0), "East"),
            (Direction::South, "S", (0, 1), "South"),
            (Direction::West, "W", (-1, 0), "West"),
        ] {
            assert_eq!(Direction::from_code(code), Some(dir));
            assert_eq!(Direction::from_code(&code.to_lowercase()), Some(dir));
            assert_eq!(dir.delta(), delta);
            assert_eq!(Direction::from_delta(delta.0, delta.1), Some(dir));
            assert_eq!(dir.as_str(), text);
            assert_eq!(dir.to_string(), text);
        }
        assert_eq!(Direction::from_code("north"), Some(Direction::North));
        assert_eq!(Direction::from_code("WeSt"), Some(Direction::West));
        assert_eq!(Direction::from_code("northwest"), None);
        assert_eq!(Direction::from_delta(1, 1), None);
        assert_eq!(
            Direction::ALL,
            [Direction::North, Direction::East, Direction::South, Direction::West]
        );
        assert_eq!(serde_json::to_value(Direction::South).unwrap(), json!("south"));
        let parsed: Direction = serde_json::from_value(json!("east")).unwrap();
        assert_eq!(parsed, Direction::East);
    }

    #[test]
    fn terrain_round_trips_and_serializes_lowercase() {
        for (ch, terrain, name) in [
            ('.', Terrain::Plain, "plain"),
            ('B', Terrain::Building, "building"),
            ('W', Terrain::Water, "water"),
            ('M', Terrain::Mountain, "mountain"),
        ] {
            assert_eq!(Terrain::from_char(ch), Some(terrain));
            assert_eq!(terrain.as_char(), ch);
            assert_eq!(serde_json::to_value(terrain).unwrap(), json!(name));
        }
        assert_eq!(Terrain::from_char('X'), None);
        assert_eq!(Terrain::from_char('b'), None);
    }

    #[test]
    fn status_and_tag_serialization_and_order() {
        assert_eq!(GameStatus::Playing.as_str(), "PLAYING");
        assert_eq!(GameStatus::CircuitBroken.as_str(), "CIRCUIT_BROKEN");
        assert_eq!(GameStatus::Win.to_string(), "WIN");
        assert!(!GameStatus::Playing.is_terminal());
        assert!(GameStatus::Lose.is_terminal());
        assert!(GameStatus::CircuitBroken.is_terminal());
        assert_eq!(
            serde_json::to_value(GameStatus::CircuitBroken).unwrap(),
            json!("CIRCUIT_BROKEN")
        );
        let tags = [
            Tag::WaterKill,
            Tag::FriendlyFire,
            Tag::MultiSave,
            Tag::BodyBlock,
            Tag::ChainCombo,
            Tag::CleanHands,
        ];
        let names = [
            "WATER_KILL",
            "FRIENDLY_FIRE",
            "MULTI_SAVE",
            "BODY_BLOCK",
            "CHAIN_COMBO",
            "CLEAN_HANDS",
        ];
        for (tag, name) in tags.into_iter().zip(names) {
            assert_eq!(tag.as_str(), name);
            assert_eq!(tag.to_string(), name);
            assert_eq!(serde_json::to_value(tag).unwrap(), json!(name));
        }
        let mut sorted = vec![
            Tag::CleanHands,
            Tag::WaterKill,
            Tag::ChainCombo,
            Tag::BodyBlock,
            Tag::MultiSave,
            Tag::FriendlyFire,
        ];
        sorted.sort();
        assert_eq!(sorted, tags);
    }

    #[test]
    fn unit_helpers_and_act_request_json() {
        let mech_a = Unit {
            id: "mech_a".into(),
            side: Side::Mech,
            kind: UnitKind::MechA,
            hp: 3,
            max_hp: 3,
            pos: Coord::new(0, 0),
            acted: false,
            intent: None,
        };
        let mech_b = Unit {
            id: "mech_b".into(),
            side: Side::Mech,
            kind: UnitKind::MechB,
            hp: 2,
            max_hp: 2,
            pos: Coord::new(5, 5),
            acted: false,
            intent: None,
        };
        let bug = Unit {
            id: "bug".into(),
            side: Side::Enemy,
            kind: UnitKind::Enemy,
            hp: 1,
            max_hp: 1,
            pos: Coord::new(2, 2),
            acted: false,
            intent: None,
        };
        assert!(mech_a.is_mech());
        assert!(!mech_a.is_enemy());
        assert!(bug.is_enemy());
        assert!(!bug.is_mech());
        assert_eq!(mech_a.move_range(), 3);
        assert_eq!(mech_b.move_range(), 2);
        assert_eq!(bug.move_range(), 0);
        let request: ActRequest = serde_json::from_value(json!({
            "unit_id": "mech_a",
            "move": {"x": 1, "y": 2},
            "attack": {"x": 2, "y": 2}
        }))
        .unwrap();
        assert_eq!(request.unit_id, "mech_a");
        assert_eq!(request.move_to, Some(Coord::new(1, 2)));
        assert_eq!(request.attack, Some(Coord::new(2, 2)));
        let move_only: ActRequest =
            serde_json::from_value(json!({"unit_id": "mech_b"})).unwrap();
        assert_eq!(move_only.move_to, None);
        assert_eq!(move_only.attack, None);
        assert_eq!(
            serde_json::to_value(&move_only).unwrap(),
            json!({"unit_id": "mech_b"})
        );
        let with_move = serde_json::to_value(&request).unwrap();
        assert_eq!(with_move["move"], json!({"x": 1, "y": 2}));
        assert_eq!(with_move["attack"], json!({"x": 2, "y": 2}));
    }

    #[test]
    fn record_illegal_increments_counter() {
        let mut state = GameState {
            level_id: "test".into(),
            level_name: "Test".into(),
            turn: 1,
            max_turns: 1,
            grid_hp: 3,
            grid_hp_max: 3,
            terrain: [[Terrain::Plain; 6]; 6],
            units: Vec::new(),
            status: GameStatus::Playing,
            tags: BTreeSet::new(),
            illegal_commands: 0,
            displaced_by: BTreeMap::new(),
            intent_schedule: BTreeMap::new(),
        };
        state.record_illegal();
        state.record_illegal();
        assert_eq!(state.illegal_commands, 2);
        assert!(state.tags.is_empty());
    }
}
