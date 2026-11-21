import { spawnSync } from 'node:child_process';
import { readFile, writeFile, mkdir, copyFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const requested = process.argv[2] ?? 'all';
if (!['node', 'bundler', 'all'].includes(requested)) throw new Error('Usage: ./build.sh [node|bundler|all]');
const manifest = JSON.parse(await readFile(resolve(root, 'package.json'), 'utf8'));
const adapter = await readFile(resolve(root, 'js/adapter.js'), 'utf8');
for (const target of requested === 'all' ? ['node', 'bundler'] : [requested]) {
  const outDir = `release/${target}`;
  await mkdir(resolve(root, outDir), { recursive: true });
  const result = spawnSync('wasm-pack', ['build', '--target', target === 'node' ? 'nodejs' : 'bundler', '--release', '--out-dir', outDir, '--out-name', 'rs_mahjong_bot', '--', '--locked', '--features', 'wasm'], { cwd: root, stdio: 'inherit' });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
  const pkg = JSON.parse(await readFile(resolve(root, outDir, 'package.json'), 'utf8'));
  Object.assign(pkg, { name: `rs-mahjong-bot-${target === 'node' ? 'node' : 'bundlers'}`, version: manifest.version, license: 'MIT', types: './index.d.ts', engines: { node: '>=20' } });
  if (target === 'node') {
    pkg.type = 'commonjs'; pkg.main = './index.cjs';
    pkg.exports = { '.': { types: './index.d.ts', import: './index.mjs', require: './index.cjs' } };
    pkg.files = ['index.cjs', 'index.mjs', 'index.d.ts', 'adapter.cjs', 'rs_mahjong_bot.js', 'rs_mahjong_bot_bg.wasm', 'LICENSE', 'THIRD_PARTY_NOTICES.md'];
    await writeFile(resolve(root, outDir, 'adapter.cjs'), `${adapter}\nmodule.exports = { fromNjord, toNjordReaction };\n`);
    await writeFile(resolve(root, outDir, 'index.cjs'), `'use strict';\nconst wasm = require('./rs_mahjong_bot.js');\nconst adapter = require('./adapter.cjs');\nmodule.exports = { decide: wasm.decide, decideJson: wasm.decideJson, ...adapter };\n`);
    await writeFile(resolve(root, outDir, 'index.mjs'), `import api from './index.cjs';\nexport const { decide, decideJson, fromNjord, toNjordReaction } = api;\nexport default api;\n`);
  } else {
    pkg.type = 'module'; pkg.main = './index.js'; pkg.module = './index.js';
    pkg.exports = { '.': { types: './index.d.ts', default: './index.js' } };
    pkg.files = ['index.js', 'index.d.ts', 'adapter.js', 'rs_mahjong_bot.js', 'rs_mahjong_bot_bg.js', 'rs_mahjong_bot_bg.wasm', 'LICENSE', 'THIRD_PARTY_NOTICES.md'];
    await writeFile(resolve(root, outDir, 'adapter.js'), `${adapter}\nexport { fromNjord, toNjordReaction };\n`);
    await writeFile(resolve(root, outDir, 'index.js'), `export { decide, decideJson } from './rs_mahjong_bot.js';\nexport { fromNjord, toNjordReaction } from './adapter.js';\n`);
  }
  for (const name of ['LICENSE', 'THIRD_PARTY_NOTICES.md']) await copyFile(resolve(root, name), resolve(root, outDir, name));
  await writeFile(resolve(root, outDir, 'README.md'), (await readFile(resolve(root,'README.md'),'utf8')).replaceAll('js/index.d.ts','index.d.ts'));
  for (const name of ['docs/parity.md','examples/request.json']) {
    await mkdir(dirname(resolve(root,outDir,name)),{recursive:true});
    await copyFile(resolve(root,name),resolve(root,outDir,name));
  }
  pkg.files.push('docs','examples');
  await copyFile(resolve(root, 'js/index.d.ts'), resolve(root, outDir, 'index.d.ts'));
  await writeFile(resolve(root, outDir, 'package.json'), `${JSON.stringify(pkg, null, 2)}\n`);
}
