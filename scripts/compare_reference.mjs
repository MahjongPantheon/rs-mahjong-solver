// Compare all cases without stopping at the first policy difference.
import { readFile } from 'node:fs/promises';
import { isDeepStrictEqual } from 'node:util';
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const { decide } = require('../release/node');
let failed = false;
const paths = process.argv.length > 2 ? process.argv.slice(2) : ['tests/reference.json', 'tests/defence-reference.json', 'tests/shanten-reference.json', 'tests/tenpai-reference.json', 'tests/kan-reference.json', 'tests/call-reference.json', 'tests/wide-reference.json', 'tests/strategy-reference.json', 'tests/discard-strategy-reference.json', 'tests/upstream-call-reference.json', 'tests/riichi-visibility-reference.json'];
for (const path of paths) {
  const corpus = JSON.parse(await readFile(path, 'utf8'));
  const differences = [];
  let dangerMatches = 0;
  let dangerTotal = 0;
  let riichiMatches = 0;
  let riichiTotal = 0;
  for (const fixture of corpus.fixtures) {
    const result = decide(fixture.request);
    const expected = fixture.expected;
    if (!('tileType' in expected) && !('action' in expected) && !('kan' in expected)) {
      const actual = {strategy:result.context.strategy, suit:result.context.suit};
      if (!isDeepStrictEqual(actual, expected)) differences.push({name:fixture.name, expected, actual});
    } else if ('action' in expected && !('kan' in expected)) {
      const actual = {action:result.action, strategy:result.context.strategy, suit:result.context.suit,
        plannedDiscard:result.context.plannedDiscard, shanten:result.candidates[0]?.shanten ?? null,
        ukeire:result.candidates[0]?.ukeire ?? null};
      const target = Object.fromEntries(Object.keys(actual).map((key) => [key, expected[key]]));
      const postAction = fixture.postCall ? decide({...fixture.postCall, context:result.context}).action : undefined;
      if (!isDeepStrictEqual(actual, target) || !isDeepStrictEqual(postAction, expected.postCallAction)) {
        differences.push({name:fixture.name, expected:target, actual, postAction});
      }
    } else if ('kan' in expected) {
      if ((result.action.type === 'meld') !== expected.kan ||
          expected.kan && !isDeepStrictEqual(result.action, expected.action)) {
        differences.push({name: fixture.name, expected: expected.kan ? expected.action : 'decline kan', actual: result.action});
      }
    } else {
      const actual = {tileType: Math.floor(result.action.tile / 4), riichi: result.action.riichi,
        shanten: result.candidates[0]?.shanten, ukeire: result.candidates[0]?.ukeire};
      if ('strategy' in expected) Object.assign(actual, {strategy:result.context.strategy, suit:result.context.suit});
      if (Object.keys(actual).some((key) => actual[key] !== expected[key])) {
        differences.push({name: fixture.name, expected: Object.fromEntries(Object.keys(actual).map((key) => [key, expected[key]])), actual});
      }
    }
    const riichiDifferences = [];
    for (const c of fixture.riichiCandidates ?? []) {
      const candidate = result.candidates.find((x) => x.tile === c.tile);
      riichiTotal++;
      if (candidate?.withRiichi === c.withRiichi) riichiMatches++;
      else riichiDifferences.push({expected:c, actual:candidate?.withRiichi});
    }
    if (riichiDifferences.length && !differences.some((d) => d.name === fixture.name)) {
      differences.push({name:fixture.name, riichiDifferences});
    }
    for (const c of expected.candidates ?? []) {
      const candidate = result.candidates.find((x) => Math.floor(x.tile/4) === Math.floor(c.tile/4));
      for (const seat of expected.threats) {
        dangerTotal++;
        if (candidate?.danger[seat] === c.danger[seat]) dangerMatches++;
      }
    }
  }
  console.log(JSON.stringify({path, decisions: corpus.fixtures.length, matching: corpus.fixtures.length - differences.length,
    dangerMatches, dangerTotal, riichiMatches, riichiTotal, differences}, null, 2));
  failed ||= differences.length > 0 || dangerMatches !== dangerTotal || riichiMatches !== riichiTotal;
}
process.exitCode = failed ? 1 : 0;
