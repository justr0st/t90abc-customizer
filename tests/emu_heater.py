#!/usr/bin/env python3
"""Runs the firmware's own heater control loop and its 20 ms / 1 s tasks in a Cortex-M4 emulator (unicorn)
against a simple thermal model of a tip, and checks the three heater options against stock.
Usage: python tests/emu_heater.py   (needs build/*.bin, written by tests/core.test.js, and: pip install unicorn)
The thermal constants are estimates, so this checks behaviour, not exact temperatures."""
import struct, sys, pathlib
from concurrent.futures import ProcessPoolExecutor
from unicorn import *
from unicorn.arm_const import *
B = 0x08005000
root = pathlib.Path(__file__).resolve().parent.parent
RET, ST, CT = 0x08000100, 0x200002fc, 0x20005200          # return trap, status struct, control struct (ours)
TYPICAL, BIG, SOLID = dict(c1=.25, c2=.75, k=2.0), dict(c1=.4, c2=2.0, k=3.0), dict(c1=.4, c2=25., k=3.0)


class Iron:
    def __init__(s, image, plant=TYPICAL, model=1, vin=20000, amps=5.0, ntc=30, sensor=None, stuck_on=False):
        img = (root / 'build' / f'{image}.bin').read_bytes()
        mu = s.mu = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS); mu.ctl_set_cpu_model(UC_CPU_ARM_CORTEX_M4)
        mu.mem_map(0x08000000, 0x40000); mu.mem_write(B, img); mu.mem_map(0x20000000, 0x10000)
        mu.mem_map(0x40000000, 0x100000); mu.mem_map(0xE0000000, 0x100000); mu.mem_write(RET, b'\xfe\xe7')
        W = s.W
        for ptr, to in ((0x20000028, 0x20005000), (0x2000002c, 0x20005014), (0x20000030, 0x20005030), (0x20000034, 0x20005100), (0x20000098, ST), (0x2000009c, CT)): W(ptr, '<I', to)
        mu.mem_write(0x20005030, img[0x080171ec - B:0x080171ec - B + 0x70]); W(0x2000501a, '<H', 0xaa); W(0x20005008, '<i', 13)
        W(0x20000186, '<B', model); W(0x20000130, '<BBHHBB', 0x10, 0, vin, int(amps * 1000), 1, 0)   # USB-PD contract, ready
        s.R = {0: 2.2, 1: 2.5, 2: 7.0}[model]
        W(ST, '<H', vin); W(ST + 8, '<h', ntc); W(ST + 0x20, '<B', model); W(ST + 0xc, '<i', int(s.R * 1000)); W(ST + 0x3c, '<H', vin)
        W(0x200001e4, '<I', 64000000)
        # leave rubbish in the log buffer: the protection code keeps its state there
        mu.mem_write(0x200044b8, b'\xa5' * 0x40)
        s.plant, s.vin, s.amps, s.ntc, s.sensor, s.stuck_on = plant, vin, amps, ntc, sensor, stuck_on
        s.t = 0; s.duty = 0.; s.T1 = s.T2 = s.Ts = 25.; s.beeps = []; s.reset = False; s.calls = 0
        tab = struct.unpack_from('<22H', img, 0x08017166 - B + model * 0x2c); s.tT, s.tA = tab[:11], tab[11:]
        r0, lr, pc = UC_ARM_REG_R0, UC_ARM_REG_LR, UC_ARM_REG_PC
        def ret(uc, v=None):
            if v is not None: uc.reg_write(r0, v)
            uc.reg_write(pc, uc.reg_read(lr))
        def at(a, f): mu.hook_add(UC_HOOK_CODE, f, begin=a, end=a)
        at(0x0800e214, lambda uc, *_: ret(uc, {3: s.vin, 4: s.adc()}.get(uc.reg_read(r0), 1500)))   # ADC averages
        def pwm(uc, *_):
            s.duty = max(0, min(1000, struct.unpack('<f', struct.pack('<I', uc.reg_read(UC_ARM_REG_S0)))[0])); ret(uc)
        at(0x08013d3c, pwm)
        at(0x0800c36c, lambda uc, *_: ret(uc))                                                       # current fine-trim
        at(0x0800e1c0, lambda uc, *_: ret(uc, 1))                                                     # in hand: never sleeps
        at(0x0800e5f0, lambda uc, *_: (s.beeps.append(uc.reg_read(r0)), ret(uc)))
        at(0x08012e00, lambda uc, *_: (uc.reg_write(UC_ARM_REG_S0, struct.unpack('<I', struct.pack('<f', s.ntc))[0]), ret(uc)))
        at(0x0800f668, lambda uc, *_: ret(uc))                                                       # USB-PD voltage request
        at(0x0800d2dc, lambda uc, *_: (s.W(ST + 0xc, '<i', int(s.R * 1000)), ret(uc, 0)))            # tip resistance measurement
        at(0x0800e268, lambda uc, *_: ret(uc))
        if image == 'stock' or img[0x0800fc30 - B:0x0800fc32 - B] != b'\x70\x47': at(0x0800fc30, lambda uc, *_: ret(uc))   # debug log
        def scb(uc, acc, addr, size, val, _):
            if addr == 0xe000ed0c and val & 4: s.reset = True; uc.emu_stop()
        mu.hook_add(UC_HOOK_MEM_WRITE, scb, begin=0xe000ed0c, end=0xe000ed0f)
        s.call(0x0800d100)
    def W(s, a, f, *v): s.mu.mem_write(a, struct.pack(f, *v))
    def rd(s, a, f): return struct.unpack(f, s.mu.mem_read(a, struct.calcsize(f)))[0]
    def call(s, a, arg=0):
        s.mu.reg_write(UC_ARM_REG_SP, 0x20008000); s.mu.reg_write(UC_ARM_REG_LR, RET | 1); s.mu.reg_write(UC_ARM_REG_R0, arg)
        keep = [0x11110000 + i for i in range(8)]; regs = range(UC_ARM_REG_R4, UC_ARM_REG_R4 + 8)
        for r, v in zip(regs, keep): s.mu.reg_write(r, v)
        s.mu.emu_start(a | 1, RET, count=2000000)
        if not s.reset: assert [s.mu.reg_read(r) for r in regs] == keep and s.mu.reg_read(UC_ARM_REG_SP) == 0x20008000, 'registers not preserved'
    def adc(s):
        if s.sensor is not None: return s.sensor(s)
        t = s.Ts - (s.ntc - 33); T, A = s.tT, s.tA
        if t < T[0]: v = A[0] * (t - 33) / (T[0] - 33)
        else: i = max(j for j in range(10) if T[j] <= t); v = A[i] + (t - T[i]) * (A[i + 1] - A[i]) / (T[i + 1] - T[i])
        return max(0, min(3100, round(v)))
    def heat(s, target): s.call(0x0800f698, target); s.call(0x0800f628, 1)
    def run(s, ms, each=None):
        for _ in range(ms):
            s.t += 1; s.W(0x20000108, '<I', s.t)
            s.call(0x08013988)
            if s.t % 20 == 0: s.call(0x08012bbc)
            if s.t % 1000 == 0: s.call(0x08012948)
            if s.reset: return s
            duty = 1. if s.stuck_on else s.duty / 1000
            p = min((s.vin / 1000) ** 2 / s.R * duty, s.vin / 1000 * s.amps); P = s.plant
            for _ in range(2):
                q = (s.T1 - s.T2) * P['k']
                s.T1 += .0005 * (p - q) / P['c1']; s.T2 += .0005 * (q - (s.T2 - 25) * .028 - P.get('sink', 0) * (s.T2 - 25)) / P['c2']
                s.Ts += .0005 * ((s.T1 + s.T2) / 2 - s.Ts) / P.get('tau', .05)
            if each: each(s)
        return s
    faults = property(lambda s: s.rd(ST + 0x1c, '<I')); mode = property(lambda s: s.rd(ST + 0x2a, '<B'))
    meas = property(lambda s: s.rd(CT + 8, '<f')); heating = property(lambda s: s.rd(CT + 2, '<B'))


def peak(image, target=350, **kw):
    i = Iron(image, **kw); i.heat(target); hi = [0]
    def each(s): hi[0] = max(hi[0], s.Ts)
    i.run(12000, each); assert not i.faults, (image, i.faults); return round(hi[0] - target, 1), i

def overshoot():
    (a, _), (b, i) = peak('stock'), peak('settle'); assert b < a / 3 and abs(i.Ts - 350) < 3, (a, b, i.Ts)
    return f'overshoot at 350 °C: stock {a} °C, less-overshoot {b} °C'
def setpoint_screen():
    out = []
    for im in ('stock', 'setheat'):
        i = Iron(im); i.heat(350); i.run(8000); t0 = i.Ts
        # the first lines of the setpoint screen handler, up to and including its heater call
        i.mu.reg_write(UC_ARM_REG_SP, 0x20008000); i.mu.emu_start(0x08015f62 | 1, 0x08015f68, count=20000)
        i.run(2600); out.append((i.heating, round(i.Ts - t0, 1)))
    assert out[0][0] == 0 and out[0][1] < -10 and out[1][0] == 1 and abs(out[1][1]) < 3, out
    return f'setpoint screen open 2.6 s: stock {out[0][1]} °C, keep-heating {out[1][1]} °C'

def frozen_cold():
    st = Iron('stock', sensor=lambda s: 20); st.heat(350); st.run(14000); assert not st.faults and st.Ts > 600, (st.faults, st.Ts)
    i = Iron('protect', sensor=lambda s: 20 + s.t % 3); i.heat(350)
    while not i.faults and i.t < 9000: i.run(20)
    trip = i.t; assert i.faults == 0x10 and 5500 < trip < 7500, (i.faults, trip)
    i.run(200); assert i.duty == 0 and i.mode == 0 and not i.heating and i.beeps == [4], (i.duty, i.mode, i.beeps)
    # taking the tip out (ADC at full scale) clears it, putting a good one back lets it heat again
    i.sensor = lambda s: 4000; i.run(1500); assert i.faults == 1, i.faults
    i.sensor = None; i.T1 = i.T2 = i.Ts = 25.
    i.run(500); assert not i.faults, i.faults
    i.heat(350); i.run(8000); assert not i.faults and abs(i.Ts - 350) < 15, (i.faults, i.Ts)
    return f'sensor stuck cold: stock reaches {st.Ts:.0f} °C in 14 s and stays on; protected stops after {trip / 1000:.1f} s, recovers after a tip change'
def frozen_hot():
    i = Iron('protect'); i.heat(350); i.run(1500); v = i.adc(); assert 100 < i.meas < 300, i.meas
    i.sensor = lambda s: v + s.t % 5; t0 = i.t
    while not i.faults and i.t < 20000: i.run(20)
    assert i.faults == 0x10 and 11000 < i.t - t0 < 14000, (i.faults, i.t - t0); return f'sensor stuck at {i.meas:.0f} °C: stops after {(i.t - t0) / 1000:.1f} s'
def not_powered():
    """No heating (here: tip resistance not measured yet) is no reason to call the sensor stuck."""
    i = Iron('protect'); i.heat(350); i.run(1500); v = i.adc(); i.sensor = lambda s: v; i.W(ST + 0xc, '<i', 0); i.run(16000)
    assert i.duty == 0 and i.rd(ST + 0x28, '<B') >= 95 and not i.faults, (i.duty, i.rd(ST + 0x28, '<B'), i.faults)
    return 'no false alarm while the firmware itself holds the heater off'
def mos():
    i = Iron('protect', stuck_on=True); i.heat(300)
    while not i.faults and i.t < 20000: i.run(20)
    assert i.faults & 0x20 and 495 < i.meas < 560 and i.beeps[-1] == 5, (i.faults, i.meas, i.beeps)
    s = Iron('stock', stuck_on=True); s.heat(300); s.run(i.t + 500); assert not s.faults
    return f'heater switch stuck on: MOS Err and alarm at {i.meas:.0f} °C (stock: nothing)'
def ntc():
    a = Iron('stock'); a.ntc = 81; a.run(2100); b = Iron('protect'); b.heat(350); b.run(1500); b.ntc = 81; b.run(2100)
    assert a.reset and not b.reset and b.faults == 4 and b.mode == 0 and b.duty == 0, (a.reset, b.reset, b.faults, b.mode)
    b.ntc = 30; b.run(2000); assert b.faults == 4
    c = Iron('protect', ntc=80); c.run(2100); assert not c.faults
    return 'handle at 81 °C: stock restarts, protected shows NTC Err with the heater off'

# normal use must never trip, including heavy joints on weak supplies and every tip type
NORMAL = {
    '20 V 5 A typical, 450 °C': (450, {}), '20 V big tip': (400, dict(plant=BIG)), '9 V 2 A big tip': (400, dict(plant=BIG, vin=9000, amps=2)),
    '9 V 2 A big tip touching a plane': (400, dict(plant=dict(BIG, sink=.02), vin=9000, amps=2)),
    'T90A': (400, dict(model=0)), 'T90C 9 V 2 A': (400, dict(model=2, vin=9000, amps=2)), '28 V 5 A': (450, dict(vin=28000)),
    '15 V 3 A slow sensor': (450, dict(vin=15000, amps=3, plant=dict(BIG, tau=.6))),
}
def normal(name):
    target, kw = NORMAL[name]; i = Iron('protect', **kw); i.heat(target); i.run(25000)
    assert not i.faults and i.mode == 1 and not i.beeps.count(4), (name, i.faults, i.meas); return f'no false alarm in 25 s: {name} ({i.meas:.0f} °C)'
def same():
    """The protection code must not change regulation at all."""
    logs = []
    for im in ('stock', 'protect'):
        log = []; i = Iron(im); i.heat(350); i.run(6000, lambda s: log.append(s.duty)); logs.append(log)
    assert logs[0] == logs[1]; return 'protected and stock give identical heater output in normal use'
def job(j):
    try: return True, (normal(j[1]) if j[0] == 'normal' else globals()[j[0]]())
    except AssertionError as e: return False, f'{j}: {e}'

if __name__ == '__main__':
    jobs = [(f,) for f in ('overshoot', 'setpoint_screen', 'frozen_cold', 'frozen_hot', 'not_powered', 'mos', 'ntc', 'same')] + [('normal', n) for n in NORMAL]
    with ProcessPoolExecutor() as ex: res = list(ex.map(job, jobs))
    for ok, msg in res: print('  ok' if ok else 'FAIL', msg)
    bad = sum(not ok for ok, _ in res); print(f'{len(res) - bad} of {len(res)} passed'); sys.exit(bool(bad))
