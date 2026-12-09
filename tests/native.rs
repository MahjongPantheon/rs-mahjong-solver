use rs_mahjong_bot::*;

fn tiles(text: &str) -> Vec<u8> {
  let mut ranks = Vec::new();
  let mut result = Vec::new();
  let mut seen = [0; 34];
  for char in text.chars() {
    if let Some(rank) = char.to_digit(10) {
      ranks.push(rank as usize);
    } else {
      let suit = match char {
        'm' => 0,
        'p' => 9,
        's' => 18,
        'z' => 27,
        _ => panic!("bad notation"),
      };
      for rank in ranks.drain(..) {
        let t = suit + rank - 1;
        result.push((t * 4 + seen[t]) as u8);
        seen[t] += 1;
      }
    }
  }
  result
}
fn request(text: &str) -> Request {
  let hand = tiles(text);
  Request {
    table: TableState {
      policy: PolicySettings::default(),
      seat: 0,
      dealer: 1,
      round_index: 0,
      honba: 0,
      riichi_sticks: 0,
      tiles_remaining: 60,
      drawn_tile: hand.last().copied(),
      hand: hand.clone(),
      dora_indicators: vec![],
      dora_indicator_tiles: vec![],
      players: std::array::from_fn(|s| Player {
        score: 25000,
        initial_seat: s as u8,
        discards: vec![],
        melds: vec![],
        riichi: false,
        ippatsu: false,
        riichi_turn: None,
        safe_tile_types: vec![],
      }),
      rules: Rules::default(),
      meld_was_called: false,
    },
    legal_actions: hand
      .iter()
      .flat_map(|&tile| {
        [
          Action::Discard {
            tile,
            riichi: false,
          },
          Action::Discard { tile, riichi: true },
        ]
      })
      .collect(),
    context: PolicyContext::default(),
    offered_tile: None,
    offered_by: None,
  }
}

#[test]
fn drops_isolated_honor_and_keeps_complete_groups() {
  let input = request("123m456m789p234s11z");
  let result = decide(&input).unwrap();
  assert!(input.legal_actions.contains(&result.action));
  assert_eq!(result.candidates[0].shanten, 0);
  assert!(result.candidates[0].ukeire > 0);
}
#[test]
fn deterministic_no_hidden_state_or_input_mutation() {
  let a = request("11134567s159p459m");
  let b = request("123456789m123p11z");
  let original = serde_json::to_string(&a).unwrap();
  let first = decide_json(&original).unwrap();
  decide(&b).unwrap();
  assert_eq!(first, decide_json(&original).unwrap());
  assert_eq!(original, serde_json::to_string(&a).unwrap());
}
#[test]
fn engine_offered_win_has_priority() {
  let mut a = request("123456789m123p11z");
  a.legal_actions.push(Action::Tsumo);
  assert_eq!(decide(&a).unwrap().action, Action::Tsumo);
}
#[test]
fn riichi_discards_the_draw_and_preserves_safe_legal_choice() {
  let mut a = request("123456789m123p11z");
  a.table.players[0].riichi = true;
  a.legal_actions
    .retain(|x| !matches!(x, Action::Discard { riichi: true, .. }));
  assert_eq!(
    decide(&a).unwrap().action,
    Action::Discard {
      tile: a.table.drawn_tile.unwrap(),
      riichi: false
    }
  );
}
#[test]
fn invalid_inputs_return_errors_instead_of_panicking() {
  let mut a = request("123456789m123p11z");
  a.table.hand[0] = 255;
  assert!(decide(&a).is_err());
  a = request("123456789m123p11z");
  a.table.hand[0] = a.table.hand[1];
  assert!(decide(&a).is_err());
  a = request("123456789m123p11z");
  a.table.seat = 4;
  assert!(decide(&a).is_err());
  a = request("123456789m123p11z");
  a.legal_actions = vec![];
  assert!(decide(&a).is_err());
  assert!(decide_json("{}").is_err());
}
#[test]
fn every_generated_decision_is_an_offered_physical_action() {
  let mut seed = 17_u64;
  for _ in 0..24 {
    let mut pool: Vec<u8> = (0..136).collect();
    for i in (1..136).rev() {
      seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
      pool.swap(i, (seed as usize) % (i + 1));
    }
    let mut a = request("123456789m123p11z");
    a.table.hand = pool[..14].to_vec();
    a.table.drawn_tile = Some(pool[13]);
    a.legal_actions = a
      .table
      .hand
      .iter()
      .map(|&tile| Action::Discard {
        tile,
        riichi: false,
      })
      .collect();
    let result = decide(&a).unwrap();
    assert!(a.legal_actions.contains(&result.action));
    assert!((-1..=8).contains(&result.candidates[0].shanten));
  }
}

#[test]
fn accepts_a_forced_legal_riichi_choice() {
  let mut a = request("123456789m123p11z");
  a.legal_actions = vec![Action::Discard {
    tile: a.table.hand[0],
    riichi: true,
  }];
  assert_eq!(decide(&a).unwrap().action, a.legal_actions[0]);
}

#[test]
fn physical_indicators_must_match_types_and_distinct_public_copies() {
  let mut a = request("123456789m123p11z");
  a.table.dora_indicators = vec![33];
  a.table.dora_indicator_tiles = vec![132];
  assert!(decide(&a).is_ok());
  a.table.dora_indicator_tiles = vec![128];
  assert!(decide(&a).unwrap_err().0.contains("match doraIndicators"));
  a.table.dora_indicators = vec![a.table.hand[0] / 4];
  a.table.dora_indicator_tiles = vec![a.table.hand[0]];
  assert!(decide(&a).unwrap_err().0.contains("overlaps"));
  a.table.dora_indicator_tiles = vec![255];
  assert!(decide(&a).is_err());
}

#[test]
fn calls_yakuhai_for_a_live_valuable_tenpai_and_returns_the_post_call_plan() {
  let mut a = request("234m345p55778s55z");
  a.table.drawn_tile = None;
  a.table.dora_indicators = vec![21];
  a.table.players[1].discards.push(Discard {
    tile: 126,
    tsumogiri: false,
    riichi: false,
    turn: None,
  });
  let meld = Meld {
    kind: MeldKind::Pon,
    tiles: vec![124, 125, 126],
    called_tile: Some(126),
    from: Some(1),
  };
  a.legal_actions = vec![Action::Pass, Action::Meld { meld: meld.clone() }];
  a.offered_tile = Some(126);
  a.offered_by = Some(1);
  let result = decide(&a).unwrap();
  assert_eq!(result.action, Action::Meld { meld });
  assert_eq!(result.context.strategy, Some(Strategy::Yakuhai));
  assert!(result.context.planned_discard.is_some());
  assert_eq!(result.candidates[0].shanten, 0);
}

#[test]
fn declares_closed_and_added_kans_when_they_preserve_live_waits() {
  let mut a = request("5555z234p567s23m11z");
  a.table.drawn_tile = Some(127);
  let meld = Meld {
    kind: MeldKind::Ankan,
    tiles: vec![124, 125, 126, 127],
    called_tile: None,
    from: None,
  };
  a.legal_actions.push(Action::Meld { meld: meld.clone() });
  assert_eq!(decide(&a).unwrap().action, Action::Meld { meld });
  let mut b = request("234p567s23m11z");
  b.table.hand.push(127);
  b.table.drawn_tile = Some(127);
  b.table.players[0].melds.push(Meld {
    kind: MeldKind::Pon,
    tiles: vec![124, 125, 126],
    called_tile: Some(126),
    from: Some(1),
  });
  b.legal_actions = b
    .table
    .hand
    .iter()
    .map(|&tile| Action::Discard {
      tile,
      riichi: false,
    })
    .collect();
  let meld = Meld {
    kind: MeldKind::Shominkan,
    tiles: vec![124, 125, 126, 127],
    called_tile: Some(126),
    from: Some(1),
  };
  b.legal_actions.push(Action::Meld { meld: meld.clone() });
  assert_eq!(decide(&b).unwrap().action, Action::Meld { meld });
}

#[test]
fn tenpai_reference_decisions() {
  let corpus: serde_json::Value =
    serde_json::from_str(include_str!("tenpai-reference.json")).unwrap();
  for fixture in corpus["fixtures"].as_array().unwrap() {
    let request: Request = serde_json::from_value(fixture["request"].clone()).unwrap();
    let result = decide(&request).unwrap();
    let expected = &fixture["expected"];
    assert_eq!(
      serde_json::to_value(result.action).unwrap(),
      serde_json::json!({
        "type": "discard", "tile": result.candidates[0].tile, "riichi": expected["riichi"]
      }),
      "{}",
      fixture["name"]
    );
    assert_eq!(
      result.candidates[0].tile / 4,
      expected["tileType"].as_u64().unwrap() as u8,
      "{}",
      fixture["name"]
    );
    assert_eq!(
      result.candidates[0].shanten,
      expected["shanten"].as_i64().unwrap() as i8,
      "{}",
      fixture["name"]
    );
    assert_eq!(
      result.candidates[0].ukeire,
      expected["ukeire"].as_u64().unwrap() as u16,
      "{}",
      fixture["name"]
    );
  }
}

#[test]
fn kan_reference_decisions_with_saved_hand_metrics() {
  let corpus: serde_json::Value = serde_json::from_str(include_str!("kan-reference.json")).unwrap();
  for fixture in corpus["fixtures"].as_array().unwrap() {
    let request: Request = serde_json::from_value(fixture["request"].clone()).unwrap();
    let result = decide(&request).unwrap();
    let is_kan = matches!(result.action, Action::Meld { .. });
    assert_eq!(
      is_kan,
      fixture["expected"]["kan"].as_bool().unwrap(),
      "{}",
      fixture["name"]
    );
    if is_kan {
      assert_eq!(
        serde_json::to_value(result.action).unwrap(),
        fixture["expected"]["action"],
        "{}",
        fixture["name"]
      );
    }
  }
}

#[test]
fn discard_returns_caller_owned_hand_metrics_and_validates_them() {
  let mut r = request("123456789m123p11z");
  let result = decide(&r).unwrap();
  let c = &result.candidates[0];
  assert_eq!(
    result.context.hand_state,
    Some(HandState {
      shanten: c.shanten,
      waits: c.waits.clone(),
      ukeire: c.ukeire
    })
  );
  r.context.hand_state = Some(HandState {
    shanten: 0,
    waits: vec![34],
    ukeire: 2,
  });
  assert!(decide(&r).unwrap_err().0.contains("saved hand state"));
  r.context.hand_state.as_mut().unwrap().waits = vec![1, 1];
  assert!(decide(&r).is_err());
}

#[test]
fn chi_pon_reference_decisions_and_post_call_plans() {
  let corpus: serde_json::Value =
    serde_json::from_str(include_str!("call-reference.json")).unwrap();
  let upstream: serde_json::Value =
    serde_json::from_str(include_str!("upstream-call-reference.json")).unwrap();
  let mut post_calls = 0;
  for fixture in corpus["fixtures"]
    .as_array()
    .unwrap()
    .iter()
    .chain(upstream["fixtures"].as_array().unwrap())
  {
    let request: Request = serde_json::from_value(fixture["request"].clone()).unwrap();
    let result = decide(&request).unwrap();
    let expected = &fixture["expected"];
    let name = fixture["name"].as_str().unwrap();
    assert_eq!(
      serde_json::to_value(&result.action).unwrap(),
      expected["action"],
      "{name} action"
    );
    assert_eq!(
      serde_json::to_value(result.context.strategy).unwrap(),
      expected["strategy"],
      "{name} strategy"
    );
    assert_eq!(
      serde_json::to_value(result.context.suit).unwrap(),
      expected["suit"],
      "{name} suit"
    );
    assert_eq!(
      serde_json::to_value(result.context.planned_discard).unwrap(),
      expected["plannedDiscard"],
      "{name} plan"
    );
    if let Some(candidate) = result.candidates.first() {
      assert_eq!(
        candidate.shanten as i64,
        expected["shanten"].as_i64().unwrap(),
        "{name} shanten"
      );
      assert_eq!(
        candidate.ukeire as u64,
        expected["ukeire"].as_u64().unwrap(),
        "{name} ukeire"
      );
    }
    if fixture.get("postCall").is_some() {
      let mut post: Request = serde_json::from_value(fixture["postCall"].clone()).unwrap();
      post.context = result.context;
      let result = decide(&post).unwrap();
      assert_eq!(
        serde_json::to_value(&result.action).unwrap(),
        expected["postCallAction"],
        "{name} post-call action"
      );
      assert!(
        post.legal_actions.contains(&result.action),
        "{name} post-call legality"
      );
      assert!(
        result.context.planned_discard.is_none(),
        "{name} consumes plan"
      );
      post_calls += 1;
    }
  }
  assert_eq!(post_calls, 341);
}

#[test]
fn wider_shanten_discards_and_retained_opening_plans_match_reference() {
  let wide: serde_json::Value = serde_json::from_str(include_str!("wide-reference.json")).unwrap();
  let strategies: serde_json::Value =
    serde_json::from_str(include_str!("discard-strategy-reference.json")).unwrap();
  for fixture in wide["fixtures"]
    .as_array()
    .unwrap()
    .iter()
    .chain(strategies["fixtures"].as_array().unwrap())
  {
    let request: Request = serde_json::from_value(fixture["request"].clone()).unwrap();
    let result = decide(&request).unwrap();
    let expected = &fixture["expected"];
    assert!(
      request.legal_actions.contains(&result.action),
      "{}",
      fixture["name"]
    );
    assert_eq!(
      result.action,
      Action::Discard {
        tile: result.candidates[0].tile,
        riichi: false
      },
      "{}",
      fixture["name"]
    );
    assert_eq!(
      result.candidates[0].tile / 4,
      expected["tileType"].as_u64().unwrap() as u8,
      "{}",
      fixture["name"]
    );
    assert_eq!(
      result.candidates[0].shanten,
      expected["shanten"].as_i64().unwrap() as i8,
      "{}",
      fixture["name"]
    );
    assert_eq!(
      result.candidates[0].ukeire,
      expected["ukeire"].as_u64().unwrap() as u16,
      "{}",
      fixture["name"]
    );
    assert_eq!(
      serde_json::to_value(result.context.strategy).unwrap(),
      expected["strategy"],
      "{}",
      fixture["name"]
    );
    assert_eq!(
      serde_json::to_value(result.context.suit).unwrap(),
      expected["suit"],
      "{}",
      fixture["name"]
    );
  }
}

#[test]
fn riichi_checks_use_hypothetical_discard_visibility() {
  let corpus: serde_json::Value =
    serde_json::from_str(include_str!("riichi-visibility-reference.json")).unwrap();
  let mut flags = 0;
  for fixture in corpus["fixtures"].as_array().unwrap() {
    let request: Request = serde_json::from_value(fixture["request"].clone()).unwrap();
    let result = decide(&request).unwrap();
    let expected = &fixture["expected"];
    let name = fixture["name"].as_str().unwrap();
    assert!(
      request.legal_actions.contains(&result.action),
      "{name} legality"
    );
    let best = &result.candidates[0];
    assert_eq!(
      result.action,
      Action::Discard {
        tile: best.tile,
        riichi: expected["riichi"].as_bool().unwrap()
      },
      "{name} action"
    );
    assert_eq!(
      u64::from(best.tile / 4),
      expected["tileType"].as_u64().unwrap(),
      "{name} tile"
    );
    assert_eq!(
      i64::from(best.shanten),
      expected["shanten"].as_i64().unwrap(),
      "{name} shanten"
    );
    assert_eq!(
      u64::from(best.ukeire),
      expected["ukeire"].as_u64().unwrap(),
      "{name} ukeire"
    );
    for c in fixture["riichiCandidates"].as_array().unwrap() {
      let candidate = result
        .candidates
        .iter()
        .find(|x| u64::from(x.tile) == c["tile"].as_u64().unwrap())
        .unwrap();
      assert_eq!(
        candidate.with_riichi,
        c["withRiichi"].as_bool().unwrap(),
        "{name}: tile {}",
        candidate.tile
      );
      flags += 1;
    }
  }
  assert_eq!(flags, 432);
}

#[test]
fn fast_lookahead_skips_second_draws_and_rejects_invalid_policy() {
  let corpus: serde_json::Value =
    serde_json::from_str(include_str!("shanten-reference.json")).unwrap();
  let mut input: Request =
    serde_json::from_value(corpus["fixtures"][0]["request"].clone()).unwrap();
  let normal = decide(&input).unwrap();
  assert!(normal.candidates.iter().any(|c| c.second_ukeire > 0.0));
  input.table.policy.lookahead = 1;
  let fast = decide(&input).unwrap();
  assert!(input.legal_actions.contains(&fast.action));
  assert!(
    fast
      .candidates
      .iter()
      .all(|c| c.second_ukeire == 0.0 && c.second_cost == 0.0)
  );
  input.table.policy.lookahead = 3;
  assert!(decide(&input).is_err());
  input.table.policy.lookahead = 2;
  input.table.policy.tenpai_danger_adjustment = 13;
  assert!(decide(&input).is_err());
}

#[test]
fn danger_tuning_moves_real_candidate_borders_in_the_configured_direction() {
  let corpus: serde_json::Value =
    serde_json::from_str(include_str!("defence-reference.json")).unwrap();
  let mut changed = 0;
  for fixture in corpus["fixtures"].as_array().unwrap().iter().take(32) {
    let input: Request = serde_json::from_value(fixture["request"].clone()).unwrap();
    let normal = decide(&input).unwrap();
    let mut aggressive = input.clone();
    aggressive.table.policy.tenpai_danger_adjustment = 1;
    aggressive.table.policy.one_shanten_danger_adjustment = 1;
    aggressive.table.policy.two_shanten_danger_adjustment = 1;
    let mut defensive = aggressive.clone();
    defensive.table.policy.tenpai_danger_adjustment = -1;
    defensive.table.policy.one_shanten_danger_adjustment = -1;
    defensive.table.policy.two_shanten_danger_adjustment = -1;
    let high = decide(&aggressive).unwrap();
    let low = decide(&defensive).unwrap();
    for candidate in &normal.candidates {
      let a = high
        .candidates
        .iter()
        .find(|c| c.tile == candidate.tile)
        .unwrap();
      let d = low
        .candidates
        .iter()
        .find(|c| c.tile == candidate.tile)
        .unwrap();
      for seat in 0..4 {
        assert!(d.danger_border[seat] <= candidate.danger_border[seat]);
        assert!(a.danger_border[seat] >= candidate.danger_border[seat]);
        changed += usize::from(a.danger_border[seat] != d.danger_border[seat]);
      }
    }
  }
  assert!(changed > 0);
}
