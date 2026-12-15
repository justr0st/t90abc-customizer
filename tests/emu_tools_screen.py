#!/usr/bin/env python3
"""Runs the patched firmware's UI dispatcher in a Cortex-M4 emulator (unicorn) and drives the Tools screen:
enter, switch pages, zero the level, exit, three times; checks the auto-rotation guard; saves screenshots to build/.
Usage: python tests/emu_tools_screen.py [build/tools_full.bin]   (written by tests/core.test.js)
Needs: pip install unicorn pillow"""
import struct,math,sys,pathlib
from unicorn import *
from unicorn.arm_const import *
from PIL import Image
B=0x08005000
root=pathlib.Path(__file__).resolve().parent.parent
img=open(sys.argv[1] if len(sys.argv)>1 else root/'build/tools_full.bin','rb').read()
mu=Uc(UC_ARCH_ARM,UC_MODE_THUMB|UC_MODE_MCLASS); mu.ctl_set_cpu_model(UC_CPU_ARM_CORTEX_M4)
mu.mem_map(0x08000000,0x40000); mu.mem_write(B,img); mu.mem_map(0x20000000,0x10000); mu.mem_map(0x40000000,0x100000)
RET=0x08000100; mu.mem_write(RET,b'\xfe\xe7')
W=lambda a,fmt,*v: mu.mem_write(a,struct.pack(fmt,*v))
W(0x20000122,'<BBHHHHH',0,0,0,0,0,159,39)
W(0x20000028,'<I',0x20000200); W(0x2000002c,'<I',0x20000214); W(0x20000030,'<I',0x20000230); W(0x20000208,'<i',13); W(0x20000234,'<H',0x75)
W(0x20000098,'<I',0x200002fc); W(0x2000009c,'<I',0x20005800); [W(c+0x20,'<II',0x20005a00,0x20005a04) for c in (0x2000580c,0x20005864)]; W(0x20005804,'<f',1500.0); W(0x20005808,'<f',351.2); W(0x200058b8,'<f',350.0)
W(0x200002fc,'<H',19870); W(0x200002fc+8,'<h',23); W(0x200002fc+0xc,'<i',2098); W(0x200002fc+0x10,'<i',1830); W(0x200002fc+0x20,'<B',1); W(0x200002fc+0x28,'<B',22); W(0x200002fc+0x24,'<i',348); W(0x200002fc+0x2a,'<B',1)
# stub accelerometer read: writes ACC to *r0, returns 0
ACC=[3990,280,-140]
stub=bytes.fromhex('0b4a 1268 0260 0a4a 1288 8280 0020 7047'.replace(' ',''))  # placeholder, replaced by hook
mu.mem_write(0x08013604,b'\x00\x20\x70\x47')  # movs r0,#0 ; bx lr
def hook(uc,addr,size,ud):
    r0=uc.reg_read(UC_ARM_REG_R0); uc.mem_write(r0,struct.pack('<hhh',*ACC))
mu.hook_add(UC_HOOK_CODE,hook,begin=0x08013604,end=0x08013604)
writes=set()
def wh(uc,acc,addr,size,val,ud):
    if 0x2000111c<=addr<0x2000111c+12800: return
    if 0x20004000<=addr<0x20004d00: return   # our emulated stack
    writes.add((hex(addr),size))
mu.hook_add(UC_HOOK_MEM_WRITE,wh)
def disp(label):
    mu.reg_write(UC_ARM_REG_SP,0x20004d00); mu.reg_write(UC_ARM_REG_LR,RET|1)
    try: mu.emu_start(0x08015eb0|1,RET,count=3_000_000)
    except UcError as e: print('CRASH',label,e,hex(mu.reg_read(UC_ARM_REG_PC))); raise SystemExit(1)
def keys(a=0,b=0): W(0x20001101,'<B',a); W(0x2000110f,'<B',b)
def grab():
    fb=mu.mem_read(0x2000111c,12800); im=Image.new('RGB',(160,40))
    for x in range(160):
        for y in range(40):
            v=struct.unpack_from('<H',fb,2*((39-y)+x*40))[0]; im.putpixel((x,y),(((v>>11)&31)*255//31,((v>>5)&63)*255//63,(v&31)*255//31))
    return im.resize((640,160),Image.NEAREST)
shots=[]
for cycle in range(3):
    W(0x20000038,'<I',8); keys(); disp('enter'); shots.append(grab()) if cycle==0 else None
    keys(1); disp('to level'); keys(); disp('lvl')
    if cycle==0: shots.append(grab())
    keys(2); disp('zero'); keys(); disp('after zero')
    if cycle==0: shots.append(grab())
    ACC=[-300+cycle*50,120,3990]; keys(); disp('moved')
    keys(1); disp('debug')
    if cycle==0: shots.append(grab())
    keys(0,1); disp('exit'); assert struct.unpack('<I',mu.mem_read(0x20000038,4))[0]==4
print('3 enter/zero/exit cycles OK; offsets now',struct.unpack('<hh',mu.mem_read(0x20000088,4)),'page byte',mu.mem_read(0x20000086,1)[0])
print('RAM written outside stack/framebuffer:',sorted(writes))
allowed={0x20000038,0x20000086,0x20000087,0x20000088,0x20000089,0x2000008a,0x2000008b,0x200002fc+0x30,0x200002fc+0x31,0x200002fc+0x32,0x200002fc+0x33}
# heater on/off (control struct at 0x20005800 here: +2 enable flag, +0x0C and +0x64 controller state) and the sleep timer
odd=[a for a,_ in writes if int(a,16) not in allowed and not 0x20001100<=int(a,16)<0x2000111c and not 0x20000100<=int(a,16)<0x20000140 and not 0x20005800<=int(a,16)<0x20005900]
print('unexpected writes:',odd or 'none'); assert not odd
out=Image.new('RGB',(640,len(shots)*170),(60,60,60))
for i,im in enumerate(shots): out.paste(im,(0,i*170))
out.save(root/'build/emu_tools_cycle.png')

# --- heater: on in the Level page while heating (mode 1), off again on the next page; standby (mode 3) wakes up
W(0x20000034,'<I',0x20000280); W(0x20000284,'<i',330)   # saved setpoint
W(0x20000230+0x10,'<i',300)                              # sleep time setting
for pid in (0x2000580c,0x20005864): W(pid+0x20,'<II',0x20005a00,0x20005a04)   # controller input/output pointers
W(0x20000098,'<I',0x200002fc)   # status pointer
MODE=0x200002fc+0x2a; HEAT=0x20005802; TIMER=0x200002fc+0x30
def tools(mode):
    W(MODE,'<B',mode); W(HEAT,'<B',0); W(TIMER,'<i',0); W(0x20000038,'<I',8); W(0x20000086,'<B',0); keys(); disp('v')
    keys(1); disp('lvl'); keys(); disp('lvl')
for mode,want in ((1,1),(0,0),(4,0)):
    tools(mode); got=mu.mem_read(HEAT,1)[0]
    print(f'mode {mode}: heater in Level page', 'on' if got else 'off'); assert got==want
    if mode==1:
        assert struct.unpack('<i',mu.mem_read(TIMER,4))[0]==300, 'sleep timer restarted'
        heat_shot=grab()
        keys(1); disp('debug'); assert mu.mem_read(HEAT,1)[0]==0, 'heater off again on the Debug page'
    keys(0,1); disp('x')
tools(3); assert mu.mem_read(MODE,1)[0]==1 and mu.mem_read(HEAT,1)[0]==1 and struct.unpack('<f',mu.mem_read(0x200058b8,4))[0]==330.0
print('mode 3 (standby): woken to mode 1 at the 330 C setpoint'); keys(0,1); disp('x'); W(MODE,'<B',0)

import math
# --- rotation guard
mu.mem_write(0x0800d568,b'\x70\x47')
ent=[]
mu.hook_add(UC_HOOK_CODE,lambda uc,a,s,u: ent.append(1),begin=0x0800d568,end=0x0800d568)
for pg in (0xA1,0xA0,0xA2):
    ent.clear(); W(0x20000086,'<B',pg); mu.reg_write(UC_ARM_REG_SP,0x20004d00); mu.emu_start(0x08011fd6|1,0x08011fdc,count=50)
    print(f'page {pg:#x}: auto-rotation', 'RUNS' if ent else 'skipped'); assert bool(ent)==(pg!=0xA1)
# --- plumb screens
W(0x20000088,'<hh',0,0); shots=[]
for acc in ([3990,280,-140],[4000,0,0],[-120,30,-4010],[2800,2800,300]):
    ACC[:]=acc; W(0x20000038,'<I',8); W(0x20000086,'<B',0); keys(); disp('v')
    if not shots: shots.append(grab())
    keys(1); disp('lvl'); keys(); disp('lvl'); shots.append(grab())
    keys(0,1); disp('x')
    d=max(range(3),key=lambda i:abs(acc[i])); o=[acc[i] for i in range(3) if i!=d]
    print(acc,'expected tilt from vertical %.1f deg'%math.degrees(math.atan2(math.hypot(*o),abs(acc[d]))))
out=Image.new('RGB',(640,len(shots)*170),(60,60,60))
for i,im in enumerate(shots): out.paste(im,(0,i*170))
shots.append(heat_shot)
out=Image.new('RGB',(640,len(shots)*170),(60,60,60))
for i,im in enumerate(shots): out.paste(im,(0,i*170))
out.save(root/'build/emu_plumb.png'); print('screenshots in build/')
