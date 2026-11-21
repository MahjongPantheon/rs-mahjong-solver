import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import * as esm from '../release/node/index.mjs';

const require = createRequire(import.meta.url);
const cjs = require('../release/node');
const corpus = JSON.parse(await readFile(new URL('./reference.json', import.meta.url), 'utf8'));
const defenceCorpus = JSON.parse(await readFile(new URL('./defence-reference.json', import.meta.url), 'utf8'));
const shantenCorpus = JSON.parse(await readFile(new URL('./shanten-reference.json', import.meta.url), 'utf8'));
const request = () => structuredClone(corpus.fixtures[0].request);

test('CommonJS, ESM, and JSON APIs execute the real WASM binary identically', () => {
  const input = request();
  const before = structuredClone(input);
  const expected = esm.decide(input);
  assert.deepEqual(cjs.decide(input), expected);
  assert.deepEqual(JSON.parse(esm.decideJson(JSON.stringify(input))), expected);
  assert.deepEqual(input, before);
  assert.ok(input.legalActions.some((a) => JSON.stringify(a) === JSON.stringify(expected.action)));
});

test('reference corpus: exact discard type, riichi, shanten, and uke-ire', () => {
  for (const fixture of corpus.fixtures) {
    const result = esm.decide(fixture.request);
    assert.equal(result.action.type, 'discard', fixture.name);
    assert.equal(Math.floor(result.action.tile / 4), fixture.expected.tileType, fixture.name);
    assert.equal(result.action.riichi, fixture.expected.riichi, fixture.name);
    assert.equal(result.candidates[0].shanten, fixture.expected.shanten, fixture.name);
    assert.equal(result.candidates[0].ukeire, fixture.expected.ukeire, fixture.name);
  }
});

test('alternating players and repeated calls do not share context or caches', () => {
  const first = esm.decide(request());
  for (const fixture of corpus.fixtures.slice(0, 5)) esm.decide(fixture.request);
  assert.deepEqual(esm.decide(request()), first);
});

test('defense corpus: 256 reference decisions and all per-opponent danger estimates', () => {
  let dangerChecks = 0;
  for (const fixture of defenceCorpus.fixtures) {
    const result = esm.decide(fixture.request);
    assert.equal(result.action.type, 'discard', fixture.name);
    assert.equal(Math.floor(result.action.tile / 4), fixture.expected.tileType, fixture.name);
    assert.equal(result.action.riichi, fixture.expected.riichi, fixture.name);
    assert.equal(result.candidates[0].shanten, fixture.expected.shanten, fixture.name);
    assert.equal(result.candidates[0].ukeire, fixture.expected.ukeire, fixture.name);
    for (const expected of fixture.expected.candidates) {
      const candidate = result.candidates.find((c) => Math.floor(c.tile/4) === Math.floor(expected.tile/4));
      assert.ok(candidate, `${fixture.name}: missing tile type ${Math.floor(expected.tile/4)}`);
      for (const seat of fixture.expected.threats) {
        assert.equal(candidate.danger[seat], expected.danger[seat], `${fixture.name}: tile ${expected.tile}, seat ${seat}`);
        dangerChecks++;
      }
    }
  }
  assert.equal(dangerChecks, 3119);
});

test('seat rotation preserves decisions against riichi and open-hand threats', () => {
  for (const index of [0, 13, 131, 235]) {
    const original = defenceCorpus.fixtures[index].request;
    const expected = esm.decide(original).action;
    for (const rotation of [1, 2, 3]) {
      const rotated = structuredClone(original);
      rotated.table.seat = rotation;
      rotated.table.dealer = (original.table.dealer + rotation) % 4;
      rotated.table.players = Array.from({length:4}, (_, seat) => structuredClone(original.table.players[(seat + 4 - rotation) % 4]));
      for (const player of rotated.table.players) for (const meld of player.melds ?? []) {
        if (meld.from !== undefined) meld.from = (meld.from + rotation) % 4;
      }
      assert.deepEqual(esm.decide(rotated).action, expected, `fixture ${index}, rotation ${rotation}`);
    }
  }
});

test('one-shanten corpus: 192 decisions and selected candidate forecasts match Python', () => {
  let forecasts = 0;
  let fractional = 0;
  for (const fixture of shantenCorpus.fixtures) {
    const result = esm.decide(fixture.request);
    assert.equal(result.action.type, 'discard', fixture.name);
    assert.equal(Math.floor(result.action.tile/4), fixture.expected.tileType, fixture.name);
    assert.equal(result.action.riichi, fixture.expected.riichi, fixture.name);
    assert.equal(result.candidates[0].shanten, fixture.expected.shanten, fixture.name);
    assert.equal(result.candidates[0].ukeire, fixture.expected.ukeire, fixture.name);
    for (const candidate of result.candidates) {
      // Diagnostic forecasts are evaluated within the policy's efficiency bounds.
      if (candidate.shanten !== 1 || candidate.secondUkeire === 0) continue;
      const expected = fixture.expected.secondLevel.find((c) => Math.floor(c.tile/4) === Math.floor(candidate.tile/4));
      assert.ok(expected, fixture.name);
      for (const field of ['secondUkeire', 'secondCost', 'averageSecondLevelWaits', 'averageSecondLevelCost']) {
        assert.equal(candidate[field], expected[field], `${fixture.name}: tile ${candidate.tile}, ${field}`);
      }
      forecasts++;
      if (!Number.isInteger(candidate.secondUkeire) || !Number.isInteger(candidate.secondCost)) fractional++;
    }
  }
  assert.ok(forecasts > 400);
  assert.ok(fractional > 0, 'atodzuke half-wait and half-value penalties survive the WASM boundary');
});

test('tenpai corpus: tanki priorities, furiten, dead waits and decomposition choices match Python', async () => {
  const corpus = JSON.parse(await readFile(new URL('./tenpai-reference.json', import.meta.url), 'utf8'));
  for (const fixture of corpus.fixtures) {
    const result = esm.decide(fixture.request);
    assert.equal(result.action.type, 'discard', fixture.name);
    assert.equal(Math.floor(result.action.tile / 4), fixture.expected.tileType, fixture.name);
    assert.equal(result.action.riichi, fixture.expected.riichi, fixture.name);
    assert.equal(result.candidates[0].shanten, fixture.expected.shanten, fixture.name);
    assert.equal(result.candidates[0].ukeire, fixture.expected.ukeire, fixture.name);
    for (const expected of fixture.expected.tenpai) {
      const c = result.candidates.find((c) => Math.floor(c.tile / 4) === Math.floor(expected.tile / 4));
      assert.equal(c.expectedValue, expected.expectedValue, `${fixture.name}: tile ${expected.tile} value`);
      assert.equal(c.withRiichi, expected.withRiichi, `${fixture.name}: tile ${expected.tile} riichi`);
      assert.equal(c.furiten, expected.furiten, `${fixture.name}: tile ${expected.tile} furiten`);
    }
  }
});

test('kan corpus: declarations honor saved hand metrics across intervening public discards', async () => {
  const corpus = JSON.parse(await readFile(new URL('./kan-reference.json', import.meta.url), 'utf8'));
  for (const fixture of corpus.fixtures) {
    const result = esm.decide(fixture.request);
    assert.equal(result.action.type === 'meld', fixture.expected.kan, fixture.name);
    if (fixture.expected.kan) assert.deepEqual(result.action, fixture.expected.action, fixture.name);
  }
  const historical = corpus.fixtures.find((f) => f.name === 'kan-riichi-good-3');
  const withoutMemory = structuredClone(historical.request);
  delete withoutMemory.context.handState;
  assert.equal(esm.decide(historical.request).action.type, 'discard');
  assert.equal(esm.decide(withoutMemory).action.type, 'meld');
});

test('hand metrics cross object/JSON APIs and the Njord adapter without hidden state', () => {
  const input = request();
  const result = esm.decide(input);
  const c = result.candidates[0];
  assert.deepEqual(result.context.handState, {shanten: c.shanten, waits: c.waits, ukeire: c.ukeire});
  const adapted = esm.fromNjord(snapshot(), {type:'egress_tileTaken',player:101,status:{takenTile:input.table.drawnTile}},
    101, {context: result.context});
  assert.deepEqual(adapted.context, result.context);
  assert.deepEqual(JSON.parse(esm.decideJson(JSON.stringify(adapted))), esm.decide(adapted));
  adapted.context.handState.waits = [34];
  assert.throws(() => esm.decide(adapted), /saved hand state/);
});

const callCorpus = JSON.parse(await readFile(new URL('./call-reference.json', import.meta.url), 'utf8'));
const upstreamCalls = JSON.parse(await readFile(new URL('./upstream-call-reference.json', import.meta.url), 'utf8'));

test('call corpora: exact chi/pon choices, opening strategies and 341 legal follow-up discards', () => {
  let postCalls = 0;
  for (const fixture of [...callCorpus.fixtures, ...upstreamCalls.fixtures]) {
    const result = esm.decide(fixture.request);
    const expected = fixture.expected;
    assert.deepEqual(result.action, expected.action, `${fixture.name}: action`);
    assert.equal(result.context.strategy, expected.strategy, `${fixture.name}: strategy`);
    assert.equal(result.context.suit, expected.suit, `${fixture.name}: suit`);
    assert.equal(result.context.plannedDiscard, expected.plannedDiscard, `${fixture.name}: plan`);
    if (result.candidates.length) {
      assert.equal(result.candidates[0].shanten, expected.shanten, `${fixture.name}: shanten`);
      assert.equal(result.candidates[0].ukeire, expected.ukeire, `${fixture.name}: ukeire`);
    }
    if (fixture.postCall) {
      const post = {...fixture.postCall, context:result.context};
      const postResult = esm.decide(post);
      assert.deepEqual(postResult.action, expected.postCallAction, `${fixture.name}: post-call action`);
      assert.ok(post.legalActions.some((a) => JSON.stringify(a) === JSON.stringify(postResult.action)), fixture.name);
      assert.equal(postResult.context.plannedDiscard, null, `${fixture.name}: consumes plan`);
      postCalls++;
    }
  }
  assert.equal(postCalls, 341);
});

test('call decisions preserve seat rotation and ignore the order of legal alternatives', () => {
  for (const name of ['call-tanyao-same-3', 'call-chinitsu-same-3', 'call-honitsu-honor-pair-3',
    'call-yakuhai-atodzuke-good-13', 'call-sanshoku-3', 'call-structured-11-8']) {
    const fixture = callCorpus.fixtures.find((f) => f.name === name);
    assert.ok(fixture, name);
    const original = fixture.request;
    const expected = esm.decide(original);
    const reversed = structuredClone(original);
    reversed.legalActions.reverse();
    assert.deepEqual(esm.decide(reversed), expected, `${name}: legal order`);
    for (const rotation of [1, 2, 3]) {
      const rotated = structuredClone(original);
      rotated.table.seat = rotation;
      rotated.table.dealer = (original.table.dealer + rotation) % 4;
      rotated.offeredBy = (original.offeredBy + rotation) % 4;
      rotated.table.players = Array.from({length:4}, (_, seat) => structuredClone(original.table.players[(seat + 4 - rotation) % 4]));
      for (const player of rotated.table.players) for (const meld of player.melds ?? []) {
        if (meld.from !== undefined) meld.from = (meld.from + rotation) % 4;
      }
      for (const action of rotated.legalActions) if (action.meld?.from !== undefined) {
        action.meld.from = (action.meld.from + rotation) % 4;
      }
      const action = structuredClone(expected.action);
      if (action.meld?.from !== undefined) action.meld.from = (action.meld.from + rotation) % 4;
      const result = esm.decide(rotated);
      assert.deepEqual(result.action, action, `${name}: rotation ${rotation}`);
      assert.equal(result.context.plannedDiscard, expected.context.plannedDiscard, name);
      assert.equal(result.context.strategy, expected.context.strategy, name);
    }
  }
});

test('wide-hand corpus: staged efficiency, isolated tiles, dora and forced strategies', async () => {
  const wide = JSON.parse(await readFile(new URL('./wide-reference.json', import.meta.url), 'utf8'));
  const strategies = JSON.parse(await readFile(new URL('./discard-strategy-reference.json', import.meta.url), 'utf8'));
  for (const fixture of [...wide.fixtures, ...strategies.fixtures]) {
    const result = esm.decide(fixture.request);
    const expected = fixture.expected;
    assert.equal(result.action.type, 'discard', fixture.name);
    assert.equal(Math.floor(result.action.tile / 4), expected.tileType, fixture.name);
    assert.equal(result.action.riichi, expected.riichi, fixture.name);
    assert.equal(result.candidates[0].shanten, expected.shanten, fixture.name);
    assert.equal(result.candidates[0].ukeire, expected.ukeire, fixture.name);
    assert.equal(result.context.strategy, expected.strategy, fixture.name);
    assert.equal(result.context.suit, expected.suit, fixture.name);
  }
});

test('strategy corpus: 131 upstream unit-test shapes across six game stages', async () => {
  const corpus = JSON.parse(await readFile(new URL('./strategy-reference.json', import.meta.url), 'utf8'));
  assert.equal(corpus.fixtures.length, 786);
  for (const fixture of corpus.fixtures) {
    const result = esm.decide(fixture.request);
    assert.deepEqual(result.action, {type:'pass'}, fixture.name);
    assert.equal(result.context.strategy, fixture.expected.strategy, `${fixture.name}: ${fixture.origin}`);
    assert.equal(result.context.suit, fixture.expected.suit, `${fixture.name}: ${fixture.origin}`);
  }
});

test('riichi corpus: hypothetical discard visibility, partial walls and existing walls', async () => {
  const corpus = JSON.parse(await readFile(new URL('./riichi-visibility-reference.json', import.meta.url), 'utf8'));
  let flags = 0;
  for (const fixture of corpus.fixtures) {
    const result = esm.decide(fixture.request);
    const expected = fixture.expected;
    assert.equal(result.action.type, 'discard', fixture.name);
    assert.equal(Math.floor(result.action.tile / 4), expected.tileType, fixture.name);
    assert.equal(result.action.riichi, expected.riichi, fixture.name);
    assert.equal(result.candidates[0].shanten, expected.shanten, fixture.name);
    assert.equal(result.candidates[0].ukeire, expected.ukeire, fixture.name);
    for (const c of fixture.riichiCandidates) {
      const candidate = result.candidates.find((x) => x.tile === c.tile);
      assert.equal(candidate?.withRiichi, c.withRiichi, `${fixture.name}: tile ${c.tile}`);
      flags++;
    }
  }
  assert.equal(flags, 432);
});

test('bundler package executes its own WASM artifact with the same decision', () => {
  const child = spawnSync(process.execPath, ['--experimental-wasm-modules', '--input-type=module', '-e', `
    import { decide } from './release/bundler/index.js';
    import fs from 'node:fs';
    const input = JSON.parse(fs.readFileSync(0,'utf8'));
    console.log(JSON.stringify(decide(input)));
  `], { cwd: fileURLToPath(new URL('..',import.meta.url)), input: JSON.stringify(request()), encoding: 'utf8' });
  assert.equal(child.status, 0, child.stderr);
  assert.deepEqual(JSON.parse(child.stdout), esm.decide(request()));
});

test('WASM boundary reports invalid state as Error and remains usable afterward', () => {
  assert.throws(() => esm.decide({}), Error);
  assert.throws(() => esm.decideJson('{broken'), Error);
  const invalid = request();
  invalid.table.hand[0] = 255;
  assert.throws(() => esm.decide(invalid), /physical tiles/);
  assert.doesNotThrow(() => esm.decide(request()));
});

function snapshot() {
  const r = request();
  const ids = [101, 205, 309, 413];
  return {
    players: ids, hand: [...r.table.hand], drawnTile: { player: 101, tile: r.table.drawnTile },
    currentRound: 0, honbaCount: 0, riichiCount: 0, tilesRemaining: 60,
    scores: Object.fromEntries(ids.map((id) => [id, 25000])),
    discards: {}, melds: {}, riichi: {}, indicators: r.table.doraIndicators.map((i) => (i < 27 ? Math.floor(i/9)*9+(i%9+1)%9 : i < 31 ? 27+(i-27+1)%4 : 31+(i-31+1)%3) + 1),
  };
}

test('Njord adapter maps physical IDs, value-only indicators, red fives and reactions', () => {
  const data = snapshot();
  const input = esm.fromNjord(data, { type: 'egress_tileTaken', player: 101, status: { takenTile: data.drawnTile.tile } }, 101);
  assert.deepEqual(input.table.rules.redFives, [19,55,91]);
  assert.deepEqual(input.table.doraIndicators, request().table.doraIndicators);
  const enriched = esm.fromNjord({ ...data, indicators: [6] },
    { type: 'egress_tileTaken', player: 101, status: { takenTile: data.drawnTile.tile } },
    101, { doraIndicatorTiles: [19] });
  assert.deepEqual(enriched.table.doraIndicatorTiles, [19]);
  assert.doesNotThrow(() => esm.decide(enriched));
  data.indicators = [1,10,19,28,32];
  assert.deepEqual(esm.fromNjord(data, { type: 'egress_tileTaken', player:101, status:{takenTile:data.drawnTile.tile} },101).table.doraIndicators,[8,17,26,30,33]);
  const result = esm.decide(input);
  assert.deepEqual(esm.toNjordReaction(result, 101, data.players), { type: 'discardTile', player: 101, tile: result.action.tile, riichi: result.action.riichi });
  assert.throws(() => esm.fromNjord(data, { type: 'egress_tileTaken', player: 205 }, 101), /not addressed/);
});

test('Njord adapter preserves explicit chi/pon/red variants and source identity', () => {
  const data = snapshot();
  data.hand = [0,4,8,12,16,20,24,28,32,36,40,44,48];
  delete data.drawnTile;
  data.indicators = [];
  data.discards = { 413: [52] };
  const input = esm.fromNjord(data, { type: 'egress_tileDiscarded', player: 413, status: { discardedTile: 52, canChi: [[44,48]], canPon: false } }, 101);
  const offered = input.legalActions.find((a) => a.type === 'meld');
  assert.deepEqual(offered.meld, { kind: 'chi', tiles: [44,48,52], calledTile: 52, from: 3 });
  const reaction = esm.toNjordReaction({ action: offered }, 101, data.players);
  assert.equal(reaction.meld.takenFrom, 413);
  assert.throws(() => esm.toNjordReaction({ action: offered }, 101), /Player IDs/);
});

test('Njord kan requests use status.player and tuple-shaped shominkan choices', () => {
  const data = snapshot();
  data.hand = [0,4,8,12,16,20,24,28,32,36,43];
  data.drawnTile = { player: 101, tile: 43 };
  data.indicators = [];
  data.melds = { 101: [{ type: 'pon', tileIds: [40,41,42], takenId: 42, takenFrom: 205 }] };
  const input = esm.fromNjord(data, { type: 'egress_tileTaken', player: 101, status: { takenTile: 43, canShominkan: [[[40,41,42],43]] } }, 101);
  assert.deepEqual(input.legalActions.find((a) => a.type === 'meld').meld.tiles, [40,41,42,43]);
  const other = snapshot(); other.hand.pop(); delete other.drawnTile; other.indicators = [];
  const kan = esm.fromNjord(other, { type: 'egress_shominkanDeclared', status: { player: 205, canRon: true, meld: { type: 'shominkan', tileIds: [120,121,122,123], takenId: 120, takenFrom: 309 } } }, 101);
  assert.equal(kan.offeredBy, 1);
  assert.equal(kan.offeredTile, 123);
  assert.deepEqual(esm.toNjordReaction({ action: { type: 'abort' } }, 101), { type: 'declareKyushukyuhai', player: 101 });
});

test('Njord post-call adapter excludes same-tile and swap-call kuikae discards', () => {
  const data=snapshot();
  data.hand=[1,12,16,20,24,28,32,36,40,44,48];
  data.melds={101:[{type:'chi',tileIds:[0,4,8],takenId:0,takenFrom:413}]};
  data.indicators=[];delete data.drawnTile;
  const input=esm.fromNjord(data,{type:'meldDeclared',player:101,meld:data.melds[101][0]},101);
  assert.equal(input.legalActions.some((a)=>a.type==='discard'&&(a.tile===1||a.tile===12)),false);
  assert.ok(input.legalActions.some((a)=>a.type==='discard'&&a.tile===16));
});
