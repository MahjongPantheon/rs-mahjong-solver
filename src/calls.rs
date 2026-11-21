//! Chi/pon selection and strategy-specific opening rules from upstream strategies.
use crate::{
  defence, efficiency::Evaluator, model::*, placement::Placement, policy, scoring, strategy, tiles,
};

pub fn decide(
  request: &Request,
  evaluator: &mut Evaluator,
  known: &[u8; 34],
  threats: &[usize],
) -> Result<Decision, BotError> {
  let table = &request.table;
  let (before, _) = evaluator.structure(table, &table.hand);
  let (_, waits) = evaluator.waits(&table.hand, &tiles::counts(&table.all_own_tiles()), false);
  let ukeire = waits.iter().map(|&w| tiles::live(known, w as usize)).sum();
  let saved_shanten = request
    .context
    .hand_state
    .as_ref()
    .map_or(before, |s| s.shanten);
  let saved_ukeire = request
    .context
    .hand_state
    .as_ref()
    .map_or(ukeire, |s| s.ukeire);
  let context = strategy::choose(
    table,
    &request.context,
    saved_shanten,
    saved_ukeire,
    request.offered_tile,
  );
  let mut calls = Vec::new();
  let mut actions: Vec<_> = request
    .legal_actions
    .iter()
    .filter_map(|a| match a {
      Action::Meld { meld } if matches!(meld.kind, MeldKind::Chi | MeldKind::Pon) => Some(meld),
      _ => None,
    })
    .collect();
  // The reference enumerates tile-type sets lexicographically and consumes the
  // first available physical copies. Keep deterministic ties across engine order.
  actions.sort_by_key(|m| {
    let mut t = m.tiles.clone();
    t.sort_unstable();
    t
  });
  for meld in actions {
    if context.strategy.is_none()
      || !meld
        .tiles
        .iter()
        .all(|t| strategy::suitable(&context, *t as usize / 4))
    {
      continue;
    }
    let called = meld.called_tile.unwrap();
    let t = called as usize / 4;
    // The upstream honor combination finder considers exactly a concealed pair.
    if t >= 27 && tiles::counts(&table.hand)[t] != 2 {
      continue;
    }
    if context.strategy == Some(Strategy::Yakuhai) && !yakuhai_call_allowed(table, called) {
      continue;
    }
    let next = policy::apply_meld(table, meld);
    // During upstream call simulation the two concealed tiles used in the meld
    // leave closed_hand before being added to the public revealed counter.
    let mut simulated_known = *known;
    for &tile in &meld.tiles {
      if tile != called {
        simulated_known[tile as usize / 4] = simulated_known[tile as usize / 4].saturating_sub(1);
      }
    }
    let legal: Vec<_> = next
      .hand
      .iter()
      .map(|&tile| Action::Discard {
        tile,
        riichi: false,
      })
      .collect();
    let raw = evaluator.candidates(&next, &next.hand, &simulated_known);
    let ranked = policy::rank(
      &next,
      raw,
      evaluator,
      (&simulated_known, threats),
      &context,
      &legal,
      true,
    );
    let Some(best) = ranked.first() else {
      continue;
    };
    // Upstream chooses its discard first, then rejects that meld on kuikae or
    // strategy grounds. Choosing a different discard can incorrectly permit it.
    if policy::kuikae(meld, best.tile) || !defence::acceptable(best, threats) {
      continue;
    }
    if table
      .hand
      .iter()
      .any(|t| !strategy::suitable(&context, *t as usize / 4))
      && strategy::suitable(&context, best.tile as usize / 4)
    {
      continue;
    }
    let min = ranked.iter().map(|c| c.shanten).min().unwrap();
    if best.shanten > min && !forced_discard(&context, best) {
      continue;
    }
    // Upstream's acceptable-path helper has no success return, so ordinary
    // non-tenpai calls under threat are declined even with enough safe discards.
    if !threats.is_empty() && best.shanten > 0 && !forced_discard(&context, best) {
      continue;
    }
    calls.push((meld.clone(), ranked));
  }
  calls.sort_by_key(|(_, c)| (c[0].shanten, std::cmp::Reverse(c[0].ukeire), c[0].value));
  if let Some((meld, candidates)) = calls.into_iter().next() {
    let best = &candidates[0];
    let next = policy::apply_meld(table, &meld);
    let forced =
      forced_discard(&context, best) || forced_call(table, &context, &meld, saved_shanten, known);
    let limit = match context.strategy {
      Some(Strategy::Tanyao) => 3,
      Some(Strategy::Honitsu | Strategy::Chinitsu) => 4,
      Some(Strategy::OpenTenpai) => 1,
      _ => 7,
    };
    if best.shanten <= limit
      && (forced || best.shanten < saved_shanten)
      && validate(table, &next, &context, best, evaluator, known)
      && push_call(table, best, threats, known)
    {
      let mut context = context;
      context.planned_discard = Some(best.tile);
      context.hand_state = Some(HandState {
        shanten: best.shanten,
        waits: best.waits.clone(),
        ukeire: best.ukeire,
      });
      return Ok(Decision {
        action: Action::Meld { meld },
        context,
        reason: "open_strategy_improves_hand".into(),
        candidates,
      });
    }
  }
  if request.legal_actions.contains(&Action::Pass) {
    Ok(Decision {
      action: Action::Pass,
      context,
      reason: "decline_call".into(),
      candidates: vec![],
    })
  } else {
    Err(BotError(
      "no supported legal action for this decision phase".into(),
    ))
  }
}

fn forced_discard(context: &PolicyContext, c: &DiscardCandidate) -> bool {
  !strategy::suitable(context, c.tile as usize / 4)
    || (context.strategy.is_some() && c.tile / 4 >= 27 && c.value == 0)
}

fn yakuhai_call_allowed(table: &TableState, called: Tile) -> bool {
  if table.open() {
    return true;
  }
  let c = tiles::counts(&table.all_own_tiles());
  let valued = |t| table.valued(table.seat, t) > 0;
  if (27..34).any(|t| valued(t) && c[t] >= 3)
    || (called >= 108 && valued(called as usize / 4) && c[called as usize / 4] == 2)
  {
    return true;
  }
  let dora: u16 = table
    .all_own_tiles()
    .into_iter()
    .chain([called])
    .map(|t| u16::from(tiles::dora(table, t)))
    .sum();
  dora >= 2 && (0..34).any(|t| c[t] >= 2 && !(t >= 27 && valued(t) && c[t] == 2))
}

fn forced_call(
  table: &TableState,
  context: &PolicyContext,
  meld: &Meld,
  saved_shanten: i8,
  known: &[u8; 34],
) -> bool {
  let called = meld.called_tile.unwrap();
  let t = called as usize / 4;
  if context.strategy == Some(Strategy::Honitsu)
    && t >= 27
    && table
      .all_own_tiles()
      .iter()
      .any(|t| !strategy::suitable(context, *t as usize / 4))
  {
    return true;
  }
  if context.strategy != Some(Strategy::Yakuhai) {
    return false;
  }
  let c = tiles::counts(&table.all_own_tiles());
  let pairs: Vec<_> = (27..34)
    .filter(|&t| c[t] == 2 && table.valued(table.seat, t) > 0)
    .collect();
  let opened_yakuhai = table
    .me()
    .melds
    .iter()
    .any(|m| m.kind == MeldKind::Pon && table.valued(table.seat, m.tiles[0] as usize / 4) > 0);
  if saved_shanten < 2 && opened_yakuhai {
    return false;
  }
  if table.open() {
    return pairs.contains(&t);
  }
  let dora: u16 = table
    .all_own_tiles()
    .into_iter()
    .chain([called])
    .map(|t| u16::from(tiles::dora(table, t)))
    .sum();
  let early_activation = pairs.contains(&27) && table.valued(table.seat, 27) == 2
    || pairs.contains(&28) && table.valued(table.seat, 28) == 2 && (dora >= 1 || pairs.len() >= 2)
    || pairs.len() >= 2 && (table.dealer() || dora >= 1)
    || dora >= 2
    || dora >= 1 && table.step() > 5;
  !early_activation && pairs.contains(&t) && known[t] == 3 && saved_shanten >= 1
}

fn hand_cost(table: &TableState, c: &DiscardCandidate) -> i32 {
  if c.waits.len() == 1 {
    let hand: Vec<_> = table
      .hand
      .iter()
      .copied()
      .filter(|&t| t != c.tile)
      .collect();
    scoring::wait_value(table, &hand, c.waits[0], false, c.furiten) as i32
  } else if c.ukeire > 0 {
    (c.expected_value / u64::from(c.ukeire)) as i32
  } else {
    0
  }
}

fn validate(
  table: &TableState,
  next: &TableState,
  context: &PolicyContext,
  best: &DiscardCandidate,
  evaluator: &mut Evaluator,
  known: &[u8; 34],
) -> bool {
  if table.open() {
    return true;
  }
  let place = Placement::new(table);
  let needed = place.needed_with_west();
  // The score estimate needs the simulated open hand, supplied by the selected
  // candidate's abstract value for multi-type waits as well as tanki waits.
  let cost = hand_cost(next, best);
  if place.final_round() && !table.dealer() && needed > 1000 {
    if best.ukeire == 0 {
      return false;
    }
    let value = match best.shanten {
      0 => cost,
      1 => best.average_second_level_cost as i32,
      _ => {
        let base = match context.strategy {
          Some(Strategy::Tanyao) => 1,
          Some(Strategy::Honitsu) => 2,
          Some(Strategy::Chinitsu) => 5,
          Some(Strategy::Yakuhai) => {
            let c = tiles::counts(&table.all_own_tiles());
            (27..34)
              .filter(|&t| c[t] >= 2 && table.valued(table.seat, t) > 0)
              .map(|t| i32::from(table.valued(table.seat, t)))
              .sum()
          }
          _ => 0,
        };
        let dora: i32 = next
          .all_own_tiles()
          .iter()
          .map(|&t| i32::from(tiles::dora(table, t)))
          .sum();
        if base + dora >= 8 {
          i32::MAX / 4
        } else {
          [0, 1000, 2000, 3900, 7700, 8000, 12000, 12000][(base + dora) as usize]
        }
      }
    };
    if value * 2 < needed {
      return false;
    }
  }
  if context.strategy == Some(Strategy::Tanyao) {
    let (shanten, waits) = evaluator.waits(&table.hand, &tiles::counts(&table.hand), false);
    let old: u16 = waits.iter().map(|&t| tiles::live(known, t as usize)).sum();
    if best.shanten > shanten
      || best.shanten == shanten && (best.ukeire <= old || (old > 0 && 10 * best.ukeire < 13 * old))
    {
      return false;
    }
  }
  if context.strategy == Some(Strategy::OpenTenpai) {
    if best.shanten != 0 || best.ukeire == 0 || cost == 0 {
      return false;
    }
    let enough = if place.final_round() && place.rank == 3 {
      needed
    } else {
      32000
    };
    let threshold = if table.step() <= 6 {
      7700
    } else if table.step() <= 12 {
      if table.dealer() { 5800 } else { 3900 }
    } else {
      0
    };
    if cost < threshold.min(enough) {
      return false;
    }
  }
  true
}

fn push_call(
  table: &TableState,
  best: &DiscardCandidate,
  threats: &[usize],
  known: &[u8; 34],
) -> bool {
  if best.shanten <= 1 || threats.is_empty() {
    return true;
  }
  if best.shanten >= 3 {
    return false;
  }
  let cost = threats
    .iter()
    .map(|&s| defence::assumed_cost(table, s, best.tile, false, known))
    .min()
    .unwrap_or(0);
  cost < if threats.len() == 1 { 7700 } else { 5200 }
}
