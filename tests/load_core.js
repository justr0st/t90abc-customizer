// Loads the core (DOM-free) script out of the built single-file tool, so tests run exactly what ships.
const fs = require('fs'), path = require('path'), vm = require('vm');
const html = fs.readFileSync(path.join(__dirname, '..', 'dist', 'T90ABC_Customizer.html'), 'utf8');
const m = html.match(/<script id="core">([\s\S]*?)<\/script>/);
if (!m) throw new Error('core script not found; run scripts/build_html.py first');
const mod = { exports: {} };
vm.runInNewContext(m[1], { module: mod, console, TextEncoder, TextDecoder, Uint8Array, Uint16Array, Int16Array, DataView, ArrayBuffer, setTimeout, Promise, JSON, Math, Date, atob: s => Buffer.from(s, 'base64').toString('binary'), btoa: s => Buffer.from(s, 'binary').toString('base64') });
module.exports = mod.exports;
