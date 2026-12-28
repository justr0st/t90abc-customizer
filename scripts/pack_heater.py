#!/usr/bin/env python3
"""Pack the heater options (settle, setheat, protect) into src/patch-data.json. Build protect/protect.elf first.
Usage: python scripts/pack_heater.py path/to/stock/t90.atk   (V217)"""
import base64, os, struct, subprocess, sys, tempfile
from patchlib import B, bl, finish, load, root
if len(sys.argv) != 2: sys.exit(__doc__)
p, d = load(sys.argv[1])
E = str(root / 'protect/protect.elf')
out = os.path.join(tempfile.mkdtemp(), 'code.bin')
subprocess.run(['arm-none-eabi-objcopy', '-O', 'binary', '-j', '.text', E, out], check=True)
code = open(out, 'rb').read()
sym = {l.split()[2]: int(l.split()[0], 16) for l in subprocess.run(['arm-none-eabi-nm', E], capture_output=True, text=True, check=True).stdout.splitlines() if len(l.split()) == 3}
LOG, HEXDUMP, HOOK, NTC, TEXTS = 0x0800FC30, 0x0800FA50, 0x08012BCA, 0x080129AE, 0x080172E8
assert sym['log_off'] == LOG and LOG + len(code) <= 0x0800FF64

def region(name, patches):
    """patches: [(address, expected stock bytes or None, new bytes)]"""
    for a, st, nw in patches: assert st is None or p[a - B:a - B + len(nw)] == st, (name, hex(a))
    d['regions'][name] = [[a - B, len(nw)] for a, _, nw in patches]
    d['stock_b64'][name] = base64.b64encode(b''.join(p[a - B:a - B + len(nw)] for a, _, nw in patches)).decode()
    d.setdefault('on_b64', {})[name] = base64.b64encode(b''.join(nw for _, _, nw in patches)).decode()

# the integral part of the tip controller starts working this many °C from the setpoint
region('settle', [(0x0800D214, struct.pack('<f', 120), struct.pack('<f', 20))])
# setpoint screen: heater_on(0) -> heater_on(1)
region('setheat', [(0x08015F62, bytes.fromhex('0020'), bytes.fromhex('0120'))])
region('protect', [
    (LOG, None, code),                                                              # debug log -> protection code
    (HEXDUMP, bytes.fromhex('2de9'), bytes.fromhex('7047')),                        # the log's hex dump: bx lr
    (HOOK, bl(HOOK, 0x0800E208), bl(HOOK, sym['heater_guard'])),                    # control task, every 20 ms
    (NTC, bytes.fromhex('00bf'), struct.pack('<H', 0xE000 | (0x08012A26 - NTC - 4) >> 1)),  # NTC fault: return, don't restart
] + [(TEXTS + lang * 0x1C + 0x10, None, struct.pack('<I', sym['heat_msg'])) for lang in range(5)])
finish(d, p); print('packed', len(code), 'bytes of protection code')
