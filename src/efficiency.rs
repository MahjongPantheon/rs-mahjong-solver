use crate::{model::*, tiles};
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
      // riichi-rust exposes a combined minimum; disambiguate only if a special hand can win.
      if best >= pairs.min(kokushi) {
        best = 8;
        let mut work = *counts;
        search(&mut work, 0, fixed, 0, 0, &mut best);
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
    ordered.sort_unstable();
    // Prefer a non-red physical copy, as the original bot's reverse traversal does.
    ordered.sort_by_key(|t| (t / 4, !table.rules.red_fives.contains(t), *t));
    for &tile in ordered.iter().rev() {
      let t = (tile / 4) as usize;
      if seen[t] {
        continue;
      }
      seen[t] = true;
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
        second_ukeire: 0,
        second_cost: 0,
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
  ) {
    let mut hand: Vec<_> = table
      .hand
      .iter()
      .copied()
      .filter(|t| *t != option.tile)
      .collect();
    for &wait in &option.waits {
      let live = tiles::live(known, wait as usize);
      if live == 0 {
        continue;
      }
      let Some(tile) = (wait * 4..wait * 4 + 4).find(|t| {
        !table.all_own_tiles().contains(t)
          && !table.players.iter().any(|p| {
            p.discards.iter().any(|d| d.tile == *t) || p.melds.iter().any(|m| m.tiles.contains(t))
          })
      }) else {
        continue;
      };
      hand.push(tile);
      let mut next_known = *known;
      next_known[wait as usize] += 1;
      let mut next = self.candidates(table, &hand, &next_known);
      next.retain(|x| x.shanten == option.shanten - 1);
      for choice in &mut next {
        if choice.shanten == 0 {
          let after: Vec<_> = hand.iter().copied().filter(|t| *t != choice.tile).collect();
          choice.expected_value = crate::scoring::expected_value(
            table,
            &after,
            &choice.waits,
            &next_known,
            !table.open(),
            choice.furiten,
          );
        }
      }
      next.sort_by_key(|x| {
        (
          std::cmp::Reverse(x.ukeire),
          std::cmp::Reverse(x.expected_value),
          x.value,
        )
      });
      if let Some(best) = next.first() {
        option.second_ukeire += u32::from(best.ukeire) * u32::from(live);
        option.second_cost += best.expected_value;
      }
      hand.pop();
    }
  }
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
