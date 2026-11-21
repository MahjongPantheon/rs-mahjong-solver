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
      if kan_worthwhile(table, action, &mut evaluator, &known, &threats) {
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
      && kan_worthwhile(table, action, &mut evaluator, &known, &threats)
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
    let mut context = strategy::choose(table, &request.context, min, ukeire, None);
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
      evaluator.second_level(table, choice, known);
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
  let forced = force_strategy
    && choices.iter().any(|x| {
      !strategy::suitable(context, x.tile as usize / 4) && defence::acceptable(x, threats)
    });
  if min == 0 && !forced {
    // Upstream uses value, furiten and danger before efficiency for tenpai.
    // Keep the original descending-type traversal for exact ties.
    choices.sort_by_key(|x| {
      (
        !defence::acceptable(x, threats),
        x.shanten,
        std::cmp::Reverse(x.expected_value),
        x.furiten,
        defence::weighted_danger(table, x, threats, known),
        std::cmp::Reverse(x.ukeire),
      )
    });
    return choices;
  }
  let best_second = choices
    .iter()
    .filter(|x| x.shanten == min && x.ukeire + width >= best_ukeire)
    .map(|x| x.second_ukeire)
    .max()
    .unwrap_or(0);
  let second_border = (best_second as f64 * 0.25).round_ties_even() as u32;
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
      -(x.second_cost as i64)
    } else {
      -(x.second_ukeire as i64)
    };
    if forced {
      return (
        u8::from(!defence::acceptable(x, threats)),
        u8::from(!unsuitable),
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
      std::cmp::Reverse(x.second_ukeire),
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
      (s, n, w.len())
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
  if meld.kind == MeldKind::Daiminkan
    && (!table.open() || before != 0 || wait_types < 2 || wait_count < 5 || !threats.is_empty())
  {
    return false;
  }
  if meld.kind == MeldKind::Shominkan
    && if threats.is_empty() {
      before > 2 || (before == 2 && wait_count < 16)
    } else {
      before != 0 || wait_types < 2 || wait_count < 3
    }
  {
    return false;
  }
  let next = apply_meld(table, meld);
  let (s, w) = evaluator.waits(&next.hand, &tiles::counts(&next.all_own_tiles()), false);
  let n: u16 = w.iter().map(|&t| tiles::live(known, t as usize)).sum();
  s == before && n == wait_count
}
