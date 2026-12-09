use crate::{defence, efficiency::Evaluator, placement::Placement, scoring, tiles, *};

#[test]
fn defence_flag_suppresses_threat_policy_without_changing_public_state() {
  let mut t = table();
  t.players[1].riichi = true;
  assert!(!defence::threats(&t).is_empty());
  t.policy.defence_enabled = false;
  assert!(defence::threats(&t).is_empty());
  assert!(t.players[1].riichi);
}

fn table() -> TableState {
  let data: serde_json::Value =
    serde_json::from_str(include_str!("../tests/reference.json")).unwrap();
  serde_json::from_value(data["fixtures"][0]["request"]["table"].clone()).unwrap()
}

#[test]
fn placement_respects_oorasu_points_and_initial_seat_ties() {
  let mut t = table();
  t.round_index = 7;
  t.players[0].score = 18000;
  t.players[1].score = 32000;
  t.players[2].score = 27000;
  t.players[3].score = 25000;
  let p = Placement::new(&t);
  assert_eq!(p.rank, 3);
  assert_eq!(p.needed(), 7000);
  assert_eq!(p.riichi(true, 8, 3900, 2000), Some(true));
  assert!(!p.take_ron(1, 1000));
  assert!(p.take_ron(3, 3900));
  assert!(p.must_push(&[1], 3, 1000));
  t.players[0].score = 50000;
  t.players[1].score = 25000;
  t.players[2].score = 15000;
  t.players[3].score = 10000;
  let p = Placement::new(&t);
  assert_eq!(p.riichi(true, 8, 12000, 8000), Some(false));
  assert_eq!(p.danger_modifier(), -3);
  t.players[0].score = 10000;
  t.players[3].score = 10000;
  assert_eq!(Placement::new(&t).rank, 2);
  t.players[0].initial_seat = 3;
  t.players[3].initial_seat = 0;
  assert_eq!(Placement::new(&t).needed(), 100);
}

#[test]
fn dora_cycles_and_physical_observations_are_not_double_counted() {
  assert_eq!(
    (
      tiles::dora_type(8),
      tiles::dora_type(17),
      tiles::dora_type(26)
    ),
    (0, 9, 18)
  );
  assert_eq!((tiles::dora_type(30), tiles::dora_type(33)), (27, 31));
  let mut t = table();
  t.hand = vec![0, 1];
  t.dora_indicators = vec![0];
  t.players[1].discards.push(Discard {
    tile: 2,
    tsumogiri: false,
    riichi: false,
    turn: Some(0),
  });
  t.players[2].melds.push(Meld {
    kind: MeldKind::Chi,
    tiles: vec![2, 4, 8],
    called_tile: Some(2),
    from: Some(1),
  });
  assert_eq!(tiles::known(&t)[0], 4);
  assert_eq!(tiles::live(&tiles::known(&t), 0), 0);
}

#[test]
fn genbutsu_and_post_riichi_public_discards_are_safe_only_against_that_player() {
  let mut t = table();
  t.dora_indicators.clear();
  let tile = t.hand[0];
  let ty = tile as usize / 4;
  t.players[1].riichi = true;
  t.players[1].riichi_turn = Some(10);
  t.players[2].discards.push(Discard {
    tile: (tile / 4) * 4 + 3,
    tsumogiri: false,
    riichi: false,
    turn: Some(11),
  });
  let known = tiles::known(&t);
  assert!(defence::safe_types(&t, 1)[ty]);
  assert_eq!(defence::danger(&t, 1, tile, &known).0, 0);
  t.players[2].discards[0].turn = Some(9);
  assert!(!defence::safe_types(&t, 1)[ty]);
  assert!(defence::danger(&t, 1, tile, &tiles::known(&t)).0 > 0);
}

#[test]
fn reference_threat_thresholds_do_not_treat_every_open_hand_as_tenpai() {
  let mut t = table();
  t.hand = vec![];
  t.dora_indicators.clear();
  t.players[1].melds.push(Meld {
    kind: MeldKind::Pon,
    tiles: vec![124, 125, 126],
    called_tile: Some(124),
    from: Some(3),
  });
  assert!(defence::threats(&t).is_empty());
  t.players[1].riichi = true;
  assert_eq!(defence::threats(&t), vec![1]);
  t.players[1].riichi = false;
  t.players[1].discards = vec![
    Discard {
      tile: 12,
      tsumogiri: false,
      riichi: false,
      turn: None
    };
    16
  ];
  assert_eq!(defence::threats(&t), vec![1]);
}

#[test]
fn riichi_rust_supplies_real_yaku_values_for_placement_and_riichi() {
  let mut t = table();
  t.dora_indicators.clear();
  // 123m123p123s111z2z + 2z: sanshoku, chanta, round-wind yakuhai.
  let hand = vec![0, 4, 8, 36, 40, 44, 72, 76, 80, 108, 109, 110, 112];
  assert_eq!(scoring::cost(&t, &hand, 28, false, false), 8000);
  assert_eq!(scoring::cost(&t, &hand, 28, true, false), 12000);
  assert_eq!(scoring::cost(&t, &hand, 28, false, true), 12000);
}

#[test]
fn seven_pairs_is_selected_using_the_reference_hand_structure_rule() {
  let t = table();
  let mut e = Evaluator::default();
  let hand = vec![0, 1, 8, 9, 16, 17, 44, 45, 76, 77, 112, 113, 132];
  assert_eq!(e.structure(&t, &hand), (0, true));
  let own = tiles::counts(&hand);
  assert_eq!(e.waits(&hand, &own, true).1, vec![33]);
}

#[test]
fn riichi_cost_counts_a_double_wind_kan_once_for_the_fu_bonus() {
  let mut t = table();
  t.dora_indicators.clear();
  t.rules.red_fives.clear();
  t.players[1].riichi = true;
  t.players[1].ippatsu = true;
  t.players[1].melds.push(Meld {
    kind: MeldKind::Ankan,
    tiles: vec![108, 109, 110, 111],
    called_tile: None,
    from: None,
  });
  assert_eq!(t.valued(1, 27), 2);
  assert_eq!(
    defence::assumed_cost(&t, 1, 132, false, &tiles::known(&t)),
    12000
  );
}

#[test]
fn defensive_components_match_the_python_oracle() {
  let corpus: serde_json::Value =
    serde_json::from_str(include_str!("../tests/defence-reference.json")).unwrap();
  let mut differences = Vec::new();
  let mut checked = 0;
  for f in corpus["fixtures"].as_array().unwrap() {
    let table: TableState = serde_json::from_value(f["request"]["table"].clone()).unwrap();
    let expected_threats: Vec<usize> =
      serde_json::from_value(f["expected"]["threats"].clone()).unwrap();
    let actual = defence::threats(&table);
    if actual != expected_threats {
      differences.push(format!(
        "{} threats: {:?} != {:?}",
        f["name"], actual, expected_threats
      ));
    }
    let known = tiles::known(&table);
    for candidate in f["expected"]["candidates"].as_array().unwrap() {
      let tile = candidate["tile"].as_u64().unwrap() as Tile;
      for &seat in &expected_threats {
        let danger = defence::danger(&table, seat, tile, &known).0;
        let expected = candidate["danger"][seat].as_u64().unwrap() as u16;
        checked += 1;
        if danger != expected {
          differences.push(format!(
            "{} tile {} seat {} danger: {} != {}",
            f["name"], tile, seat, danger, expected
          ));
        }
        for (field, ryanmen) in [("cost", false), ("ryanmenCost", true)] {
          let cost = defence::assumed_cost(&table, seat, tile, ryanmen, &known);
          let expected = candidate[field][seat].as_i64().unwrap() as i32;
          if cost != expected {
            differences.push(format!(
              "{} tile {} seat {} {}: {} != {}",
              f["name"], tile, seat, field, cost, expected
            ));
          }
        }
      }
    }
  }
  assert!(checked > 2000);
  assert!(
    differences.is_empty(),
    "{} mismatches:\n{}",
    differences.len(),
    differences.join("\n")
  );
}

#[test]
fn one_shanten_second_level_matches_the_python_oracle() {
  let corpus: serde_json::Value =
    serde_json::from_str(include_str!("../tests/shanten-reference.json")).unwrap();
  let mut differences = Vec::new();
  let mut checked = 0;
  for f in corpus["fixtures"].as_array().unwrap() {
    let request: Request = serde_json::from_value(f["request"].clone()).unwrap();
    let known = tiles::known(&request.table);
    let mut evaluator = Evaluator::default();
    let raw = evaluator.candidates(&request.table, &request.table.hand, &known);
    for expected in f["expected"]["secondLevel"].as_array().unwrap() {
      let tile = expected["tile"].as_u64().unwrap() as Tile;
      let mut candidate = raw.iter().find(|c| c.tile / 4 == tile / 4).unwrap().clone();
      evaluator.second_level(&request.table, &mut candidate, &known, &request.context);
      let actual = serde_json::to_value(&candidate).unwrap();
      for field in [
        "shanten",
        "ukeire",
        "secondUkeire",
        "secondCost",
        "averageSecondLevelWaits",
        "averageSecondLevelCost",
      ] {
        let a = actual[field].as_f64().unwrap();
        let e = expected[field].as_f64().unwrap();
        checked += 1;
        if (a - e).abs() > 0.000001 {
          differences.push(format!(
            "{} tile {} {}: {} != {}",
            f["name"], tile, field, a, e
          ));
        }
      }
      assert_eq!(
        candidate.waits,
        serde_json::from_value::<Vec<u8>>(expected["waits"].clone()).unwrap(),
        "{} tile {} waits",
        f["name"],
        tile
      );
    }
  }
  assert_eq!(checked, 4968);
  assert!(
    differences.is_empty(),
    "{} mismatches:\n{}",
    differences.len(),
    differences.join("\n")
  );
}

#[test]
fn tenpai_decompositions_and_wait_values_match_reference() {
  let corpus: serde_json::Value =
    serde_json::from_str(include_str!("../tests/tenpai-reference.json")).unwrap();
  let mut checks = 0;
  for fixture in corpus["fixtures"].as_array().unwrap() {
    let request: Request = serde_json::from_value(fixture["request"].clone()).unwrap();
    let table = &request.table;
    let result = crate::decide(&request).unwrap();
    for c in fixture["expected"]["tenpai"].as_array().unwrap() {
      let tile = c["tile"].as_u64().unwrap() as u8;
      let actual = result
        .candidates
        .iter()
        .find(|x| x.tile / 4 == tile / 4)
        .unwrap();
      let hand: Vec<_> = table
        .hand
        .iter()
        .copied()
        .filter(|&t| t != actual.tile)
        .collect();
      let name = format!("{} tile {}", fixture["name"], tile);
      assert_eq!(
        actual.with_riichi,
        c["withRiichi"].as_bool().unwrap(),
        "{name} riichi"
      );
      assert_eq!(
        actual.expected_value,
        c["expectedValue"].as_u64().unwrap(),
        "{name} value"
      );
      assert_eq!(
        actual.furiten,
        c["furiten"].as_bool().unwrap(),
        "{name} furiten"
      );
      assert_eq!(
        serde_json::to_value(crate::policy::tanki_type(
          table,
          actual,
          &tiles::known(table)
        ))
        .unwrap(),
        c["tankiType"],
        "{name} tanki category"
      );
      if actual.waits.len() == 1 {
        let pattern = crate::riichi::first_pattern(table, &hand, actual.waits[0]);
        assert_eq!(
          serde_json::to_value(pattern).unwrap(),
          c["pattern"],
          "{name} decomposition"
        );
        let value = crate::scoring::wait_value(
          table,
          &hand,
          actual.waits[0],
          actual.with_riichi,
          actual.furiten,
        );
        assert_eq!(value, c["handCost"].as_u64().unwrap(), "{name} hand cost");
      }
      checks += 1;
    }
  }
  assert!(checks > 250);
}

#[test]
fn two_or_more_shanten_ranking_boundaries_match_upstream_without_calculator_coupling() {
  let corpus: serde_json::Value =
    serde_json::from_str(include_str!("../tests/ranking-reference.json")).unwrap();
  for fixture in corpus["fixtures"].as_array().unwrap() {
    let table: TableState = serde_json::from_value(fixture["table"].clone()).unwrap();
    let mut candidates: Vec<DiscardCandidate> =
      serde_json::from_value(fixture["candidates"].clone()).unwrap();
    crate::policy::rank_far(&table, &mut candidates, &[], &tiles::known(&table));
    assert_eq!(
      candidates[0].tile as u64,
      fixture["expectedTile"].as_u64().unwrap(),
      "{}",
      fixture["name"]
    );
  }
}

#[test]
fn strategy_activation_on_upstream_unit_shapes_matches_default_policy() {
  let corpus: serde_json::Value =
    serde_json::from_str(include_str!("../tests/strategy-reference.json")).unwrap();
  for fixture in corpus["fixtures"].as_array().unwrap() {
    let request: Request = serde_json::from_value(fixture["request"].clone()).unwrap();
    let saved = request.context.hand_state.as_ref().unwrap();
    let selected = crate::strategy::choose(
      &request.table,
      &request.context,
      saved.shanten,
      saved.ukeire,
      request.offered_tile,
    );
    assert_eq!(
      serde_json::to_value(selected.strategy).unwrap(),
      fixture["expected"]["strategy"],
      "{} {}",
      fixture["name"],
      fixture["origin"]
    );
    assert_eq!(
      serde_json::to_value(selected.suit).unwrap(),
      fixture["expected"]["suit"],
      "{} {}",
      fixture["name"],
      fixture["origin"]
    );
  }
}
