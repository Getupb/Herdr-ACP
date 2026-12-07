import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {execFile} from 'node:child_process';
import {mkdtemp,mkdir,readFile,realpath,rm,stat,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {dirname,join} from 'node:path';
import {promisify} from 'node:util';
import {fileURLToPath} from 'node:url';

const run=promisify(execFile);
const helper=fileURLToPath(new URL('./native-settings.mjs',import.meta.url));
async function setup(t){
 const dir=await mkdtemp(join(tmpdir(),'herdr-previous-root-test-'));
 t.after(()=>rm(dir,{recursive:true,force:true,maxRetries:4,retryDelay:100}));
 const previous=join(dir,'original'),settings=join(dir,'preview','terminal-settings.json');
 const oldPrefs=join(previous,'.local-herdr-config','terminal-settings.json');
 const env=Object.fromEntries(Object.entries(process.env).filter(([k])=>!['PATH','APPDATA','LOCALAPPDATA','HERDR_PLUGIN_CONFIG_DIR'].includes(k.toUpperCase())));
 Object.assign(env,{HERDR_ACP_PREVIOUS_ROOT:previous,HERDR_ACP_TERMINAL_SETTINGS:settings,HERDR_PLUGIN_CONFIG_DIR:join(dir,'preview','plugin'),
   PATH:join(dir,'bin'),APPDATA:join(dir,'roaming'),LOCALAPPDATA:join(dir,'appdata')});
 const call=async(...args)=>JSON.parse((await run(process.execPath,[helper,...args],{cwd:dir,env,windowsHide:true})).stdout);
 const file=async(path,body)=>{await mkdir(dirname(path),{recursive:true});await writeFile(path,body,{mode:0o700});return realpath(path);};
 return {dir,previous,oldPrefs,settings,env,call,file};
}

test('preview discovers old Codex/Claude ACP wrappers but never inherits a main agent',async t=>{
 const {previous,settings,oldPrefs,call,file,env}=await setup(t);
 const origin=JSON.stringify({adapter:'codex-acp',language:'zh-CN',loginChecks:{dummy:{fingerprint:'do-not-copy'}}});
 await file(oldPrefs,origin);
 for(const [cmd,base,pkg] of [['codex-acp','.local-adapters','codex-acp'],['claude-agent-acp','.local-adapters/claude','claude-agent-acp']]){
   if(process.platform==='win32'){
     const root=join(previous,base,'node_modules','@agentclientprotocol',pkg);
     await file(join(root,'package.json'),JSON.stringify({name:'@agentclientprotocol/'+pkg,bin:{[cmd]:'fixture.cjs'}}));
     await file(join(root,'fixture.cjs'),'throw Error("discovery must not run the adapter")');
   }else{
     await file(join(previous,base,cmd),'#!/bin/sh\nexit 7\n');
   }
 }
 const without=env.HERDR_ACP_PREVIOUS_ROOT;
 env.HERDR_ACP_PREVIOUS_ROOT='../relative-not-trusted';
 assert.notEqual((await call('choices')).adapter,'codex-acp');
 env.HERDR_ACP_PREVIOUS_ROOT=without;
 const restored=await call('choices');
 assert.ok(restored.adapters.includes('claude-acp'));
 assert.ok(restored.adapters.includes('codex-acp'));
 assert.equal(restored.adapter,null);
 assert.equal(await readFile(settings).then(()=>true,()=>false),false,'preview scan does not write settings');
 assert.equal((await call('language','en')).adapter,null,'unrelated updates do not bind the old lead');
 assert.deepEqual(JSON.parse(await readFile(settings,'utf8')),{language:'en'});
 await file(settings,JSON.stringify({adapter:'explicit-preview'}));
 await call('language','en');
 assert.equal((await call('list')).adapter,'explicit-preview');
 assert.equal(await readFile(oldPrefs,'utf8'),origin);
 const local=JSON.parse(await readFile(settings,'utf8'));
 assert.deepEqual(local,{adapter:'explicit-preview',language:'en'});
 const cleared=await call('unset-adapter');
 assert.equal(cleared.adapter,null);
 assert.ok(cleared.providers.some(row=>row.id==='claude-acp'));
 assert.equal(JSON.parse(await readFile(settings,'utf8')).adapter,null);
 assert.equal(await readFile(oldPrefs,'utf8'),origin);
});
test('historical login state is separate, bounded, and must match the installed executable and adapter',async t=>{
 const {oldPrefs,settings,env,call,file}=await setup(t);
 const fake=await file(process.platform==='win32'
   ?join(env.LOCALAPPDATA,'codebuddy','bin','codebuddy.exe'):join(env.PATH,'codebuddy'),
   'fake executable: read-only evidence does not run this binary');
 const stamp=await stat(fake);
 const fp=cfg=>createHash('sha256').update(JSON.stringify([cfg,[[stamp.size,stamp.mtimeMs]]])).digest('hex');
 const signature=createHash('sha256').update(fake).update(fp({command:fake,args:[]})).update(fp({command:fake,args:['--acp']})).digest('hex');
 const last=new Date(Date.now()-38*3600000).toISOString();
 const saved={loginChecks:{codebuddy:{state:'logged-in',checkedAt:last,fingerprint:signature}}};
 await file(oldPrefs,JSON.stringify(saved));
 const row=async()=>(await call('login-status','codebuddy')).providers[0];
 assert.deepEqual(await row().then(p=>[p.loginState,p.lastKnownLoginState,p.loginCheckedAt]),['unknown','logged-in',last]);
 saved.loginChecks.codebuddy.fingerprint='stale-after-upgrade';
 await file(oldPrefs,JSON.stringify(saved));
 assert.deepEqual(await row().then(p=>[p.loginState,p.lastKnownLoginState]),['unknown',undefined]);
 assert.equal(await readFile(settings).then(()=>true,()=>false),false);
});
