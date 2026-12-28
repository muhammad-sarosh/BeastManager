import hashlib, io, json, os, re, subprocess, sys, uuid, zipfile
from pathlib import Path
from urllib.request import urlopen

ROOT = Path(sys.executable if getattr(sys,'frozen',False) else __file__).resolve().parent
DATA = ROOT/'data'
REG = json.loads((Path(__file__).parent/'registry.json').read_text('utf-8-sig'))
PL = 'BepInEx/plugins/'
VER = r'\d+\.\d+\.\d+'
ID = r'[a-z0-9][a-z0-9.-]{0,70}'
def check(ok,msg):
    if not ok: raise ValueError(msg)

def detect():
    roots = [Path.home()/'.steam/steam', Path.home()/'.local/share/Steam']
    if os.name=='nt':
        import winreg
        try:
            roots.append(Path(winreg.QueryValueEx(winreg.OpenKey(winreg.HKEY_CURRENT_USER,r'Software\Valve\Steam'),'SteamPath')[0]))
        except OSError: pass
        roots += [Path(c+':/Steam') for c in 'CDEFS']+[Path('C:/Program Files (x86)/Steam')]
    for root in roots.copy():
        v = root/'steamapps/libraryfolders.vdf'
        if v.exists():
            roots += [Path(x.replace('\\\\','\\')) for x in re.findall(r'"path"\s+"([^"]+)"',v.read_text(errors='ignore'))]
    for root in roots:
        p=root/'steamapps/common/Chained Beasts'
        if (p/'ChainedBeasts.exe').is_file(): return str(p)
    return ''

def sha(b): return hashlib.sha256(b).hexdigest()
def atomic(path,b):
    path.parent.mkdir(parents=True,exist_ok=True)
    tmp=path.with_name(uuid.uuid4().hex+'.tmp')
    try:
        tmp.write_bytes(b)
        tmp.replace(path)
    finally: tmp.unlink(missing_ok=True)

def safe(name):
    for s in name.split('/'):
        check(re.fullmatch(r'[\w. +()-]{1,120}',s) and not s.endswith((' ','.')) and
              not re.fullmatch(r'(?i)(con|prn|aux|nul|com\d|lpt\d)(\..*)?',s),'Unsafe path '+name)
    return name

def validate(m):
    check(re.fullmatch(ID,m['id']) and re.fullmatch(VER,m['version']) and
          isinstance(m['name'],str) and 0<len(m['name'])<=80 and
          m['scope'] in ('everyone','local','host'),'Invalid mod metadata')
    for k,v in m.get('requires',{}).items():
        check(re.fullmatch(ID,k) and re.fullmatch(VER,v),'Invalid dependency')
    configs=m.get('configs',[])
    check(isinstance(configs,list) and all(isinstance(c,str) and safe(c).endswith('.cfg') and '/' not in c for c in configs),'Expected config filenames ending in .cfg')
    return m

def unpack(raw, expected=None):
    with zipfile.ZipFile(io.BytesIO(raw)) as z:
        check(len(z.infolist())<6000 and sum(i.file_size for i in z.infolist())<600_000_000,'Package too large')
        files={}
        seen=set()
        for i in z.infolist():
            if i.is_dir(): continue
            n=i.filename.removeprefix('Payload/')
            if not n.startswith(PL): continue
            safe(n)
            check(n.lower() not in seen,'Duplicate file')
            seen.add(n.lower())
            files[n]=z.read(i)
        check(any(n.lower().endswith('.dll') for n in files),'No plugin DLL under '+PL)
        if 'mod.json' in z.namelist():
            m=validate(json.loads(z.read('mod.json')))
            check(isinstance(m.get('description',''),str) and len(m.get('description',''))<=300,'Invalid description')
        else:
            check(expected and expected.get('dll') and expected['id'] in ('couch-online','presets'),'A root mod.json is required.')
            item=next((r for r in REG if r.get('dll') and set(files)=={PL+r['dll']}),None)
            check(item,'Include a root mod.json for third-party plugins.')
            check(expected['version']==item['version'],'New releases must include mod.json')
            m=dict(item)
            m['version']=expected['version']
        if expected:
            check((expected['id'],expected['version'])==(m['id'],m['version']),'Unexpected package identity')
        check(m.get('gameBuild')==27542405 and m.get('format')==1,'Requires format 1 for build 27542405')
        return m,files

def download(url):
    check(url.startswith('https://'),'HTTPS required')
    with urlopen(url,timeout=25) as r:
        raw=r.read(160_000_001)
        check(len(raw)<=160_000_000,'Download too large')
        return raw

def latest(m):
    try:
        info=json.loads(download('https://api.github.com/repos/'+m['repo']+'/releases/latest'))
    except Exception as e:
        if getattr(e,'code',None)==404: raise ValueError('No public release found') from e
        raise
    v=info['tag_name'].lstrip('v')
    a=next((a for a in info['assets'] if a['name']==m['asset'].format(version=v)),None)
    check(a and re.fullmatch(VER,v),'No matching release for '+m['name'])
    return dict(m,version=v,url=a['browser_download_url'],digest=a.get('digest'))

def compare(local,remote):
    return [k+'   '+local.get(k,'missing')+' / '+remote.get(k,'missing')
            for k in sorted(local.keys()|remote.keys()) if local.get(k)!=remote.get(k)]

class Manager:
    def __init__(self,base=DATA):
        self.base=base
        self.state=base/'state.json'
        self.s=json.loads(self.state.read_bytes()) if self.state.exists() else dict(game=detect(),mods={},profiles={'Default':[]},current='Default',owned={})
        self.game=Path(self.s['game'])
    def save(self):
        atomic(self.state,json.dumps(self.s,indent=2).encode())
    def blob(self,b):
        key=sha(b)
        p=self.base/'storage'/key
        if not p.exists(): atomic(p,b)
        return key
    def read(self,key):
        check(re.fullmatch('[0-9a-f]{64}',key),'Invalid storage key')
        b=(self.base/'storage'/key).read_bytes()
        check(sha(b)==key,'Damaged storage')
        return b
    def add(self,b,expected=None):
        m,files=unpack(b,expected)
        self.s['mods'][m['id']]=dict(m,files={n:self.blob(x) for n,x in files.items()})
        return m['id']
    @property
    def active(self): return self.s['profiles'][self.s['current']]
    def plan(self):
        result={}
        mods=self.s['mods']
        for profile,ids in self.s['profiles'].items():
            for k in ids:
                for d,v in mods[k].get('requires',{}).items():
                    check(d in ids and mods[d]['version']==v,profile+' requires '+d+' '+v+' for '+k)
        for k in self.active:
            m=mods[k]
            for n,h in m['files'].items():
                check(n.lower() not in result,'Conflicting file '+n)
                result[n.lower()]=(n,h)
        return dict(result.values())
    def path(self,n):
        p=self.game/safe(n)
        check(p.resolve().is_relative_to(self.game.resolve()) and not p.is_symlink(),'Unsafe destination')
        return p
    def guard(self):
        check(self.s['game'] and (self.game/'ChainedBeasts.exe').is_file(),'Choose the game folder in Settings.')
        if os.name=='nt':
            running=b'chainedbeasts.exe' in subprocess.check_output(['tasklist','/FI','IMAGENAME eq ChainedBeasts.exe'],creationflags=0x08000000).lower()
        else:
            running=any('chainedbeasts' in p.read_text(errors='ignore').lower() for p in Path('/proc').glob('[0-9]*/comm') if p.exists())
        check(not running,'Close Chained Beasts first.')
        check(sha((self.game/'GameAssembly.dll').read_bytes())=='aaf09f7000da65742bf7f26cccbb64d77dfdfcf829e373ce1f238598d111b1b3','Requires Steam build 27542405.')
        check(sha((self.game/'ChainedBeasts_Data/il2cpp_data/Metadata/global-metadata.dat').read_bytes())=='2eb1233fc429842679c84c427a8e64a2da27ab8ccd289af41f5ac58c96ff35bf','Game metadata mismatch')
    def snapshot(self,changes):
        return {n:self.blob(self.path(n).read_bytes()) if self.path(n).exists() else None for n in changes}
    def write(self,changes):
        for n,h in changes.items():
            p=self.path(n)
            if h is None: p.unlink(missing_ok=True)
            else: atomic(p,self.read(h))
    def commit(self,changes):
        self.guard()
        before=self.snapshot(changes)
        old=json.loads(self.state.read_bytes()) if self.state.exists() else dict(game=str(self.game),mods={},profiles={'Default':[]},current='Default',owned={})
        check(old['game']==str(self.game),'Game location changed')
        delta={n:h for n,h in changes.items() if before[n]!=h}
        if delta or old!=self.s:
            atomic(self.base/'undo.json',json.dumps([old,{n:before[n] for n in delta},delta]).encode())
        try:
            self.write(delta)
            self.save()
        except Exception:
            self.write({n:before[n] for n in delta})
            raise
    def restore(self):
        old,before,after=json.loads((self.base/'undo.json').read_bytes())
        check(old['game']==str(self.game) and self.snapshot(after)==after,'Files changed since backup')
        self.s=old
        self.commit(before)
    def apply(self,mode=None,extra=None):
        wanted=self.plan()
        changes=extra or {}
        for n,h in self.snapshot(set(wanted)|set(self.s['owned'])).items():
            check(h in (self.s['owned'].get(n),wanted.get(n)) or h is None,'External file conflict: '+n)
            changes[n]=wanted.get(n)
        self.s['owned']=wanted
        if mode is not None:
            n='doorstop_config.ini'
            if self.path(n).exists():
                b=self.path(n).read_bytes()
                b,count=re.subn(rb'(?im)^enabled[ \t]*=[ \t]*(true|false)',b'enabled = '+(b'true' if mode else b'false'),b,count=1)
                check(count,'Unknown Doorstop configuration')
                changes[n]=self.blob(b)
            elif mode: raise ValueError('Install BepInEx first.')
        self.commit(changes)
    def framework(self):
        b=(ROOT/'loader.zip').read_bytes()
        check(sha(b)==(ROOT/'loader.sha256').read_text().strip(),'Invalid loader archive')
        changes={}
        with zipfile.ZipFile(io.BytesIO(b)) as z:
            for n in z.namelist():
                p=self.path(n)
                if p.exists():
                    if n.startswith(('BepInEx/config/','BepInEx/interop/')) or n=='doorstop_config.ini': continue
                    check(sha(p.read_bytes())==sha(z.read(n)),'Framework conflict: '+n)
                else: changes[n]=self.blob(z.read(n))
        return changes
