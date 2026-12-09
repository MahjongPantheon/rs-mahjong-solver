use crate::model::*;

pub fn counts(tiles: &[Tile]) -> [u8; 34] {
  let mut result = [0; 34];
  for tile in tiles {
    result[usize::from(tile / 4)] += 1;
  }
  result
}
pub fn simple(t: usize) -> bool {
  t < 27 && t % 9 != 0 && t % 9 != 8
}
pub fn terminal(t: usize) -> bool {
  t < 27 && (t % 9 == 0 || t % 9 == 8)
}
pub fn isolated(c: &[u8; 34], t: usize) -> bool {
  c[t] == 1
    && (t >= 27
      || ((t.saturating_sub(2)..=(t + 2).min(26)).all(|i| i == t || i / 9 != t / 9 || c[i] == 0)))
}
pub fn dora_type(indicator: u8) -> u8 {
  match indicator {
    0..=26 => indicator / 9 * 9 + (indicator % 9 + 1) % 9,
    27..=30 => 27 + (indicator - 27 + 1) % 4,
    _ => 31 + (indicator - 31 + 1) % 3,
  }
}
pub fn dora(table: &TableState, tile: Tile) -> u8 {
  u8::from(table.rules.red_fives.contains(&tile))
    + table
      .dora_indicators
      .iter()
      .filter(|&&i| dora_type(i) == tile / 4)
      .count() as u8
}
/// A called tile may occur in both historical river and meld; count a physical copy once.
pub fn known(table: &TableState) -> [u8; 34] {
  let mut seen = [false; 136];
  for &tile in &table.hand {
    seen[tile as usize] = true;
  }
  for player in &table.players {
    for discard in &player.discards {
      seen[discard.tile as usize] = true;
    }
    for tile in player.melds.iter().flat_map(|m| &m.tiles) {
      seen[*tile as usize] = true;
    }
  }
  let mut result = [0; 34];
  for (tile, &visible) in seen.iter().enumerate() {
    if visible {
      result[tile / 4] += 1;
    }
  }
  for &indicator in &table.dora_indicators {
    result[indicator as usize] += 1;
  }
  result
}
pub fn live(known: &[u8; 34], t: usize) -> u16 {
  4_u16.saturating_sub(known[t] as u16)
}

pub fn valuation(table: &TableState, tile: Tile, tanyao: bool) -> u32 {
  let t = usize::from(tile / 4);
  let mut value = 100;
  if t >= 27 {
    value += 20 * u32::from(table.valued(table.seat, t));
  } else {
    let grades = if tanyao {
      [10, 20, 30, 50, 40, 50, 30, 20, 10]
    } else {
      [10, 20, 40, 50, 30, 50, 40, 20, 10]
    };
    value += grades[t % 9];
    for &indicator in &table.dora_indicators {
      let d = dora_type(indicator) as usize;
      if d < 27 && d / 9 == t / 9 {
        match (d % 9).abs_diff(t % 9) {
          1 => value += 1000,
          2 => value += 100,
          _ => (),
        }
      }
    }
  }
  value += u32::from(dora(table, tile)) * 10000;
  if t >= 27 {
    let revealed = known(table)[t].saturating_sub(counts(&table.hand)[t]) as usize;
    value = value * [100, 75, 20, 0, 0][revealed.min(4)] / 100;
  }
  value
}

pub fn validate(request: &Request) -> Result<(), BotError> {
  let table = &request.table;
  let err = |s: &str| Err(BotError(s.to_owned()));
  if !(1..=2).contains(&table.policy.lookahead)
    || [
      table.policy.tenpai_danger_adjustment,
      table.policy.one_shanten_danger_adjustment,
      table.policy.two_shanten_danger_adjustment,
    ]
    .iter()
    .any(|value| !(-12..=12).contains(value))
  {
    return err("invalid policy: lookahead must be 1 or 2 and danger adjustments -12..12");
  }
  if table.seat > 3 || table.dealer > 3 || table.round_index > 15 {
    return err("invalid seat, dealer, or roundIndex");
  }
  if table.tiles_remaining > 70
    || table.dora_indicators.len() > 5
    || table.dora_indicators.iter().any(|&t| t > 33)
  {
    return err("invalid wall count or dora indicator type");
  }
  if !table.dora_indicator_tiles.is_empty()
    && (table.dora_indicator_tiles.len() != table.dora_indicators.len()
      || table
        .dora_indicator_tiles
        .iter()
        .zip(&table.dora_indicators)
        .any(|(&tile, &ty)| tile > 135 || tile / 4 != ty))
  {
    return err("doraIndicatorTiles must match doraIndicators in order and type");
  }
  if request.legal_actions.is_empty() || request.legal_actions.len() > 256 {
    return err("legalActions must contain 1..256 choices");
  }
  if table.hand.len() > 14 || table.hand.iter().any(|&t| t > 135) {
    return err("hand must contain physical tiles 0..135");
  }
  let mut hand_seen = [false; 136];
  for &tile in &table.hand {
    if hand_seen[tile as usize] {
      return err("duplicate physical tile in hand");
    }
    hand_seen[tile as usize] = true;
  }
  if table.drawn_tile.is_some_and(|t| !table.hand.contains(&t)) {
    return err("drawnTile must be in hand");
  }
  if table
    .rules
    .red_fives
    .iter()
    .any(|t| *t > 135 || t / 4 % 9 != 4 || *t / 4 >= 27)
    || table.rules.red_fives.len() > 12
  {
    return err("invalid redFives");
  }
  let mut initial = [false; 4];
  for (seat, player) in table.players.iter().enumerate() {
    if player.initial_seat > 3 || initial[player.initial_seat as usize] {
      return err("initialSeat must be a permutation of 0..3");
    }
    initial[player.initial_seat as usize] = true;
    if player.discards.len() > 40
      || player.melds.len() > 4
      || player.safe_tile_types.iter().any(|&t| t > 33)
    {
      return err("invalid public player state");
    }
    for discard in &player.discards {
      if discard.tile > 135 || hand_seen[discard.tile as usize] {
        return err("public discard overlaps concealed hand or is invalid");
      }
    }
    for meld in &player.melds {
      validate_meld(meld, seat as u8)?;
      if meld.tiles.iter().any(|t| hand_seen[*t as usize]) {
        return err("public meld overlaps concealed hand");
      }
    }
  }
  if known(table).iter().any(|&n| n > 4) {
    return err("more than four known copies of a tile type (indicators are counted)");
  }
  let mut indicator_seen = [false; 136];
  for &tile in &table.dora_indicator_tiles {
    if indicator_seen[tile as usize]
      || hand_seen[tile as usize]
      || table.players.iter().any(|p| {
        p.discards.iter().any(|d| d.tile == tile) || p.melds.iter().any(|m| m.tiles.contains(&tile))
      })
    {
      return err("physical dora indicator overlaps another visible tile");
    }
    indicator_seen[tile as usize] = true;
  }
  let has_turn = request
    .legal_actions
    .iter()
    .any(|a| matches!(a, Action::Discard { .. } | Action::Tsumo));
  let expected = if has_turn { 14 } else { 13 } - table.me().melds.len() * 3;
  if !request
    .legal_actions
    .iter()
    .all(|a| matches!(a, Action::Confirm))
    && table.hand.len() != expected
  {
    return err("concealed hand length does not match meld count and decision phase");
  }
  if request
    .offered_tile
    .is_some_and(|t| t > 135 || table.hand.contains(&t))
    || request.offered_by.is_some_and(|s| s > 3 || s == table.seat)
  {
    return err("invalid offeredTile/offeredBy");
  }
  if let Some(state) = &request.context.hand_state {
    let mut seen = [false; 34];
    if !(-1..=8).contains(&state.shanten)
      || state.ukeire > 136
      || state
        .waits
        .iter()
        .any(|&t| t > 33 || std::mem::replace(&mut seen[t as usize], true))
    {
      return err("invalid saved hand state");
    }
  }
  if request.context.suit.is_some_and(|s| s > 2)
    || request.context.planned_discard.is_some_and(|t| t > 135)
  {
    return err("invalid policy context");
  }
  for action in &request.legal_actions {
    match action {
      Action::Discard { tile, riichi } => {
        if !table.hand.contains(tile) || (*riichi && (table.open() || table.me().riichi)) {
          return err("invalid legal discard");
        }
      }
      Action::Meld { meld } => {
        validate_meld(meld, table.seat)?;
        let mut needed = meld.tiles.clone();
        if meld.kind == MeldKind::Shominkan {
          let Some(pon) = table
            .me()
            .melds
            .iter()
            .find(|m| m.kind == MeldKind::Pon && m.tiles.iter().all(|t| meld.tiles.contains(t)))
          else {
            return err("shominkan must extend an existing pon");
          };
          needed.retain(|t| !pon.tiles.contains(t));
        } else if meld.open() {
          if request.offered_tile != meld.called_tile || request.offered_by != meld.from {
            return err("called meld must use offered tile and source");
          }
          needed.retain(|t| Some(*t) != meld.called_tile);
        }
        if needed.iter().any(|t| !table.hand.contains(t)) {
          return err("legal meld uses tiles outside hand");
        }
      }
      Action::Ron if request.offered_tile.is_none() || request.offered_by.is_none() => {
        return err("ron requires offeredTile and offeredBy");
      }
      _ => (),
    }
  }
  Ok(())
}

fn validate_meld(meld: &Meld, seat: u8) -> Result<(), BotError> {
  let expected = if matches!(meld.kind, MeldKind::Chi | MeldKind::Pon) {
    3
  } else {
    4
  };
  if meld.tiles.len() != expected || meld.tiles.iter().any(|&t| t > 135) {
    return Err(BotError("invalid meld tile count or ID".into()));
  }
  let mut ids = meld.tiles.clone();
  ids.sort_unstable();
  ids.dedup();
  if ids.len() != expected {
    return Err(BotError("duplicate physical tile in meld".into()));
  }
  let t: Vec<_> = ids.iter().map(|t| t / 4).collect();
  let shape = if meld.kind == MeldKind::Chi {
    t[0] < 27 && t[0] / 9 == t[2] / 9 && t[1] == t[0] + 1 && t[2] == t[0] + 2
  } else {
    t.iter().all(|x| *x == t[0])
  };
  if !shape {
    return Err(BotError("invalid meld shape".into()));
  }
  if meld.open() {
    if !meld.called_tile.is_some_and(|t| ids.contains(&t))
      || !meld.from.is_some_and(|s| s < 4 && s != seat)
      || (meld.kind == MeldKind::Chi && meld.from != Some((seat + 3) % 4))
    {
      return Err(BotError("invalid meld source".into()));
    }
  } else if meld.from.is_some() || meld.called_tile.is_some() {
    return Err(BotError("ankan cannot have a called tile or source".into()));
  }
  Ok(())
}
