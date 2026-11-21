//! Wait-quality rules from upstream game/ai/riichi.py.
use crate::{model::*, placement::Placement, scoring, tiles};

pub fn should_riichi(
  table: &TableState,
  choice: &DiscardCandidate,
  threats: &[usize],
  known: &[u8; 34],
) -> bool {
  if choice.shanten != 0
    || table.open()
    || table.me().riichi
    || table.me().score < 1000
    || table.tiles_remaining <= 4
  {
    return false;
  }
  // Upstream emulates this discard without adding it to the public revealed
  // counter. Riichi's live-wait and kabe checks use that temporary visibility;
  // candidate efficiency and tanki ranking retain their earlier snapshot.
  let mut remaining_known = *known;
  let discarded = choice.tile as usize / 4;
  remaining_known[discarded] = remaining_known[discarded].saturating_sub(1);
  let n: u16 = choice
    .waits
    .iter()
    .map(|&w| tiles::live(&remaining_known, w as usize))
    .sum();
  if n == 0 {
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
  if let Some(force) = Placement::new(table).riichi(all_yaku, n, min_reach, min_dama) {
    return force;
  }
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
  let suji = self_suji(table, wait, Some(choice.tile));
  let kabe = self_kabe(&remaining_known, wait);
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
  for group in first_pattern(table, &hand, wait as u8) {
    if !group.contains(&(wait as u8)) {
      continue;
    }
    if group.len() == 2 {
      if !suji && !kabe {
        return false;
      }
      if step < 6 && (n == 1 || (3..=5).contains(&rank)) {
        return false;
      }
    }
    if group.len() == 3 && group[0] != group[1] && threats.is_empty() && (4..=6).contains(&rank) {
      return n == 4 || step >= 6;
    }
  }
  true
}

pub fn self_suji(table: &TableState, t: usize, discard: Option<Tile>) -> bool {
  if t >= 27 {
    return false;
  }
  let has = |i: usize| {
    discard.is_some_and(|d| d as usize / 4 == i)
      || table.me().discards.iter().any(|d| d.tile as usize / 4 == i)
  };
  let base = t / 9 * 9;
  let group = t % 3;
  has(base + group + 3) || has(base + group) && has(base + group + 6)
}
pub fn self_kabe(known: &[u8; 34], t: usize) -> bool {
  crate::defence::strong_kabe(known, t)
}
/// Upstream chooses the lexicographically first complete decomposition. Normalize
/// riichi-rust's groups and include fixed melds before comparing alternatives.
pub fn first_pattern(table: &TableState, hand: &[Tile], wait: u8) -> Vec<Vec<u8>> {
  let mut counts: Vec<i8> = tiles::counts(hand).iter().map(|&n| n as i8).collect();
  counts[wait as usize] += 1;
  let fixed: Vec<Vec<u8>> = table
    .me()
    .melds
    .iter()
    .map(|m| m.tiles.iter().map(|t| t / 4).collect())
    .collect();
  riichi_rust::find_all_agari_patterns(&counts)
    .into_iter()
    .map(|pattern| {
      let mut groups: Vec<Vec<u8>> = pattern
        .into_iter()
        .map(|group| group.into_iter().map(|t| (t - 1) as u8).collect())
        .collect();
      groups.extend(fixed.iter().cloned());
      for group in &mut groups {
        group.sort_unstable();
      }
      groups.sort();
      groups
    })
    .min()
    .unwrap_or_default()
}

pub fn wait_kind(table: &TableState, hand: &[Tile], wait: u8) -> (bool, bool) {
  let pattern = first_pattern(table, hand, wait);
  // With yaku, the first matching pair/sequence determines the riichi branch.
  let tanki = pattern
    .iter()
    .find(|s| s.contains(&wait) && (s.len() == 2 || s[0] != s[1]))
    .is_some_and(|s| s.len() == 2);
  (tanki, pattern.len() == 7)
}
