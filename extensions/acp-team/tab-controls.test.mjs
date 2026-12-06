import {test} from 'node:test';
import assert from 'node:assert/strict';
import {spawn,execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {createHash,randomUUID} from 'node:crypto';
import {mkdtemp,writeFile,readFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as sleep} from 'node:timers/promises';
const file=name=>fileURLToPath(new URL('./'+name,import.meta.url));
const exec=promisify(execFile);
import {local} from './terminal-preferences.mjs';

test('native per-tab controls change live model and effort without editing a draft or a different tab',async t=>{
 const temp=await mkdtemp(join(tmpdir(),'herdr-toy-controls-'));
 const config=join(temp,'adapters.json'),settings=join(temp,'prefs.json');
 const route='test-'+randomUUID();
 const fixture={command:process.execPath,args:[file('fixture.mjs')]};
 await writeFile(config,JSON.stringify({'tab-fixture':fixture}));
 const prefs={adapter:'tab-fixture',language:'en'};
 await writeFile(settings,JSON.stringify(prefs));
 const children=[];
 t.after(async()=>{
   for(const c of children)if(c.exitCode===null)c.kill();
   await rm(temp,{recursive:true,force:true,maxRetries:4,retryDelay:100});
 });
 function start(pane) {
   const c=spawn(process.execPath,[file('cli.mjs'),'--config',config],{
     cwd:temp,stdio:'pipe',windowsHide:true,
     env:{...process.env,HERDR_BIN_PATH:'',HERDR_PLUGIN_ID:'local.acp-team',
       HERDR_PLUGIN_ENTRYPOINT_ID:'console',HERDR_PANE_ID:pane,HERDR_SOCKET_PATH:route,
       HERDR_ACP_TERMINAL_SETTINGS:settings,
     }
   });
   const output={text:''};
   c.stdout.setEncoding('utf8').on('data',d=>output.text+=d);
   c.stderr.resume();
   const done=new Promise(resolve=>c.once('close',resolve));
   children.push(c);
   return {c,done,output,pane};
 }
 const left=start('wA:pC'),right=start('wA:pD');
 const command=async(action,pane,...args)=>{
   try{return JSON.parse((await exec(process.execPath,[file('native-settings.mjs'),action,pane,route,...args],{windowsHide:true})).stdout);}
   catch(e){return JSON.parse(e.stdout);}
 };
 const read=async pane=>{
   for(let i=0;i<14;i++){
     const value=await command('tab-options',pane);
     if(value.options)return value;
     await sleep(60);
   }
   throw Error('console did not publish its per-pane controls');
 };
 const [a,b]=await Promise.all([read(left.pane),read(right.pane)]);
 assert.notEqual(a.generation,b.generation);
 assert.equal(a.options.find(o=>o.id==='model').current,'fixture-latest');
 assert.equal(a.options.find(o=>o.id==='effort').current,'medium');
 left.c.stdin.write('/compose\npreserve draft one\n');
 await sleep(100);
 const changed=await command('tab-option',left.pane,a.generation,'model','fixture-fast');
 assert.equal(changed.options.find(o=>o.id==='model').current,'fixture-fast');
 const effort=await command('tab-option',left.pane,a.generation,'effort','high');
 assert.equal(effort.options.find(o=>o.id==='effort').current,'high');
 const same=await read(right.pane);
 assert.equal(same.options.find(o=>o.id==='model').current,'fixture-latest');
 assert.equal(same.options.find(o=>o.id==='effort').current,'medium');
 assert.match((await command('tab-option',right.pane,a.generation,'model','fixture-fast')).error,/changed/i);
 assert.match((await command('tab-option',left.pane,a.generation,'model','evil option')).error,/advertise/i);
 const missing=await command('tab-options','w111:p3');
 assert.ok(missing.error);
 await writeFile(join(temp,'real.md'),'fixture artifact');
 left.c.stdin.write('preserve draft two: [report](real.md)\n/send\n');
 const manifest=async pane=>{
   const key=createHash('sha256').update(route+'\0'+pane).digest('hex');
   return JSON.parse(await readFile(join(local,'tab-controls',key+'.outputs.json'),'utf8'));
 };
 for(let i=0;i<30&&!(await manifest(left.pane)).turns.length;i++)await sleep(50);
 assert.deepEqual((await manifest(left.pane)).turns,[{number:1,paths:['real.md']}]);
 assert.deepEqual((await manifest(right.pane)).turns,[]);
 left.c.stdin.end('/quit\n');
 right.c.stdin.end('/quit\n');
 assert.equal(await left.done,0);
 assert.equal(await right.done,0);
 assert.match(left.output.text,/preserve draft one\\npreserve draft two/);
 assert.deepEqual(JSON.parse(await readFile(settings,'utf8')),prefs);
});

test('probing the exact pane reports bridge support without calling the ACP/model handler',async()=>{
 const {serveTabControls,probeTabControls}=await import('./tab-controls.mjs');
 const socket='probe-'+randomUUID(), pane='wZ:pA';
 let active=0;
 const env={HERDR_PLUGIN_ID:'local.acp-team',HERDR_PLUGIN_ENTRYPOINT_ID:'console',HERDR_SOCKET_PATH:socket,HERDR_PANE_ID:pane};
 assert.equal(await probeTabControls(pane,socket),false);
 const server=await serveTabControls(env,async()=>{active++;throw Error('ping must not call the model handler');});
 try{
   assert.equal(await probeTabControls(pane,socket),true);
   assert.equal(await probeTabControls(pane,socket+'-other'),false);
   assert.equal(active,0);
 }finally{await server.close();}
});
