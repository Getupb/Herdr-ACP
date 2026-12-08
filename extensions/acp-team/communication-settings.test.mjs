import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import {mkdtemp,readFile,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';
import test from 'node:test';

const run=promisify(execFile);
const helper=fileURLToPath(new URL('./native-settings.mjs',import.meta.url));

test('communication helper saves validated policy without affecting other terminal settings',async t=>{
  const dir=await mkdtemp(join(tmpdir(),'herdr-comm-settings-'));
  t.after(()=>rm(dir,{recursive:true,force:true}));
  const path=join(dir,'settings.json');
  await writeFile(path,JSON.stringify({language:'zh-CN',effort:'high',adapters:{},communication:{format:'legacy {text}'}}));
  const env={...process.env,HERDR_ACP_TERMINAL_SETTINGS:path,HERDR_PLUGIN_CONFIG_DIR:dir};
  const command=async(...args)=>{
    const {stdout}=await run(process.execPath,[helper,...args],{env,windowsHide:true,timeout:10000});
    return JSON.parse(stdout);
  };
  const prior=await command('comm-list');
  assert.deepEqual(prior.communication.blocked,[]);
  assert.equal('format' in prior.communication,false);
  assert.equal(prior.adapter,null);
  const settings={
    blocked:['worker-b'],
    fallbacks:{'worker-a':['worker-c','worker-d']},
    agents:{'worker-a':{identity:'Reviewer',memory:'Verify the assumptions'}},
    rules:'Use independently verifiable sources.',
  };
  await command('comm-save',JSON.stringify(settings));
  assert.deepEqual((await command('comm-list')).communication,settings);
  assert.ok((await command('comm-list')).adapters.includes('worker-c'));
  await assert.rejects(command('comm-assist','demo'));
  const stored=JSON.parse(await readFile(path,'utf8'));
  assert.equal(stored.language,'zh-CN');
  assert.equal(stored.effort,'high');
  await assert.rejects(command('comm-save','malformed-json'));
  assert.deepEqual(JSON.parse(await readFile(path,'utf8')),stored);
});
