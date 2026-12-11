#!/usr/bin/env python3
"""Pack the compiled Tools screen (tools-screen/tools.elf) into src/patch-data.json.
Usage: python scripts/pack_tools_screen.py path/to/stock/t90.atk   (V217)"""
import struct,subprocess,json,base64,zlib,sys,pathlib,tempfile,os
root=pathlib.Path(__file__).resolve().parent.parent
if len(sys.argv)!=2: sys.exit(__doc__)
atk=open(sys.argv[1],'rb').read(); assert atk[:6]==bytes([8,2,10,1,0xA0,0x20]), 'not an .atk file'
tmp=tempfile.mkdtemp()
B=0x08005000
E=str(root/'tools-screen/tools.elf')
subprocess.run(['arm-none-eabi-objcopy','-O','binary','-j','.text',E,os.path.join(tmp,'cave.bin')],check=True)
subprocess.run(['arm-none-eabi-objcopy','-O','binary','-j','.text2',E,os.path.join(tmp,'cave2.bin')],check=True)
blob=open(os.path.join(tmp,'cave.bin'),'rb').read(); blob2=open(os.path.join(tmp,'cave2.bin'),'rb').read()
sym={l.split()[2]:int(l.split()[0],16) for l in subprocess.run(['arm-none-eabi-nm',E],capture_output=True,text=True).stdout.splitlines() if len(l.split())==3}
CAVE=0x0801E8A0; CAVE2=0x0801677C
assert sym['tools_screen']==CAVE and CAVE+len(blob)<=0x0801F000-16 and sym['rot_guard']==CAVE2 and CAVE2+len(blob2)<=0x080168C8
def bl(src,dst):
    off=dst-(src+4); S=1 if off<0 else 0; off&=0x1FFFFFF
    I1=(off>>23)&1; I2=(off>>22)&1; J1=(1-I1)^S; J2=(1-I2)^S
    return struct.pack('<HH',0xF000|(S<<10)|((off>>12)&0x3ff),0xD000|(J1<<13)|(J2<<11)|((off>>1)&0x7ff))
p=bytes(b^0xFF for b in atk[13:])
PD=root/'src/patch-data.json'
assert zlib.crc32(p)==json.load(open(PD))['stock_crc'], 'this is not the stock V217 firmware'
assert p[0x08011fd8-B:0x08011fdc-B]==bl(0x08011fd8,0x0800d568)
d=json.load(open(PD))
ui=0x080173e4-B; lab=p.find(b'16.Ver Info\x00'); c2=CAVE2-B
d['tools']={'cave':CAVE-B,'blob':base64.b64encode(blob).decode(),'patches':[
 [ui,p[ui:ui+4].hex(),struct.pack('<I',sym['tools_screen']|1).hex()],
 [lab,b'16.Ver Info'.hex(),(b'16.Tools'+b'\0'*3).hex()],
 [0x08011fd8-B,p[0x08011fd8-B:0x08011fdc-B].hex(),bl(0x08011fd8,sym['rot_guard']).hex()],
 [c2,p[c2:c2+len(blob2)].hex(),blob2.hex()]]}
# no option region may overlap a tools patch
spans=[]
for k,v in d['regions'].items():
    for a,l in (v if isinstance(v[0],list) else [v]): spans.append((k,a,l))
for x in d['sites'].values(): spans+= [('color',a,4) for a in x]
spans+= [('tbl',a,2) for a in d['table_c638']]+[('snap',d['snap'],8),('rot',d['rot'],2)]
for o,s,n in d['tools']['patches']:
    L=len(s)//2
    for k,a,l in spans: assert a+l<=o or a>=o+L, ('overlap',k,hex(a+B),hex(o+B))
m=bytearray(p)
for k,a,l in spans: m[a:a+l]=b'\0'*l
for o,s,n in d['tools']['patches']: m[o:o+len(s)//2]=b'\0'*(len(s)//2)
d['masked_crc']=zlib.crc32(bytes(m)); json.dump(d,open(PD,'w')); print('packed',len(blob),len(blob2),'ends',hex(CAVE+len(blob)))
