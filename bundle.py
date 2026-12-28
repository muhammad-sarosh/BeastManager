from engine import *
out=Path(sys.argv[1])
out.mkdir(parents=True,exist_ok=True)
src=ROOT.parent/'Chained Beasts Presets'
with zipfile.ZipFile(src/'ChainedBeasts-Presets-1.3.1-Standalone.zip') as z, zipfile.ZipFile(out/'loader.zip','w',zipfile.ZIP_DEFLATED,compresslevel=1) as w:
    for n in z.namelist():
        if n.startswith('Payload/') and not n.startswith('Payload/'+PL) and not n.endswith('/'):
            w.writestr(n[8:],z.read(n))
(out/'loader.sha256').write_text(sha((out/'loader.zip').read_bytes()))
for m,p in zip(REG,[ROOT.parent/'Chained Beasts Mod 2',src]):
    b=(p/m['asset'].format(**m)).read_bytes()
    _,files=unpack(b,m)
    with zipfile.ZipFile(out/(m['id']+'.zip'),'w',zipfile.ZIP_DEFLATED) as z:
        z.writestr('mod.json',json.dumps(m))
        for n,x in files.items(): z.writestr(n,x)
print(detect())
