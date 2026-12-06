import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline/promises';
import {fileURLToPath} from 'node:url';
import {localCli,localProviders} from './local-clis.mjs';
import {catalog,legacyLead,preferredLead,readPreferences} from './terminal-preferences.mjs';
import {safe} from './team.mjs';

const teamServer=fileURLToPath(new URL('./mcp.mjs',import.meta.url));

export function terminalArgs(provider,cli,cwd,env=process.env){
  if(provider.id!=='codex-acp')return [...cli.prefix];
  const key='mcp_servers.herdr_acp_team';
  const forwarded=Object.fromEntries(['HERDR_ACP_TERMINAL_SETTINGS','HERDR_PLUGIN_CONFIG_DIR']
    .filter(name=>env[name]).map(name=>[name,env[name]]));
  const settings=[
    ['command',JSON.stringify(process.execPath)],
    ['args',JSON.stringify([teamServer,'--native-codex',cwd])],
    ['tool_timeout_sec','250'],
    ...Object.entries(forwarded).map(([name,value])=>['env.'+name,JSON.stringify(value)]),
  ];
  return [...cli.prefix,...settings.flatMap(([name,value])=>['-c',key+'.'+name+'='+value])];
}

export async function launchTerminal({cwd=process.cwd(),env=process.env,stdio='inherit'}={}){
  const prefs=await readPreferences();
  const selected=env.HERDR_ACP_TAB_LEAD??prefs.adapter;
  let id=selected??await legacyLead();
  if(!id){
    const codex=localProviders.find(p=>p.id==='codex-acp');
    id=await localCli(codex)?codex.id:preferredLead(prefs,await catalog({prefs}));
  }
  const provider=localProviders.find(p=>p.id===id);
  const cli=provider&&await localCli(provider);
  if(!cli)throw Error('No interactive CLI found for '+(id??'the main agent')+'. Check Settings > Connections.\n找不到交互式 CLI，请检查「设置 → 连接」。');
  const child=spawn(cli.command,terminalArgs(provider,cli,cwd,env),{cwd,env,stdio,shell:false});
  return new Promise((resolve,reject)=>{
    child.once('error',reject);
    child.once('exit',(code,signal)=>resolve(code??(signal?1:0)));
  });
}

export async function main(){
  try{const code=await launchTerminal();if(code!==0)throw Error("Agent CLI exited with status "+code+".");}
  catch(error){
    console.error(safe(error?.message??error));
    process.exitCode=1;
    if(process.stdin.isTTY||process.env.HERDR_PLUGIN_ID==="local.acp-team"){
      const input=createInterface({input:process.stdin,output:process.stdout});
      try{await input.question('Press Enter to close / 按 Enter 关闭。');}catch{}finally{input.close();}
    }
  }
}
