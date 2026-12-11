// Flash protocol test against a simulated bootloader. Usage: T90_ATK=path/to/t90.atk node tests/flash.test.js
const fs = require('fs'), assert = require('assert');
const T = require('./load_core.js');
const src = process.env.T90_ATK; if (!src) { console.error('Set T90_ATK to the stock V217 t90.atk'); process.exit(2); }
const stock = new Uint8Array(fs.readFileSync(src));
const { header, payload } = T.parseAtk(stock);
const C0 = { '0xfc63': 0xfc63, '0x4dc': 0x4dc, '0x2945': 0x2945, '0xc638': 0xc638 };
const modAtk = T.buildAtk(header, T.applyMods(payload, { snap: '1', rot: 'swapped', tools: true, colors: C0, ...T.STOCKVAL }));
const eq = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
function mockBoot(opts={}) {
  const st={hdr:null,started:false,data:[],seqExp:0,ended:false,booted:false,frames:0,errors:[],rejectOnce:new Set(opts.rejectOnce||[]),rejectAlways:opts.rejectAlways,busy:opts.busyStart||0};
  const q=[];
  const reply=(fn,seq,res)=>{const f=new Uint8Array(64);f[0]=0xDF;f[1]=fn;f[2]=seq;f[3]=1;f[4]=res;let s=0;for(let i=0;i<5;i++)s=(s+f[i])&255;f[5]=(256-s)&255;q.push(f);};
  const io={
    drain(){q.length=0;},
    async send(f){
      st.frames++;
      if(f.length!==64) st.errors.push('len');
      let s=0;for(let i=0;i<5+f[3];i++)s=(s+f[i])&255; if(s!==0) st.errors.push('chk');
      if(f[0]!==0xAF) st.errors.push('addr');
      const fn=f[1],seq=f[2],n=f[3],d=f.slice(4,4+n);
      if(opts.silent) return;
      if(fn===0x10){const r=new Uint8Array(64);r.set([0xDF,0x10,0,2,0x01,0x02]);let s2=0;for(let i=0;i<6;i++)s2=(s2+r[i])&255;r[6]=(256-s2)&255;q.push(r);}
      else if(fn===0x11){st.hdr=d;reply(fn,0,0);}
      else if(fn===0x12){if(!st.hdr)st.errors.push('start before hdr'); while(st.busy-->0) reply(fn,0,2); st.started=true;reply(fn,0,0);}
      else if(fn===0x13){
        if(!st.started) st.errors.push('data before start');
        const idx=st.data.length/32|0;
        if(st.rejectAlways===idx){reply(fn,seq,4);return;}
        if(st.rejectOnce.has(idx)){st.rejectOnce.delete(idx);reply(fn,seq,4);return;}
        if(seq!==st.seqExp) st.errors.push('seq '+seq+' exp '+st.seqExp);
        st.seqExp=(st.seqExp+1)&255; st.data.push(...d); reply(fn,seq,0);
      }
      else if(fn===0x14){st.ended=true;reply(fn,0,0);}
      else if(fn===0x15){st.booted=true;if(!opts.noBootReply)reply(fn,0,0);}
    },
    async recv(t){ if(q.length) return q.shift(); await new Promise(r=>setTimeout(r,Math.min(t,20))); return q.length?q.shift():null; },
  };
  return {io,st};
}
let n = 0; const ok = (c, msg) => { assert(c, msg); n++; console.log('  ok', msg); };
const fails = async (p, msg) => { let e = null; try { await p; } catch (x) { e = x; } assert(e, msg); n++; console.log('  ok', msg, '->', e.message); };
(async () => {
  for (const [name, atk] of [['stock', stock], ['modded + Tools', modAtk]]) {
    const { io, st } = mockBoot({ busyStart: 2 });
    const res = await T.flashAtk(io, atk, () => {}, () => {});
    ok(res && st.errors.length === 0 && eq(st.hdr, atk.slice(0, 13)) && eq(Uint8Array.from(st.data), atk.slice(13)) && st.ended && st.booted, `${name}: ${st.frames} frames, data identical, checksums and sequence OK`);
  }
  { const { io, st } = mockBoot({ rejectOnce: [5, 100] }); await T.flashAtk(io, stock, () => {}, () => {}); ok(eq(Uint8Array.from(st.data), stock.slice(13)) && !st.errors.length, 'chunks rejected once are retried'); }
  await fails(T.flashAtk(mockBoot({ rejectAlways: 50 }).io, stock, () => {}, () => {}), 'persistent reject aborts');
  await fails(T.flashAtk(mockBoot({ silent: true }).io, stock, () => {}, () => {}), 'silent device aborts');
  { const r = await T.flashAtk(mockBoot({ noBootReply: true }).io, stock, () => {}, () => {}); ok(r, 'missing BOOT reply still completes (reported as unconfirmed): ' + r); }
  { const b = stock.slice(); b[0] = 0; await fails(T.flashAtk(mockBoot().io, b, () => {}, () => {}), 'non-.atk file refused before sending'); }
  { const j = stock.slice(); for (let i = 13; i < 45; i++) j[i] = 0; await fails(T.flashAtk(mockBoot().io, j, () => {}, () => {}), 'non-firmware payload refused before sending'); }
  console.log(`\n${n} checks passed`);
})().catch(e => { console.error(e); process.exit(1); });
