# Reference policy and validation

Reference: MahjongRepository/tenhou-python-bot commit
`112b08faab08ee862813de06cb5acc5db1c4feb0`, default BotDefaultConfig.
Runtime calculations reuse the pinned MahjongPantheon/riichi-rust dependency.

## Differential coverage

| Corpus | Cases | Matching discard type, riichi, shanten and live uke-ire |
| --- | ---: | ---: |
| Closed offense (`tests/reference.json`) | 40 | 40 |
| Riichi defense and placement | 128 | 128 |
| Open-hand defense and placement | 128 | 128 |
| One-shanten offense, defense and opening plans | 192 | 192 |
| Total | 488 | 488 |

The 256 defense cases in `tests/defence-reference.json` also verify **3,119 exact
per-opponent tile-danger estimates**, **6,238 assumed hand-cost estimates** (with
and without ryanmen), and threat classification for every snapshot. Rust tests
check those components directly; Node tests run every decision and danger estimate
through the compiled WASM. Both Node CommonJS/ESM and the bundler artifact are tested.
Seat-rotation tests check that decisions do not depend on the caller occupying seat 0.

The one-shanten corpus (`tests/shanten-reference.json`, seed 20261123) adds 128
closed-hand cases and 16 each retaining tanyao, yakuhai, honitsu and chinitsu plans.
Structured hands are accepted by the reference's shanten calculation, independently
of the Rust policy. Each hand is tested at steps 2, 6, 12 and 16 with distinct public
tile allocations, dora and alternating riichi threats. Native tests compare all
**828 one-shanten candidate forecasts**: waits, shanten, live uke-ire, second-level
uke-ire, second-level value, average future wait count and average future value.
WASM tests compare every decision and all evaluated candidate forecasts, including
fractional atodzuke penalties. This corpus improved from 162/192 to 192/192 matching
decisions during the one-shanten port.

The first defense comparison matched 122/128 decisions and 1,696/2,026 danger
estimates. The defense port now matches all of those cases, plus the open-hand cases.

The offense corpus uses eight fixed shapes and 32 deterministic random hands (seed
20261121). The defense corpus (seed 20261122) uses distinct physical tile allocations,
four game stages, one or two riichi threats, open meld patterns, mixed/flush-like
rivers, dealers, South 4 score differences, honba and riichi sticks. These are
synthetic public snapshots, not full game replays or a playing-strength benchmark.
The cases are generated without selecting only decisions the Rust port already matches.

Regenerate intentionally with the reference's pinned `mahjong==1.2.0.dev7`:

```sh
python scripts/generate_reference.py ../tenhou-python-bot tests/reference.json
python scripts/generate_defence_reference.py ../tenhou-python-bot tests/defence-reference.json
python scripts/generate_shanten_reference.py ../tenhou-python-bot tests/shanten-reference.json
./build.sh
node scripts/compare_reference.mjs
```

The comparator reports every whole-decision mismatch and a danger-match count,
then exits unsuccessfully if any differ. Defense fixtures keep one case per line
to bound generated diffs. Python and its dependencies are development-only and
are not required by builds, tests using checked-in fixtures, or runtime calls.

## Defense behavior ported

- Full strong/weak kabe matrix, river-based suji and declaration traps, possible
  wait forms, matagi/aidayonken, early-discard bonuses and unverified-suji counts.
- Separate yakuhai, tanyao, toitoi, honitsu, chinitsu and atodzuke inference,
  including yaku absorption, tile safety, bonus danger and tenpai probability.
- Live red-dora visibility, threat cost scales, cost-weighted folding and its
  multi-threat multiplier; safe opponents contribute zero cost to fold weighting.
- Tenpai ordering by value, furiten and danger; dora retention within efficiency
  bounds; placement overrides limited to the reference's supported shanten levels.
- Late-round and very-late-round border adjustments use mutually exclusive stages;
  safe tiles bypass adjustments and late-stage IGNORE behavior follows upstream.

## One-shanten behavior ported

- Future tenpai values retain the current branch's riichi flag; hypothetical
  one-shanten branches use damaten, rather than automatically adding riichi.
- Virtual discards contribute to furiten. Virtual draws use the reference's copy
  selection and hand ordering, with visibility counted separately from physical IDs.
- Open plans skip unsuitable improving tiles, halve atodzuke waits/values, and
  preserve the reference's tie order. Half-wait totals remain fractional.
- Danger borders use the arithmetic mean of future branch values and the rounded
  average future wait count, rather than dividing total value by initial uke-ire.
- Discard selection applies the two efficiency filters, protects the only yakuhai
  pair/pon, and follows the reference's early/middle/late safe-tile timing.
- Opening-plan activation reconstructs the pre-draw hand's shanten before evaluating
  the new draw, matching the reference's saved-shanten ordering in these cases.

Several surprising upstream behaviors are deliberately retained: dora-connector
danger uses neighbors of the **indicator**; its ordered-list/set comparison only
recognizes the first two aidayonken patterns; honitsu inference compares suit
dictionaries including their counts. The oracle locks in these behaviors instead
of silently changing the default policy while claiming parity.
The second-level closed-hand cost tie-break also runs before its emulated discard
upstream; its calculator rejects that 15-tile hand, so the tie keeps iteration order.
Restoring a scored virtual discard appends it to the hand, affecting later ties;
the port preserves that order locally without retaining state between requests.

## Remaining parity work

Passing this corpus does **not** establish full move-for-move or playing-strength
parity. In particular, further differential coverage and porting are needed for:

- Fine tanki wait tie breaks and ambiguous winning-hand decomposition ordering.
- Calls, kans, post-call plans and opening-strategy transitions across the full
  upstream unit suite and realistic replay histories, including transitions that
  depend on the reference's previously saved uke-ire rather than current visibility.
- Wider shanten/strategy combinations beyond the checked-in synthetic corpora.
- Scoring differences between riichi-rust and MahjongRepository/mahjong that can
  affect close riichi/placement decisions.

Caller-owned context retains the reference's selected opening strategy and intended
post-call discard. A snapshot does not encode those past intentions, so omitting
context recomputes them. Supply chronological public history and known safe types,
including temporary furiten safety, for the same defensive information as upstream.
Optional physical `doraIndicatorTiles` distinguish a visible red indicator from
another copy; type-only indicators cannot convey that distinction.

The engine supplies legal alternatives. This library does not port Tenhou networking,
game services, logging/statistics services or the replay client.
