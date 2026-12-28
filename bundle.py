from engine import *

# Package the loader separately. Supply a trusted standalone Payload archive on a clean build.
out=Path(sys.argv[1])
out.mkdir(parents=True,exist_ok=True)
loader=out/'loader.zip'
if len(sys.argv)>2:
    with zipfile.ZipFile(sys.argv[2]) as src, zipfile.ZipFile(loader,'w',zipfile.ZIP_DEFLATED) as z:
        for n in src.namelist():
            if n.startswith('Payload/') and not n.startswith('Payload/'+PL) and not n.endswith('/'):
                z.writestr(safe(n[8:]),src.read(n))
    (out/'loader.sha256').write_text(sha(loader.read_bytes()))
check(loader.exists() and sha(loader.read_bytes())==(out/'loader.sha256').read_text().strip(),'Supply loader.zip and loader.sha256 or run bundle.py . <standalone.zip>')
