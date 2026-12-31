import hashlib, io, json, os, re, subprocess, sys, uuid, zipfile
from pathlib import Path
from version import APP_VERSION

PACKAGE_FORMAT = 1
GAME_BUILD = 27542405
RELEASE_PAGE = 'https://github.com/muhammad-sarosh/BeastManager/releases/latest'

ROOT = Path(sys.executable if getattr(sys,'frozen',False) else __file__).resolve().parent
RESOURCES = ROOT
APPIMAGE = None
if sys.platform=='linux' and getattr(sys,'frozen',False) and os.getenv('APPIMAGE'):
    APPIMAGE = Path(os.environ['APPIMAGE']).resolve()
    ROOT = Path(os.environ.get('XDG_DATA_HOME') or Path.home()/'.local/share')/'BeastManager'
    ROOT.mkdir(parents=True,exist_ok=True)
DATA = ROOT/'data'

def release_name(v):
    suffix='Linux-x86_64.AppImage' if APPIMAGE else 'Windows.zip'
    return f'BeastManager-{v}-{suffix}'

def native_env():
    env=dict(os.environ, PYINSTALLER_RESET_ENVIRONMENT='1')
    if sys.platform=='linux' and getattr(sys,'frozen',False):
        for key in ('APPDIR','APPIMAGE','QT_PLUGIN_PATH','QML2_IMPORT_PATH','QT_QPA_PLATFORM_PLUGIN_PATH','LD_LIBRARY_PATH'):
            env.pop(key,None)
        if env.get('LD_LIBRARY_PATH_ORIG'):
            env['LD_LIBRARY_PATH']=env['LD_LIBRARY_PATH_ORIG']
    return env

PL = 'BepInEx/plugins/'
VER = r'\d+\.\d+\.\d+'
ID = r'[a-z0-9][a-z0-9.-]{0,70}'
def check(ok,msg):
    if not ok: raise ValueError(msg)

def detect():
    roots = [Path.home()/'.steam/steam', Path.home()/'.local/share/Steam', Path.home()/'.var/app/com.valvesoftware.Steam/.local/share/Steam']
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
    check(isinstance(m,dict) and all(k in m for k in ('id','version','name','scope')),
          'mod.json needs id, version, name and scope')
    check(type(m.get('format')) is int and m['format']==PACKAGE_FORMAT and
          type(m.get('gameBuild')) is int and m['gameBuild']==GAME_BUILD,
          f'Requires format {PACKAGE_FORMAT} for build {GAME_BUILD}')
    check(isinstance(m['id'],str) and isinstance(m['version'],str) and
          isinstance(m.get('requires',{}),dict),'Invalid ID, version or dependencies')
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
        for key in ('mod.json','icon.png'):
            check(z.namelist().count(key)<=1,'Duplicate '+key)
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
        else: raise ValueError('A root mod.json is required')
        # A broken optional update source must not block a trusted manual import.
        # Automated downloads still require an exact source match after unpacking.
        try:
            source(m)
        except (KeyError, TypeError, ValueError, AttributeError):
            m.pop('updates',None)
        m.pop('iconHash',None)
        if 'icon.png' in z.namelist():
            icon=z.read('icon.png')
            check(len(icon)<=2_000_000 and icon.startswith(b'\x89PNG\r\n\x1a\n') and
                  all(0<int.from_bytes(icon[i:i+4],'big')<=1024 for i in (16,20)),'Invalid or oversized PNG')
            m['iconHash']=sha(icon)
        if expected:
            check((expected['id'],expected['version'])==(m['id'],m['version']),'Unexpected package identity')

        return m,files

from urllib.parse import urlsplit, quote
from urllib.request import Request, build_opener, HTTPRedirectHandler

def https(url):
    u=urlsplit(url)
    if u.scheme!='https' or not u.hostname or u.username or u.password or '\\' in url:
        raise ValueError('A public HTTPS URL is required')
    return url

def source(m):
    u=m.get('updates')
    if u is None: return {}
    p=u['provider']
    if p in ('github','gitlab'):
        repo=u['repository']
        check(re.fullmatch(r'[\w.-]+(?:/[\w.-]+)+',repo) and not {'.','..'}.intersection(repo.split('/')),'Invalid repository')
        check(isinstance(u['asset'],str) and u['asset'].endswith('.zip'),'Expected ZIP asset')
    elif p=='custom': https(u['url'])
    elif p=='nexus':
        check(re.fullmatch('[a-z0-9-]+',u['game']) and type(u['modId']) is int and u['modId']>0,'Invalid Nexus source')
    else: raise ValueError('Unsupported update provider')
    return u

def homepage(u):
    p=u.get('provider')
    if p=='nexus': return f"https://www.nexusmods.com/{u['game']}/mods/{u['modId']}"
    if p=='custom': return u['url']
    if p: return 'https://'+p+'.com/'+u['repository']
    return ''

class Redirect(HTTPRedirectHandler):
    def redirect_request(self,req,fp,code,msg,headers,newurl):
        if req.has_header('Apikey'): raise ValueError('Unexpected Nexus redirect')
        return super().redirect_request(req,fp,code,msg,headers,https(newurl))

def download(url,limit=160_000_000,headers=None):
    req=Request(https(url),headers=headers or {})
    with build_opener(Redirect).open(req,timeout=15) as r:
        raw=r.read(limit+1)
        check(len(raw)<=limit,'Download too large')
        return raw

def version(v):
    check(re.fullmatch(VER,v),'Use a three-part version')
    return tuple(map(int,v.split('.')))

def latest_manager():
    """Only advertise official stable releases with a compatible build."""
    data=json.loads(download('https://api.github.com/repos/muhammad-sarosh/BeastManager/releases/latest',2_000_000))
    if data.get('draft') or data.get('prerelease'): return None
    v=data['tag_name'].removeprefix('v')
    if version(v)<=version(APP_VERSION): return None
    check(any(a['name']==release_name(v) for a in data['assets']),
          'The latest release has no compatible download yet')
    return v

def latest(m):
    u=source(m)
    p=u['provider']
    digest=url=None
    if p=='custom':
        info=json.loads(download(u['url'],1_000_000))
        v=info['version']
        url=https(info['download'])
        digest='sha256:'+info['sha256'].lower()
        check(re.fullmatch('sha256:[0-9a-f]{64}',digest),'Invalid SHA-256')
    elif p=='nexus':
        key=os.getenv('NEXUS_API_KEY')
        check(key,'Set NEXUS_API_KEY for version checks or visit the mod page')
        info=json.loads(download(f"https://api.nexusmods.com/v1/games/{u['game']}/mods/{u['modId']}.json",2_000_000,
            {'apikey':key,'Application-Name':'Chained Beasts Mod Manager','Application-Version':APP_VERSION}))
        v=info['version']
    else:
        github=p=='github'
        repo=u['repository']
        endpoint=('https://api.github.com/repos/'+repo+'/releases/latest' if github else
                  'https://gitlab.com/api/v4/projects/'+quote(repo,safe='')+'/releases/permalink/latest')
        info=json.loads(download(endpoint,2_000_000))
        v=info['tag_name'].removeprefix('v')
        assets=info['assets'] if github else info['assets']['links']
        name=u['asset'].replace('{version}',v)
        a=next((a for a in assets if a['name']==name),None)
        check(a,'No matching asset '+name)
        url=https(a.get('browser_download_url') or a.get('direct_asset_url') or a['url'])
        digest=a.get('digest')
    if version(v)>version(m['version']):
        return dict(id=m['id'],version=v,url=url,digest=digest,source=u,previous=m['version'])

def retrieve(release):
    data=download(release['url'])
    if release['digest']: check('sha256:'+sha(data)==release['digest'],'Release checksum mismatch')
    meta,_=unpack(data,release)
    check(source(meta)==release['source'],'Source changed. Review the new ZIP manually.')
    return data

def vanilla():
    steam='steam'
    if os.name=='nt':
        import winreg
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER,r'Software\Valve\Steam') as key:
            steam=winreg.QueryValueEx(key,'SteamExe')[0]
    args=[steam]
    if sys.platform=='linux':
        import shutil
        if not shutil.which('steam') and shutil.which('flatpak'):
            args=['flatpak','run','com.valvesoftware.Steam']
    subprocess.Popen(args+['-applaunch','3569420','--doorstop-enabled','false'],env=native_env())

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
        if not p.exists() or sha(p.read_bytes())!=key: atomic(p,b)
        return key
    def read(self,key):
        check(re.fullmatch('[0-9a-f]{64}',key),'Invalid storage key')
        b=(self.base/'storage'/key).read_bytes()
        check(sha(b)==key,'Damaged storage')
        return b
    def add(self,b,expected=None):
        m,files=unpack(b,expected)
        if 'iconHash' in m:
            with zipfile.ZipFile(io.BytesIO(b)) as z: self.blob(z.read('icon.png'))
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
            running=False
            for path in Path('/proc').glob('[0-9]*/comm'):
                try:
                    if 'chainedbeasts' in path.read_text(errors='ignore').lower():
                        running=True
                        break
                except (FileNotFoundError,PermissionError,ProcessLookupError):
                    continue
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
    def inspect_import(self,files):
        tracked={n.casefold() for mod in self.s['mods'].values() for n in mod['files']}
        same=True
        conflicts={}
        for n,data in files.items():
            path=self.path(n)
            digest=sha(path.read_bytes()) if path.is_file() else None
            if digest!=sha(data):
                same=False
                if digest is not None and n.casefold() not in tracked:
                    conflicts[n]=digest
        return same,conflicts

    def backup_import(self,approved):
        from datetime import datetime
        stamp=datetime.now().strftime('%Y%m%d-%H%M%S-%f')
        dest=self.base/'backups'/('before-import-'+stamp+'.zip')
        buf=io.BytesIO()
        with zipfile.ZipFile(buf,'w',zipfile.ZIP_DEFLATED) as archive:
            for n,h in approved.items():
                archive.writestr(n,self.read(h))
        atomic(dest,buf.getvalue())
        with zipfile.ZipFile(dest) as archive:
            check(all(sha(archive.read(n))==h for n,h in approved.items()),'Backup verification failed')

    def commit(self,changes,observed=None,approved=None):
        self.guard()
        before=self.snapshot(changes)
        for n,h in (observed or {}).items():
            check(before[n]==h,'File changed while installing. Retry the import: '+n)
        if approved:
            for n,h in approved.items():
                check(n.startswith(PL) and before.get(n)==h and changes.get(n),'File changed since confirmation: '+n)
            self.backup_import(approved)
        old=json.loads(self.state.read_bytes()) if self.state.exists() else dict(game=str(self.game),mods={},profiles={'Default':[]},current='Default',owned={})
        check(old['game']==str(self.game),'Game location changed')
        delta={n:h for n,h in changes.items() if before[n]!=h}
        if not delta and old==self.s: return
        undo=self.base/'undo.json'
        previous=undo.read_bytes() if undo.exists() else None
        # Validate staged content before touching game files or replacing Undo.
        for h in set(delta.values())-{None}: self.read(h)
        written=[]
        try:
            atomic(undo,json.dumps([old,{n:before[n] for n in delta},delta]).encode())
            for n,h in delta.items():
                self.write({n:h})
                written.append(n)
            self.save()
        except Exception:
            self.s=old
            # A locked destination was never written. Don't let it block rollback.
            self.write({n:before[n] for n in reversed(written)})
            if previous is None: undo.unlink(missing_ok=True)
            else: atomic(undo,previous)
            raise
    def restore(self):
        check((self.base/'undo.json').exists(),'There is no change to undo yet.')
        old,before,after=json.loads((self.base/'undo.json').read_bytes())
        check(old['game']==str(self.game) and self.snapshot(after)==after,'Files changed since backup')
        self.s=old
        self.commit(before)
    def apply(self,enable_loader=False,extra=None,approved=None,expected_configs=None):
        wanted=self.plan()
        changes=extra or {}
        paths=set(wanted)|set(self.s['owned'])
        check(len({n.casefold() for n in paths})==len(paths),'Plugin path case changed. Keep the original capitalization.')
        observed=self.snapshot(sorted(paths))
        for n,h in observed.items():
            if approved and n in approved:
                check(n in wanted and n not in self.s['owned'] and h==approved[n],'File changed since confirmation: '+n)
                changes[n]=wanted[n]
                continue
            check(h in (self.s['owned'].get(n),wanted.get(n)) or h is None,'External file conflict: '+n)
            changes[n]=wanted.get(n)
        self.s['owned']=wanted
        if enable_loader or self.active:
            n='doorstop_config.ini'
            if n in changes or self.path(n).exists():
                b=self.read(changes[n]) if n in changes else self.path(n).read_bytes()
                b,count=re.subn(rb'(?im)^enabled[ \t]*=[ \t]*(true|false)',b'enabled = true',b,count=1)
                check(count,'Unknown Doorstop configuration')
                changes[n]=self.blob(b)
            else: raise ValueError('Install BepInEx first.')
        observed.update(expected_configs or {})
        self.commit(changes,observed,approved)
    def framework(self):
        b=(RESOURCES/'loader.zip').read_bytes()
        check(sha(b)==(RESOURCES/'loader.sha256').read_text().strip(),'Invalid loader archive')
        changes={}
        with zipfile.ZipFile(io.BytesIO(b)) as z:
            for n in z.namelist():
                p=self.path(n)
                if p.exists():
                    if n.startswith(('BepInEx/config/','BepInEx/interop/')) or n=='doorstop_config.ini': continue
                    check(sha(p.read_bytes())==sha(z.read(n)),'Framework conflict: '+n)
                else: changes[n]=self.blob(z.read(n))
        return changes
