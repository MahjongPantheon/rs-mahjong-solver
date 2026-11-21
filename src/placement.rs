//! Thresholds and placement rules ported from upstream game/ai/placement.py.
use crate::model::*;

pub struct Placement<'a> {
  table: &'a TableState,
  pub order: Vec<usize>,
  pub rank: usize,
}
impl<'a> Placement<'a> {
  pub fn new(table: &'a TableState) -> Self {
    let mut order: Vec<_> = (0..4).collect();
    order.sort_by_key(|&s| {
      (
        std::cmp::Reverse(table.players[s].score),
        table.players[s].initial_seat,
      )
    });
    let rank = order
      .iter()
      .position(|&s| s == table.seat as usize)
      .unwrap();
    Self { table, order, rank }
  }
  pub fn final_round(&self) -> bool {
    self.table.round_index >= self.table.rules.last_round
  }
  pub fn diff(&self, rank: usize) -> i32 {
    (self.table.me().score - self.table.players[self.order[rank]].score).abs()
  }
  pub fn comfortable(&self) -> i32 {
    (if self.table.dealer() { 12100 } else { 10100 })
      + i32::from(self.table.riichi_sticks) * 1000
      + i32::from(self.table.honba) * 400
  }
  fn evaluation(&self) -> u8 {
    if self.rank != 0 || self.table.me().score < 38000 {
      0
    } else if self.diff(1) >= 24100 {
      2
    } else {
      u8::from(self.diff(1) >= self.comfortable())
    }
  }
  pub fn danger_modifier(&self) -> i8 {
    let late = self.table.round_index >= self.table.rules.last_round.saturating_sub(1);
    match (self.evaluation(), late) {
      (2, true) => -3,
      (2, false) | (1, true) => -2,
      _ => 0,
    }
  }
  pub fn needed(&self) -> i32 {
    if !self.final_round() || self.rank != 3 {
      return 0;
    }
    self.diff(2)
      + if self.table.me().initial_seat > self.table.players[self.order[2]].initial_seat {
        100
      } else {
        0
      }
  }
  pub fn needed_with_west(&self) -> i32 {
    let needed = self.needed();
    if needed == 0 {
      return 0;
    }
    let over = self
      .table
      .players
      .iter()
      .filter(|p| p.score >= 30000)
      .count();
    if over == 0 {
      1000
    } else if over == 1 {
      needed.min(self.table.players[self.order[0]].score - 30000)
    } else {
      needed
    }
  }
  /// Some(true) forces riichi; Some(false) forces damaten; None uses wait-quality policy.
  pub fn riichi(&self, yaku: bool, waits: u16, riichi_cost: i32, dama: i32) -> Option<bool> {
    if !self.final_round() {
      return None;
    }
    if self.rank == 0
      && (yaku
        || self.evaluation() >= 2
        || (self.evaluation() >= 1 && (waits < 6 || self.table.step() > 11)))
    {
      return Some(false);
    }
    if self.rank == 1
      && dama < self.diff(0)
      && self.diff(0) <= riichi_cost * 2
      && self.diff(3) >= 18100
    {
      return Some(true);
    }
    if (self.rank == 1 || self.rank == 2) && yaku {
      let multiplier = if self.rank == 1 && self.diff(3) > 1000 {
        4
      } else {
        2
      };
      if self.diff(self.rank - 1) > riichi_cost * multiplier && self.diff(self.rank + 1) <= 1000 {
        return Some(false);
      }
    }
    if self.rank == 3 && dama < self.diff(2) {
      return Some(true);
    }
    None
  }
  pub fn take_ron(&self, from: u8, cost: i32) -> bool {
    if self.table.me().riichi || self.table.dealer() || self.needed() == 0 {
      return true;
    }
    let direct = cost + i32::from(self.table.honba) * 300;
    let pot = i32::from(self.table.riichi_sticks) * 1000;
    if self.table.round_index < self.table.rules.last_round + 4 {
      let over = self
        .table
        .players
        .iter()
        .filter(|p| p.score >= 30000)
        .count();
      if over == 0
        || (over == 1
          && from as usize == self.order[0]
          && self.table.players[self.order[0]].score < 30000 + direct)
      {
        return true;
      }
    }
    let covered = direct * if from as usize == self.order[2] { 2 } else { 1 } + pot;
    covered >= self.needed()
  }
  pub fn must_push(&self, threats: &[usize], shanten: i8, cost: i32) -> bool {
    if !self.final_round() || threats.is_empty() {
      return false;
    }
    if self.rank == 3 {
      return true;
    }
    if shanten > 1 || threats.len() > 1 {
      return false;
    }
    let threat = threats[0];
    let bonus = i32::from(self.table.riichi_sticks) * 1000 + i32::from(self.table.honba) * 300;
    match self.rank {
      2 => {
        threat == self.order[3]
          && threat != self.table.dealer as usize
          && if shanten == 0 && self.table.step() < 10 {
            self.diff(3) < self.comfortable()
          } else {
            self.diff(3) < 4000
          }
      }
      1 => {
        if threat == self.order[3]
          && self.diff(3) < 18100 + bonus + i32::from(self.table.honba) * 300
        {
          return false;
        }
        self.diff(2) >= self.comfortable() && self.diff(0) <= cost + bonus
      }
      0 => {
        threat == self.order[1]
          && self.diff(2) >= self.comfortable()
          && if shanten == 0 && self.table.step() < 10 {
            self.diff(1) < self.comfortable()
          } else {
            self.diff(1) <= 4000
          }
      }
      _ => false,
    }
  }
}
