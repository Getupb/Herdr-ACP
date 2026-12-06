import {execFile} from 'node:child_process';
import {isAbsolute} from 'node:path';
import {promisify} from 'node:util';
import {validPane} from './tab-controls.mjs';

const run=promisify(execFile);
const source='herdr-acp-team';
const providerLabel=id=>({'codex-acp':'codex','claude-acp':'claude','qoder-cn':'qoder'})[id]??id;

// The workspace runtime injects the authoritative pane identity into the PTY.
// Never look up the focused pane: another tab can be focused during a turn.
export function createHerdrStatus(env=process.env,execute=run){
 const {HERDR_PANE_ID:pane,HERDR_BIN_PATH:bin,HERDR_SOCKET_PATH:socket}=env;
 if(env.HERDR_PLUGIN_ID!=='local.acp-team'||env.HERDR_PLUGIN_ENTRYPOINT_ID!=='console'||
    !validPane(pane)||!isAbsolute(bin??'')||!socket)
   return {publish:async()=>{},release:async()=>{}};
 let queue=Promise.resolve(),active=null,seq=Date.now()*1000;
 const send=(action,agent,extra)=>execute(bin,
   ['pane',action,pane,'--source',source,'--agent',providerLabel(agent),'--seq',String(++seq),...extra],
   {env,windowsHide:true,timeout:2200,maxBuffer:16384,shell:false}).catch(()=>{});
 return {
   publish(agent,state){
     if(!/^[A-Za-z0-9_-]{1,40}$/.test(agent??'')||!['idle','working','blocked'].includes(state))return queue;
     if(active?.agent===agent&&active.state===state)return queue;
     active={agent,state};
     queue=queue.then(()=>send('report-agent',agent,['--state',state]));
     return queue;
   },
   release(){
     if(!active)return queue;
     const {agent}=active;
     active=null;
     queue=queue.then(()=>send('release-agent',agent,[]));
     return queue;
   }
 };
}
