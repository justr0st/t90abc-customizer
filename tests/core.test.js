// Usage: T90_ATK=path/to/stock/t90.atk node tests/core.test.js
// Needs your own copy of the stock V217 firmware (it is not part of this repository).
const fs = require('fs'), path = require('path'), assert = require('assert');
const T = require('./load_core.js');
const src = process.env.T90_ATK; if (!src) { console.error('Set T90_ATK to the stock V217 t90.atk'); process.exit(2); }
const stock = new Uint8Array(fs.readFileSync(src));
const eq = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
const C0 = { '0xfc63': 0xfc63, '0x4dc': 0x4dc, '0x2945': 0x2945, '0xc638': 0xc638 };
let n = 0; const ok = (c, msg) => { assert(c, msg); n++; console.log('  ok', msg); };
const throws = (f, msg) => { assert.throws(f); n++; console.log('  ok', msg); };
const { header, payload } = T.parseAtk(stock);

console.log('format / inspect');
ok(T.inspect(payload).stock, 'stock V217 recognized');
ok(eq(T.buildAtk(header, T.applyMods(payload, { snap: 'stock', rot: 'stock', colors: C0, ...T.STOCKVAL })), stock), 'no-op round trip is byte-identical');
const bad = payload.slice(); bad[0x9000] ^= 1; throws(() => T.inspect(bad), 'tampered firmware rejected');
throws(() => T.parseAtk(stock.slice(0, 5000)), 'truncated file rejected');

ok(T.identify(header, payload) === 'v1.1.7, built 2026-11-30', 'version and build date read from the file');

console.log('readout snap (1 °C is the hand-verified patch)');
const s1 = T.parseAtk(T.buildAtk(header, T.applyMods(payload, { snap: '1', colors: C0, ...T.STOCKVAL }))).payload;
ok(Buffer.from(s1.slice(0x824e, 0x8256)).toString('hex') === '411c022900d83446', 'snap ±1 bytes at 0x0800d24e');
for (const s of ['0', '2', '3', '5']) ok(T.inspect(T.parseAtk(T.buildAtk(header, T.applyMods(payload, { snap: s, colors: C0 }))).payload).snap === s, `snap ${s} re-inspects`);

console.log('heater options');
const base = { snap: 'stock', rot: 'stock', colors: C0, ...T.STOCKVAL };
const at = (p, a, n) => Buffer.from(p.slice(a - 0x08005000, a - 0x08005000 + n)).toString('hex');
ok(['settle', 'setheat', 'protect'].every(k => T.inspect(payload)[k] === false), 'heater options are off in stock');
ok(at(T.applyMods(payload, { ...base, settle: true }), 0x0800d214, 4) === '0000a041', 'less overshoot: integral window is 20.0');
ok(at(T.applyMods(payload, { ...base, setheat: true }), 0x08015f62, 2) === '0120', 'setpoint screen: heater on');
for (const k of ['settle', 'setheat', 'protect']) {
  const m = T.applyMods(payload, { ...base, [k]: true }), i = T.inspect(m);
  ok(i[k] === true && !i.stock && ['settle', 'setheat', 'protect'].every(j => j === k || !i[j]), `${k} alone round-trips`);
  ok(eq(T.applyMods(m, base), payload), `${k} reverts to stock`);
}
const half = T.applyMods(payload, { ...base, protect: true }); half[0x0800fc40 - 0x08005000] ^= 1;
throws(() => T.inspect(half), 'damaged protection code rejected');

console.log('all options');
const logo = new Uint8Array(12800); for (let i = 0; i < 12800; i++) logo[i] = (i * 7) & 255;
const C1 = { '0xfc63': T.hexTo565('#00ff00'), '0x4dc': T.hexTo565('#ffffff'), '0x2945': T.hexTo565('#202040'), '0xc638': T.hexTo565('#ff0000') };
const all = { snap: '2', rot: 'swapped', tools: true, colors: C1, smooth: 10, boot: 2, min: 60, max: 420, pstep: 5, tsp: 120, tmenu: 200, settle: true, setheat: true, protect: true, ver: 'My {model} V{version}', logo };
const allAtk = T.buildAtk(header, T.applyMods(payload, all)); const allP = T.parseAtk(allAtk);
const r = T.inspect(allP.payload);
for (const k of ['snap', 'rot', 'tools', 'smooth', 'boot', 'min', 'max', 'pstep', 'tsp', 'tmenu', 'settle', 'setheat', 'protect', 'ver']) ok(r[k] === all[k], `${k} round-trips (${r[k]})`);
ok(eq(r.logo, logo), 'logo round-trips');
ok(JSON.stringify(r.colors) === JSON.stringify(C1), 'colors round-trip');
ok(eq(T.buildAtk(allP.header, T.applyMods(allP.payload, { snap: 'stock', rot: 'stock', tools: false, colors: C0, ...T.STOCKVAL })), stock), 'fully modded file reverts to byte-identical stock');
for (const b of [{ max: 460 }, { min: 20 }, { max: 421 }, { ver: '{version} {model}' }, { ver: 'é' }, { settle: 1 }, { protect: 'yes' }, { ver: 'x'.repeat(30) }]) throws(() => T.applyMods(payload, { ...all, ...b }), 'rejects ' + JSON.stringify(b));

console.log('settings export / import');
const json = T.exportConfig(all);
ok(eq(T.buildAtk(header, T.applyMods(payload, T.importConfig(json, payload))), allAtk), 'import reproduces the identical .atk');
ok(eq(T.buildAtk(allP.header, T.applyMods(allP.payload, T.importConfig(json, allP.payload))), allAtk), 'import onto a modded file gives the same result');
const old = JSON.parse(json); for (const k of ['settle', 'setheat', 'protect']) delete old[k];
ok(['settle', 'setheat', 'protect'].every(k => T.importConfig(JSON.stringify(old), payload)[k] === false), 'older settings files leave the heater options off');
for (const [nm, t] of [['not json', '{x'], ['other app', '{"app":"x","format":1}'], ['other fw', json.replace('"V217"', '"V216"')]]) throws(() => T.importConfig(t, payload), 'import rejects ' + nm);

const out = path.join(__dirname, '..', 'build'); fs.mkdirSync(out, { recursive: true });
fs.writeFileSync(path.join(out, 'tools_full.bin'), allP.payload);
fs.writeFileSync(path.join(out, 'stock.bin'), payload);
for (const k of ['settle', 'setheat', 'protect']) fs.writeFileSync(path.join(out, k + '.bin'), T.applyMods(payload, { ...base, [k]: true }));
console.log(`\n${n} checks passed. Wrote build/*.bin for the emulator tests`);
