use crate::{efficiency::Evaluator, model::*, placement::Placement, tiles};

pub fn choose(
  table: &TableState,
  previous: &PolicyContext,
  shanten: i8,
  ukeire: u16,
  offered: Option<Tile>,
) -> PolicyContext {
  if table.open() && previous.strategy.is_some() {
    return previous.clone();
  }
  let own = table.all_own_tiles();
  let c = tiles::counts(&own);
  let known = tiles::known(table);
  let all: Vec<_> = own.iter().copied().chain(offered).collect();
  let total_dora: u16 = all.iter().map(|&t| u16::from(tiles::dora(table, t))).sum();
  let selected = |strategy, suit| PolicyContext {
    strategy: Some(strategy),
    suit,
    planned_discard: None,
    hand_state: previous.hand_state.clone(),
  };
  let closed = tiles::counts(&table.hand);
  let unsuitable: usize = (0..34)
    .filter(|&t| !tiles::simple(t))
    .map(|t| c[t] as usize)
    .sum();
  let bad_pairs = (0..34).filter(|&t| !tiles::simple(t) && c[t] == 2).count();
  let valued_pairs: Vec<_> = (27..34)
    .filter(|&t| table.valued(table.seat, t) > 0 && c[t] == 2)
    .collect();
  let bad_connected: usize = (0..27)
    .filter(|&t| !tiles::simple(t) && !tiles::isolated(&closed, t))
    .map(|t| c[t] as usize)
    .sum();
  let bad_dora: u16 = all
    .iter()
    .filter(|&&t| !tiles::simple(t as usize / 4))
    .map(|&t| u16::from(tiles::dora(table, t)))
    .sum();
  let edge_set = (0..3).any(|s| {
    [0, 6]
      .iter()
      .any(|&start| (s * 9 + start..s * 9 + start + 3).all(|t| c[t] > 0))
  });
  if table.rules.open_tanyao
    && unsuitable < 5
    && !(0..34).any(|t| !tiles::simple(t) && c[t] >= 3)
    && valued_pairs.is_empty()
    && bad_pairs <= 1
    && bad_connected < 3
    && !(bad_connected >= 2 && shanten == 1)
    && !edge_set
    && bad_dora < 2
    && total_dora - bad_dora >= 2
    && !(total_dora - bad_dora == 2 && table.step() < 5)
  {
    return selected(Strategy::Tanyao, None);
  }
  let opportunity = offered.is_some_and(|t| valued_pairs.contains(&(t as usize / 4)));
  let live_pair = valued_pairs.iter().any(|&t| known[t] < 4 || opportunity);
  let valued_pon = (27..34).any(|t| table.valued(table.seat, t) > 0 && c[t] >= 3);
  let place = Placement::new(table);
  if live_pair || valued_pon {
    let double_east = valued_pairs.contains(&27) && table.valued(table.seat, 27) == 2;
    let double_south = valued_pairs.contains(&28) && table.valued(table.seat, 28) == 2;
    let last_chance = opportunity && valued_pairs.iter().any(|&t| known[t] == 3) && shanten >= 1;
    let score_scale = [0, 1000, 2000, 3900, 7700, 8000, 12000, 12000];
    let han = valued_pairs
      .iter()
      .map(|&t| table.valued(table.seat, t) as usize)
      .max()
      .unwrap_or(1)
      + total_dora as usize;
    let end = place.final_round()
      && opportunity
      && ((place.rank == 3 && (han >= 8 || score_scale[han.min(7)] >= place.needed_with_west()))
        || (place.rank == 2 && place.diff(3) < place.comfortable()));
    if double_east
      || (double_south && (total_dora >= 1 || valued_pairs.len() >= 2))
      || (valued_pairs.len() >= 2 && (table.dealer() || total_dora >= 1))
      || total_dora >= 2
      || (total_dora >= 1 && table.step() > 5)
      || last_chance
      || end
    {
      return selected(Strategy::Yakuhai, None);
    }
  }
  // Honitsu counts the offered tile as part of the prospective hand;
  // chinitsu's shape tests deliberately use our existing tiles instead.
  let dora_counts = tiles::counts(&all);
  for flush in [Strategy::Honitsu, Strategy::Chinitsu] {
    let c = tiles::counts(if flush == Strategy::Honitsu {
      &all
    } else {
      &own
    });
    let valued_pairs: Vec<_> = (27..34)
      .filter(|&t| table.valued(table.seat, t) > 0 && c[t] == 2)
      .collect();
    let valued_pon = (27..34).any(|t| table.valued(table.seat, t) > 0 && c[t] >= 3);
    let mut suits: Vec<_> = (0..3)
      .map(|s| (s, (s * 9..s * 9 + 9).map(|t| c[t] as usize).sum::<usize>()))
      .collect();
    suits.sort_by_key(|&(s, n)| (std::cmp::Reverse(n), s));
    let (suit, n) = suits[0];
    let other: usize = suits.iter().skip(1).map(|x| x.1).sum();
    let other_connected: usize = (0..27)
      .filter(|&t| t / 9 != suit && !tiles::isolated(&c, t))
      .map(|t| c[t] as usize)
      .sum();
    let other_dora: u16 = all
      .iter()
      .filter(|&&t| {
        t / 4 < 27 && t as usize / 4 / 9 != suit && !tiles::isolated(&dora_counts, t as usize / 4)
      })
      .map(|&t| u16::from(tiles::dora(table, t)))
      .sum();
    let our_dora: u16 = all
      .iter()
      .filter(|&&t| t / 4 < 27 && t as usize / 4 / 9 == suit)
      .map(|&t| u16::from(tiles::dora(table, t)))
      .sum();
    let other_sets: usize = suits
      .iter()
      .skip(1)
      .map(|&(s, _)| {
        (s * 9..s * 9 + 7)
          .filter(|&t| c[t] > 0 && c[t + 1] > 0 && c[t + 2] > 0)
          .count()
          + (s * 9..s * 9 + 9).filter(|&t| c[t] >= 3).count()
      })
      .sum();
    let ryanmens: usize = suits
      .iter()
      .skip(1)
      .map(|&(s, _)| {
        (s * 9 + 1..s * 9 + 7)
          .filter(|&t| c[t] > 0 && c[t + 1] > 0)
          .count()
      })
      .sum();
    let honor_pairs = (27..34).filter(|&t| c[t] >= 2).count();
    let honor_dora_pairs = (27..34)
      .filter(|&t| {
        c[t] >= 2
          && table
            .dora_indicators
            .iter()
            .any(|&i| tiles::dora_type(i) as usize == t)
      })
      .count();
    let unvalued_single = (27..34)
      .filter(|&t| c[t] == 1 && table.valued(table.seat, t) == 0)
      .count();
    let valued_dora_pon = (27..34).any(|t| {
      c[t] >= 3
        && table.valued(table.seat, t) > 0
        && table
          .dora_indicators
          .iter()
          .any(|&i| tiles::dora_type(i) as usize == t)
    });
    let no_value = valued_pairs.is_empty() && !valued_pon;
    let honor_activation = other < 5
      && !(other >= 4 && table.step() > 6)
      && !(other >= 3 && table.step() > 11)
      && other_dora < 2
      && !valued_dora_pon
      && honor_pairs > 0
      && ryanmens < 2
      && !(no_value
        && ((n <= 7 && honor_pairs < 2)
          || other >= 4
          || (n <= 9 && honor_pairs == 1 && our_dora == 0 && honor_dora_pairs == 0)))
      && !(other_connected >= 3
        && ((honor_dora_pairs == 0
          && ((ryanmens >= 1 && other_dora >= 1)
            || (valued_pairs.is_empty() && honor_pairs < 2)
            || (honor_pairs == 1 && unvalued_single >= 2)
            || (shanten == 1 && table.step() > 8)))
          || (honor_dora_pairs > 0 && shanten == 1)))
      && !(other_sets >= 1 && (table.step() > 5 || shanten == 1 || other_dora >= 1));
    if flush == Strategy::Honitsu && honor_activation {
      return selected(Strategy::Honitsu, Some(suit as u8));
    }
    let honor_pons = (27..34).any(|t| c[t] >= 3);
    let chinitsu = n >= 9
      && other_dora < 3
      && !(other_dora == 2 && (our_dora == 0 || shanten == 1 || table.step() > 8))
      && !(n == 9 && shanten == 1)
      && !(n == 10 && shanten == 1 && table.step() > 8)
      && !(n <= 11 && table.step() > 11)
      && !honor_pons
      && valued_pairs.is_empty()
      && honor_dora_pairs == 0
      && honor_pairs < 2
      && !(honor_pairs == 1 && (n < 11 || table.step() > 8))
      && !(other_sets >= 1
        && (table.step() > 8 || (table.step() > 5 && shanten == 1) || other_dora >= 1));
    if flush == Strategy::Chinitsu && chinitsu {
      return selected(Strategy::Chinitsu, Some(suit as u8));
    }
  }
  let formal = shanten > 0
    && table.step() >= 11
    && match shanten {
      3.. => true,
      2 => total_dora < 2 || table.step() >= 12,
      1 => {
        let wait_offset = if ukeire <= 16 {
          0
        } else if ukeire <= 28 {
          1
        } else {
          2
        };
        let dora_offset = total_dora.min(2) as usize;
        table.step() >= 11 + (wait_offset + dora_offset).min(3)
      }
      _ => false,
    };
  if formal {
    return selected(Strategy::FormalTenpai, None);
  }
  if shanten == 1
    && offered.is_some_and(|tile| {
      let mut hand = table.hand.clone();
      hand.push(tile);
      Evaluator::default().shanten(&tiles::counts(&hand), false) == 0
    })
  {
    return selected(Strategy::OpenTenpai, None);
  }
  PolicyContext {
    hand_state: previous.hand_state.clone(),
    ..PolicyContext::default()
  }
}

pub fn suitable(context: &PolicyContext, t: usize) -> bool {
  match context.strategy {
    Some(Strategy::Tanyao) => tiles::simple(t),
    Some(Strategy::Honitsu) => t >= 27 || context.suit == Some((t / 9) as u8),
    Some(Strategy::Chinitsu) => t < 27 && context.suit == Some((t / 9) as u8),
    _ => true,
  }
}
/// Strategy filtering runs after danger filtering and before forced discards.
pub fn discard_types(
  table: &TableState,
  context: &PolicyContext,
  choices: &[&DiscardCandidate],
  known: &[u8; 34],
) -> [bool; 34] {
  if context.strategy == Some(Strategy::Yakuhai) {
    return yakuhai_discards(table, choices);
  }
  let mut selected = choices.to_vec();
  if context.strategy == Some(Strategy::Tanyao)
    && choices
      .iter()
      .map(|c| c.shanten)
      .min()
      .is_some_and(|s| s <= 1)
  {
    let unsuitable: Vec<_> = choices
      .iter()
      .copied()
      .filter(|c| !suitable(context, c.tile as usize / 4))
      .collect();
    if !unsuitable.is_empty() {
      selected = unsuitable;
    } else {
      let preferred: Vec<_> = choices
        .iter()
        .copied()
        .filter(|c| {
          c.shanten == 0
            && c
              .waits
              .iter()
              .all(|&w| suitable(context, w as usize) || tiles::live(known, w as usize) == 0)
        })
        .collect();
      if !preferred.is_empty() {
        selected = preferred;
      }
    }
  }
  let mut allowed = [false; 34];
  for c in selected {
    allowed[c.tile as usize / 4] = true;
  }
  allowed
}

/// Preserve the only yakuhai pair/closed pon, then prefer tenpai that can still
/// complete that yaku. Apply to danger-acceptable choices, as upstream does.
pub fn yakuhai_discards(table: &TableState, choices: &[&DiscardCandidate]) -> [bool; 34] {
  let c = tiles::counts(&table.hand);
  let pairs: Vec<_> = (27..34)
    .filter(|&t| c[t] == 2 && table.valued(table.seat, t) > 0)
    .collect();
  let pons: Vec<_> = (27..34)
    .filter(|&t| c[t] == 3 && table.valued(table.seat, t) > 0)
    .collect();
  let total_pons = pons.len()
    + table
      .me()
      .melds
      .iter()
      .filter(|m| m.kind == MeldKind::Pon && table.valued(table.seat, m.tiles[0] as usize / 4) > 0)
      .count();
  let protected = if total_pons == 0 && pairs.len() == 1 {
    Some(pairs[0])
  } else if total_pons == 1 && pons.len() == 1 {
    Some(pons[0])
  } else {
    None
  };
  let mut selected: Vec<_> = choices
    .iter()
    .copied()
    .filter(|c| protected != Some(c.tile as usize / 4))
    .collect();
  if selected.is_empty() {
    selected = choices.to_vec();
  }
  let preferred: Vec<_> = selected
    .iter()
    .copied()
    .filter(|c| {
      !(total_pons == 0
        && pairs.len() == 1
        && c.shanten == 0
        && !c.waits.contains(&(pairs[0] as u8)))
    })
    .collect();
  if !preferred.is_empty() {
    selected = preferred;
  }
  let mut allowed = [false; 34];
  for c in selected {
    allowed[c.tile as usize / 4] = true;
  }
  allowed
}
