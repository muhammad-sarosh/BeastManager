"""Portable profile manifests, verified package staging and transactional activation."""
import copy
import io
import ipaddress
import json
import re
import socket
import zipfile
from http.client import HTTPSConnection
from urllib.request import build_opener, HTTPSHandler, ProxyHandler
from urllib.parse import quote

from engine import (PL, ID, VER, Redirect, atomic, check, https, safe,
                    sha, source, unpack)

CONFIG = 'BepInEx/config/'
MAX_PROFILE = 12_000_000
MAX_ZIP = 160_000_000


class PublicConnection(HTTPSConnection):
    """Resolve once per hop and connect only to public addresses, keeping TLS hostname checks."""
    def connect(self):
        connect = self._create_connection

        def public(address, *args, **kwargs):
            host, port = address
            addresses = socket.getaddrinfo(host, port, type=socket.SOCK_STREAM)
            for family, _, _, _, addr in addresses:
                ip = ipaddress.ip_address(addr[0])
                check(ip.is_global and not ip.is_multicast, 'Non-public download address')
            return connect((addresses[0][4][0], port), *args, **kwargs)

        self._create_connection = public
        super().connect()


class PublicHTTPS(HTTPSHandler):
    def https_open(self, req):
        return self.do_open(PublicConnection, req, context=self._context)


def fetch(url, limit):
    with build_opener(ProxyHandler({}), Redirect, PublicHTTPS).open(https(url), timeout=15) as response:
        raw = response.read(limit+1)
        check(len(raw) <= limit, 'Download too large')
        return raw


def fingerprint(files):
    return sha(json.dumps(files, sort_keys=True, separators=(',', ':')).encode())


def origin(doc, key):
    try:
        src = source({'updates': doc['sources'].get(key)})
        return src if isinstance(src, dict) else {}
    except (KeyError, TypeError, ValueError, AttributeError):
        return {}


def reason(doc, key):
    src = origin(doc, key)
    if not src:
        return 'Invalid source' if doc['sources'].get(key) else 'No download source'
    if src['provider'] == 'nexus':
        return 'Nexus requires a manual download'
    return ''


def matches(doc, key, mod):
    return (mod is not None and mod['version'] == doc['mods'][key] and
            (key not in doc['hashes'] or fingerprint(mod['files']) == doc['hashes'][key]))


def verify(doc, key, raw):
    meta, files = unpack(raw, dict(id=key, version=doc['mods'][key]))
    check(matches(doc, key, dict(meta, files={n:sha(b) for n,b in files.items()})),
          'Plugin files differ from the shared build')
    return meta


def exact(doc, key):
    src = origin(doc, key)
    v = doc['mods'][key]
    provider = src['provider']
    if provider == 'custom':
        info = json.loads(fetch(src['url'], 1_000_000))
        check(info['version'] == v, 'Feed does not offer this version')
        url, digest = info['download'], 'sha256:'+info['sha256'].lower()
    else:
        repo = src['repository']
        github = provider == 'github'
        base = ('https://api.github.com/repos/'+repo+'/releases/' if github else
                'https://gitlab.com/api/v4/projects/'+quote(repo, safe='')+'/releases/')
        tags = (['tags/v'+v, 'tags/'+v, 'latest'] if github else
                ['v'+v, v, 'permalink/latest'])
        for tag in tags:
            try:
                info = json.loads(fetch(base+tag, 2_000_000))
                if info['tag_name'].removeprefix('v') == v and not info.get('draft'):
                    break
            except (OSError, KeyError, ValueError):
                continue
        else:
            raise ValueError('Exact release unavailable')
        assets = info['assets'] if github else info['assets']['links']
        name = src['asset'].replace('{version}', v)
        asset = next((a for a in assets if a['name']==name), None)
        check(asset, 'No matching release ZIP')
        url = asset.get('browser_download_url') or asset.get('direct_asset_url') or asset['url']
        digest = asset.get('digest')
    raw = fetch(url, MAX_ZIP)
    if digest:
        check('sha256:'+sha(raw)==digest, 'Release checksum mismatch')
    meta = verify(doc, key, raw)
    check(source(meta)==src, 'Package source changed')
    return raw


def cfg_path(name):
    check(isinstance(name,str) and '/' not in name and safe(name).endswith('.cfg')
          and name.lower()!='bepinex.cfg', 'Invalid shared config filename')
    return CONFIG+name


def parse(raw):
    check(len(raw)<=MAX_PROFILE, 'Profile exceeds 12 MB')
    doc = json.loads(raw)
    check(isinstance(doc,dict) and doc.get('format',1) in (1,2) and
          isinstance(doc.get('name'),str) and doc['name'].strip() and
          isinstance(doc.get('mods'),dict) and len(doc['mods'])<=256, 'Invalid profile')
    for field in ('party','sources','hashes','settings','names'):
        check(isinstance(doc.setdefault(field,{}),dict) and
              doc[field].keys() <= doc['mods'].keys(), 'Invalid profile '+field)
    for key,v in doc['mods'].items():
        check(re.fullmatch(ID,key) and isinstance(v,str) and len(v)<=40 and
              re.fullmatch(VER,v) and doc['party'].get(key,v)==v, 'Invalid mod or version')
        if key in doc['names']:
            check(isinstance(doc['names'][key],str) and len(doc['names'][key])<=80,'Invalid display name')
        if key in doc['hashes']:
            check(re.fullmatch('[a-f0-9]{64}',doc['hashes'][key]),'Invalid plugin checksum')
        configs=doc['settings'].get(key,{})
        check(isinstance(configs,dict),'Invalid settings')
        for name,text in configs.items():
            cfg_path(name)
            check(isinstance(text,str) and '\x00' not in text and len(text.encode())<=2_000_000,
                  'Invalid or oversized config')
    return doc


def export(m, settings):
    doc=dict(format=2,name=m.s['current'],mods={},party={},sources={},hashes={},settings={},names={})
    for key in m.active:
        mod=m.s['mods'][key]
        doc['mods'][key]=mod['version']
        doc['names'][key]=mod['name']
        if mod['scope']=='everyone':
            doc['party'][key]=mod['version']
        doc['hashes'][key]=fingerprint(mod['files'])
        if mod.get('updates'):
            doc['sources'][key]=mod['updates']
        if settings:
            for name in mod.get('configs',[]):
                if name.lower()=='bepinex.cfg': continue
                path=m.path(cfg_path(name))
                if path.is_file():
                    check(path.stat().st_size<=2_000_000, 'Config too large. Turn off settings sharing.')
                    doc['settings'].setdefault(key,{})[name]=path.read_bytes().decode('utf8')
    return parse(encode(doc))


def encode(doc):
    return json.dumps(doc,ensure_ascii=False,indent=2).encode()


def member(key,v):
    return 'mod-'+key+'-'+v+'.zip'


def open_profile(path):
    if path.suffix.lower()!='.zip':
        check(path.stat().st_size<=MAX_PROFILE,'Profile exceeds 12 MB')
        return parse(path.read_bytes()),{}
    with zipfile.ZipFile(path) as z:
        names=z.namelist()
        check(len(names)==len(set(names)) and 'profile.json' in names and
              z.getinfo('profile.json').file_size<=MAX_PROFILE,'Invalid profile bundle')
        doc=parse(z.read('profile.json'))
        embedded={k:member(k,v) for k,v in doc['mods'].items() if member(k,v) in names}
        check(set(names)=={'profile.json',*embedded.values()},'Unexpected file in profile bundle')
        sizes=[z.getinfo(n).file_size for n in embedded.values()]
        check(sum(sizes)<=2_000_000_000 and all(size<=MAX_ZIP for size in sizes),'Bundle too large')
        return doc,embedded


def import_sources(m,doc,keys,path,embedded):
    staged,errors={},{}
    if embedded:
        current,entries=open_profile(path)
        check(current==doc and entries==embedded,'Profile changed during review')
        with zipfile.ZipFile(path) as z:
            for key in keys:
                if key not in embedded: continue
                try:
                    raw=z.read(embedded[key])
                    meta=verify(doc,key,raw)
                    check(source(meta)==origin(doc,key),'Unexpected update source in bundled ZIP')
                    staged[key]=m.blob(raw)
                except Exception as exc:
                    errors[key]='Invalid bundled ZIP: '+str(exc)[:180]
    downloaded,failed=resolve(doc,[k for k in keys if k not in embedded],m)
    return {**staged,**downloaded},{**errors,**failed}


def bundle(m, keys, path, doc=None):
    """Reconstruct individual installable packages from the managed plugin store."""
    tmp=path.with_suffix('.zip.tmp')
    check(not tmp.exists(),'Temporary file already exists')
    try:
        with zipfile.ZipFile(tmp,'x') as outer:
            if doc is not None:
                outer.writestr('profile.json',encode(doc))
            total=0
            for key in keys:
                meta=m.s['mods'][key].copy()
                files=meta.pop('files')
                icon=meta.pop('iconHash',None)
                try: source(meta)
                except (KeyError,TypeError,ValueError,AttributeError): meta.pop('updates',None)
                data=io.BytesIO()
                with zipfile.ZipFile(data,'w',zipfile.ZIP_DEFLATED) as z:
                    z.writestr('mod.json',encode(meta))
                    if icon: z.writestr('icon.png',m.read(icon))
                    for n,h in files.items():
                        check(n.startswith(PL),'Unexpected plugin path')
                        z.writestr(safe(n),m.read(h))
                check(data.tell()<=MAX_ZIP,'Package too large: '+key)
                unpack(data.getvalue())
                total+=data.tell()
                check(total<=2_000_000_000,'Bundle exceeds 2 GB')
                outer.writestr(member(key,meta['version']),data.getvalue())
        tmp.replace(path)
    finally:
        tmp.unlink(missing_ok=True)


def missing(m, job):
    doc=job['doc']
    return [k for k in doc['mods'] if not matches(doc,k,m.s['mods'].get(k))
            and k not in job['staged']]


def resolve(doc, keys, m=None):
    staged,errors={},{}
    for key in keys:
        why=reason(doc,key)
        if why:
            errors[key]=why
            continue
        try:
            raw=exact(doc,key)
            if m is not None:
                staged[key]=m.blob(raw)
        except Exception as exc:
            errors[key]=str(exc)[:180] or 'Could not verify download'
    return staged,errors


def packages(paths, errors):
    """Read individual mod ZIPs or one level of nested ZIPs, never extract paths."""
    remaining=2_000_000_000
    count=0
    for path in paths:
        try:
            with zipfile.ZipFile(path) as z:
                single='mod.json' in z.namelist()
                entries=[None] if single else [i for i in z.infolist() if i.filename!='profile.json']
                count+=len(entries)
                check(entries and count<=256,'Expected up to 256 mods')
                for item in entries:
                    name=item.filename if item else path.name
                    try:
                        size=item.file_size if item else path.stat().st_size
                        remaining-=size
                        check(name.lower().endswith('.zip') and size<=MAX_ZIP and remaining>=0,
                              'Expected mod ZIPs up to 160 MB each and 2 GB total')
                        raw=z.read(item) if item else path.read_bytes()
                        meta,_=unpack(raw)
                    except Exception as exc:
                        errors.append(name+': '+str(exc))
                        continue
                    yield meta,raw
        except Exception as exc:
            errors.append(path.name+': '+str(exc))


def manual(m, job, paths):
    errors=[]
    for meta,raw in packages(paths,errors):
        key=meta['id']
        try:
            check(key in missing(m,job),'Not missing: '+key)
            verify(job['doc'],key,raw)
            job['staged'][key]=m.blob(raw)
            job['errors'].pop(key,None)
        except Exception as exc:
            errors.append(key+': '+str(exc))
    return errors


def inspect_batch(paths):
    batch={}
    errors=[]
    for meta,raw in packages(paths,errors):
        key=meta['id']
        check(key not in batch,'Duplicate mod: '+key)
        batch[key]=(meta,sha(raw))
    check(not errors,'\n'.join(errors[:10]))
    check(batch,'No mod ZIPs found')
    return batch


def install_batch(m, paths, batch, name, new):
    check(name.strip() and (name in m.s['profiles'])!=new,'Select a valid destination profile.')
    candidate=copy.deepcopy(m)
    candidate.s['profiles'].setdefault(name,[])
    candidate.s['current']=name
    remaining=dict(batch)
    errors=[]
    for meta,raw in packages(paths,errors):
        key=meta['id']
        check(key in remaining and sha(raw)==remaining.pop(key)[1],'ZIP changed during review')
        candidate.add(raw)
        if key not in candidate.active:
            candidate.active.append(key)
    check(not errors and not remaining,'ZIP changed during review')
    candidate.plan()
    loader=not (candidate.game/'BepInEx/core/BepInEx.Core.dll').exists()
    candidate.apply(extra=candidate.framework() if loader else {})


def activate(m,job):
    """Validate every package and config before committing one undoable change."""
    doc=job['doc']
    name=job['name']
    check(name.strip() and name not in m.s['profiles'],'Choose a unique profile name.')
    check(not missing(m,job),'Some mods are still missing.')
    candidate=copy.deepcopy(m)
    for key,h in job['staged'].items():
        raw=m.read(h)
        verify(doc,key,raw)
        candidate.add(raw)
    candidate.s['profiles'][name]=list(doc['mods'])
    candidate.s['current']=name
    candidate.plan()
    extra={}
    if candidate.active and not (candidate.game/'BepInEx/core/BepInEx.Core.dll').exists():
        extra=candidate.framework()
    observed={}
    if job['settings']:
        for key,configs in doc['settings'].items():
            for filename,text in configs.items():
                check(filename in candidate.s['mods'][key].get('configs',[]),
                      'Undeclared settings file: '+filename)
                n=cfg_path(filename)
                check(n.casefold() not in {p.casefold() for p in observed},'Duplicate settings file')
                observed.update(m.snapshot([n]))
                extra[n]=m.blob(text.encode())
    candidate.apply(extra=extra,expected_configs=observed)


def save_job(m,job):
    atomic(m.base/'pending'/job['id'],encode(job))


def pending(m):
    for path in sorted((m.base/'pending').glob('*.json')):
        if re.fullmatch(r'[0-9a-f]{32}\.json',path.name):
            job=json.loads(path.read_bytes())
            job['id']=path.name
            yield job
