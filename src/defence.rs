//! Public-information threat estimates and push/fold borders, following the reference bot.
use crate::{enemy_yaku::Analysis, model::*, placement::Placement, scoring, tiles};
pub const IGNORE: u16 = u16::MAX;

pub fn threats(table: &TableState) -> Vec<usize> {
  if !table.policy.defence_enabled {
    return vec![];
  }
  let known = tiles::known(table);
  (1..4)
    .map(|offset| (table.seat as usize + offset) % 4)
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
      let han = Analysis::new(table, seat).sure_han(table, seat, &known)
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
      .sum::<u16>()
      + table
        .rules
        .red_fives
        .iter()
        .filter(|tile| {
          !table.hand.contains(tile)
            && !table.dora_indicator_tiles.contains(tile)
            && !table.players.iter().any(|p| {
              p.discards.iter().any(|d| d.tile == **tile)
                || p.melds.iter().any(|m| m.tiles.contains(tile))
            })
        })
        .count() as u16;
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
        .map(|m| usize::from(table.valued(seat as u8, m.tiles[0] as usize / 4) > 0))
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
    let han = Analysis::new(table, seat).han_for_tile(table, seat, t, known);
    if han == 0 {
      return 0;
    }
    let index = han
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
  let yaku = (!p.riichi && !p.melds.is_empty()).then(|| Analysis::new(table, seat));
  if yaku.as_ref().is_some_and(|a| a.safe(table, seat, t, known)) {
    return (0, false);
  }
  let yaku_bonus = yaku
    .as_ref()
    .map_or(0, |a| a.bonus(table, seat, tile, known));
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
    let late = if p.discards.len() > 12 {
      2
    } else if p.discards.len() > 6 {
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
  // Suji patterns use the opponent's river, while impossible ryanmen shapes
  // above also use post-riichi furiten tiles from the other players' rivers.
  let mut river = [false; 34];
  for d in &p.discards {
    river[d.tile as usize / 4] = true;
  }
  let suji = |tile: usize| {
    let base = tile / 9 * 9;
    let group = tile % 3;
    river[base + group + 3] || river[base + group] && river[base + group + 6]
  };
  let kabe = kabe(known, t);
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
  let shonpai = known[t] == 1;
  if let Some(strong) = kabe.filter(|strong| *strong || !tiles::terminal(t)) {
    value += match (p.melds.iter().any(Meld::open), strong, shonpai) {
      (false, true, true) => 200,
      (false, true, false) => 40,
      (false, false, true) => 120,
      (false, false, false) => 80,
      (true, true, true) => 300,
      (true, true, false) => 60,
      (true, false, true) => 200,
      (true, false, false) => 120,
    };
  } else if suji(t) {
    value += if tiles::terminal(t) {
      if p.riichi {
        if shonpai { 80 } else { 40 }
      } else if shonpai {
        200
      } else {
        100
      }
    } else {
      // The reference replaces the normal suji value with the declaration
      // trap value; it does not add both. Its rank check spans all suits.
      if let Some(declared) = p.discards.iter().find(|d| d.riichi) {
        let d = declared.tile as usize / 4;
        if d % 9 == 4 && (r == 1 || r == 7) {
          300
        } else if (r == 2 || r == 6) && (3..=5).contains(&(d % 9)) && d < 27 && suji(d) {
          400
        } else {
          120
        }
      } else if p.melds.iter().any(Meld::open) {
        160
      } else {
        120
      }
    };
  }
  if sides > 0 {
    let matagi = matagi(p, t, &river);
    let aidayonken = aidayonken(p, t);
    value += i32::from(matagi) * 80 + i32::from(aidayonken) * 80;
    value += early_bonus(p, t, matagi || aidayonken);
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
      let d = i as usize;
      d < 27 && d / 9 == t / 9 && (d % 9).abs_diff(r) == 1
    }) {
      value += 80;
    }
  }
  value += i32::from(tiles::dora(table, tile)) * 200 + yaku_bonus;
  (value.clamp(0, u16::MAX as i32) as u16, sides > 0)
}

/// The upstream full/weak wall matrix. Partial walls do not add base danger.
fn kabe(known: &[u8; 34], tile: usize) -> Option<bool> {
  const STRONG: &[(&[usize], &[usize])] = &[
    (&[1], &[0]),
    (&[2], &[0, 1]),
    (&[6], &[7, 8]),
    (&[7], &[8]),
    (&[0, 3], &[2, 3]),
    (&[1, 3], &[2]),
    (&[1, 4], &[2, 3]),
    (&[2, 4], &[3]),
    (&[2, 5], &[3, 4]),
    (&[3, 5], &[4]),
    (&[3, 6], &[4, 5]),
    (&[4, 6], &[5]),
    (&[4, 7], &[5, 6]),
    (&[5, 7], &[6]),
    (&[5, 8], &[6, 7]),
  ];
  const WEAK: &[(&[usize], &[usize])] = &[
    (&[3], &[1, 2]),
    (&[4], &[2, 6]),
    (&[5], &[6, 7]),
    (&[1, 5], &[3]),
    (&[2, 6], &[4]),
    (&[3, 7], &[5]),
  ];
  let base = tile / 9 * 9;
  for (matrix, strong) in [(STRONG, true), (WEAK, false)] {
    if matrix.iter().any(|(walls, blocked)| {
      blocked.contains(&(tile % 9)) && walls.iter().all(|&w| known[base + w] == 4)
    }) {
      return Some(strong);
    }
  }
  None
}

pub fn strong_kabe(known: &[u8; 34], tile: usize) -> bool {
  tile < 27 && kabe(known, tile) == Some(true)
}

fn matagi(p: &Player, tile: usize, river: &[bool; 34]) -> bool {
  if p.discards.len() <= 5 {
    return false;
  }
  let take = if p.discards.len() > 9 { 2 } else { 1 };
  let base = tile / 9 * 9;
  p.discards
    .iter()
    .rev()
    .filter(|d| !d.tsumogiri)
    .take(take)
    .any(|d| {
      let d = d.tile as usize / 4;
      d < 27
        && d / 9 == tile / 9
        && (0..6).any(|low| {
          (d == base + low + 1 || d == base + low + 2)
            && (tile == base + low || tile == base + low + 3)
            && !river[base + low]
            && !river[base + low + 3]
        })
    })
}

fn active_discards(p: &Player) -> &[Discard] {
  p.discards
    .iter()
    .rposition(|d| !d.tsumogiri)
    .map_or(&[], |i| &p.discards[..=i])
}

fn aidayonken(p: &Player, tile: usize) -> bool {
  let discards = active_discards(p);
  let has = |rank| {
    discards
      .iter()
      .any(|d| d.tile as usize / 4 == tile / 9 * 9 + rank)
  };
  // Upstream compares list(set intersection) to an ordered pattern. With its
  // integer ranks only [1, 6] and [2, 7] pass that comparison; [3, 8] and
  // [4, 9] iterate in reverse order. Preserve the measured reference behavior.
  (0..2).any(|low| {
    has(low)
      && has(low + 5)
      && !has(low + 1)
      && !has(low + 4)
      && (tile % 9 == low + 1 || tile % 9 == low + 4)
  })
}

fn early_bonus(p: &Player, tile: usize, other_bonus: bool) -> i32 {
  if ![0, 1, 7, 8].contains(&(tile % 9)) {
    return 0;
  }
  let discards = active_discards(p);
  let central: Vec<_> = discards
    .iter()
    .map(|d| d.tile as usize / 4)
    .filter(|&t| tiles::simple(t))
    .collect();
  let latest: Vec<_> = discards
    .iter()
    .rev()
    .filter(|d| !d.tsumogiri)
    .take(3)
    .map(|d| d.tile as usize / 4)
    .collect();
  if discards.len() <= 5 || central.len() <= 3 || latest.len() < 3 {
    return 0;
  }
  for &d in central.iter().take((central.len() - 3).min(3)) {
    if d / 9 != tile / 9 || latest.contains(&d) {
      continue;
    }
    let r = tile % 9;
    if !other_bonus {
      if (d % 9 == 1 && r == 0) || (d % 9 == 7 && r == 8) {
        return -80;
      }
      if (d % 9 == 2 && r <= 1) || (d % 9 == 6 && r >= 7) {
        return -60;
      }
    }
    if d % 9 == 4 && (r == 0 || r == 8) {
      return 80;
    }
  }
  0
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
        option.average_second_level_cost.min(i32::MAX as u32) as i32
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
    let mut any_ryanmen = false;
    for &seat in threats {
      let (danger, ryanmen) = danger(table, seat, option.tile, known);
      any_ryanmen |= ryanmen;
      option.danger[seat] = danger;
      let enemy = assumed_cost(table, seat, option.tile, any_ryanmen, known);
      if danger == 0 || enemy == 0 {
        option.danger_border[seat] = IGNORE;
        continue;
      }
      let ratio = our_cost as f64 / enemy.max(1) as f64 * 100.0;
      let avg = if option.ukeire > 0 {
        option.average_second_level_waits
      } else {
        0.0
      };
      let mut border = if danger == 0 {
        IGNORE
      } else if our_cost == 0 {
        0
      } else if option.shanten <= 2 && placement.must_push(threats, option.shanten, our_cost) {
        IGNORE
      } else {
        border(option.shanten, option.ukeire, avg, ratio)
      };
      if option.shanten != 0 && min == 0 {
        border = tune(border, -2);
      }
      let configured = match option.shanten {
        0 => table.policy.tenpai_danger_adjustment,
        1 => table.policy.one_shanten_danger_adjustment,
        2 => table.policy.two_shanten_danger_adjustment,
        _ => 0,
      };
      border = tune(border, placement.danger_modifier() + configured);
      if option.shanten == 0 && table.step() > 15 || option.shanten == 1 && table.step() > 12 {
        border = tune(border, -2);
      } else if (option.shanten == 0 && table.step() > 12
        || option.shanten == 2 && table.step() > 10)
        && border != IGNORE
      {
        border = tune(border, -1);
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
  let mut any_ryanmen = false;
  let costs: Vec<_> = threats
    .iter()
    .map(|&s| {
      any_ryanmen |= danger(table, s, option.tile, known).1;
      if option.danger[s] == 0 {
        0
      } else {
        assumed_cost(table, s, option.tile, any_ryanmen, known) as u64
      }
    })
    .collect();
  let max = costs.iter().max().copied().unwrap_or(1);
  let relevant: Vec<_> = threats
    .iter()
    .zip(costs)
    .filter(|(_, c)| *c > 0 && *c * 100 >= max * 40)
    .collect();
  // Scale the reference's 1.0/0.8 factors by five to keep comparisons exact
  // without rounding floating point scores.
  let multiplier = if relevant.len() > 1 { 4 } else { 5 };
  relevant
    .into_iter()
    .map(|(&s, c)| u64::from(option.danger[s]) * c)
    .sum::<u64>()
    * multiplier
}
