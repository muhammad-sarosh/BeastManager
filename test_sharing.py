"""Isolated sender, receiver and offline sharing tests."""
import io
import json
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

import engine as e
import sharing as s


def package(key, src=None, data=b'plugin', **fields):
    raw=io.BytesIO()
    meta=dict(format=1,id=key,name=key,gameBuild=e.GAME_BUILD,version='1.0.0',scope='everyone')
    if src: meta['updates']=src
    meta.update(fields)
    with zipfile.ZipFile(raw,'w') as z:
        z.writestr('mod.json',json.dumps(meta))
        z.writestr(e.PL+key+'.dll',data)
    return raw.getvalue()


class Sharing(unittest.TestCase):
    def manager(self,name):
        m=e.Manager(self.root/name/'data')
        m.game=self.root/name/'game'
        m.s['game']=str(m.game)
        e.atomic(m.game/'BepInEx/core/BepInEx.Core.dll',b'loader')
        e.atomic(m.game/'doorstop_config.ini',b'enabled = true')
        m.save()
        return m

    def setUp(self):
        tmp=tempfile.TemporaryDirectory(dir='.build')
        self.addCleanup(tmp.cleanup)
        self.root=Path(tmp.name).resolve()
        guard=patch.object(e.Manager,'guard')
        guard.start()
        self.addCleanup(guard.stop)
        self.sender=self.manager('sender')
        self.m=self.manager('receiver')
        self.github=dict(provider='github',repository='example/mod',asset='demo-{version}.zip')
        self.remote=package('demo',self.github,configs=['demo.cfg'])
        self.local=package('offline',requires={'demo':'1.0.0'})
        for raw in [self.remote,self.local]:
            self.sender.active.append(self.sender.add(raw))
        self.cfg=s.CONFIG+'demo.cfg'
        e.atomic(self.sender.game/self.cfg,b'[Main]\r\nEnabled = true\r\n')
        e.atomic(self.m.game/self.cfg,b'original')
        self.doc=s.export(self.sender,True)
        self.job=dict(id='a'*32+'.json',doc=self.doc,name='Shared',settings=True,staged={},errors={})
        self.bundle=self.root/'mods.zip'

    def test_resume(self):
        info=dict(tag_name='v1.0.0',assets=[dict(name='demo-1.0.0.zip',url='https://example.com/mod.zip')])
        with patch.object(s,'fetch',side_effect=[json.dumps(info).encode(),self.remote]) as get:
            self.job['staged'],self.job['errors']=s.resolve(self.doc,self.doc['mods'],self.m)
            self.assertIn('tags/v1.0.0',get.call_args_list[0].args[0])
        self.assertEqual(s.missing(self.m,self.job),['offline'])
        s.save_job(self.m,self.job)
        self.m=e.Manager(self.m.base)
        job=next(s.pending(self.m))
        with self.assertRaises(ValueError): s.activate(self.m,job)
        self.assertEqual(self.m.active,[])
        self.assertFalse((self.m.game/e.PL/'demo.dll').exists())
        s.bundle(self.sender,['offline'],self.bundle)
        with zipfile.ZipFile(self.bundle) as z:
            self.assertEqual(z.namelist(),['mod-offline-1.0.0.zip'])
        self.assertEqual(s.manual(self.m,job,[self.bundle]),[])
        s.activate(self.m,job)
        current=e.Manager(self.m.base)
        self.assertEqual(current.active,['demo','offline'])
        self.assertEqual((current.game/self.cfg).read_bytes(),(self.sender.game/self.cfg).read_bytes())
        current.restore()
        self.assertEqual(current.active,[])
        self.assertEqual((current.game/self.cfg).read_bytes(),b'original')

    def test_no_settings(self):
        self.assertEqual(s.export(self.sender,False)['settings'],{})
        self.job['settings']=False
        s.bundle(self.sender,self.sender.active,self.bundle)
        self.assertFalse(s.manual(self.m,self.job,[self.bundle]))
        s.activate(self.m,self.job)
        self.assertEqual((self.m.game/self.cfg).read_bytes(),b'original')

    def test_invalid_source_becomes_manual(self):
        broken=package('broken',dict(provider='custom',url='http://not-https'))
        self.sender.active.append(self.sender.add(broken))
        doc=s.export(self.sender,False)
        self.assertEqual(s.reason(doc,'broken'),'No download source')
        s.bundle(self.sender,['broken'],self.bundle)
        batch=s.inspect_batch([self.bundle])
        self.assertNotIn('updates',batch['broken'][0])
        s.install_batch(self.m,[self.bundle],batch,'Manual',True)
        self.assertEqual(e.Manager(self.m.base).active,['broken'])

    def test_failed_downloads(self):
        for src in [{},'oops',dict(provider='custom',url='http://bad'),
                    dict(provider='nexus',game='game',modId=1),self.github]:
            with patch.object(s,'fetch',side_effect=OSError('not available')):
                self.doc['sources']['demo']=src
                self.assertIn('demo',s.resolve(self.doc,['demo'])[1])
        self.doc['sources']['demo']=dict(provider='custom',url='https://example.com/feed')
        with patch.object(s,'fetch',return_value=b'{"version":"2.0.0"}'):
            self.assertIn('demo',s.resolve(self.doc,['demo'])[1])

    def test_reject_mismatch(self):
        for raw in [package('offline',data=b'different'),package('offline',version='2.0.0'),b'broken']:
            self.bundle.write_bytes(raw)
            self.assertTrue(s.manual(self.m,self.job,[self.bundle]))
            self.assertFalse(self.job['staged'])
        self.doc['settings']['demo']={'../other.cfg':'invalid'}
        with self.assertRaises(ValueError): s.parse(s.encode(self.doc))
        self.doc['settings']['demo']={'unrelated.cfg':'invalid'}
        s.bundle(self.sender,self.sender.active,self.bundle)
        self.assertFalse(s.manual(self.m,self.job,[self.bundle]))
        with self.assertRaises(ValueError): s.activate(self.m,self.job)
        self.assertFalse((self.m.game/e.PL/'demo.dll').exists())

    def test_tampered_bundle(self):
        with zipfile.ZipFile(self.bundle,'w') as z:
            z.writestr('profile.json',s.encode(self.doc))
            z.writestr('mod-offline-1.0.0.zip',package('offline',data=b'changed'))
        doc,embedded=s.open_profile(self.bundle)
        staged,errors=s.import_sources(self.m,doc,['offline'],self.bundle,embedded)
        self.assertFalse(staged)
        self.assertIn('offline',errors)
        with zipfile.ZipFile(self.bundle,'a') as z:
            z.writestr('../unexpected.zip',self.remote)
        with self.assertRaises(ValueError):
            s.open_profile(self.bundle)

    def test_alternate_providers(self):
        for src in (dict(provider='gitlab',repository='group/team/project',asset='demo-{version}.zip'),
                    dict(provider='custom',url='https://example.com/feed')):
            raw=package('demo',src)
            self.doc['sources']['demo']=src
            url='https://example.com/package.zip'
            info=dict(tag_name='v1.0.0',version='1.0.0',download=url,sha256=e.sha(raw),
                      assets=dict(links=[dict(name='demo-1.0.0.zip',url=url)]))
            with patch.object(s,'fetch',side_effect=[json.dumps(info).encode(),raw]):
                self.assertEqual(s.exact(self.doc,'demo'),raw)
            info['version']='1.0.1'
            info['tag_name']='v1.0.1'
            with patch.object(s,'fetch',return_value=json.dumps(info).encode()):
                with self.assertRaises(ValueError): s.exact(self.doc,'demo')

    def test_bulk(self):
        s.bundle(self.sender,self.sender.active,self.bundle)
        paths=[self.bundle]
        batch=s.inspect_batch(paths)
        s.install_batch(self.m,paths,batch,'My group',True)
        m=e.Manager(self.m.base)
        self.assertEqual(m.active,['demo','offline'])
        self.assertEqual(m.s['profiles']['Default'],[])
        a,b=self.root/'a.zip',self.root/'b.zip'
        a.write_bytes(package('a'))
        b.write_bytes(package('b'))
        batch=s.inspect_batch([a,b])
        b.write_bytes(package('b',data=b'changed'))
        with self.assertRaises(ValueError): s.install_batch(m,[a,b],batch,'Default',False)
        self.assertEqual(e.Manager(m.base).active,['demo','offline'])
        s.install_batch(m,[a,b],s.inspect_batch([a,b]),'My group',False)
        self.assertEqual(e.Manager(m.base).active,['demo','offline','a','b'])

    def test_conflict(self):
        s.bundle(self.sender,self.sender.active,self.bundle)
        s.manual(self.m,self.job,[self.bundle])
        e.atomic(self.m.game/e.PL/'demo.dll',b'external')
        with self.assertRaises(ValueError): s.activate(self.m,self.job)
        self.assertEqual(e.Manager(self.m.base).active,[])
        self.assertEqual((self.m.game/self.cfg).read_bytes(),b'original')
        self.assertEqual((self.m.game/e.PL/'demo.dll').read_bytes(),b'external')


if __name__=='__main__':
    unittest.main()
