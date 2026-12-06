import {execFile,spawn} from 'node:child_process';
import {promisify} from 'node:util';
import {isAbsolute} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as sleep} from 'node:timers/promises';
import {focusOrOpenDefaultConsole} from './default-console.mjs';

const [binary,session,mode]=process.argv.slice(2);
if(!binary||!session)throw Error('Missing Herdr binary or session name');
const exec=promisify(execFile);
const call=async(...args)=>{
  const {stdout}=await exec(binary,['--session',session,...args],{encoding:'utf8',windowsHide:true,timeout:2200});
  const reply=JSON.parse(stdout);
  if(reply.error)throw Error(reply.error.message??'Herdr API unavailable');
  return reply.result;
};
async function currentSessionSocket(){
  const {stdout}=await exec(binary,['--session',session,'session','list','--json'],{encoding:'utf8',windowsHide:true,timeout:1700});
  const row=JSON.parse(stdout).sessions?.find(row=>row.name===session&&row.running===true);
  return typeof row?.socket_path==='string'&&isAbsolute(row.socket_path)?row.socket_path:null;
}
async function focusConsole({signal,retry=false}={}){
  for(let n=0;n<(retry?36:1)&&!signal?.aborted;n++){
    try{return await focusOrOpenDefaultConsole(call,{signal,cwd:process.env.ACP_TEAM_CWD,initial:process.cwd(),getSocketPath:currentSessionSocket});}
    catch(e){
      if(!retry)throw e;
      await sleep(260,undefined,{signal}).catch(()=>{});
    }
  }
  return null;
}

const listing=await call('plugin','list','--json');
if(!listing.plugins.some(plugin=>plugin.plugin_id==='local.acp-team')){
  await call('plugin','link',fileURLToPath(new URL('.',import.meta.url)));
}
if(mode==='--pane'){
  try{const result=await focusConsole();if(result)console.log(JSON.stringify(result));else process.exitCode=1;}
  catch{console.error('未连接到 Herdr 会话，请先双击 Start-Herdr-ACP.cmd。');process.exitCode=1;}
}else{
  const stop=new AbortController();
  const client=spawn(binary,['--session',session],{stdio:'inherit',shell:false});
  const done=new Promise((ok,fail)=>{client.once('exit',(code,signal)=>ok(code??(signal?1:0)));client.once('error',fail);});
  const opening=focusConsole({signal:stop.signal,retry:true});
  try{process.exitCode=await done;}finally{stop.abort();await opening;}
}
