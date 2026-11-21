//! Public meld/river inference from upstream defence/yaku_analyzer.
use crate::{model::*, tiles};

#[derive(Clone, Copy, PartialEq)]
enum Yaku {
  Yakuhai(u8),
  Chinitsu(usize),
  Honitsu(usize),
  Toitoi,
  Tanyao,
  Atodzuke,
}

pub struct Analysis {
  active: Vec<Yaku>,
}

impl Analysis {
  pub fn new(table: &TableState, seat: usize) -> Self {
    let p = &table.players[seat];
    let mut active = Vec::new();
    let yakuhai = p
      .melds
      .iter()
      .map(|m| table.valued(seat as u8, m.tiles[0] as usize / 4))
      .sum();
    if yakuhai > 0 {
      active.push(Yaku::Yakuhai(yakuhai));
    }
    if let Some(suit) = flush(p, false) {
      active.push(Yaku::Chinitsu(suit));
    }
    if let Some(suit) = flush(p, true) {
      active.push(Yaku::Honitsu(suit));
    }
    if p.melds.len() >= 2
      && (p.discards.len() >= 10 || p.melds.len() >= 3)
      && p.melds.iter().all(|m| m.kind != MeldKind::Chi)
    {
      active.push(Yaku::Toitoi);
    }
    if !p.melds.is_empty()
      && p
        .melds
        .iter()
        .flat_map(|m| &m.tiles)
        .all(|t| tiles::simple(*t as usize / 4))
    {
      active.push(Yaku::Tanyao);
    }
    if active.is_empty() {
      active.push(Yaku::Atodzuke);
    }
    Self { active }
  }

  fn safe_for(table: &TableState, seat: usize, yaku: Yaku, tile: usize, known: &[u8; 34]) -> bool {
    match yaku {
      Yaku::Yakuhai(_) => false,
      Yaku::Chinitsu(s) => tile >= 27 || tile / 9 != s,
      Yaku::Honitsu(s) => tile < 27 && tile / 9 != s,
      Yaku::Toitoi => known[tile] == 4,
      Yaku::Tanyao => !tiles::simple(tile),
      Yaku::Atodzuke => tile < 27 || table.valued(seat as u8, tile) == 0,
    }
  }

  pub fn safe(&self, table: &TableState, seat: usize, tile: usize, known: &[u8; 34]) -> bool {
    self
      .active
      .iter()
      .all(|&y| Self::safe_for(table, seat, y, tile, known))
  }

  fn absorbed(
    &self,
    table: &TableState,
    seat: usize,
    yaku: Yaku,
    tile: Option<usize>,
    known: &[u8; 34],
  ) -> bool {
    let absorber = match yaku {
      Yaku::Honitsu(_) => self.active.iter().find(|y| matches!(y, Yaku::Chinitsu(_))),
      Yaku::Toitoi => self.active.iter().find(|y| **y == Yaku::Tanyao),
      Yaku::Atodzuke => return self.active.len() > 1,
      _ => None,
    };
    absorber.is_some_and(|&y| tile.is_none_or(|t| !Self::safe_for(table, seat, y, t, known)))
  }

  fn han(p: &Player, yaku: Yaku) -> usize {
    let open = p.melds.iter().any(Meld::open);
    match yaku {
      Yaku::Yakuhai(h) => h as usize,
      Yaku::Chinitsu(_) => {
        if open {
          5
        } else {
          6
        }
      }
      Yaku::Honitsu(_) => {
        if open {
          2
        } else {
          3
        }
      }
      Yaku::Toitoi => 2,
      _ => 1,
    }
  }

  pub fn sure_han(&self, table: &TableState, seat: usize, known: &[u8; 34]) -> usize {
    if let Some(Yaku::Yakuhai(h)) = self.active.first() {
      return *h as usize;
    }
    self
      .active
      .iter()
      .find(|&&y| !self.absorbed(table, seat, y, None, known))
      .map_or(1, |&y| Self::han(&table.players[seat], y))
  }

  pub fn han_for_tile(
    &self,
    table: &TableState,
    seat: usize,
    tile: usize,
    known: &[u8; 34],
  ) -> usize {
    let p = &table.players[seat];
    // Integer half-han units retain the reference's 0.5 tenpai probability.
    self
      .active
      .iter()
      .filter(|&&y| {
        !Self::safe_for(table, seat, y, tile, known)
          && !self.absorbed(table, seat, y, Some(tile), known)
      })
      .map(|&y| {
        let modifier = match y {
          Yaku::Chinitsu(s) | Yaku::Honitsu(s)
            if p.melds.len() <= 3
              && !p
                .discards
                .iter()
                .any(|d| d.tile < 108 && d.tile as usize / 4 / 9 == s) =>
          {
            1
          }
          _ => 2,
        };
        Self::han(p, y) * modifier
      })
      .sum::<usize>()
      / 2
  }

  pub fn bonus(&self, table: &TableState, seat: usize, tile: Tile, known: &[u8; 34]) -> i32 {
    let t = tile as usize / 4;
    let valued = table.valued(seat as u8, t) > 0;
    self
      .active
      .iter()
      .map(|&y| match y {
        Yaku::Honitsu(_) if t >= 27 => match known[t] {
          1 => 280,
          2 => 160,
          3 => 80,
          _ => 0,
        },
        Yaku::Toitoi => match known[t] {
          1 => {
            (if valued { 240 } else { 160 })
              + i32::from(
                tiles::dora(table, tile) - u8::from(table.rules.red_fives.contains(&tile)),
              ) * 240
          }
          2 if valued => 120,
          _ => 0,
        },
        Yaku::Atodzuke if valued && known[t] < 3 => 400,
        _ => 0,
      })
      .sum()
  }
}

fn flush(p: &Player, honors: bool) -> Option<usize> {
  let discards = p.discards.len();
  if p.melds.is_empty() || (discards < if honors { 6 } else { 5 } && p.melds.len() < 3) {
    return None;
  }
  let mut current = None;
  for m in &p.melds {
    let t = m.tiles[0] as usize / 4;
    if t >= 27 {
      if honors {
        continue;
      } else {
        return None;
      }
    }
    if current.is_some_and(|s| s != t / 9) {
      return None;
    }
    current = Some(t / 9);
  }
  let mut counts = [0; 4];
  for d in &p.discards {
    counts[(d.tile as usize / 4 / 9).min(3)] += 1;
  }
  let least = (0..3).min_by_key(|&s| counts[s]).unwrap();
  if honors {
    if counts[least] * 100 <= discards * 20 && counts[3] * 100 <= discards * 30 {
      // The upstream compares the full count_tiles_by_suits dictionaries:
      // a meld's suit has count=1, so the river's least suit must too.
      if current.is_some_and(|s| s != least || counts[least] != 1) {
        return None;
      }
      current = Some(least);
    }
  } else {
    let s = current?;
    if counts[s] != counts[least]
      || if discards >= 10 {
        counts[least] * 100 > discards * 30
      } else {
        p.melds.len() < 2 || counts[least] > 1
      }
    {
      return None;
    }
  }
  let suit = current?;
  let positions: Vec<_> = p
    .discards
    .iter()
    .enumerate()
    .filter(|(_, d)| d.tile < 108 && d.tile as usize / 4 / 9 == suit)
    .map(|(i, _)| i)
    .collect();
  if let Some(&first) = positions.first() {
    let reference = positions[usize::from(positions.len() > 1)];
    if first <= discards / if honors { 4 } else { 3 }
      || p.discards[reference..]
        .iter()
        .any(|d| !d.tsumogiri && d.tile < 108 && d.tile as usize / 4 / 9 != suit)
    {
      return None;
    }
  }
  Some(suit)
}
