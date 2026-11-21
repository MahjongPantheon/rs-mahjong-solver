# rs-mahjong-bot

Rust riichi mahjong decision library, with Node.js CommonJS/ESM and bundler WebAssembly packages.
The engine supplies a player-visible table snapshot and its legal action alternatives;
`decide` returns one of those actions. There is no connection, service process, random
generator, persistent cache, Python interpreter, or hidden opponent hand in the decision API.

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
import { decide, fromNjord, toNjordReaction } from './release/node/index.mjs';
// CommonJS: const { decide } = require('./release/node/index.cjs');

const request = fromNjord(snapshot, pendingRequest, playerId, { context });
const result = decide(request); // synchronous; throws Error for invalid snapshots
context = result.context;      // caller owns this, separately for each bot and each round
const reaction = toNjordReaction(result, playerId, snapshot.players);
```

The adapter is an integration example, not a change to Njord. Use an authoritative
snapshot **after** the draw or accepted meld and before answering its request. Validate
and send the returned reaction through the normal engine request window. Do not replace
the engine's win/kan/call legality checks with the bot's policy. `candidates` contains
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
- Red fives default to Tenhou's physical IDs `16,52,88`. The Njord adapter explicitly
  supplies Pantheon's IDs `19,55,91`. Njord's `indicators` field actually contains
  one-based **dora values** (`getIndicators()` already advances the indicator); the
  adapter reverses that cycle to recover the zero-based public indicator types.
- Public observations count each physical tile once, even if a called tile remains in
  river history. Indicators are also subtracted from live uke-ire by tile type.
- A discard decision requires `14 - 3*melds` concealed tiles; reactions require
  `13 - 3*melds`. The engine provides all permitted physical choices, including red variants.

The original bot retains its opening strategy, planned post-call discard and last hand
assessment. Pass `result.context` back in the next request and reset it at every deal.
Context is optional, serializable and specific to one player. Its `handState` contains
`shanten`, zero-based `waits` and live `ukeire` from the last discard evaluation. Those
saved metrics affect kan thresholds and own-turn strategy activation even after other
players reveal more tiles. Without context, the library reconstructs from the current
snapshot, which can differ from the reference's historical assessment.
All computation caches are local to one call; identical requests give identical results.

For faithful defense, supply chronological public discards (`turn`, `tsumogiri`, `riichi`),
riichi announcement turns, ippatsu and known safe tile types. Njord's current snapshot
does not include all of that history. The adapter accepts `options.publicPlayers` to
enrich it from public engine events; it never infers missing opponents' hands. Without
that enrichment, post-riichi safety and discard-pattern analysis have less information.
Include temporary furiten safety in `safeTileTypes`. The adapter also accepts
`options.doraIndicatorTiles` when physical indicators are available; type-only values
cannot reveal whether an indicator is a red five.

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
