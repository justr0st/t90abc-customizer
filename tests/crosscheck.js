// Used by the Rust tests (rust/core/tests/crosscheck.rs) to compare the Rust core with this one.
// Usage: node tests/crosscheck.js <in.atk> <settings.json> <out.atk> <out.json>
// Applies the settings with the HTML tool's core, writes the .atk and the settings re-exported.
const fs = require('fs');
const T = require('./load_core.js');
const [inp, cfg, outAtk, outJson] = process.argv.slice(2);
const { header, payload } = T.parseAtk(new Uint8Array(fs.readFileSync(inp)));
const st = T.importConfig(fs.readFileSync(cfg, 'utf8'), payload);
fs.writeFileSync(outAtk, T.buildAtk(header, T.applyMods(payload, st)));
fs.writeFileSync(outJson, T.exportConfig(st));
