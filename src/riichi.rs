//! Wait-quality rules from upstream game/ai/riichi.py.
use crate::{model::*, placement::Placement, scoring, tiles};

pub fn should_riichi(
  table: &TableState,
  choice: &DiscardCandidate,
  threats: &[usize],
  known: &[u8; 34],
) -> bool {
  if choice.shanten != 0
    || choice.ukeire == 0
    || table.open()
    || table.me().riichi
    || table.me().score < 1000
    || table.tiles_remaining <= 4
  {
    return false;
  }
  if table.step() == 0 && !table.meld_was_called {
    return true;
  }
  let hand: Vec<_> = table
    .hand
    .iter()
    .copied()
    .filter(|t| *t != choice.tile)
    .collect();
  let dama: Vec<_> = choice
    .waits
    .iter()
    .map(|&w| scoring::cost(table, &hand, w, false, false))
    .collect();
  let reach: Vec<_> = choice
    .waits
    .iter()
    .map(|&w| scoring::cost(table, &hand, w, true, false))
    .collect();
  let min_dama = dama.iter().filter(|&&c| c > 0).min().copied().unwrap_or(0);
  let min_reach = reach.iter().filter(|&&c| c > 0).min().copied().unwrap_or(0);
  let all_yaku = dama.iter().all(|&c| c > 0);
  if let Some(force) = Placement::new(table).riichi(all_yaku, choice.ukeire, min_reach, min_dama) {
    return force;
  }
  let n = choice.ukeire;
  let step = table.step();
  let dealer = table.dealer();
  if choice.waits.len() > 1 {
    if threats.contains(&(table.dealer as usize)) && min_reach <= 1300 {
      return false;
    }
    if !all_yaku {
      return true;
    }
    if n <= 2 || (!threats.is_empty() && step >= 9) {
      return false;
    }
    if n <= 4 {
      return min_dama < if dealer { 7700 } else { 5200 };
    }
    if n <= 6 {
      let limit = if step > 6 {
        if dealer { 11600 } else { 7700 }
      } else if dealer {
        18000
      } else {
        12000
      };
      return min_dama < limit;
    }
    return min_dama < if dealer { 18000 } else { 12000 };
  }
  let wait = choice.waits[0] as usize;
  let rank = wait % 9;
  let suji = self_suji(table, wait);
  let kabe = self_kabe(known, wait);
  let (tanki, pairs) = wait_kind(table, &hand, wait as u8);
  if min_dama > 0 {
    if wait >= 27 {
      return min_dama < if dealer { 12000 } else { 8000 };
    }
    if tanki && !pairs {
      if (3..=5).contains(&rank) || n == 1 {
        return false;
      }
      if !tiles::terminal(wait) && min_dama >= if dealer { 7700 } else { 5200 } {
        return false;
      }
      return (suji || kabe) && threats.is_empty();
    }
    if pairs {
      if n == 1 {
        return false;
      }
      if (tiles::terminal(wait) && step < 7)
        || (tiles::terminal(wait) && step < 12 && n == 3)
        || ((rank == 1 || rank == 7) && step < 12 && n == 3)
      {
        return true;
      }
      return (suji || kabe) && threats.is_empty();
    }
    if n == 1 {
      return false;
    }
    if dealer {
      return true;
    }
    if !threats.is_empty() && min_reach < 2600 {
      return false;
    }
    if (3..=5).contains(&rank) {
      return min_reach >= 2600;
    }
    if n == 2 && min_dama >= if dealer { 7700 } else { 5200 } {
      return false;
    }
    if n > 2 && (suji || kabe) {
      return true;
    }
    if rank == 1 || rank == 7 {
      if step < 7 && min_dama < if dealer { 18000 } else { 8000 } {
        return true;
      }
      if step < 12 && min_dama < if dealer { 12000 } else { 5200 } {
        return true;
      }
    }
    if rank == 2 || rank == 6 {
      if step < 7 && min_dama < if dealer { 12000 } else { 5200 } {
        return true;
      }
      if step < 12 && min_dama < if dealer { 7700 } else { 5200 } {
        return true;
      }
    }
    if dealer && step < 15 && 2000 < min_dama && min_dama < 7700 {
      return true;
    }
    return suji || kabe;
  }
  if wait >= 27 {
    return true;
  }
  if n > 1
    && (tiles::terminal(wait)
      || table
        .dora_indicators
        .iter()
        .any(|&i| tiles::dora_type(i) as usize == wait))
  {
    return true;
  }
  if tanki {
    if !suji && !kabe {
      return false;
    }
    if step < 6 && (n == 1 || (3..=5).contains(&rank)) {
      return false;
    }
  } else if threats.is_empty() && (4..=6).contains(&rank) {
    return n == 4 || step >= 6;
  }
  true
}

pub fn self_suji(table: &TableState, t: usize) -> bool {
  if t >= 27 {
    return false;
  }
  let has = |i: usize| table.me().discards.iter().any(|d| d.tile as usize / 4 == i);
  let base = t / 9 * 9;
  let rank = t % 9;
  if rank < 3 {
    has(t + 3)
  } else if rank > 5 {
    has(t - 3)
  } else {
    has(base + rank - 3) && has(base + rank + 3)
  }
}
pub fn self_kabe(known: &[u8; 34], t: usize) -> bool {
  if t >= 27 {
    return false;
  }
  let r = t % 9;
  let left = r < 2 || known[t - 1] == 4 || known[t - 2] == 4;
  let right = r > 6 || known[t + 1] == 4 || known[t + 2] == 4;
  left && right
}
pub fn wait_kind(table: &TableState, hand: &[Tile], wait: u8) -> (bool, bool) {
  let mut tiles: Vec<_> = hand.iter().map(|t| (t / 4 + 1) as i8).collect();
  for meld in &table.me().melds {
    if !meld.open() {
      tiles.extend(meld.tiles.iter().take(3).map(|t| (t / 4 + 1) as i8));
    }
  }
  tiles.push((wait + 1) as i8);
  tiles.sort_unstable();
  let mut counts = vec![0_i8; 34];
  for tile in tiles {
    counts[(tile - 1) as usize] += 1;
  }
  let patterns = riichi_rust::find_all_agari_patterns(&counts);
  let Some(pattern) = patterns.first() else {
    return (false, false);
  };
  (
    pattern
      .iter()
      .any(|s| s.len() == 2 && s.contains(&((wait + 1) as i8))),
    pattern.len() == 7,
  )
}
