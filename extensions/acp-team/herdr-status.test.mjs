import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createHerdrStatus} from './herdr-status.mjs';

const identity={
 HERDR_PLUGIN_ID:'local.acp-team',HERDR_PLUGIN_ENTRYPOINT_ID:'console',
 HERDR_PANE_ID:'w3:pC',HERDR_BIN_PATH:process.execPath,HERDR_SOCKET_PATH:'session socket'
};
test('reports only the exact ACP pane and serializes real task transitions',async()=>{
 const calls=[];
 const run=async(bin,args,opts)=>{
   assert.equal(bin,process.execPath);
   assert.equal(opts.shell,false);
   calls.push(args);
   if(calls.length===1)await new Promise(r=>setTimeout(r,20));
 };
 const result=createHerdrStatus(identity,run);
 void result.publish('codex-acp','idle');
 void result.publish('codex-acp','working');
 void result.publish('codex-acp','working');
 void result.publish('codex-acp','idle');
 void result.publish('doubao','working');
 void result.publish('doubao','blocked');
 await result.release();
 assert.deepEqual(calls.map(args=>[args[1],args[2],args[6],args[10]]),[
   ['report-agent','w3:pC','codex','idle'],['report-agent','w3:pC','codex','working'],
   ['report-agent','w3:pC','codex','idle'],['report-agent','w3:pC','doubao','working'],
   ['report-agent','w3:pC','doubao','blocked'],['release-agent','w3:pC','doubao',undefined]
 ]);
 assert.ok(calls.every((call,i)=>i===0||Number(call[8])>Number(calls[i-1][8])));
});
test('no client call from an unidentified shell or non-console plugin',async()=>{
 const fail=()=>assert.fail('Unbound process must not report an arbitrary pane');
 for(const env of [{...identity,HERDR_PLUGIN_ENTRYPOINT_ID:'login'},{...identity,HERDR_PANE_ID:'focused'},{}]){
   const status=createHerdrStatus(env,fail);
   await status.publish('codex-acp','working');
   await status.release();
 }
});
