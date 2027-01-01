use serde::{Deserialize, Serialize};
use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::marker::PhantomData;

pub const BOARD_SIZE: i32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    #[default]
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
#[serde(rename_all = "snake_case")]
pub enum Terrain {
    Plain,
    Building,
    Water,
    Mountain,
    CrackedMountain,
    Forest,
    Cracked,
    Chasm,
}

impl Terrain {
    pub fn from_char(c: char) -> Option<Terrain> {
        match c {
            '.' => Some(Terrain::Plain),
            'B' => Some(Terrain::Building),
            'W' => Some(Terrain::Water),
            'M' => Some(Terrain::Mountain),
            'C' => Some(Terrain::CrackedMountain),
            'F' => Some(Terrain::Forest),
            'R' => Some(Terrain::Cracked),
            'H' => Some(Terrain::Chasm),
            _ => None,
        }
    }

    pub fn as_char(self) -> char {
        match self {
            Terrain::Plain => '.',
            Terrain::Building => 'B',
            Terrain::Water => 'W',
            Terrain::Mountain => 'M',
            Terrain::CrackedMountain => 'C',
            Terrain::Forest => 'F',
            Terrain::Cracked => 'R',
            Terrain::Chasm => 'H',
        }
    }

    pub fn is_standable(self) -> bool {
        matches!(
            self,
            Terrain::Plain | Terrain::Forest | Terrain::Cracked
        )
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
    MechC,
    Enemy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttackKind {
    Melee,
    Projectile,
    #[serde(alias = "Artillery")]
    Artillery,
}

impl AttackKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AttackKind::Melee => "Melee",
            AttackKind::Projectile => "Projectile",
            AttackKind::Artillery => "Artillery",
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BattlePhase {
    #[serde(alias = "deploying", alias = "Deploying")]
    Deploying,
    #[default]
    #[serde(alias = "combat", alias = "Combat")]
    Combat,
}

impl BattlePhase {
    pub fn as_str(self) -> &'static str {
        match self {
            BattlePhase::Deploying => "DEPLOYING",
            BattlePhase::Combat => "COMBAT",
        }
    }
}

impl fmt::Display for BattlePhase {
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
    SpawnBlock,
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
            Tag::SpawnBlock => "SPAWN_BLOCK",
        }
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TileStatus {
    #[serde(alias = "Smoke", alias = "smoke")]
    Smoke,
    #[serde(alias = "Fire", alias = "fire")]
    Fire,
    #[serde(alias = "Acid", alias = "acid")]
    Acid,
}

impl TileStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TileStatus::Smoke => "SMOKE",
            TileStatus::Fire => "FIRE",
            TileStatus::Acid => "ACID",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum UnitStatus {
    #[serde(alias = "Shield", alias = "shield")]
    Shield,
    #[serde(alias = "Frozen", alias = "frozen")]
    Frozen,
    #[serde(alias = "OnFire", alias = "on_fire", alias = "onfire")]
    OnFire,
    #[serde(alias = "Acid", alias = "acid")]
    Acid,
    #[serde(alias = "Webbed", alias = "webbed")]
    Webbed,
}

impl UnitStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            UnitStatus::Shield => "SHIELD",
            UnitStatus::Frozen => "FROZEN",
            UnitStatus::OnFire => "ON_FIRE",
            UnitStatus::Acid => "ACID",
            UnitStatus::Webbed => "WEBBED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitTrait {
    #[serde(alias = "Flying")]
    Flying,
    #[serde(alias = "Armor")]
    Armor,
    #[serde(alias = "Leap")]
    Leap,
}

impl UnitTrait {
    pub fn as_str(self) -> &'static str {
        match self {
            UnitTrait::Flying => "Flying",
            UnitTrait::Armor => "Armor",
            UnitTrait::Leap => "Leap",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeaponKind {
    #[serde(alias = "Punch")]
    Punch,
    #[serde(alias = "Cannon")]
    Cannon,
    #[serde(alias = "Artillery")]
    Artillery,
    #[serde(alias = "Grapple")]
    Grapple,
    #[serde(alias = "Swap")]
    Swap,
    #[serde(alias = "Laser")]
    Laser,
    #[serde(alias = "SmokePulse")]
    SmokePulse,
}

impl WeaponKind {
    pub fn as_str(self) -> &'static str {
        match self {
            WeaponKind::Punch => "Punch",
            WeaponKind::Cannon => "Cannon",
            WeaponKind::Artillery => "Artillery",
            WeaponKind::Grapple => "Grapple",
            WeaponKind::Swap => "Swap",
            WeaponKind::Laser => "Laser",
            WeaponKind::SmokePulse => "SmokePulse",
        }
    }

    pub fn default_for_kind(kind: UnitKind) -> WeaponKind {
        match kind {
            UnitKind::MechA => WeaponKind::Punch,
            UnitKind::MechB => WeaponKind::Artillery,
            UnitKind::MechC => WeaponKind::Cannon,
            UnitKind::Enemy => WeaponKind::Punch,
        }
    }
}

impl fmt::Display for WeaponKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TideAxis {
    #[serde(alias = "Row")]
    Row,
    #[serde(alias = "Column")]
    Column,
}

impl TideAxis {
    pub fn as_str(self) -> &'static str {
        match self {
            TideAxis::Row => "Row",
            TideAxis::Column => "Column",
        }
    }
}

fn default_airstrike_damage() -> i32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HazardEvent {
    Airstrike {
        turn: u32,
        targets: Vec<Coord>,
        #[serde(default = "default_airstrike_damage")]
        damage: i32,
        #[serde(default)]
        lethal: bool,
    },
    TidalWave {
        turn: u32,
        axis: TideAxis,
        index: u32,
    },
}

impl HazardEvent {
    pub fn turn(&self) -> u32 {
        match self {
            HazardEvent::Airstrike { turn, .. } | HazardEvent::TidalWave { turn, .. } => *turn,
        }
    }

    pub fn kind_label(&self) -> &'static str {
        match self {
            HazardEvent::Airstrike { .. } => "Airstrike",
            HazardEvent::TidalWave { .. } => "TidalWave",
        }
    }

    pub fn affected_tiles(&self) -> Vec<Coord> {
        match self {
            HazardEvent::Airstrike { targets, .. } => {
                let mut tiles: Vec<Coord> = targets
                    .iter()
                    .copied()
                    .filter(|pos| pos.in_bounds())
                    .collect();
                tiles.sort_by(|left, right| {
                    left.y.cmp(&right.y).then(left.x.cmp(&right.x))
                });
                tiles.dedup();
                tiles
            }
            HazardEvent::TidalWave { axis, index, .. } => {
                if *index >= BOARD_SIZE as u32 {
                    return Vec::new();
                }
                let index = *index as i32;
                let mut tiles = Vec::new();
                match axis {
                    TideAxis::Row => {
                        for x in 0..BOARD_SIZE {
                            tiles.push(Coord::new(x, index));
                        }
                    }
                    TideAxis::Column => {
                        for y in 0..BOARD_SIZE {
                            tiles.push(Coord::new(index, y));
                        }
                    }
                }
                tiles
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnemyKind {
    #[default]
    #[serde(alias = "MeleeBug")]
    MeleeBug,
    #[serde(alias = "Spitter")]
    Spitter,
    #[serde(alias = "ArtilleryBug")]
    ArtilleryBug,
    #[serde(alias = "Webber")]
    Webber,
}

impl EnemyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EnemyKind::MeleeBug => "MeleeBug",
            EnemyKind::Spitter => "Spitter",
            EnemyKind::ArtilleryBug => "ArtilleryBug",
            EnemyKind::Webber => "Webber",
        }
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_true(value: &bool) -> bool {
    *value
}

fn default_true() -> bool {
    true
}

fn serialize_coord_map<T, S>(
    map: &BTreeMap<Coord, T>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    T: Serialize,
    S: serde::Serializer,
{
    let mut output = serializer.serialize_map(Some(map.len()))?;
    for (pos, value) in map {
        output.serialize_entry(&format!("{},{}", pos.x, pos.y), value)?;
    }
    output.end()
}

fn deserialize_coord_map<'de, T, D>(
    deserializer: D,
) -> Result<BTreeMap<Coord, T>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    struct CoordMapVisitor<T>(PhantomData<T>);

    impl<'de, T> Visitor<'de> for CoordMapVisitor<T>
    where
        T: Deserialize<'de>,
    {
        type Value = BTreeMap<Coord, T>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a map keyed by x,y coordinates")
        }

        fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: MapAccess<'de>,
        {
            let mut output = BTreeMap::new();
            while let Some((key, value)) = map.next_entry::<String, T>()? {
                let pos = Coord::parse(&key).ok_or_else(|| {
                    serde::de::Error::custom(format!("invalid coordinate key: {key}"))
                })?;
                output.insert(pos, value);
            }
            Ok(output)
        }
    }

    deserializer.deserialize_map(CoordMapVisitor(PhantomData))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Intent {
    pub order: u32,
    pub kind: AttackKind,
    pub damage: i32,
    #[serde(default)]
    pub dir: Direction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Coord>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub push: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_to: Option<Coord>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub attack: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit {
    pub id: String,
    pub side: Side,
    pub kind: UnitKind,
    pub hp: i32,
    pub max_hp: i32,
    pub pos: Coord,
    #[serde(default)]
    pub moved: bool,
    pub acted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_origin: Option<Coord>,
    pub intent: Option<Intent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon: Option<WeaponKind>,
    #[serde(default)]
    pub move_range: i32,
    #[serde(default)]
    pub base_damage: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enemy_kind: Option<EnemyKind>,
    #[serde(default)]
    pub traits: BTreeSet<UnitTrait>,
    #[serde(default)]
    pub statuses: BTreeSet<UnitStatus>,
    #[serde(default)]
    pub submerged: bool,
    #[serde(default)]
    pub disabled: bool,
}

impl Unit {
    pub fn is_mech(&self) -> bool {
        self.side == Side::Mech
    }

    pub fn is_enemy(&self) -> bool {
        self.side == Side::Enemy
    }

    pub fn move_range(&self) -> i32 {
        self.move_range
    }

    pub fn effective_weapon(&self) -> WeaponKind {
        self.weapon
            .unwrap_or_else(|| WeaponKind::default_for_kind(self.kind))
    }

    pub fn is_active_mech(&self) -> bool {
        self.is_mech() && self.hp > 0 && !self.disabled
    }

    pub fn is_active_enemy(&self) -> bool {
        self.is_enemy() && self.hp > 0 && !self.disabled
    }

    pub fn is_flying(&self) -> bool {
        self.traits.contains(&UnitTrait::Flying)
    }

    pub fn has_status(&self, status: UnitStatus) -> bool {
        self.statuses.contains(&status)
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
    #[serde(default)]
    pub phase: BattlePhase,
    #[serde(
        default,
        serialize_with = "serialize_coord_map",
        deserialize_with = "deserialize_coord_map"
    )]
    pub tile_statuses: BTreeMap<Coord, BTreeSet<TileStatus>>,
    #[serde(default)]
    pub active_spawns: Vec<PendingSpawn>,
    #[serde(default)]
    pub spawn_schedule: Vec<SpawnConfig>,
    #[serde(
        default,
        serialize_with = "serialize_coord_map",
        deserialize_with = "deserialize_coord_map"
    )]
    pub building_hp: BTreeMap<Coord, i32>,
    #[serde(default)]
    pub hazards: Vec<HazardEvent>,
    #[serde(default)]
    pub pending_hazards: Vec<HazardEvent>,
    #[serde(default)]
    pub webbed_by: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    pub deploy_zone: Option<Vec<Coord>>,
    #[serde(default)]
    pub submerged_mechs: bool,
    #[serde(default)]
    pub disabled_mechs: bool,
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
    #[serde(default)]
    pub intents: Vec<Intent>,
    #[serde(default)]
    pub move_range: i32,
    #[serde(default)]
    pub enemy_kind: Option<EnemyKind>,
    #[serde(default)]
    pub base_damage: i32,
    #[serde(default)]
    pub traits: BTreeSet<UnitTrait>,
    #[serde(default)]
    pub statuses: BTreeSet<UnitStatus>,
}

fn default_spawn_hp() -> i32 {
    1
}

fn default_spawn_move_range() -> i32 {
    3
}

fn default_spawn_base_damage() -> i32 {
    1
}

fn default_enemy_kind() -> EnemyKind {
    EnemyKind::MeleeBug
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpawnConfig {
    pub turn: u32,
    pub pos: Coord,
    #[serde(default)]
    pub id: String,
    #[serde(default = "default_spawn_hp")]
    pub hp: i32,
    #[serde(default = "default_spawn_move_range")]
    pub move_range: i32,
    #[serde(default = "default_enemy_kind")]
    pub enemy_kind: EnemyKind,
    #[serde(default = "default_spawn_base_damage")]
    pub base_damage: i32,
    #[serde(default)]
    pub traits: BTreeSet<UnitTrait>,
}

impl SpawnConfig {
    pub fn effective_id(&self) -> String {
        if self.id.is_empty() {
            format!("spawn_t{}_{}_{}", self.turn, self.pos.x, self.pos.y)
        } else {
            self.id.clone()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingSpawn {
    #[serde(default)]
    pub turn: u32,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub pos: Coord,
    #[serde(default = "default_spawn_hp")]
    pub hp: i32,
    #[serde(default = "default_spawn_move_range")]
    pub move_range: i32,
    #[serde(default = "default_enemy_kind")]
    pub enemy_kind: EnemyKind,
    #[serde(default = "default_spawn_base_damage")]
    pub base_damage: i32,
    #[serde(default)]
    pub traits: BTreeSet<UnitTrait>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileStatusConfig {
    pub pos: Coord,
    #[serde(default)]
    pub statuses: BTreeSet<TileStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildingHpConfig {
    pub pos: Coord,
    pub hp: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Level {
    pub id: String,
    pub name: String,
    pub max_turns: u32,
    pub grid_hp: i32,
    pub terrain: Vec<String>,
    #[serde(default)]
    pub mech_a: Coord,
    #[serde(default)]
    pub mech_b: Coord,
    pub enemies: Vec<EnemyConfig>,
    #[serde(default)]
    pub mechs: Vec<MechConfig>,
    #[serde(default)]
    pub deploy_zone: Option<Vec<Coord>>,
    #[serde(default)]
    pub spawn_schedule: Vec<SpawnConfig>,
    #[serde(default)]
    pub hazards: Vec<HazardEvent>,
    #[serde(default)]
    pub tile_statuses: Vec<TileStatusConfig>,
    #[serde(default)]
    pub building_hp: Vec<BuildingHpConfig>,
    #[serde(default)]
    pub submerged_mechs: bool,
    #[serde(default)]
    pub disabled_mechs: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MechConfig {
    pub id: String,
    #[serde(default)]
    pub kind: Option<UnitKind>,
    #[serde(default)]
    pub weapon: Option<WeaponKind>,
    #[serde(default)]
    pub hp: i32,
    #[serde(default)]
    pub move_range: i32,
    #[serde(default)]
    pub traits: BTreeSet<UnitTrait>,
    pub pos: Coord,
}

impl MechConfig {
    pub fn effective_kind(&self) -> UnitKind {
        if let Some(kind) = self.kind {
            kind
        } else if self.id.ends_with("_b") {
            UnitKind::MechB
        } else if self.id.ends_with("_c") {
            UnitKind::MechC
        } else {
            UnitKind::MechA
        }
    }

    pub fn effective_weapon(&self) -> WeaponKind {
        self.weapon
            .unwrap_or_else(|| WeaponKind::default_for_kind(self.effective_kind()))
    }

    pub fn effective_hp(&self) -> i32 {
        if self.hp != 0 {
            self.hp
        } else {
            match self.effective_kind() {
                UnitKind::MechA => 3,
                UnitKind::MechB => 2,
                UnitKind::MechC => 3,
                UnitKind::Enemy => 0,
            }
        }
    }

    pub fn effective_move_range(&self) -> i32 {
        if self.move_range != 0 {
            self.move_range
        } else {
            match self.effective_kind() {
                UnitKind::MechA => 3,
                UnitKind::MechB => 3,
                UnitKind::MechC => 3,
                UnitKind::Enemy => 0,
            }
        }
    }
}

impl Level {
    pub fn effective_mechs(&self) -> Vec<MechConfig> {
        if !self.mechs.is_empty() {
            return self.mechs.clone();
        }
        vec![
            MechConfig {
                id: "mech_a".to_string(),
                kind: Some(UnitKind::MechA),
                weapon: None,
                hp: 0,
                move_range: 0,
                traits: BTreeSet::new(),
                pos: self.mech_a,
            },
            MechConfig {
                id: "mech_b".to_string(),
                kind: Some(UnitKind::MechB),
                weapon: None,
                hp: 0,
                move_range: 0,
                traits: BTreeSet::new(),
                pos: self.mech_b,
            },
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActRequest {
    pub unit_id: String,
    #[serde(rename = "move", default, skip_serializing_if = "Option::is_none")]
    pub move_to: Option<Coord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<Coord>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub repair: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepOutcome {
    pub state: GameState,
    pub new_tags: Vec<Tag>,
}

pub const OPENING_REPORT_VERSION: u32 = 2;
pub const END_RESOLUTION_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum EndEnemyOutcome {
    Resolved { state_after: GameState },
    Skipped { reason: OpeningSkipReason },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpawnSkipReason {
    NotStandable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum EndSpawnOutcome {
    Spawned { state_after: GameState },
    Blocked {
        occupant_id: String,
        state_after: GameState,
    },
    Skipped { reason: SpawnSkipReason },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EndStep {
    Hazard {
        hazard: HazardEvent,
        state_after: GameState,
    },
    Enemy {
        actor_id: String,
        intent: Option<Intent>,
        outcome: EndEnemyOutcome,
    },
    Spawn {
        spawn: PendingSpawn,
        outcome: EndSpawnOutcome,
    },
    Burn { state_after: GameState },
    Start {
        actor_id: String,
        intent: Option<Intent>,
        state_after: GameState,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndResolution {
    pub version: u32,
    pub steps: Vec<EndStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndOutcome {
    pub outcome: StepOutcome,
    pub resolution: EndResolution,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningEnemy {
    pub unit_id: String,
    pub enemy_kind: Option<EnemyKind>,
    pub pos: Coord,
    pub hp: i32,
    pub max_hp: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningPlacement {
    pub unit_id: String,
    pub pos: Coord,
    pub unit: Unit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningSkipReason {
    Dead,
    Disabled,
    Frozen,
    Smoke,
    NoIntent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum OpeningStepOutcome {
    Resolved { state_after: GameState },
    Skipped { reason: OpeningSkipReason },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningStep {
    pub actor_id: String,
    pub intent: Option<Intent>,
    pub outcome: OpeningStepOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningReport {
    pub version: u32,
    pub initial_enemies: Vec<OpeningEnemy>,
    pub placements: Vec<OpeningPlacement>,
    pub state_before_opening: GameState,
    pub state_after_opening: GameState,
    pub steps: Vec<OpeningStep>,
    pub final_status: GameStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeployOutcome {
    pub outcome: StepOutcome,
    pub opening: OpeningReport,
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
    #[error("deployment is required before this action")]
    DeploymentRequired,
    #[error("game is not in the deploying phase")]
    NotDeploying,
    #[error("{0}")]
    InvalidDeployment(String),
    #[error("unit {0} has already moved this turn")]
    AlreadyMoved(String),
    #[error("unit {0} is disabled")]
    DisabledUnit(String),
    #[error("{0}")]
    InvalidUndo(String),
    #[error("{0}")]
    InvalidRepair(String),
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
        assert_eq!(Coord::default(), Coord::new(0, 0));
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
        assert_eq!(Direction::default(), Direction::North);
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
    fn new_terrain_serialization_and_chars() {
        for (ch, terrain, name) in [
            ('C', Terrain::CrackedMountain, "cracked_mountain"),
            ('F', Terrain::Forest, "forest"),
            ('R', Terrain::Cracked, "cracked"),
            ('H', Terrain::Chasm, "chasm"),
        ] {
            assert_eq!(Terrain::from_char(ch), Some(terrain));
            assert_eq!(terrain.as_char(), ch);
            assert_eq!(serde_json::to_value(terrain).unwrap(), json!(name));
        }
        assert_eq!(Terrain::from_char('c'), None);
        assert_eq!(Terrain::from_char('X'), None);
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
            Tag::SpawnBlock,
        ];
        let names = [
            "WATER_KILL",
            "FRIENDLY_FIRE",
            "MULTI_SAVE",
            "BODY_BLOCK",
            "CHAIN_COMBO",
            "CLEAN_HANDS",
            "SPAWN_BLOCK",
        ];
        for (tag, name) in tags.into_iter().zip(names) {
            assert_eq!(tag.as_str(), name);
            assert_eq!(tag.to_string(), name);
            assert_eq!(serde_json::to_value(tag).unwrap(), json!(name));
        }
        let mut sorted = vec![
            Tag::SpawnBlock,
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
    fn new_enum_serde_aliases() {
        assert_eq!(BattlePhase::default(), BattlePhase::Combat);
        assert_eq!(BattlePhase::Deploying.as_str(), "DEPLOYING");
        assert_eq!(BattlePhase::Combat.as_str(), "COMBAT");
        assert_eq!(serde_json::to_value(BattlePhase::Deploying).unwrap(), json!("DEPLOYING"));
        assert_eq!(serde_json::to_value(BattlePhase::Combat).unwrap(), json!("COMBAT"));
        for text in ["DEPLOYING", "deploying", "Deploying"] {
            let parsed: BattlePhase = serde_json::from_value(json!(text)).unwrap();
            assert_eq!(parsed, BattlePhase::Deploying);
        }
        for text in ["COMBAT", "combat", "Combat"] {
            let parsed: BattlePhase = serde_json::from_value(json!(text)).unwrap();
            assert_eq!(parsed, BattlePhase::Combat);
        }
        for (value, name) in [
            (TileStatus::Smoke, "SMOKE"),
            (TileStatus::Fire, "FIRE"),
            (TileStatus::Acid, "ACID"),
        ] {
            assert_eq!(value.as_str(), name);
            assert_eq!(serde_json::to_value(value).unwrap(), json!(name));
        }
        let smoke: TileStatus = serde_json::from_value(json!("Smoke")).unwrap();
        assert_eq!(smoke, TileStatus::Smoke);
        let fire: TileStatus = serde_json::from_value(json!("fire")).unwrap();
        assert_eq!(fire, TileStatus::Fire);
        for (value, name, aliases) in [
            (UnitStatus::Shield, "SHIELD", vec!["Shield", "shield", "SHIELD"]),
            (UnitStatus::Frozen, "FROZEN", vec!["Frozen", "frozen", "FROZEN"]),
            (UnitStatus::OnFire, "ON_FIRE", vec!["OnFire", "on_fire", "onfire", "ON_FIRE"]),
            (UnitStatus::Acid, "ACID", vec!["Acid", "acid", "ACID"]),
            (UnitStatus::Webbed, "WEBBED", vec!["Webbed", "webbed", "WEBBED"]),
        ] {
            assert_eq!(value.as_str(), name);
            assert_eq!(serde_json::to_value(value).unwrap(), json!(name));
            for alias in aliases {
                let parsed: UnitStatus = serde_json::from_value(json!(alias)).unwrap();
                assert_eq!(parsed, value);
            }
        }
        for (value, text) in [
            (UnitTrait::Flying, "flying"),
            (UnitTrait::Armor, "armor"),
            (UnitTrait::Leap, "leap"),
        ] {
            assert_eq!(serde_json::to_value(value).unwrap(), json!(text));
        }
        let flying: UnitTrait = serde_json::from_value(json!("Flying")).unwrap();
        assert_eq!(flying, UnitTrait::Flying);
        assert_eq!(UnitTrait::Flying.as_str(), "Flying");
        let leap: UnitTrait = serde_json::from_value(json!("Leap")).unwrap();
        assert_eq!(leap, UnitTrait::Leap);
        assert_eq!(UnitTrait::Leap.as_str(), "Leap");
        let lower_leap: UnitTrait = serde_json::from_value(json!("leap")).unwrap();
        assert_eq!(lower_leap, UnitTrait::Leap);
        for (value, text, label) in [
            (EnemyKind::MeleeBug, "melee_bug", "MeleeBug"),
            (EnemyKind::Spitter, "spitter", "Spitter"),
            (EnemyKind::ArtilleryBug, "artillery_bug", "ArtilleryBug"),
            (EnemyKind::Webber, "webber", "Webber"),
        ] {
            assert_eq!(serde_json::to_value(value).unwrap(), json!(text));
            let parsed: EnemyKind = serde_json::from_value(json!(label)).unwrap();
            assert_eq!(parsed, value);
            assert_eq!(value.as_str(), label);
        }
        assert_eq!(EnemyKind::default(), EnemyKind::MeleeBug);
        assert_eq!(AttackKind::Artillery.as_str(), "Artillery");
        assert_eq!(serde_json::to_value(AttackKind::Artillery).unwrap(), json!("artillery"));
        let artillery: AttackKind = serde_json::from_value(json!("Artillery")).unwrap();
        assert_eq!(artillery, AttackKind::Artillery);
        assert_eq!(serde_json::to_value(UnitKind::MechC).unwrap(), json!("mech_c"));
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
            moved: false,
            acted: false,
            move_origin: None,
            intent: None,
            weapon: None,
            move_range: 3,
            base_damage: 0,
            enemy_kind: None,
            traits: BTreeSet::new(),
            statuses: BTreeSet::new(),
            submerged: false,
            disabled: false,
        };
        let mech_b = Unit {
            id: "mech_b".into(),
            side: Side::Mech,
            kind: UnitKind::MechB,
            hp: 2,
            max_hp: 2,
            pos: Coord::new(5, 5),
            moved: false,
            acted: false,
            move_origin: None,
            intent: None,
            weapon: None,
            move_range: 2,
            base_damage: 0,
            enemy_kind: None,
            traits: BTreeSet::new(),
            statuses: BTreeSet::new(),
            submerged: false,
            disabled: false,
        };
        let bug = Unit {
            id: "bug".into(),
            side: Side::Enemy,
            kind: UnitKind::Enemy,
            hp: 1,
            max_hp: 1,
            pos: Coord::new(2, 2),
            moved: false,
            acted: false,
            move_origin: None,
            intent: None,
            weapon: None,
            move_range: 0,
            base_damage: 1,
            enemy_kind: Some(EnemyKind::MeleeBug),
            traits: BTreeSet::from([UnitTrait::Flying]),
            statuses: BTreeSet::new(),
            submerged: false,
            disabled: false,
        };
        assert!(mech_a.is_mech());
        assert!(!mech_a.is_enemy());
        assert!(bug.is_enemy());
        assert!(!bug.is_mech());
        assert!(mech_a.is_active_mech());
        assert!(bug.is_active_enemy());
        assert!(bug.is_flying());
        assert_eq!(mech_a.move_range(), 3);
        assert_eq!(mech_b.move_range(), 2);
        assert_eq!(bug.move_range(), 0);
        assert_eq!(mech_a.effective_weapon(), WeaponKind::Punch);
        assert_eq!(mech_b.effective_weapon(), WeaponKind::Artillery);
        let request: ActRequest = serde_json::from_value(json!({
            "unit_id": "mech_a",
            "move": {"x": 1, "y": 2},
            "attack": {"x": 2, "y": 2}
        }))
        .unwrap();
        assert_eq!(request.unit_id, "mech_a");
        assert_eq!(request.move_to, Some(Coord::new(1, 2)));
        assert_eq!(request.attack, Some(Coord::new(2, 2)));
        assert!(!request.repair);
        let move_only: ActRequest =
            serde_json::from_value(json!({"unit_id": "mech_b"})).unwrap();
        assert_eq!(move_only.move_to, None);
        assert_eq!(move_only.attack, None);
        assert_eq!(move_only.repair, false);
        assert_eq!(
            serde_json::to_value(&move_only).unwrap(),
            json!({"unit_id": "mech_b"})
        );
        let repaired: ActRequest =
            serde_json::from_value(json!({"unit_id": "mech_b", "repair": true})).unwrap();
        assert!(repaired.repair);
        assert_eq!(
            serde_json::to_value(&repaired).unwrap(),
            json!({"unit_id": "mech_b", "repair": true})
        );
        let with_move = serde_json::to_value(&request).unwrap();
        assert_eq!(with_move["move"], json!({"x": 1, "y": 2}));
        assert_eq!(with_move["attack"], json!({"x": 2, "y": 2}));
        assert!(with_move.get("repair").is_none());
    }

    #[test]
    fn intent_new_fields_keep_legacy_json_shape() {
        let legacy: Intent = serde_json::from_value(json!({
            "order": 1,
            "kind": "melee",
            "damage": 2,
            "dir": "north"
        }))
        .unwrap();
        assert_eq!(legacy.dir, Direction::North);
        assert_eq!(legacy.target, None);
        assert!(!legacy.push);
        assert_eq!(
            serde_json::to_value(&legacy).unwrap(),
            json!({"order": 1, "kind": "melee", "damage": 2, "dir": "north"})
        );
        let artillery = Intent {
            order: 2,
            kind: AttackKind::Artillery,
            damage: 1,
            dir: Direction::East,
            target: Some(Coord::new(3, 4)),
            push: true,
            move_to: None,
            attack: true,
        };
        let text = serde_json::to_value(&artillery).unwrap();
        assert_eq!(text["target"], json!({"x": 3, "y": 4}));
        assert_eq!(text["push"], json!(true));
        assert_eq!(serde_json::from_value::<Intent>(text).unwrap(), artillery);
    }

    #[test]
    fn spawn_and_level_defaults_parse() {
        let spawn: SpawnConfig = serde_json::from_value(json!({
            "turn": 2,
            "pos": {"x": 1, "y": 3}
        }))
        .unwrap();
        assert_eq!(spawn.id, "");
        assert_eq!(spawn.effective_id(), "spawn_t2_1_3");
        assert_eq!(spawn.hp, 1);
        assert_eq!(spawn.move_range, 3);
        assert_eq!(spawn.enemy_kind, EnemyKind::MeleeBug);
        assert_eq!(spawn.base_damage, 1);
        assert!(spawn.traits.is_empty());
        let level: Level = serde_json::from_value(json!({
            "id": "l",
            "name": "L",
            "max_turns": 1,
            "grid_hp": 1,
            "terrain": ["......", "......", "......", "......", "......", "......"],
            "enemies": [{
                "id": "bug",
                "hp": 1,
                "pos": {"x": 1, "y": 1},
                "intents": []
            }]
        }))
        .unwrap();
        assert_eq!(level.mech_a, Coord::new(0, 0));
        assert_eq!(level.mech_b, Coord::new(0, 0));
        assert_eq!(level.deploy_zone, None);
        assert!(level.spawn_schedule.is_empty());
        assert!(level.mechs.is_empty());
        assert!(!level.submerged_mechs);
        assert!(!level.disabled_mechs);
        let enemy = &level.enemies[0];
        assert!(enemy.intents.is_empty());
        assert_eq!(enemy.enemy_kind, None);
        assert_eq!(enemy.base_damage, 0);
        assert_eq!(enemy.move_range, 0);
    }

    #[test]
    fn weapon_kind_serde_names_aliases_and_defaults() {
        for (weapon, name, label) in [
            (WeaponKind::Punch, "punch", "Punch"),
            (WeaponKind::Cannon, "cannon", "Cannon"),
            (WeaponKind::Artillery, "artillery", "Artillery"),
            (WeaponKind::Grapple, "grapple", "Grapple"),
            (WeaponKind::Swap, "swap", "Swap"),
            (WeaponKind::Laser, "laser", "Laser"),
            (WeaponKind::SmokePulse, "smoke_pulse", "SmokePulse"),
        ] {
            assert_eq!(weapon.as_str(), label);
            assert_eq!(weapon.to_string(), label);
            assert_eq!(serde_json::to_value(weapon).unwrap(), json!(name));
            let lower: WeaponKind = serde_json::from_value(json!(name)).unwrap();
            assert_eq!(lower, weapon);
            let pascal: WeaponKind = serde_json::from_value(json!(label)).unwrap();
            assert_eq!(pascal, weapon);
        }
        assert_eq!(WeaponKind::default_for_kind(UnitKind::MechA), WeaponKind::Punch);
        assert_eq!(WeaponKind::default_for_kind(UnitKind::MechB), WeaponKind::Artillery);
        assert_eq!(WeaponKind::default_for_kind(UnitKind::MechC), WeaponKind::Cannon);
    }

    #[test]
    fn unit_effective_weapon_prefers_explicit_weapon_and_legacy_json_omits_it() {
        let legacy: Unit = serde_json::from_value(json!({
            "id": "mech_a",
            "side": "mech",
            "kind": "mech_a",
            "hp": 3,
            "max_hp": 3,
            "pos": {"x": 0, "y": 0},
            "acted": false,
            "intent": null
        }))
        .unwrap();
        assert_eq!(legacy.weapon, None);
        assert_eq!(legacy.effective_weapon(), WeaponKind::Punch);
        assert!(serde_json::to_value(&legacy).unwrap().get("weapon").is_none());
        let mut unit = legacy.clone();
        unit.kind = UnitKind::MechC;
        assert_eq!(unit.effective_weapon(), WeaponKind::Cannon);
        unit.weapon = Some(WeaponKind::Laser);
        assert_eq!(unit.effective_weapon(), WeaponKind::Laser);
        let serialized = serde_json::to_value(&unit).unwrap();
        assert_eq!(serialized["weapon"], json!("laser"));
        let parsed: Unit = serde_json::from_value(serialized).unwrap();
        assert_eq!(parsed, unit);
    }

    #[test]
    fn mech_config_defaults_inference_and_level_effective_mechs() {
        let left_b: MechConfig = serde_json::from_value(json!({
            "id": "left_b",
            "pos": {"x": 1, "y": 1}
        }))
        .unwrap();
        assert_eq!(left_b.effective_kind(), UnitKind::MechB);
        assert_eq!(left_b.effective_weapon(), WeaponKind::Artillery);
        assert_eq!(left_b.effective_hp(), 2);
        assert_eq!(left_b.effective_move_range(), 3);
        let cannon_c: MechConfig = serde_json::from_value(json!({
            "id": "cannon_c",
            "pos": {"x": 2, "y": 2}
        }))
        .unwrap();
        assert_eq!(cannon_c.effective_kind(), UnitKind::MechC);
        assert_eq!(cannon_c.effective_weapon(), WeaponKind::Cannon);
        assert_eq!(cannon_c.effective_hp(), 3);
        assert_eq!(cannon_c.effective_move_range(), 3);
        let punch: MechConfig = serde_json::from_value(json!({
            "id": "puncher",
            "pos": {"x": 3, "y": 3}
        }))
        .unwrap();
        assert_eq!(punch.effective_kind(), UnitKind::MechA);
        assert_eq!(punch.effective_weapon(), WeaponKind::Punch);
        assert_eq!(punch.effective_hp(), 3);
        assert_eq!(punch.effective_move_range(), 3);
        let custom: MechConfig = serde_json::from_value(json!({
            "id": "custom",
            "kind": "mech_c",
            "weapon": "laser",
            "hp": 5,
            "move_range": 4,
            "traits": ["flying"],
            "pos": {"x": 4, "y": 4}
        }))
        .unwrap();
        assert_eq!(custom.effective_kind(), UnitKind::MechC);
        assert_eq!(custom.effective_weapon(), WeaponKind::Laser);
        assert_eq!(custom.effective_hp(), 5);
        assert_eq!(custom.effective_move_range(), 4);
        assert!(custom.traits.contains(&UnitTrait::Flying));

        let legacy_level: Level = serde_json::from_value(json!({
            "id": "l",
            "name": "L",
            "max_turns": 1,
            "grid_hp": 1,
            "terrain": ["......", "......", "......", "......", "......", "......"],
            "mech_a": {"x": 0, "y": 0},
            "mech_b": {"x": 5, "y": 5},
            "enemies": []
        }))
        .unwrap();
        let legacy_mechs = legacy_level.effective_mechs();
        assert_eq!(legacy_mechs.len(), 2);
        assert_eq!(legacy_mechs[0].id, "mech_a");
        assert_eq!(legacy_mechs[0].effective_weapon(), WeaponKind::Punch);
        assert_eq!(legacy_mechs[0].pos, Coord::new(0, 0));
        assert_eq!(legacy_mechs[0].effective_move_range(), 3);
        assert_eq!(legacy_mechs[1].id, "mech_b");
        assert_eq!(legacy_mechs[1].effective_weapon(), WeaponKind::Artillery);
        assert_eq!(legacy_mechs[1].pos, Coord::new(5, 5));
        assert_eq!(legacy_mechs[1].effective_move_range(), 3);

        let custom_level: Level = serde_json::from_value(json!({
            "id": "l",
            "name": "L",
            "max_turns": 1,
            "grid_hp": 1,
            "terrain": ["......", "......", "......", "......", "......", "......"],
            "mechs": [
                {"id": "puncher", "pos": {"x": 0, "y": 0}},
                {"id": "cannon_c", "pos": {"x": 1, "y": 0}}
            ],
            "enemies": []
        }))
        .unwrap();
        assert_eq!(custom_level.mech_a, Coord::new(0, 0));
        assert_eq!(custom_level.mech_b, Coord::new(0, 0));
        let custom_mechs = custom_level.effective_mechs();
        assert_eq!(custom_mechs.len(), 2);
        assert_eq!(custom_mechs[0].id, "puncher");
        assert_eq!(custom_mechs[1].effective_weapon(), WeaponKind::Cannon);
    }

    #[test]
    fn mech_config_move_range_defaults_to_three_and_keeps_explicit_override() {
        for (id, kind, expected_kind) in [
            ("mech_a", "mech_a", UnitKind::MechA),
            ("mech_b", "mech_b", UnitKind::MechB),
            ("mech_c", "mech_c", UnitKind::MechC),
        ] {
            let config: MechConfig = serde_json::from_value(json!({
                "id": id,
                "kind": kind,
                "pos": {"x": 0, "y": 0}
            }))
            .unwrap();
            assert_eq!(config.effective_kind(), expected_kind);
            assert_eq!(config.effective_move_range(), 3);
        }
        let overridden: MechConfig = serde_json::from_value(json!({
            "id": "mech_b",
            "kind": "mech_b",
            "move_range": 5,
            "pos": {"x": 0, "y": 0}
        }))
        .unwrap();
        assert_eq!(overridden.effective_move_range(), 5);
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
            phase: BattlePhase::Combat,
            tile_statuses: BTreeMap::new(),
            active_spawns: Vec::new(),
            spawn_schedule: Vec::new(),
            building_hp: BTreeMap::new(),
            hazards: Vec::new(),
            pending_hazards: Vec::new(),
            webbed_by: BTreeMap::new(),
            deploy_zone: None,
            submerged_mechs: false,
            disabled_mechs: false,
        };
        state.record_illegal();
        state.record_illegal();
        assert_eq!(state.illegal_commands, 2);
        assert!(state.tags.is_empty());
    }

    #[test]
    fn hazard_event_serde_defaults_aliases_and_affected_tiles() {
        let airstrike: HazardEvent = serde_json::from_value(json!({
            "kind": "airstrike",
            "turn": 2,
            "targets": [
                {"x": 1, "y": 1},
                {"x": 0, "y": 1},
                {"x": 1, "y": 1},
                {"x": 1, "y": 2},
                {"x": 0, "y": 5}
            ]
        }))
        .unwrap();
        assert_eq!(airstrike.kind_label(), "Airstrike");
        assert_eq!(airstrike.turn(), 2);
        match &airstrike {
            HazardEvent::Airstrike { damage, lethal, .. } => {
                assert_eq!(*damage, 1);
                assert!(!*lethal);
            }
            other => panic!("unexpected hazard {other:?}"),
        }
        assert_eq!(
            airstrike.affected_tiles(),
            vec![
                Coord::new(0, 1),
                Coord::new(1, 1),
                Coord::new(1, 2),
                Coord::new(0, 5)
            ]
        );
        let serialized = serde_json::to_value(&airstrike).unwrap();
        assert_eq!(serialized["kind"], json!("airstrike"));
        assert_eq!(serialized["damage"], json!(1));
        assert_eq!(serialized["lethal"], json!(false));

        let row: HazardEvent = serde_json::from_value(json!({
            "kind": "tidal_wave",
            "turn": 1,
            "axis": "Row",
            "index": 2
        }))
        .unwrap();
        assert_eq!(row.kind_label(), "TidalWave");
        assert_eq!(row.turn(), 1);
        assert_eq!(
            row.affected_tiles(),
            (0..6).map(|x| Coord::new(x, 2)).collect::<Vec<_>>()
        );
        let column: HazardEvent = serde_json::from_value(json!({
            "kind": "tidal_wave",
            "turn": 1,
            "axis": "Column",
            "index": 3
        }))
        .unwrap();
        assert_eq!(
            column.affected_tiles(),
            (0..6).map(|y| Coord::new(3, y)).collect::<Vec<_>>()
        );
        assert_eq!(serde_json::to_value(&column).unwrap()["axis"], json!("column"));
        let out_of_range: HazardEvent = serde_json::from_value(json!({
            "kind": "tidal_wave",
            "turn": 1,
            "axis": "row",
            "index": 6
        }))
        .unwrap();
        assert!(out_of_range.affected_tiles().is_empty());

        let config: BuildingHpConfig =
            serde_json::from_value(json!({"pos": {"x": 2, "y": 3}, "hp": 4})).unwrap();
        assert_eq!(config.pos, Coord::new(2, 3));
        assert_eq!(config.hp, 4);
        let level: Level = serde_json::from_value(json!({
            "id": "l",
            "name": "L",
            "max_turns": 2,
            "grid_hp": 3,
            "terrain": ["......", "......", "......", "......", "......", "......"],
            "enemies": []
        }))
        .unwrap();
        assert!(level.building_hp.is_empty());
        assert!(level.hazards.is_empty());
    }
}
