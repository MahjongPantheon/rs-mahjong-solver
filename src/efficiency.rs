use crate::{model::*, scoring, strategy, tiles};
use std::collections::HashMap;

#[derive(Default)]
pub struct Evaluator {
  cache: HashMap<([u8; 34], bool), i8>,
}
impl Evaluator {
  pub fn shanten(&mut self, counts: &[u8; 34], chiitoitsu: bool) -> i8 {
    if let Some(&s) = self.cache.get(&(*counts, chiitoitsu)) {
      return s;
    }
    let s = if chiitoitsu {
      let pairs = counts.iter().filter(|&&n| n >= 2).count() as i8;
      let kinds = counts.iter().filter(|&&n| n > 0).count() as i8;
      6 - pairs + (7 - kinds).max(0)
    } else {
      let fixed = ((14 - counts.iter().map(|&n| n as usize).sum::<usize>()) / 3) as i8;
      let input: Vec<_> = counts.iter().map(|&n| n as i8).collect();
      let mut best = riichi_rust::calc_shanten(&input);
      let pairs = 6 - counts.iter().filter(|&&n| n >= 2).count() as i8
        + (7 - counts.iter().filter(|&&n| n > 0).count() as i8).max(0);
      let orphan_types = [0, 8, 9, 17, 18, 26, 27, 28, 29, 30, 31, 32, 33];
      let kokushi = 13
        - orphan_types.iter().filter(|&&i| counts[i] > 0).count() as i8
        - i8::from(orphan_types.iter().any(|&i| counts[i] >= 2));
      // The reference deliberately selects chiitoitsu separately and never pursues kokushi.
      // riichi-rust exposes a combined minimum. Disambiguate special hands and
      // verify tenpai/agari: overlapping triplets and runs can hide a winning form.
      if best >= pairs.min(kokushi) {
        best = 8;
        let mut work = *counts;
        search(&mut work, 0, fixed, 0, 0, &mut best);
      } else if best == 0
        && counts.iter().map(|&n| n as usize).sum::<usize>() % 3 == 2
        && regular_agari(counts)
      {
        best = -1;
      }
      best
    };
    self.cache.insert((*counts, chiitoitsu), s);
    s
  }
  pub fn structure(&mut self, table: &TableState, hand: &[Tile]) -> (i8, bool) {
    let c = tiles::counts(hand);
    let regular = self.shanten(&c, false);
    if !table.open() && table.me().melds.is_empty() {
      let pairs = self.shanten(&c, true);
      let border = if table.step() <= 10 { 3 } else { 2 };
      if (pairs == 0 && regular >= 1) || (pairs == 1 && regular >= border) {
        return (pairs, true);
      }
    }
    (regular, false)
  }
  pub fn waits(&mut self, hand: &[Tile], all_own: &[u8; 34], chiitoitsu: bool) -> (i8, Vec<u8>) {
    let mut c = tiles::counts(hand);
    let before = self.shanten(&c, chiitoitsu);
    let mut waits = Vec::new();
    for t in 0..34 {
      if all_own[t] >= 4 {
        continue;
      }
      c[t] += 1;
      if self.shanten(&c, chiitoitsu) < before {
        waits.push(t as u8);
      }
      c[t] -= 1;
    }
    (before, waits)
  }
  pub fn candidates(
    &mut self,
    table: &TableState,
    hand: &[Tile],
    known: &[u8; 34],
  ) -> Vec<DiscardCandidate> {
    self.options(table, hand, known, false)
  }

  fn options(
    &mut self,
    table: &TableState,
    hand: &[Tile],
    known: &[u8; 34],
    preserve_order: bool,
  ) -> Vec<DiscardCandidate> {
    let (_, pairs) = self.structure(table, hand);
    let own = tiles::counts(
      &hand
        .iter()
        .copied()
        .chain(
          table
            .me()
            .melds
            .iter()
            .flat_map(|m| m.tiles.iter().copied()),
        )
        .collect::<Vec<_>>(),
    );
    let mut result = Vec::new();
    let mut seen = [false; 34];
    let mut ordered = hand.to_vec();
    if !preserve_order {
      // Real draws are sorted; virtual draws in the reference are appended.
      ordered.sort_by_key(|t| (t / 4, !table.rules.red_fives.contains(t), *t));
    }
    let mut previous = None;
    for &tile in ordered.iter().rev() {
      let t = (tile / 4) as usize;
      if if preserve_order {
        previous == Some(t)
      } else {
        seen[t]
      } {
        continue;
      }
      seen[t] = true;
      previous = Some(t);
      let remaining: Vec<_> = hand.iter().copied().filter(|x| *x != tile).collect();
      let (shanten, waits) = self.waits(&remaining, &own, pairs);
      let ukeire = waits.iter().map(|&w| tiles::live(known, w as usize)).sum();
      let furiten = table
        .me()
        .discards
        .iter()
        .any(|d| waits.contains(&(d.tile / 4)))
        || waits.contains(&(tile / 4));
      result.push(DiscardCandidate {
        tile,
        shanten,
        waits,
        ukeire,
        second_ukeire: 0.0,
        second_cost: 0.0,
        average_second_level_waits: 0.0,
        average_second_level_cost: 0,
        value: tiles::valuation(table, tile, false),
        danger: [0; 4],
        danger_border: [0; 4],
        with_riichi: false,
        expected_value: 0,
        furiten,
      });
    }
    result
  }
  pub fn second_level(
    &mut self,
    table: &TableState,
    option: &mut DiscardCandidate,
    known: &[u8; 34],
    context: &PolicyContext,
  ) {
    option.second_ukeire = 0.0;
    option.second_cost = 0.0;
    option.average_second_level_waits = 0.0;
    option.average_second_level_cost = 0;
    // Fast policy keeps first-draw ukeire/value but does not forecast a second draw.
    if table.policy.lookahead == 1 {
      return;
    }
    let mut future = table.clone();
    future.hand.retain(|&t| t != option.tile);
    future.players[table.seat as usize].discards.push(Discard {
      tile: option.tile,
      tsumogiri: false,
      riichi: false,
      turn: None,
    });
    let mut average_costs = Vec::new();
    for &wait in &option.waits {
      if table.open() && !strategy::suitable(context, wait as usize) {
        continue;
      }
      let live = tiles::live(known, wait as usize);
      if live == 0 {
        continue;
      }
      // Upstream chooses a virtual copy absent from our hand/melds, even when
      // that physical ID is already public. Keep visibility counts separately.
      let own = future.all_own_tiles();
      let Some(tile) = (wait * 4..wait * 4 + 4).find(|t| !own.contains(t)) else {
        continue;
      };
      future.hand.push(tile);
      let mut next_known = *known;
      next_known[wait as usize] += 1;
      let mut next = self.options(&future, &future.hand, &next_known, true);
      next.retain(|x| x.shanten == option.shanten - 1);
      let mut best = 0;
      let mut best_ukeire = 0.0;
      let mut atodzuke = false;
      if table.open() {
        for (index, choice) in next.iter().enumerate() {
          let unsuitable = choice
            .waits
            .iter()
            .any(|&w| !strategy::suitable(context, w as usize));
          let ukeire = choice
            .waits
            .iter()
            .filter(|&&w| strategy::suitable(context, w as usize))
            .map(|&w| f64::from(tiles::live(&next_known, w as usize)))
            .sum::<f64>()
            / if unsuitable { 2.0 } else { 1.0 };
          if ukeire > best_ukeire || ukeire >= best_ukeire && !unsuitable {
            best = index;
            best_ukeire = ukeire;
            atodzuke = unsuitable;
          }
        }
      } else if let Some((index, choice)) = next
        .iter()
        .enumerate()
        .min_by_key(|(_, c)| std::cmp::Reverse(c.ukeire))
      {
        // The reference's cost tie-break runs before the next discard, so its
        // calculator sees 15 tiles and returns no value. Ties keep draw order.
        best = index;
        best_ukeire = f64::from(choice.ukeire);
      }
      if let Some(choice) = next.get(best) {
        option.second_ukeire += best_ukeire * f64::from(live);
        if option.shanten == 1 {
          let after: Vec<_> = future
            .hand
            .iter()
            .copied()
            .filter(|&t| t != choice.tile)
            .collect();
          let cost = scoring::expected_value(
            &future,
            &after,
            &choice.waits,
            &next_known,
            option.with_riichi,
            choice.furiten,
          ) as f64;
          if best_ukeire != 0.0 {
            average_costs.push(cost / best_ukeire);
          }
          option.second_cost += cost / if atodzuke { 2.0 } else { 1.0 };
          // Restoring the reference's emulated second discard appends it to
          // the hand. Preserve that order for ties on subsequent virtual draws.
          future.hand.retain(|&t| t != choice.tile);
          future.hand.push(choice.tile);
        }
      }
      future.hand.retain(|&t| t != tile);
    }
    if option.shanten == 1 {
      if option.ukeire > 0 {
        option.average_second_level_waits =
          (option.second_ukeire / f64::from(option.ukeire) * 100.0).round_ties_even() / 100.0;
      }
      if !average_costs.is_empty() {
        option.average_second_level_cost =
          (average_costs.iter().sum::<f64>() / average_costs.len() as f64) as u32;
      }
    }
  }
}

// A winning-form check is sufficient for riichi-rust's ambiguous triplet/run
// tenpai result; avoid running full shanten search for every hypothetical draw.
fn regular_agari(counts: &[u8; 34]) -> bool {
  fn sets(c: &mut [u8; 34]) -> bool {
    let Some(t) = c.iter().position(|&n| n > 0) else {
      return true;
    };
    if c[t] >= 3 {
      c[t] -= 3;
      let complete = sets(c);
      c[t] += 3;
      if complete {
        return true;
      }
    }
    if t < 27 && t % 9 <= 6 && c[t + 1] > 0 && c[t + 2] > 0 {
      for n in &mut c[t..=t + 2] {
        *n -= 1;
      }
      let complete = sets(c);
      for n in &mut c[t..=t + 2] {
        *n += 1;
      }
      if complete {
        return true;
      }
    }
    false
  }
  for t in 0..34 {
    if counts[t] >= 2 {
      let mut c = *counts;
      c[t] -= 2;
      if sets(&mut c) {
        return true;
      }
    }
  }
  false
}

fn search(c: &mut [u8; 34], start: usize, melds: i8, taatsu: i8, pair: i8, best: &mut i8) {
  let Some(i) = (start..34).find(|&i| c[i] > 0) else {
    *best = (*best).min(8 - 2 * melds - taatsu.min(4 - melds) - pair);
    return;
  };
  if melds > 4 || taatsu > 4 {
    return;
  }
  if c[i] >= 3 {
    c[i] -= 3;
    search(c, i, melds + 1, taatsu, pair, best);
    c[i] += 3;
  }
  if i < 27 && i % 9 <= 6 && c[i + 1] > 0 && c[i + 2] > 0 {
    c[i] -= 1;
    c[i + 1] -= 1;
    c[i + 2] -= 1;
    search(c, i, melds + 1, taatsu, pair, best);
    c[i] += 1;
    c[i + 1] += 1;
    c[i + 2] += 1;
  }
  if c[i] >= 2 {
    c[i] -= 2;
    if pair == 0 {
      search(c, i, melds, taatsu, 1, best);
    }
    search(c, i, melds, taatsu + 1, pair, best);
    c[i] += 2;
  }
  if i < 27 {
    for delta in [1, 2] {
      if i % 9 + delta < 9 && c[i + delta] > 0 {
        c[i] -= 1;
        c[i + delta] -= 1;
        search(c, i, melds, taatsu + 1, pair, best);
        c[i] += 1;
        c[i + delta] += 1;
      }
    }
  }
  c[i] -= 1;
  search(c, i, melds, taatsu, pair, best);
  c[i] += 1;
}
