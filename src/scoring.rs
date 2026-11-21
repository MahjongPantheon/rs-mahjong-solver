use crate::{model::*, tiles};
use riichi_rust::{RiichiHand, RiichiOptions, calc_riichi};

/// Score a hypothetical wait with a non-red copy, matching the reference's estimation.
pub fn cost(table: &TableState, hand: &[Tile], winning_type: u8, riichi: bool, tsumo: bool) -> i32 {
  let mut options = RiichiOptions {
    dora: table
      .dora_indicators
      .iter()
      .map(|&i| (tiles::dora_type(i) + 1) as i8)
      .collect(),
    aka_count: hand
      .iter()
      .chain(table.me().melds.iter().flat_map(|m| &m.tiles))
      .filter(|t| table.rules.red_fives.contains(t))
      .count() as i8,
    first_take: false,
    riichi,
    ippatsu: false,
    double_riichi: false,
    last_tile: false,
    after_kan: false,
    tile_discarded_by_someone: if tsumo { -1 } else { (winning_type + 1) as i8 },
    bakaze: (28 + table.round_index / 4) as i8,
    jikaze: (table.wind(table.seat) + 1) as i8,
    allow_aka: !table.rules.red_fives.is_empty(),
    allow_kuitan: table.rules.open_tanyao,
    with_kiriage: false,
    disabled_yaku: vec![],
    local_yaku_enabled: vec![],
    all_local_yaku_enabled: false,
    allow_double_yakuman: false,
  };
  let mut closed: Vec<_> = hand.iter().map(|t| (t / 4 + 1) as i8).collect();
  if tsumo {
    closed.push((winning_type + 1) as i8);
  }
  let input = RiichiHand {
    closed_part: closed,
    open_part: table
      .me()
      .melds
      .iter()
      .map(|m| {
        (
          m.open(),
          m.tiles.iter().map(|t| (t / 4 + 1) as i8).collect(),
        )
      })
      .collect(),
  };
  calc_riichi(input, &mut options, false).map_or(0, |r| if r.is_agari { r.ten } else { 0 })
}

/// Abstract value for a single wait, including dead waits used by tanki ranking.
pub fn wait_value(table: &TableState, hand: &[Tile], wait: u8, riichi: bool, furiten: bool) -> u64 {
  let tsumo = cost(table, hand, wait, riichi, true).max(0) as u64;
  let ron = if furiten {
    0
  } else {
    cost(table, hand, wait, riichi, false).max(0) as u64
  };
  (tsumo + 3 * ron) / 4
}

pub fn expected_value(
  table: &TableState,
  hand: &[Tile],
  waits: &[u8],
  known: &[u8; 34],
  riichi: bool,
  furiten: bool,
) -> u64 {
  waits
    .iter()
    .map(|&w| {
      let tsumo = cost(table, hand, w, riichi, true).max(0) as u64;
      let ron = if furiten {
        0
      } else {
        cost(table, hand, w, riichi, false).max(0) as u64
      };
      (tsumo + 3 * ron) * u64::from(tiles::live(known, w as usize)) / 4
    })
    .sum()
}
