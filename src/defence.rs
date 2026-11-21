//! Public-information threat estimates and push/fold borders, following the reference bot.
use crate::{model::*, placement::Placement, scoring, tiles};
pub const IGNORE: u16 = u16::MAX;

pub fn threats(table: &TableState) -> Vec<usize> {
  (0..4)
    .filter(|&seat| {
      if seat == table.seat as usize {
        return false;
      }
      let p = &table.players[seat];
      let n = p.melds.len();
      let step = p.discards.len();
      if p.riichi {
        return true;
      }
      if n == 0 {
        return false;
      }
      let han = open_han(table, seat, None)
        + p
          .melds
          .iter()
          .flat_map(|m| &m.tiles)
          .map(|&t| tiles::dora(table, t) as usize)
          .sum::<usize>();
      (n == 1 && step > 5 && han >= 4)
        || (n >= 2 && step > 4 && han >= 3)
        || (step > 10 && han >= 2 && seat == table.dealer as usize)
        || step > 14
        || (step > 9 && n >= 2)
        || n >= 3
    })
    .collect()
}
fn open_han(table: &TableState, seat: usize, tile: Option<usize>) -> usize {
  let p = &table.players[seat];
  let yakuhai: usize = p
    .melds
    .iter()
    .filter(|m| m.kind != MeldKind::Chi)
    .map(|m| table.valued(seat as u8, m.tiles[0] as usize / 4) as usize)
    .sum();
  let all: Vec<_> = p
    .melds
    .iter()
    .flat_map(|m| &m.tiles)
    .map(|t| *t as usize / 4)
    .collect();
  let suit = all.iter().find(|&&t| t < 27).map(|t| t / 9);
  let flush =
    suit.is_some_and(|s| all.iter().all(|&t| t >= 27 || t / 9 == s)) && p.melds.len() >= 2;
  let honor = all.iter().any(|&t| t >= 27);
  if flush && tile.is_none_or(|t| t >= 27 && honor || Some(t / 9) == suit) {
    return yakuhai + if honor { 2 } else { 5 };
  }
  if all.iter().all(|&t| tiles::simple(t)) && tile.is_none_or(tiles::simple) {
    return yakuhai + 1;
  }
  if p.melds.len() >= 2 && p.melds.iter().all(|m| m.kind != MeldKind::Chi) {
    return yakuhai + 2;
  }
  if yakuhai > 0 { yakuhai } else { 1 }
}
pub fn safe_types(table: &TableState, seat: usize) -> [bool; 34] {
  let p = &table.players[seat];
  let mut safe = [false; 34];
  for &t in &p.safe_tile_types {
    safe[t as usize] = true;
  }
  for d in &p.discards {
    safe[d.tile as usize / 4] = true;
  }
  if p.riichi {
    let turn = p
      .riichi_turn
      .or_else(|| p.discards.iter().find(|d| d.riichi).and_then(|d| d.turn));
    if let Some(turn) = turn {
      for discard in table.players.iter().flat_map(|p| &p.discards) {
        if discard.turn.is_some_and(|t| t > turn) {
          safe[discard.tile as usize / 4] = true;
        }
      }
    }
  }
  safe
}
pub fn assumed_cost(
  table: &TableState,
  seat: usize,
  tile: Tile,
  ryanmen: bool,
  known: &[u8; 34],
) -> i32 {
  let p = &table.players[seat];
  let t = tile as usize / 4;
  let bonus = tiles::dora(table, tile) as usize
    * if t >= 27 {
      if known[t] < 2 { 3 } else { 2 }
    } else {
      1
    };
  if p.riichi {
    let declared = p
      .discards
      .iter()
      .position(|d| d.riichi)
      .unwrap_or_else(|| p.discards.len().saturating_sub(1))
      + 1;
    let live_dora: u16 = table
      .dora_indicators
      .iter()
      .map(|&i| tiles::live(known, tiles::dora_type(i) as usize))
      .sum();
    let kans: Vec<_> = p.melds.iter().filter(|m| m.tiles.len() == 4).collect();
    let other_kans = table
      .players
      .iter()
      .enumerate()
      .filter(|(s, _)| *s != seat)
      .flat_map(|(_, p)| &p.melds)
      .filter(|m| m.tiles.len() == 4)
      .count();
    let index = usize::from(declared >= 6)
      + usize::from(declared >= 12)
      + usize::from(p.ippatsu)
      + usize::from(live_dora >= 4)
      + bonus
      + kans.len() * 2
      + kans
        .iter()
        .flat_map(|m| &m.tiles)
        .map(|&t| tiles::dora(table, t) as usize)
        .sum::<usize>()
      + kans
        .iter()
        .map(|m| table.valued(seat as u8, m.tiles[0] as usize / 4) as usize)
        .sum::<usize>()
      + other_kans
      + usize::from(
        t < 27
          && ((3..=5).contains(&(t % 9))
            || (ryanmen && (t % 9 == 1 || t % 9 == 2 || t % 9 == 6 || t % 9 == 7))),
      );
    let scale = if seat == table.dealer as usize {
      [
        2900, 5800, 7700, 12000, 12000, 18000, 18000, 24000, 24000, 48000,
      ]
    } else {
      [
        2000, 3900, 5200, 8000, 8000, 12000, 12000, 16000, 16000, 32000,
      ]
    };
    scale[index.min(9)]
  } else {
    let kan_bonus = p
      .melds
      .iter()
      .filter(|m| m.tiles.len() == 4 && (!m.open() || !tiles::simple(m.tiles[0] as usize / 4)))
      .count();
    let index = open_han(table, seat, Some(t))
      + p
        .melds
        .iter()
        .flat_map(|m| &m.tiles)
        .map(|&t| tiles::dora(table, t) as usize)
        .sum::<usize>()
      + bonus
      + kan_bonus;
    let scale = if seat == table.dealer as usize {
      [
        1000, 2900, 5800, 12000, 12000, 18000, 18000, 24000, 24000, 24000, 36000, 36000, 48000,
      ]
    } else {
      [
        1000, 2000, 3900, 8000, 8000, 12000, 12000, 16000, 16000, 16000, 24000, 24000, 32000,
      ]
    };
    scale[index.clamp(1, 12) - 1]
  }
}

/// Enumerate tanki, shanpon, edge, closed and two-sided shapes left in the unseen pool.
pub fn danger(table: &TableState, seat: usize, tile: Tile, known: &[u8; 34]) -> (u16, bool) {
  let t = tile as usize / 4;
  let safe = safe_types(table, seat);
  if safe[t] {
    return (0, false);
  }
  let p = &table.players[seat];
  let revealed = known[t];
  let tanki = tiles::live(known, t) as i32;
  let shanpon = if t >= 27 {
    3_i32.saturating_sub(revealed as i32).max(0)
  } else if revealed == 2 {
    1
  } else {
    0
  };
  if t >= 27 {
    if tanki + shanpon == 0 {
      return (0, false);
    }
    let value = table.valued(seat as u8, t).min(2) as usize;
    let late = if table.step() > 15 {
      2
    } else if table.step() > 12 {
      1
    } else {
      0
    };
    let second = [[60, 80, 120], [80, 120, 200], [160, 200, 300]];
    let first = [[120, 160, 240], [160, 240, 480], [240, 400, 600]];
    let base = if revealed >= 3 {
      40
    } else if revealed == 2 {
      second[late][value]
    } else {
      first[late][value]
    };
    let flush = p.melds.len() >= 2
      && p
        .melds
        .iter()
        .flat_map(|m| &m.tiles)
        .filter(|t| **t / 4 < 27)
        .map(|t| *t / 4 / 9)
        .collect::<std::collections::HashSet<_>>()
        .len()
        <= 1;
    let yaku_bonus = if flush {
      if revealed >= 3 {
        80
      } else if revealed == 2 {
        160
      } else {
        240
      }
    } else {
      0
    };
    return (
      (base + (tanki + shanpon) * 12 + i32::from(tiles::dora(table, tile)) * 200 + yaku_bonus)
        .max(0) as u16,
      false,
    );
  }
  let r = t % 9;
  let base = t / 9 * 9;
  let copies = |i: usize| tiles::live(known, base + i) as i32;
  let penchan = if r == 2 {
    copies(0) * copies(1)
  } else if r == 6 {
    copies(8) * copies(7)
  } else {
    0
  };
  let kanchan = if (1..=7).contains(&r) {
    copies(r - 1) * copies(r + 1)
  } else {
    0
  };
  let mut ryanmen = 0;
  let mut sides = 0;
  if r <= 5 && !safe[t + 3] {
    let forms = copies(r + 1) * copies(r + 2);
    ryanmen += forms;
    sides += i32::from(forms > 0);
  }
  if r >= 3 && !safe[t - 3] {
    let forms = copies(r - 1) * copies(r - 2);
    ryanmen += forms;
    sides += i32::from(forms > 0);
  }
  if tanki + shanpon + penchan + kanchan + ryanmen == 0 {
    return (0, false);
  }
  let suji = if r < 3 {
    safe[t + 3]
  } else if r > 5 {
    safe[t - 3]
  } else {
    safe[t - 3] && safe[t + 3]
  };
  let kabe = crate::riichi::self_kabe(known, t);
  let mut value = (tanki + shanpon) * 12
    + (penchan + kanchan) * 3
    + ryanmen * 8
    + if sides == 2 {
      500
    } else if sides == 1 {
      300
    } else {
      0
    };
  let seen_before = known[t].saturating_sub(tiles::counts(&table.hand)[t]) > 0;
  if kabe {
    value += if p.riichi {
      if seen_before { 40 } else { 80 }
    } else if seen_before {
      80
    } else {
      140
    };
  } else if suji {
    value += if tiles::terminal(t) {
      if p.riichi {
        if seen_before { 40 } else { 80 }
      } else if seen_before {
        100
      } else {
        200
      }
    } else if p.riichi {
      120
    } else {
      160
    };
    if p.discards.iter().any(|d| {
      d.riichi && d.tile as usize / 4 / 9 == t / 9 && (d.tile as usize / 4 % 9).abs_diff(r) == 3
    }) {
      if r == 1 || r == 7 {
        value += 300;
      } else if r == 2 || r == 6 {
        value += 400;
      }
    }
  }
  if sides > 0 {
    let discards: Vec<_> = p
      .discards
      .iter()
      .filter(|d| !d.tsumogiri)
      .map(|d| d.tile as usize / 4)
      .collect();
    // Matagi suji around the latest hand discards (one in midgame, two late).
    if p.discards.len() > 5 {
      let take = if p.discards.len() > 9 { 2 } else { 1 };
      if discards.iter().rev().take(take).any(|&d| {
        d < 27
          && d / 9 == t / 9
          && [(r as i32 - 1, r as i32 + 2), (r as i32 - 2, r as i32 + 1)]
            .iter()
            .any(|&(a, b)| {
              a >= 0
                && b < 9
                && (d % 9) as i32 > a
                && ((d % 9) as i32) < b
                && !safe[base + a as usize]
                && !safe[base + b as usize]
            })
      }) {
        value += 80;
      }
    }
    for first in 0..4 {
      let a = base + first;
      let b = a + 5;
      if discards.contains(&a)
        && discards.contains(&b)
        && (t == a + 1 || t == b - 1)
        && !safe[a + 1]
        && !safe[b - 1]
      {
        value += 80;
        break;
      }
    }
    let early: Vec<_> = p
      .discards
      .iter()
      .take(5)
      .filter(|d| !d.tsumogiri)
      .map(|d| d.tile as usize / 4)
      .filter(|&d| d < 27 && d / 9 == t / 9)
      .collect();
    if tiles::terminal(t)
      && early
        .iter()
        .any(|&d| (d % 9).abs_diff(r) == 1 || (d % 9).abs_diff(r) == 2)
    {
      value -= 80;
    }
    if (r == 1 || r == 7)
      && early
        .iter()
        .any(|&d| (d % 9).abs_diff(r) == 1 && !tiles::terminal(d))
    {
      value -= 40;
    }
    let mut verified = 0;
    for suit in 0..3 {
      for k in 0..3 {
        let a = safe[suit * 9 + k];
        let b = safe[suit * 9 + k + 3];
        let c = safe[suit * 9 + k + 6];
        verified += if a && c {
          2
        } else if a || c {
          1 + i32::from(b)
        } else if b {
          2
        } else {
          0
        };
      }
    }
    value += (10 - (18 - verified)) * 20;
    if table.dora_indicators.iter().any(|&i| {
      let d = tiles::dora_type(i) as usize;
      d < 27 && d / 9 == t / 9 && (d % 9).abs_diff(r) == 1
    }) {
      value += 80;
    }
  }
  value += i32::from(tiles::dora(table, tile)) * 200;
  (value.clamp(0, u16::MAX as i32) as u16, sides > 0)
}

pub fn annotate(
  table: &TableState,
  options: &mut [DiscardCandidate],
  threats: &[usize],
  known: &[u8; 34],
) {
  let min = options.iter().map(|x| x.shanten).min().unwrap_or(8);
  let placement = Placement::new(table);
  for option in options {
    let after: Vec<_> = table
      .hand
      .iter()
      .copied()
      .filter(|t| *t != option.tile)
      .collect();
    let our_cost = if option.shanten == 0 {
      let mut cost = if option.ukeire > 0 {
        option
          .waits
          .iter()
          .map(|&w| {
            scoring::cost(table, &after, w, option.with_riichi, true).max(0) as u32
              * u32::from(tiles::live(known, w as usize))
          })
          .sum::<u32>()
          / u32::from(option.ukeire)
      } else {
        0
      };
      if cost == 0 && table.step() > 12 {
        cost = 1000;
      }
      if cost < 2500 && table.step() > 15 {
        cost = 2500;
      }
      cost as i32
    } else if option.shanten == 1 {
      if min == 0 {
        2000
      } else if option.ukeire > 0 {
        (option.second_cost / u64::from(option.ukeire)).min(i32::MAX as u64) as i32
      } else {
        0
      }
    } else {
      let dora: usize = table
        .all_own_tiles()
        .iter()
        .map(|&t| tiles::dora(table, t) as usize)
        .sum();
      let scale = if table.dealer() {
        [
          0, 1000, 2900, 5800, 7700, 12000, 18000, 18000, 24000, 24000, 48000,
        ]
      } else {
        [
          0, 1000, 2000, 3900, 5200, 8000, 12000, 12000, 16000, 16000, 32000,
        ]
      };
      scale[(1 + dora).min(10)]
    };
    for &seat in threats {
      let (danger, ryanmen) = danger(table, seat, option.tile, known);
      option.danger[seat] = danger;
      let enemy = assumed_cost(table, seat, option.tile, ryanmen, known);
      let ratio = our_cost as f64 / enemy.max(1) as f64 * 100.0;
      let avg = if option.ukeire > 0 {
        option.second_ukeire as f64 / f64::from(option.ukeire)
      } else {
        0.0
      };
      let mut border = if danger == 0 || placement.must_push(threats, option.shanten, our_cost) {
        IGNORE
      } else if our_cost == 0 {
        0
      } else {
        border(option.shanten, option.ukeire, avg, ratio)
      };
      if option.shanten != 0 && min == 0 {
        border = tune(border, -2);
      }
      border = tune(border, placement.danger_modifier());
      if option.shanten == 0 && table.step() > 12 || option.shanten == 2 && table.step() > 10 {
        border = tune(border, -1);
      }
      if option.shanten == 0 && table.step() > 15 || option.shanten == 1 && table.step() > 12 {
        border = tune(border, -2);
      }
      if option.shanten == 2 && table.step() > 12 {
        border = 0;
      }
      option.danger_border[seat] = border;
    }
  }
}
fn border(shanten: i8, ukeire: u16, avg: f64, ratio: f64) -> u16 {
  let select = |thresholds: &[f64], values: &[u16]| {
    values[thresholds
      .iter()
      .position(|&t| ratio >= t)
      .unwrap_or(thresholds.len())]
  };
  match shanten {
    0 => match ukeire {
      6.. => select(&[70., 50., 30.], &[IGNORE, 1200, 1000, 600]),
      4..=5 => select(&[100., 70., 50., 30.], &[IGNORE, 1200, 800, 700, 500]),
      2..=3 => select(
        &[200., 100., 70., 50., 30.],
        &[IGNORE, 1200, 1000, 700, 600, 400],
      ),
      _ => select(&[400., 200., 100., 50.], &[IGNORE, 1200, 800, 600, 400]),
    },
    1 => {
      let v = if ukeire >= 32 && avg >= 6. {
        [IGNORE, 1200, 1000, 600, 400, 120]
      } else if ukeire >= 20 && avg >= 6. {
        [IGNORE, 1200, 1000, 500, 300, 120]
      } else if ukeire >= 12 && avg >= 4. {
        [1000, 800, 700, 400, 200, 0]
      } else if ukeire >= 7 && avg >= 2. {
        [800, 700, 500, 200, 80, 0]
      } else if ukeire >= 3 && avg >= 1. {
        [600, 400, 200, 80, 0, 0]
      } else {
        [0; 6]
      };
      select(&[400., 200., 100., 50., 20.], &v)
    }
    2 if ukeire >= 40 => select(&[400., 200., 100.], &[800, 600, 120, 0]),
    2 if ukeire >= 20 => select(&[400., 200., 100.], &[700, 300, 80, 0]),
    _ => 0,
  }
}
fn tune(border: u16, modifier: i8) -> u16 {
  let levels = [
    0, 80, 120, 200, 300, 400, 500, 600, 700, 800, 1000, 1200, IGNORE,
  ];
  let at = levels.iter().position(|&x| x == border).unwrap_or(0) as i8;
  levels[(at + modifier).clamp(0, 12) as usize]
}
pub fn acceptable(option: &DiscardCandidate, threats: &[usize]) -> bool {
  threats
    .iter()
    .all(|&s| option.danger[s] <= option.danger_border[s])
}
pub fn weighted_danger(
  table: &TableState,
  option: &DiscardCandidate,
  threats: &[usize],
  known: &[u8; 34],
) -> u64 {
  let costs: Vec<_> = threats
    .iter()
    .map(|&s| assumed_cost(table, s, option.tile, true, known) as u64)
    .collect();
  let max = costs.iter().max().copied().unwrap_or(1);
  threats
    .iter()
    .zip(costs)
    .filter(|(_, c)| *c * 100 >= max * 40)
    .map(|(&s, c)| u64::from(option.danger[s]) * c)
    .sum()
}
