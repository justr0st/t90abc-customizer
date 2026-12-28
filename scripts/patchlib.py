"""Shared by the pack_*.py scripts: reading the stock firmware and finishing src/patch-data.json."""
import json, pathlib, struct, zlib
root = pathlib.Path(__file__).resolve().parent.parent
PD = root / 'src/patch-data.json'
B = 0x08005000

def load(atk_path):
    """Returns (stock payload, patch data); refuses anything but stock V217."""
    atk = open(atk_path, 'rb').read(); assert atk[:6] == bytes([8, 2, 10, 1, 0xA0, 0x20]), 'not an .atk file'
    p = bytes(b ^ 0xFF for b in atk[13:]); d = json.load(open(PD))
    assert zlib.crc32(p) == d['stock_crc'], 'this is not the stock V217 firmware'
    return p, d

def bl(src, dst):
    off = dst - (src + 4); S = 1 if off < 0 else 0; off &= 0x1FFFFFF
    I1 = (off >> 23) & 1; I2 = (off >> 22) & 1; J1 = (1 - I1) ^ S; J2 = (1 - I2) ^ S
    return struct.pack('<HH', 0xF000 | (S << 10) | ((off >> 12) & 0x3ff), 0xD000 | (J1 << 13) | (J2 << 11) | ((off >> 1) & 0x7ff))

def finish(d, p):
    """Checks that no two patches overlap, recomputes the masked CRC and saves."""
    spans = []
    for k, v in d['regions'].items():
        for a, l in (v if isinstance(v[0], list) else [v]): spans.append((k, a, l))
    for x in d['sites'].values(): spans += [('color', a, 4) for a in x]
    spans += [('tbl', a, 2) for a in d['table_c638']] + [('snap', d['snap'], 8), ('rot', d['rot'], 2)]
    spans += [('tools', o, len(s) // 2) for o, s, _ in d['tools']['patches']]
    s = sorted(spans, key=lambda x: x[1])
    for (k1, a1, l1), (k2, a2, _) in zip(s, s[1:]): assert a1 + l1 <= a2, ('overlap', k1, hex(a1 + B), k2, hex(a2 + B))
    m = bytearray(p)
    for _, a, l in spans: m[a:a + l] = b'\0' * l
    d['masked_crc'] = zlib.crc32(bytes(m)); json.dump(d, open(PD, 'w'))
