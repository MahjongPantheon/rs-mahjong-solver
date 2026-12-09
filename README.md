# rs-mahjong-solver

Rust riichi mahjong decision library, with Node.js CommonJS/ESM and bundler WebAssembly packages.
The caller supplies a player-visible table snapshot and its legal action alternatives;
`decide` returns one of those actions. There is no connection, service process, random
generator, persistent cache, Python interpreter, or hidden opponent hand in the decision API.

The public API uses common riichi mahjong terms and is independent of any game server.
Each integration owns conversion between its engine's snapshots, requests and reactions
and the library's `Request`/`Decision` schema. Engine-specific adapters and interfaces
belong in the consuming application.

The policy is being ported from MahjongRepository/tenhou-python-bot's default configuration
at commit `112b08faab08ee862813de06cb5acc5db1c4feb0`. Hand scoring and the combined shanten
calculation reuse [MahjongPantheon/riichi-rust](https://github.com/MahjongPantheon/riichi-rust),
pinned in Cargo.toml. The original bot's Python calculation package is used only when
regenerating development oracle fixtures. It is absent from runtime/build dependencies.

## Build and test

```sh
rustup toolchain install 1.100.0 --profile minimal --component rustfmt --component clippy --target wasm32-unknown-unknown
cargo install wasm-pack --version 0.15.1 --locked
cargo test --locked --all-targets
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo fmt --check
./build.sh                 # release/node and release/bundler
node --test tests/*.test.mjs
```

`./build.sh node` and `./build.sh bundler` build individual targets. Node 20+ is required
for the build scripts and Node package. The generated directories are installable npm
packages (`npm install /path/to/rs-mahjong-bot/release/node`). Build outputs are ignored;
Cargo.lock and the pinned toolchain make source builds reproducible. Nothing is published
by the build script. No npm dependencies are needed for packaging or wrapper tests.

## Node.js

```js
import { readFile } from 'node:fs/promises';
import { decide } from './release/node/index.mjs';
// CommonJS: const { decide } = require('./release/node/index.cjs');

const request = JSON.parse(await readFile('./examples/request.json', 'utf8'));
const result = decide(request); // synchronous; throws Error for invalid snapshots
console.log(result.action);    // one of request.legalActions
request.context = result.context; // retain per bot; use with its next table snapshot
```

Node and bundler packages export `decide` and `decideJson`. Supply an authoritative
snapshot **after** the draw or accepted meld and before answering the engine's request.
Translate `result.action` into the engine's reaction format and submit it through the
normal request window. The engine remains responsible for win/kan/call legality.
`candidates` contains
shanten, live uke-ire, second-level evaluation, value, danger and danger borders for
diagnostics; the first candidate is the selected discard when the action is a discard.
`averageSecondLevelWaits` and `averageSecondLevelCost` expose the one-shanten
forecasts used by defense. `secondUkeire` and `secondCost` may be fractional because
open-hand atodzuke branches receive half weight (both fields are `f64` in Rust).
Forecast fields are zero for candidates outside the policy's evaluated efficiency bounds.

See [js/index.d.ts](js/index.d.ts) for the complete public schema and
[examples/request.json](examples/request.json) for a standalone request.

## Rust

```rust
let result = rs_mahjong_bot::decide(&request)?; // Request -> Result<Decision, BotError>
let json = rs_mahjong_bot::decide_json(input)?;
```

`cargo run --release --example decide` accepts one JSON request per stdin line.
The native library does not depend on wasm-bindgen unless the `wasm` feature is enabled.

## Input conventions

- Hand, meld and discard tiles are physical IDs `0..135`; concealed `hand` excludes melds.
- Dora indicators and `safeTileTypes` are **zero-based types** `0..33`.
- Optional `doraIndicatorTiles` supplies the corresponding physical indicators in
  the same order, allowing exact visible red-dora accounting. Types remain required.
- `players` is a fixed four-seat array, indexed by `seat`, not a player-ID map.
- `dealer` is a fixed seat index. `roundIndex=0` is East 1, `7` is South 4.
- Tile types `0..8`, `9..17`, `18..26` are characters, circles and bamboo; `27..30`
  are East/South/West/North, and `31..33` are white/green/red dragons. Each type has
  four physical copies: `type * 4` through `type * 4 + 3`.
- Red fives default to physical IDs `16,52,88`. Set `table.rules.redFives` explicitly
  when the engine uses different red copies, or `[]` when red fives are disabled.
  Convert dora values to the actual preceding indicator types before constructing
  `doraIndicators`; it contains indicators, not the tiles that receive the bonus.
- Public observations count each physical tile once, even if a called tile remains in
  river history. Indicators are also subtracted from live uke-ire by tile type.
- A discard decision requires `14 - 3*melds` concealed tiles; reactions require
  `13 - 3*melds`. The engine provides all permitted physical choices, including red variants.
- `Meld.from` and `offeredBy` are fixed seat indexes, not external player IDs.
- `offeredTile` stays outside the concealed hand when evaluating a reaction.

## Per-player policy options

`table.policy` accepts `defenceEnabled` (default true), `tenpaiDangerAdjustment`,
`oneShantenDangerAdjustment`, and `twoShantenDangerAdjustment` (integers -12..12,
default zero). These port Python's `FEATURE_DEFENCE_ENABLED` and the three
`TUNE_DANGER_BORDER_*` settings. Each positive step allows a higher danger border;
negative steps fold earlier. `lookahead: 1` skips second-draw forecasting for a faster
policy; the default `2` preserves the reference policy. The caller owns response
delays and policy options separately for each player.

The original bot retains its opening strategy, planned post-call discard and last hand
assessment. Pass `result.context` back in the next request and reset it at every deal.
Context is optional, serializable and specific to one player. Its `handState` contains
`shanten`, zero-based `waits` and live `ukeire` from the last discard evaluation. Those
saved metrics affect kan thresholds and own-turn strategy activation even after other
players reveal more tiles. Without context, the library reconstructs from the current
snapshot, which can differ from the reference's historical assessment.
All computation caches are local to one call; identical requests give identical results.

For faithful defense, populate `table.players` with chronological public discards
(`turn`, `tsumogiri`, `riichi`), riichi announcement turns, ippatsu and known safe tile
types. Include temporary furiten safety in `safeTileTypes`. Incomplete public history
reduces the information available for post-riichi safety and discard-pattern analysis.
Supply `table.doraIndicatorTiles` when physical indicators are available; type-only
values cannot reveal whether an indicator is a red five. Each integration is responsible
for collecting this public history without exposing concealed opponent tiles.

## Policy and fidelity

The port includes regular/seven-pairs structure selection, two-step uke-ire and dora
retention; wait-value and riichi/damaten decisions; tanyao, yakuhai, honitsu, chinitsu,
formal and common open-tenpai strategies; closed/open/added kan evaluation; public
riichi/open-hand threat detection, genbutsu, suji, kabe, possible wait shapes,
matagi/aidayonken patterns, push/fold borders, and final-round placement rules.

Exact move-for-move parity across the full upstream test suite is **not established**.
See [docs/parity.md](docs/parity.md) for the tested corpus and remaining differences.
The current oracle checks 1,168 exact discard decisions, 245 kan declaration decisions,
536 exact call decisions with 341 follow-up discards, 786 strategy/suit activations,
3,119 danger estimates, 6,238 threat-cost estimates, 828 detailed one-shanten forecasts,
360 tenpai candidate assessments, 432 visibility-focused riichi flags and
96 controlled-metric ranking cases. Tanki priorities cover value, furiten, live waits,
suji/kabe and decomposition order. Calls cover same-shanten strategy improvements,
yakuhai/atodzuke viability, kuikae, defense, placement and opening-plan selection.
Wider-hand selection covers staged efficiency filters, dora retention and isolation;
open tanyao distinguishes live from exhausted no-yaku waits. Riichi checks use
the reference's hypothetical-discard visibility for live waits and kabe. Further policy
validation covers combinations beyond these snapshots. Calculation-library differences, full-history
ingestion, replay, Tenhou networking and logging/statistics services are outside scope.
This is not a playing-strength benchmark.

The reference's default abort on offered kyuushu kyuuhai is retained; kokushi is not an
offensive target. Riichi-rust's combined shanten includes kokushi/seven pairs; the port
disambiguates the regular-hand minimum when either special form ties or beats it,
checks ambiguous triplet/sequence winning forms, then applies the reference's explicit
seven-pairs selection rule.
