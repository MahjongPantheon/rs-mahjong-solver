# Reference policy and validation

Reference: MahjongRepository/tenhou-python-bot commit
`112b08faab08ee862813de06cb5acc5db1c4feb0`, default BotDefaultConfig.
Runtime calculations reuse the pinned MahjongPantheon/riichi-rust dependency.

## Differential coverage

| Corpus | Cases | Matching policy checks |
| --- | ---: | ---: |
| Closed offense (`tests/reference.json`) | 40 | 40 |
| Riichi defense and placement | 128 | 128 |
| Open-hand defense and placement | 128 | 128 |
| One-shanten offense, defense and opening plans | 192 | 192 |
| Tenpai, tanki and decomposition choices | 196 | 196 |
| Closed, open, added and riichi kans | 245 | 245 |
| Chi/pon calls, opening strategies and post-call plans | 272 | 272 |
| Two-or-more-shanten offense, defense and retained plans | 256 | 256 |
| Strategy activation on upstream unit-test shapes | 786 | 786 |
| Own-turn tanyao, yakuhai and chinitsu discards | 12 | 12 |
| Adapted upstream chi/pon test opportunities | 264 | 264 |
| Riichi hypothetical-discard visibility and wall controls | 216 | 216 |
| Total | 2,735 | 2,735 |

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

The tenpai corpus (`tests/tenpai-reference.json`, seed 20261124) covers six-pair,
regular and open hands, plus fixed ambiguous triplet/sequence and suji/kabe shapes.
Four public-history variants exercise furiten, exhausted waits, strong walls, dora,
game stages and riichi threats. It improved from **169/196 to 196/196** exact discard,
riichi, shanten and live-uke-ire matches. Native tests also verify **360 candidate
assessments**, including 321 tanki categories, hypothetical hand values, furiten,
riichi flags and lexicographically first decompositions for single-type waits.
WASM tests compare the decisions and candidate values/flags.

The kan corpus (`tests/kan-reference.json`, seed 20261125) checks **245 declare/decline
results**, including the exact physical meld for all 128 accepted declarations. A
declined kan's subsequent discard is not part of this oracle. It includes upstream
regression shapes, structured random hands, riichi threats, the final tile, and public
discards since the preceding hand assessment. Retaining that assessment in caller-owned
`context.handState` resolves **10 historical-metric differences**. Three upstream
assertions on otherwise allocated snapshots are recorded in `oracleErrors`; they
provide no decision oracle and are excluded from the 245 comparisons.

The call corpus (`tests/call-reference.json`, seed 20261126) checks **272 exact
chi/pon/pass decisions**, physical meld copies, selected strategy/suit, planned
discard, shanten and uke-ire. It combines adapted upstream regression shapes and
48 structured hands at four game stages, with closed and retained open plans,
riichi threats, dora, dealers and South 4 placement. Generation requires physically
legal chi/pon alternatives; it does not filter cases by agreement with the Rust port.
The first 244 cases exposed 47 differences. After porting and expanding the corpus,
all 272 decisions match. Tests additionally execute **174 post-call snapshots** with
the returned context and verify the exact legal discard and consumption of its plan.
WASM tests also verify seat rotation and independence from legal-alternative order.

The wider-shanten corpus (`tests/wide-reference.json`, seed 20261127) checks
**256 discards** across 64 closed and retained-plan shapes at four game stages.
It covers two through five shanten, duplicate tiles, dora, one/two riichi threats
and South 4 placement. All 2,728 first-level candidate metrics and valuations
already agreed when the initial comparison matched 255/256 decisions. The remaining
case exposed the missing preference for an isolated tile at four-or-more shanten;
all 256 decisions now match. `tests/ranking-reference.json` adds **96 controlled-metric
component cases** generated through the upstream selection helpers. They exercise
20%/25% filter boundaries, fractional second-level uke-ire, dora retention, isolation
and tie order without coupling policy checks to either calculation library.

The strategy corpus (`tests/strategy-reference.json`, seed 20261128) extracts
**131 distinct shapes from upstream strategy unit tests** and checks activation
at six game stages, for **786 strategy/suit comparisons**. Saved pre-draw metrics
isolate policy activation from differences in calculation libraries. These cases
already matched before this pass; their requests offer only pass and do not claim
to check full discard or call decisions. `tests/discard-strategy-reference.json`
adds **12 own-turn decisions** covering live versus exhausted no-yaku tanyao waits,
retaining the only yakuhai pair, and discarding an unsuitable chinitsu pair.

The adapted upstream call corpus (`tests/upstream-call-reference.json`, seed
20261130) captures **73 distinct opportunities while running the upstream strategy
and kan tests** (94 passed, three skipped), then rebuilds them with fresh physical
copies and four public-table allocations. It retains fixed melds, the offered
source, indicators, open plans and rule settings. One shape exceeds four copies
of a tile, and six have no legal chi/pon; neither provides a legal call oracle.
The resulting **264 exact call decisions** all matched before this pass, including
**167 additional post-call discards**. This checks decisions beyond the earlier
activation-only corpus without importing upstream test history into the library.
Each fixture records its originating test and line.

The riichi visibility corpus (`tests/riichi-visibility-reference.json`) checks
**216 whole decisions and 432 tenpai-candidate riichi flags** across all three
suits, dealer/non-dealer hands and three game stages. It compares walls completed
only by the proposed discard against partial walls and walls already fully public.
It improved from **180/216 to 216/216** matching decisions after reproducing the
reference's hypothetical-discard visibility: riichi wait counts and kabe remove
that tile from concealed visibility before it enters the public revealed counter.
Candidate efficiency and tanki ranking use their own earlier snapshot. This is a
policy simulation detail; it does not change either calculation library or the
caller's public table.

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
python scripts/generate_tenpai_reference.py ../tenhou-python-bot tests/tenpai-reference.json
python scripts/generate_kan_reference.py ../tenhou-python-bot tests/kan-reference.json
python scripts/generate_call_reference.py ../tenhou-python-bot tests/call-reference.json
python scripts/generate_wide_reference.py ../tenhou-python-bot tests/wide-reference.json
python scripts/generate_strategy_reference.py ../tenhou-python-bot tests/strategy-reference.json
python scripts/generate_discard_strategy_reference.py ../tenhou-python-bot tests/discard-strategy-reference.json
python scripts/generate_ranking_reference.py ../tenhou-python-bot tests/ranking-reference.json tests/wide-reference.json
python scripts/generate_upstream_call_reference.py ../tenhou-python-bot tests/upstream-call-reference.json
python scripts/generate_riichi_visibility_reference.py ../tenhou-python-bot tests/riichi-visibility-reference.json
./build.sh
node scripts/compare_reference.mjs
```

The comparator reports every whole-decision mismatch and a danger-match count,
plus candidate riichi flags where provided, then exits unsuccessfully if any differ.
The adapted-call generator also requires pytest to run its upstream source tests.
Defense fixtures keep one case per line to bound generated diffs. Python and its dependencies are development-only and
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

## Wider-shanten selection and strategy filtering

- Apply danger and strategy filters before the first efficiency filter. Calculate
  one-shanten forecasts before danger annotation only when threats require them;
  calculate other forecasts on the remaining eligible candidates.
- For two/three shanten, filter first-level uke-ire, then second-level uke-ire,
  and repeat the percentage filter within non-dora candidates. Prefer isolation
  on equal forecasts; use the simpler efficiency/value key when danger intervenes.
- For four-or-more shanten, filter uke-ire, protect dora, then prefer isolated tiles.
  High-shanten selection does not introduce an extra furiten tie break.
- Force safe unsuitable strategy discards before checking whether the remaining
  choices increase shanten. Open tanyao prefers waits that all retain its yaku,
  allowing unsuitable waits only when those tiles are exhausted; if no such route
  exists, preserve the reference's fallback.

## Tenpai and kan behavior ported

- Tanki ranking first compares hand value, removes zero-value options, prefers
  non-furiten waits, then applies the reference's honor, terminal and suji/kabe
  priorities for equal or one-tile-different uke-ire. Dead waits keep their hand
  value for this comparison, matching upstream's ordering.
- All-zero expected values fall back to the safest discard without introducing
  a furiten tie break. Exhausted honors retain their forced-discard behavior when
  an opening strategy is active, including for closed hands.
- Decomposition groups and alternatives are ordered lexicographically, including
  fixed melds. Riichi follows the first applicable pair/sequence branch; tanki
  classification detects a matching pair anywhere in that first decomposition.
- Riichi uses the reference's hypothetical-discard visibility for live wait counts
  and strong-kabe checks; tanki ranking keeps its earlier visibility snapshot.
- A narrow regular-agari check corrects a riichi-rust shanten result that misses
  an overlapping triplet/sequence winning form. Scoring still uses riichi-rust.
- Closed/open/added kan efficiency checks use current visibility, while open/added
  kan thresholds and riichi-kan comparisons use saved metrics where upstream does.
  The returned context stores each selected discard assessment, including post-call
  plans, and remains serializable and isolated per caller.

## Call and opening-strategy behavior ported

- Evaluate each prospective open hand before checking kuikae and unsuitable-tile
  requirements. Order calls by shanten, uke-ire and discard valuation, then validate
  the best call, matching the reference's selection stages and physical-copy ties.
- Allow same-shanten calls when the strategy forces an unsuitable discard, a
  honitsu honor pon or a required yakuhai pair. Closed tanyao still requires at
  least 30% uke-ire improvement when shanten stays unchanged.
- Enforce strategy shanten limits, yakuhai atodzuke prerequisites, live yaku routes,
  threat restrictions and comeback value for tenpai/one-shanten/weaker hands.
  Yakuhai discard filtering applies across shanten levels and declines simulated
  calls that would have to fold after preserving the yaku.
- Honitsu shape checks include the offered tile; chinitsu shape checks use the
  existing hand. Common open-tenpai activation requires the offered tile to bring
  the hand to regular tenpai, and applies its value thresholds only when opening.
- Match two upstream simulation quirks locally: newly melded concealed copies leave
  closed-hand visibility before entering the public revealed counter; the
  acceptable-path helper has no success return, declining ordinary non-tenpai calls
  under threat. Neither behavior changes the caller's actual table snapshot.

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

- Further call and opening-strategy combinations beyond the adapted upstream
  opportunities, including interactions with additional public threat patterns.
- Broader kan and ambiguous-decomposition combinations beyond these synthetic cases,
  including upstream cases that assert rather than return a decision.
- Wider shanten/strategy combinations beyond the checked-in synthetic corpora.

Caller-owned context retains the reference's selected opening strategy, intended
post-call discard and previous hand assessment (`handState`: shanten, waits and uke-ire).
A snapshot does not encode those past decisions or their visibility, so omitting
context reconstructs from current information. Existing river and known-safe-type
fields, including temporary furiten safety, determine the available defensive information.
Optional physical `doraIndicatorTiles` distinguish a visible red indicator from
another copy; type-only indicators cannot convey that distinction.

The engine supplies legal alternatives. Full-history ingestion, replay support,
Tenhou networking, logging/statistics services, and differences between the
riichi-rust and MahjongRepository/mahjong calculation libraries are outside the
requested scope. They are not remaining policy-port work.
