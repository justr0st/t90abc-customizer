#!/usr/bin/env python3
"""Pack the compiled Tools screen (tools-screen/tools.elf) into src/patch-data.json.
Usage: python scripts/pack_tools_screen.py path/to/stock/t90.atk   (V217)"""
import struct,subprocess,base64,sys,tempfile,os
from patchlib import B,bl,finish,load,root
if len(sys.argv)!=2: sys.exit(__doc__)
p,d=load(sys.argv[1])
tmp=tempfile.mkdtemp()
E=str(root/'tools-screen/tools.elf')
subprocess.run(['arm-none-eabi-objcopy','-O','binary','-j','.text',E,os.path.join(tmp,'cave.bin')],check=True)
subprocess.run(['arm-none-eabi-objcopy','-O','binary','-j','.text2',E,os.path.join(tmp,'cave2.bin')],check=True)
blob=open(os.path.join(tmp,'cave.bin'),'rb').read(); blob2=open(os.path.join(tmp,'cave2.bin'),'rb').read()
sym={l.split()[2]:int(l.split()[0],16) for l in subprocess.run(['arm-none-eabi-nm',E],capture_output=True,text=True).stdout.splitlines() if len(l.split())==3}
CAVE=0x0801E8A0; CAVE2=0x0801677C
assert sym['tools_screen']==CAVE and CAVE+len(blob)<=0x0801F000-16 and sym['rot_guard']==CAVE2 and CAVE2+len(blob2)<=0x080168C8
assert p[0x08011fd8-B:0x08011fdc-B]==bl(0x08011fd8,0x0800d568)
ui=0x080173e4-B; lab=p.find(b'16.Ver Info\x00'); c2=CAVE2-B
d['tools']={'cave':CAVE-B,'blob':base64.b64encode(blob).decode(),'patches':[
 [ui,p[ui:ui+4].hex(),struct.pack('<I',sym['tools_screen']|1).hex()],
 [lab,b'16.Ver Info'.hex(),(b'16.Tools'+b'\0'*3).hex()],
 [0x08011fd8-B,p[0x08011fd8-B:0x08011fdc-B].hex(),bl(0x08011fd8,sym['rot_guard']).hex()],
 [c2,p[c2:c2+len(blob2)].hex(),blob2.hex()]]}
finish(d,p); print('packed',len(blob),len(blob2),'ends',hex(CAVE+len(blob)))
