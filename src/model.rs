use serde::{Deserialize, Serialize};

/// Physical copy 0..=135. Tile type is `tile / 4`.
pub type Tile = u8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeldKind {
  Chi,
  Pon,
  Ankan,
  Daiminkan,
  Shominkan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Meld {
  pub kind: MeldKind,
  pub tiles: Vec<Tile>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub called_tile: Option<Tile>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub from: Option<u8>,
}
impl Meld {
  pub fn open(&self) -> bool {
    self.kind != MeldKind::Ankan
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Discard {
  pub tile: Tile,
  #[serde(default)]
  pub tsumogiri: bool,
  #[serde(default)]
  pub riichi: bool,
  /// Global chronological discard index, needed to reconstruct post-riichi safety.
  #[serde(default)]
  pub turn: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Player {
  pub score: i32,
  #[serde(default)]
  pub discards: Vec<Discard>,
  #[serde(default)]
  pub melds: Vec<Meld>,
  #[serde(default)]
  pub riichi: bool,
  #[serde(default)]
  pub ippatsu: bool,
  #[serde(default)]
  pub riichi_turn: Option<u16>,
  #[serde(default)]
  pub safe_tile_types: Vec<u8>,
  /// Original seat for placement tie breaks; seats in `players` stay fixed all session.
  pub initial_seat: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rules {
  #[serde(default = "yes")]
  pub open_tanyao: bool,
  #[serde(default = "red_fives")]
  pub red_fives: Vec<Tile>,
  #[serde(default = "last_round")]
  pub last_round: u8,
}
fn yes() -> bool {
  true
}
fn red_fives() -> Vec<Tile> {
  vec![16, 52, 88]
}
fn last_round() -> u8 {
  7
}
impl Default for Rules {
  fn default() -> Self {
    Self {
      open_tanyao: true,
      red_fives: red_fives(),
      last_round: 7,
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PolicySettings {
  #[serde(default = "yes")]
  pub defence_enabled: bool,
  #[serde(default)]
  pub tenpai_danger_adjustment: i8,
  #[serde(default)]
  pub one_shanten_danger_adjustment: i8,
  #[serde(default)]
  pub two_shanten_danger_adjustment: i8,
  #[serde(default = "normal_lookahead")]
  pub lookahead: u8,
}
fn normal_lookahead() -> u8 {
  2
}
impl Default for PolicySettings {
  fn default() -> Self {
    Self {
      defence_enabled: true,
      tenpai_danger_adjustment: 0,
      one_shanten_danger_adjustment: 0,
      two_shanten_danger_adjustment: 0,
      lookahead: 2,
    }
  }
}
impl PolicySettings {
  fn is_default(&self) -> bool {
    self == &Self::default()
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableState {
  #[serde(default, skip_serializing_if = "PolicySettings::is_default")]
  pub policy: PolicySettings,
  pub seat: u8,
  pub dealer: u8,
  pub round_index: u8,
  #[serde(default)]
  pub honba: u16,
  #[serde(default)]
  pub riichi_sticks: u16,
  pub tiles_remaining: u8,
  pub hand: Vec<Tile>,
  #[serde(default)]
  pub drawn_tile: Option<Tile>,
  /// Zero-based tile TYPES (0..=33), not physical copies. They are counted as visible.
  #[serde(default)]
  pub dora_indicators: Vec<u8>,
  /// Optional physical indicators, aligned with dora_indicators, for red visibility.
  #[serde(default)]
  pub dora_indicator_tiles: Vec<Tile>,
  pub players: [Player; 4],
  #[serde(default)]
  pub rules: Rules,
  #[serde(default)]
  pub meld_was_called: bool,
}
impl TableState {
  pub fn me(&self) -> &Player {
    &self.players[self.seat as usize]
  }
  pub fn open(&self) -> bool {
    self.me().melds.iter().any(Meld::open)
  }
  pub fn step(&self) -> usize {
    self.me().discards.len()
  }
  pub fn dealer(&self) -> bool {
    self.seat == self.dealer
  }
  pub fn wind(&self, seat: u8) -> usize {
    27 + ((seat + 4 - self.dealer) % 4) as usize
  }
  pub fn valued(&self, seat: u8, tile_type: usize) -> u8 {
    u8::from(tile_type >= 31)
      + u8::from(tile_type == self.wind(seat))
      + u8::from(tile_type == 27 + (self.round_index / 4) as usize)
  }
  pub fn all_own_tiles(&self) -> Vec<Tile> {
    self
      .hand
      .iter()
      .copied()
      .chain(self.me().melds.iter().flat_map(|m| m.tiles.iter().copied()))
      .collect()
  }
}

/// All legal alternatives are supplied by the authoritative engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
  Discard {
    tile: Tile,
    #[serde(default)]
    riichi: bool,
  },
  Meld {
    meld: Meld,
  },
  Ron,
  Tsumo,
  Abort,
  Pass,
  Confirm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
  Tanyao,
  Yakuhai,
  Honitsu,
  Chinitsu,
  FormalTenpai,
  OpenTenpai,
}

/// Last completed discard evaluation, retained explicitly by the caller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HandState {
  pub shanten: i8,
  pub waits: Vec<u8>,
  pub ukeire: u16,
}

/// Explicit caller-owned memory preserves the upstream bot's sticky opening strategy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PolicyContext {
  #[serde(default)]
  pub strategy: Option<Strategy>,
  #[serde(default)]
  pub suit: Option<u8>,
  #[serde(default)]
  pub planned_discard: Option<Tile>,
  #[serde(default)]
  pub hand_state: Option<HandState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
  pub table: TableState,
  pub legal_actions: Vec<Action>,
  #[serde(default)]
  pub context: PolicyContext,
  /// For ron evaluation. Physical tile remains outside the concealed hand.
  #[serde(default)]
  pub offered_tile: Option<Tile>,
  #[serde(default)]
  pub offered_by: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
  pub action: Action,
  pub context: PolicyContext,
  pub reason: String,
  pub candidates: Vec<DiscardCandidate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscardCandidate {
  pub tile: Tile,
  pub shanten: i8,
  pub waits: Vec<u8>,
  pub ukeire: u16,
  /// May include half-wait penalties for atodzuke branches.
  pub second_ukeire: f64,
  pub second_cost: f64,
  #[serde(default)]
  pub average_second_level_waits: f64,
  #[serde(default)]
  pub average_second_level_cost: u32,
  pub value: u32,
  pub danger: [u16; 4],
  pub danger_border: [u16; 4],
  pub with_riichi: bool,
  pub expected_value: u64,
  pub furiten: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotError(pub String);
impl std::fmt::Display for BotError {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    self.0.fmt(f)
  }
}
impl std::error::Error for BotError {}
