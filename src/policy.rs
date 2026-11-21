use crate::{
  defence, efficiency::Evaluator, model::*, placement::Placement, riichi, scoring, strategy, tiles,
};

pub fn decide(request: &Request) -> Result<Decision, BotError> {
  tiles::validate(request)?;
  let table = &request.table;
  let finish = |action, context, reason: &str, candidates| Decision {
    action,
    context,
    reason: reason.into(),
    candidates,
  };
  if request.legal_actions.contains(&Action::Confirm) {
    return Ok(finish(
      Action::Confirm,
      PolicyContext::default(),
      "confirm_round",
      vec![],
    ));
  }
  if request.legal_actions.contains(&Action::Tsumo) {
    return Ok(finish(
      Action::Tsumo,
      request.context.clone(),
      "take_tsumo",
      vec![],
    ));
  }
  if request.legal_actions.contains(&Action::Ron) {
    let cost = scoring::cost(
      table,
      &table.hand,
      request.offered_tile.unwrap() / 4,
      table.me().riichi,
      false,
    );
    if Placement::new(table).take_ron(request.offered_by.unwrap(), cost) {
      return Ok(finish(
        Action::Ron,
        request.context.clone(),
        "take_ron",
        vec![],
      ));
    }
  }
  let own_turn = request
    .legal_actions
    .iter()
    .any(|a| matches!(a, Action::Discard { .. }));
  if request.legal_actions.contains(&Action::Abort) {
    return Ok(finish(
      Action::Abort,
      PolicyContext::default(),
      "kyuushu_kyuuhai",
      vec![],
    ));
  }
  let known = tiles::known(table);
  let threats = defence::threats(table);
  let mut evaluator = Evaluator::default();
  if own_turn && table.me().riichi {
    if let Some(action) = request
      .legal_actions
      .iter()
      .find(|a| matches!(a,Action::Meld{meld} if meld.kind==MeldKind::Ankan))
    {
      if kan_worthwhile(
        table,
        action,
        &mut evaluator,
        &known,
        &threats,
        request.context.hand_state.as_ref(),
      ) {
        return Ok(finish(
          action.clone(),
          request.context.clone(),
          "riichi_ankan",
          vec![],
        ));
      }
    }
    if let Some(action) = request
      .legal_actions
      .iter()
      .find(|a| matches!(a,Action::Discard{tile,..} if Some(*tile)==table.drawn_tile))
    {
      return Ok(finish(
        action.clone(),
        request.context.clone(),
        "riichi_tsumogiri",
        vec![],
      ));
    }
    return Err(BotError(
      "riichi turn requires a legal drawn-tile discard".into(),
    ));
  }
  if !own_turn && table.me().riichi && request.legal_actions.contains(&Action::Pass) {
    return Ok(finish(
      Action::Pass,
      request.context.clone(),
      "riichi_pass",
      vec![],
    ));
  }
  for action in &request.legal_actions {
    if matches!(action,Action::Meld{meld} if matches!(meld.kind,MeldKind::Ankan|MeldKind::Daiminkan|MeldKind::Shominkan))
      && kan_worthwhile(
        table,
        action,
        &mut evaluator,
        &known,
        &threats,
        request.context.hand_state.as_ref(),
      )
    {
      return Ok(finish(
        action.clone(),
        request.context.clone(),
        "kan_preserves_efficiency",
        vec![],
      ));
    }
  }
  if own_turn {
    let raw = evaluator.candidates(table, &table.hand, &known);
    let (min, ukeire) = raw
      .iter()
      .min_by_key(|x| (x.shanten, std::cmp::Reverse(x.ukeire)))
      .map(|x| (x.shanten, x.ukeire))
      .unwrap_or((8, 0));
    // Upstream activates an opening plan before replacing its saved shanten
    // with this draw's discard evaluation. Reconstruct that pre-draw hand.
    let strategy_shanten = request.context.hand_state.as_ref().map_or_else(
      || {
        table.drawn_tile.map_or(min, |drawn| {
          let previous: Vec<_> = table.hand.iter().copied().filter(|&t| t != drawn).collect();
          evaluator.structure(table, &previous).0
        })
      },
      |state| state.shanten,
    );
    let saved_ukeire = request
      .context
      .hand_state
      .as_ref()
      .map_or(ukeire, |state| state.ukeire);
    let mut context = strategy::choose(
      table,
      &request.context,
      strategy_shanten,
      saved_ukeire,
      None,
    );
    let mut choices = rank(
      table,
      raw,
      &mut evaluator,
      (&known, &threats),
      &context,
      &request.legal_actions,
      false,
    );
    if let Some(planned) = request.context.planned_discard {
      if choices
        .iter()
        .any(|c| c.tile == planned && defence::acceptable(c, &threats))
      {
        choices.sort_by_key(|c| c.tile != planned);
      }
    }
    let Some(best) = choices.first() else {
      return Err(BotError("no legal discard candidate".into()));
    };
    let action = Action::Discard {
      tile: best.tile,
      riichi: best.with_riichi,
    };
    context.planned_discard = None;
    context.hand_state = Some(HandState {
      shanten: best.shanten,
      waits: best.waits.clone(),
      ukeire: best.ukeire,
    });
    let reason = if threats.is_empty() {
      "offensive_efficiency"
    } else if defence::acceptable(best, &threats) {
      "push_within_danger_border"
    } else {
      "fold_safest"
    };
    return Ok(finish(action, context, reason, choices));
  }
  let (before, _) = evaluator.structure(table, &table.hand);
  let (_, waits) = evaluator.waits(&table.hand, &tiles::counts(&table.all_own_tiles()), false);
  let ukeire = waits.iter().map(|&w| tiles::live(&known, w as usize)).sum();
  let base_context = strategy::choose(
    table,
    &request.context,
    before,
    ukeire,
    request.offered_tile,
  );
  let mut calls = Vec::new();
  for action in &request.legal_actions {
    let Action::Meld { meld } = action else {
      continue;
    };
    if !matches!(meld.kind, MeldKind::Chi | MeldKind::Pon) || base_context.strategy.is_none() {
      continue;
    }
    if !meld
      .tiles
      .iter()
      .all(|t| strategy::suitable(&base_context, *t as usize / 4))
    {
      continue;
    }
    let next = apply_meld(table, meld);
    let legal: Vec<_> = next
      .hand
      .iter()
      .filter(|&&tile| !kuikae(meld, tile))
      .map(|&tile| Action::Discard {
        tile,
        riichi: false,
      })
      .collect();
    let raw = evaluator.candidates(&next, &next.hand, &known);
    let ranked = rank(
      &next,
      raw,
      &mut evaluator,
      (&known, &threats),
      &base_context,
      &legal,
      true,
    );
    let Some(best) = ranked.first() else {
      continue;
    };
    if best.shanten >= before || !defence::acceptable(best, &threats) {
      continue;
    }
    if !threats.is_empty()
      && best.shanten > 0
      && ranked
        .iter()
        .filter(|c| c.shanten == best.shanten && defence::acceptable(c, &threats))
        .count()
        < best.shanten as usize + 1
    {
      continue;
    }
    if base_context.strategy == Some(Strategy::OpenTenpai) {
      if best.shanten != 0 || best.ukeire == 0 {
        continue;
      }
      let cost = (best.expected_value / u64::from(best.ukeire)) as i32;
      let enough = Placement::new(table).needed_with_west().max(1000);
      let threshold = if table.step() <= 6 {
        7700
      } else if table.step() <= 12 {
        if table.dealer() { 5800 } else { 3900 }
      } else {
        0
      };
      if cost
        < threshold.min(
          if Placement::new(table).rank == 3 && Placement::new(table).final_round() {
            enough
          } else {
            32000
          },
        )
      {
        continue;
      }
    }
    let needed = Placement::new(table).needed_with_west();
    if !table.open()
      && !table.dealer()
      && needed > 1000
      && best.shanten == 0
      && best.ukeire > 0
      && 2 * (best.expected_value / u64::from(best.ukeire)) < (needed as u64)
    {
      continue;
    }
    let mut context = base_context.clone();
    context.planned_discard = Some(best.tile);
    context.hand_state = Some(HandState {
      shanten: best.shanten,
      waits: best.waits.clone(),
      ukeire: best.ukeire,
    });
    calls.push((action.clone(), context, ranked));
  }
  calls.sort_by_key(|(_, _, c)| {
    (
      c[0].shanten,
      std::cmp::Reverse(c[0].ukeire),
      std::cmp::Reverse(c[0].expected_value),
    )
  });
  if let Some((action, context, candidates)) = calls.into_iter().next() {
    return Ok(finish(
      action,
      context,
      "open_strategy_improves_hand",
      candidates,
    ));
  }
  if request.legal_actions.contains(&Action::Pass) {
    return Ok(finish(Action::Pass, base_context, "decline_call", vec![]));
  }
  Err(BotError(
    "no supported legal action for this decision phase".into(),
  ))
}

fn rank(
  table: &TableState,
  raw: Vec<DiscardCandidate>,
  evaluator: &mut Evaluator,
  risk: (&[u8; 34], &[usize]),
  context: &PolicyContext,
  legal: &[Action],
  after_meld: bool,
) -> Vec<DiscardCandidate> {
  let (known, threats) = risk;
  let mut choices = Vec::new();
  for mut choice in raw {
    let mut allowed: Vec<_> = legal
      .iter()
      .filter_map(|a| {
        if let Action::Discard { tile, .. } = a {
          if tile / 4 == choice.tile / 4 {
            Some(*tile)
          } else {
            None
          }
        } else {
          None
        }
      })
      .collect();
    allowed.sort_by_key(|&t| (table.rules.red_fives.contains(&t), std::cmp::Reverse(t)));
    let Some(&tile) = allowed.first() else {
      continue;
    };
    choice.tile = tile;
    choice.value = tiles::valuation(table, tile, context.strategy == Some(Strategy::Tanyao));
    choice.with_riichi = !after_meld
      && legal.contains(&Action::Discard { tile, riichi: true })
      && (!legal.contains(&Action::Discard {
        tile,
        riichi: false,
      }) || riichi::should_riichi(table, &choice, threats, known));
    if choice.shanten == 0 {
      let after: Vec<_> = table.hand.iter().copied().filter(|t| *t != tile).collect();
      choice.expected_value = scoring::expected_value(
        table,
        &after,
        &choice.waits,
        known,
        choice.with_riichi,
        choice.furiten,
      );
    }
    choices.push(choice);
  }
  if choices.is_empty() {
    return choices;
  }
  let min = choices.iter().map(|x| x.shanten).min().unwrap();
  let best_ukeire = choices
    .iter()
    .filter(|x| x.shanten == min)
    .map(|x| x.ukeire)
    .max()
    .unwrap_or(0);
  let width = ((f64::from(best_ukeire) * 0.2).round_ties_even() as u16).max(if min == 0 {
    2
  } else if min == 1 {
    4
  } else {
    8
  });
  for choice in &mut choices {
    if (1..=3).contains(&choice.shanten)
      && (choice.shanten == 1 && !threats.is_empty()
        || choice.shanten == min && choice.ukeire + width >= best_ukeire)
    {
      evaluator.second_level(table, choice, known, context);
    }
  }
  defence::annotate(table, &mut choices, threats, known);
  let min_acceptable = choices
    .iter()
    .filter(|x| defence::acceptable(x, threats))
    .map(|x| x.shanten)
    .min();
  if min_acceptable.is_none_or(|s| s > min) {
    choices.sort_by_key(|x| {
      (
        defence::weighted_danger(table, x, threats, known),
        x.shanten,
        std::cmp::Reverse(x.ukeire),
        x.value,
      )
    });
    return choices;
  }
  let force_strategy = table.open()
    || (min != 0
      && matches!(
        context.strategy,
        Some(Strategy::Honitsu | Strategy::Chinitsu)
      ));
  // DiscardOption marks exhausted honors before strategy filtering. Upstream
  // honors that forced flag whenever a strategy is active, including closed hands.
  let must_discard = |c: &DiscardCandidate| {
    (context.strategy.is_some() && c.tile / 4 >= 27 && c.value == 0)
      || (force_strategy && !strategy::suitable(context, c.tile as usize / 4))
  };
  let forced = choices
    .iter()
    .any(|c| must_discard(c) && defence::acceptable(c, threats));
  if min == 0 && !forced {
    rank_tenpai(table, &mut choices, threats, known);
    return choices;
  }
  if min == 1 && !forced {
    rank_one_shanten(table, &mut choices, context, threats, known);
    return choices;
  }
  let best_second = choices
    .iter()
    .filter(|x| x.shanten == min && x.ukeire + width >= best_ukeire)
    .map(|x| x.second_ukeire)
    .fold(0.0, f64::max);
  let second_border = (best_second * 0.25).round_ties_even();
  let min_dora = choices
    .iter()
    .filter(|x| {
      defence::acceptable(x, threats)
        && x.shanten == min
        && x.ukeire + width >= best_ukeire
        && x.second_ukeire + second_border >= best_second
    })
    .map(|x| tiles::dora(table, x.tile))
    .min()
    .unwrap_or(0);
  let isolated = tiles::counts(&table.hand);
  choices.sort_by_key(|x| {
    let remaining: Vec<_> = table
      .hand
      .iter()
      .copied()
      .filter(|t| *t != x.tile)
      .collect();
    let bad_yaku = table.open()
      && !matches!(
        context.strategy,
        Some(Strategy::FormalTenpai | Strategy::Yakuhai)
      )
      && !strategy::retain_yaku(table, context, &remaining);
    let unsuitable = !strategy::suitable(context, x.tile as usize / 4);
    let efficiency = if min == 0 {
      0
    } else if x.ukeire + width < best_ukeire || x.second_ukeire + second_border < best_second {
      2
    } else if min >= 2 && tiles::dora(table, x.tile) > min_dora {
      1
    } else {
      0
    };
    let offense = if min == 0 {
      -(x.expected_value as i64)
    } else if min == 1 {
      -((x.second_cost * 2.0) as i64)
    } else {
      -((x.second_ukeire * 2.0) as i64)
    };
    if forced {
      return (
        u8::from(!defence::acceptable(x, threats)),
        u8::from(!must_discard(x)),
        (0, defence::weighted_danger(table, x, threats, known)),
        x.shanten,
        0,
        (0, 0),
        std::cmp::Reverse(0),
        std::cmp::Reverse(x.ukeire),
        false,
        defence::weighted_danger(table, x, threats, known),
        (false, x.value, std::cmp::Reverse(x.tile)),
      );
    }
    (
      u8::from(!defence::acceptable(x, threats)),
      u8::from(forced && !unsuitable),
      (u8::from(bad_yaku), 0),
      if forced { 0 } else { x.shanten },
      efficiency,
      (
        if threats.is_empty() {
          0
        } else {
          defence::weighted_danger(table, x, threats, known)
        },
        offense,
      ),
      std::cmp::Reverse((x.second_ukeire * 2.0) as u32),
      std::cmp::Reverse(x.ukeire),
      x.furiten,
      defence::weighted_danger(table, x, threats, known),
      (
        if min >= 2 {
          !tiles::isolated(&isolated, x.tile as usize / 4)
        } else {
          false
        },
        x.value,
        std::cmp::Reverse(x.tile),
      ),
    )
  });
  choices
}

pub(crate) fn tanki_type(table: &TableState, c: &DiscardCandidate, known: &[u8; 34]) -> Option<u8> {
  let &[wait] = c.waits.as_slice() else {
    return None;
  };
  let hand: Vec<_> = table
    .hand
    .iter()
    .copied()
    .filter(|&t| t != c.tile)
    .collect();
  if !riichi::first_pattern(table, &hand, wait)
    .iter()
    .any(|s| s.len() == 2 && s.contains(&wait))
  {
    return None;
  }
  let t = wait as usize;
  if t >= 27 {
    return Some(if table.valued(table.seat, t) > 0 {
      3
    } else {
      1
    });
  }
  let protected = riichi::self_suji(table, t, Some(c.tile)) || riichi::self_kabe(known, t);
  Some(match t % 9 {
    0 | 8 => {
      if protected {
        4
      } else {
        6
      }
    }
    1 | 7 => {
      if protected {
        7
      } else {
        9
      }
    }
    2 | 6 => {
      if protected {
        10
      } else {
        12
      }
    }
    _ => {
      if protected {
        13
      } else {
        15
      }
    }
  })
}

fn rank_tenpai(
  table: &TableState,
  choices: &mut [DiscardCandidate],
  threats: &[usize],
  known: &[u8; 34],
) {
  // The caller in upstream first sorts by uke-ire, preserving descending tile
  // order on ties. Subsequent stable sorts retain that traversal.
  choices.sort_by_key(|c| {
    (
      !defence::acceptable(c, threats),
      c.shanten,
      std::cmp::Reverse(c.ukeire),
    )
  });
  let mut eligible: Vec<_> = (0..choices.len())
    .filter(|&i| choices[i].shanten == 0 && defence::acceptable(&choices[i], threats))
    .collect();
  let danger = |i: usize| defence::weighted_danger(table, &choices[i], threats, known);
  eligible.sort_by_key(|&i| {
    (
      std::cmp::Reverse(choices[i].expected_value),
      choices[i].furiten,
      danger(i),
    )
  });
  if eligible
    .first()
    .is_some_and(|&i| choices[i].expected_value == 0)
  {
    // Karaten and no-yaku formal tenpai still choose the safest discard.
    // Restart from uke-ire traversal; the value sort must not introduce a furiten tie break.
    eligible.sort_unstable();
    eligible.sort_by_key(|&i| {
      (
        danger(i),
        std::cmp::Reverse(choices[i].ukeire),
        choices[i].value,
      )
    });
  } else {
    let kinds: Vec<_> = eligible
      .iter()
      .map(|&i| tanki_type(table, &choices[i], known))
      .collect();
    if !eligible.is_empty() && kinds.iter().all(Option::is_some) {
      let mut kind = [0_u8; 34];
      let mut costs = [0_u64; 34];
      for (&i, k) in eligible.iter().zip(kinds) {
        let c = &choices[i];
        let t = c.tile as usize / 4;
        kind[t] = k.unwrap();
        let hand: Vec<_> = table
          .hand
          .iter()
          .copied()
          .filter(|&t| t != c.tile)
          .collect();
        costs[t] = scoring::wait_value(table, &hand, c.waits[0], c.with_riichi, c.furiten);
      }
      eligible.sort_by_key(|&i| {
        (
          std::cmp::Reverse(costs[choices[i].tile as usize / 4]),
          danger(i),
        )
      });
      eligible.retain(|&i| costs[choices[i].tile as usize / 4] != 0);
      if eligible.iter().any(|&i| !choices[i].furiten) {
        eligible.retain(|&i| !choices[i].furiten);
      }
      if let Some(&first) = eligible.first() {
        let best_cost = costs[choices[first].tile as usize / 4];
        eligible.retain(|&i| costs[choices[i].tile as usize / 4] == best_cost);
      }
      if eligible.len() >= 2 {
        let first_ukeire = choices[eligible[0]].ukeire;
        let second_ukeire = choices[eligible[1]].ukeire;
        if first_ukeire == second_ukeire {
          let priorities = if first_ukeire == 1 {
            [0, 15, 14, 13, 12, 12, 9, 11, 11, 7, 10, 10, 5, 8, 8, 6]
          } else {
            [0, 15, 13, 12, 14, 14, 9, 11, 11, 7, 10, 10, 5, 8, 8, 6]
          };
          eligible.sort_by_key(|&i| {
            (
              std::cmp::Reverse(priorities[kind[choices[i].tile as usize / 4] as usize]),
              danger(i),
            )
          });
        } else if first_ukeire == second_ukeire + 1 {
          let preferred = |i: usize| kind[choices[i].tile as usize / 4] <= 5;
          if preferred(eligible[1]) && !preferred(eligible[0]) {
            eligible.swap(0, 1);
          }
        }
      }
    }
  }
  let mut order = [usize::MAX; 34];
  for (rank, &i) in eligible.iter().enumerate() {
    order[choices[i].tile as usize / 4] = rank;
  }
  choices.sort_by_key(|c| order[c.tile as usize / 4]);
}

fn rank_one_shanten(
  table: &TableState,
  choices: &mut [DiscardCandidate],
  context: &PolicyContext,
  threats: &[usize],
  known: &[u8; 34],
) {
  let mut eligible: Vec<_> = (0..choices.len())
    .filter(|&i| choices[i].shanten == 1 && defence::acceptable(&choices[i], threats))
    .collect();
  if table.open() && context.strategy == Some(Strategy::Yakuhai) {
    let closed = tiles::counts(&table.hand);
    let pairs: Vec<_> = (27..34)
      .filter(|&t| closed[t] == 2 && table.valued(table.seat, t) > 0)
      .collect();
    let pons: Vec<_> = (27..34)
      .filter(|&t| closed[t] == 3 && table.valued(table.seat, t) > 0)
      .collect();
    let opened = table
      .me()
      .melds
      .iter()
      .filter(|m| m.kind == MeldKind::Pon && table.valued(table.seat, m.tiles[0] as usize / 4) > 0)
      .count();
    let protected = if pons.is_empty() && opened == 0 && pairs.len() == 1 {
      Some(pairs[0])
    } else if pons.len() == 1 && opened == 0 {
      Some(pons[0])
    } else {
      None
    };
    let preferred: Vec<_> = eligible
      .iter()
      .copied()
      .filter(|&i| protected != Some(choices[i].tile as usize / 4))
      .collect();
    if !preferred.is_empty() {
      eligible = preferred;
    }
  }
  let best_ukeire = eligible
    .iter()
    .map(|&i| choices[i].ukeire)
    .max()
    .unwrap_or(0);
  let width = (f64::from(best_ukeire) * 0.2).round_ties_even().max(4.0) as u16;
  let danger_present = eligible
    .iter()
    .any(|&i| threats.iter().any(|&s| choices[i].danger[s] > 0));
  eligible.retain(|&i| choices[i].ukeire + width >= best_ukeire);
  let best_second = eligible
    .iter()
    .map(|&i| choices[i].second_ukeire)
    .fold(0.0, f64::max);
  let second_width = (best_second * 0.25).round_ties_even();
  eligible.retain(|&i| choices[i].second_ukeire + second_width >= best_second);
  eligible.sort_by_key(|&i| {
    let c = &choices[i];
    let danger_tie = if table.step() < 5 || best_ukeire <= 12 {
      c.value as i32
    } else {
      simplified_danger(table, c.tile, known) * if table.step() < 13 { -1 } else { 1 }
    };
    (
      if danger_present {
        defence::weighted_danger(table, c, threats, known)
      } else {
        0
      },
      -((c.second_cost * 2.0) as i64),
      std::cmp::Reverse((c.second_ukeire * 2.0) as u32),
      std::cmp::Reverse(c.ukeire),
      if danger_present {
        c.value as i32
      } else {
        danger_tie
      },
      c.value,
    )
  });
  let mut order = [usize::MAX; 34];
  for (rank, &i) in eligible.iter().enumerate() {
    order[choices[i].tile as usize / 4] = rank;
  }
  choices.sort_by_key(|c| order[c.tile as usize / 4]);
}

fn simplified_danger(table: &TableState, tile: Tile, known: &[u8; 34]) -> i32 {
  let t = tile as usize / 4;
  let base = if t >= 27 {
    let common_yakuhai = t >= 31 || t == 27 + table.round_index as usize / 4;
    match (known[t], common_yakuhai) {
      (4, _) => 0,
      (3, false) => 10,
      (3, true) => 11,
      (2, false) => 20,
      (2, true) => 21,
      (_, false) => 30,
      (_, true) => 32,
    }
  } else if tiles::terminal(t) {
    100
  } else if t % 9 < 2 || t % 9 > 6 {
    200
  } else {
    300
  };
  base
    + if base == 0 {
      0
    } else {
      i32::from(tiles::dora(table, tile))
    }
}

fn apply_meld(table: &TableState, meld: &Meld) -> TableState {
  let mut next = table.clone();
  next.hand.retain(|t| !meld.tiles.contains(t));
  if meld.kind == MeldKind::Shominkan {
    if let Some(pon) = next.players[table.seat as usize]
      .melds
      .iter_mut()
      .find(|m| m.kind == MeldKind::Pon && m.tiles.iter().all(|t| meld.tiles.contains(t)))
    {
      *pon = meld.clone();
    }
  } else {
    next.players[table.seat as usize].melds.push(meld.clone());
  }
  next.drawn_tile = None;
  next
}

fn kuikae(meld: &Meld, tile: Tile) -> bool {
  let Some(called) = meld.called_tile.map(|t| t / 4) else {
    return false;
  };
  let t = tile / 4;
  if t == called {
    return true;
  }
  if meld.kind != MeldKind::Chi || t / 9 != called / 9 {
    return false;
  }
  let low = meld.tiles.iter().map(|t| t / 4).min().unwrap();
  let high = low + 2;
  (called == low && t == high + 1) || (called == high && t + 1 == low)
}
fn kan_worthwhile(
  table: &TableState,
  action: &Action,
  evaluator: &mut Evaluator,
  known: &[u8; 34],
  threats: &[usize],
  saved: Option<&HandState>,
) -> bool {
  let Action::Meld { meld } = action else {
    return false;
  };
  if table.tiles_remaining <= 1 {
    return false;
  }
  let own_turn = table.hand.len() % 3 == 2;
  let (before, wait_count, wait_types) = if own_turn {
    if table.me().riichi {
      let hand: Vec<_> = table
        .hand
        .iter()
        .copied()
        .filter(|t| Some(*t) != table.drawn_tile)
        .collect();
      let (s, w) = evaluator.waits(&hand, &tiles::counts(&table.all_own_tiles()), false);
      let n = w.iter().map(|&t| tiles::live(known, t as usize)).sum();
      saved.map_or((s, n, w.len()), |state| {
        (0, state.ukeire, state.waits.len())
      })
    } else {
      let options = evaluator.candidates(table, &table.hand, known);
      let Some(best) = options
        .iter()
        .min_by_key(|x| (x.shanten, std::cmp::Reverse(x.ukeire)))
      else {
        return false;
      };
      (best.shanten, best.ukeire, best.waits.len())
    }
  } else {
    let (s, w) = evaluator.waits(&table.hand, &tiles::counts(&table.all_own_tiles()), false);
    let n = w.iter().map(|&t| tiles::live(known, t as usize)).sum();
    (s, n, w.len())
  };
  let (gate_shanten, gate_ukeire, gate_wait_types) = saved
    .map_or((before, wait_count, wait_types), |state| {
      (state.shanten, state.ukeire, state.waits.len())
    });
  if meld.kind == MeldKind::Daiminkan
    && (!table.open()
      || gate_shanten != 0
      || gate_wait_types < 2
      || gate_ukeire < 5
      || !threats.is_empty())
  {
    return false;
  }
  if meld.kind == MeldKind::Shominkan
    && if threats.is_empty() {
      before > 2 || (before == 2 && gate_ukeire < 16)
    } else {
      gate_shanten != 0 || gate_wait_types < 2 || gate_ukeire < 3
    }
  {
    return false;
  }
  let next = apply_meld(table, meld);
  let (s, w) = evaluator.waits(&next.hand, &tiles::counts(&next.all_own_tiles()), false);
  let n: u16 = w.iter().map(|&t| tiles::live(known, t as usize)).sum();
  s == before && n == wait_count
}
