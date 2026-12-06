
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {cp,mkdir,mkdtemp,readFile,readdir,realpath,rm,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {spawn} from 'node:child_process';
import {fileURLToPath} from 'node:url';

test('a real ACP console indexes its two operator turns without changing the files',async t=>{
 const dir=await mkdtemp(join(tmpdir(),'herdr-output-console-'));
 t.after(()=>rm(dir,{recursive:true,force:true,maxRetries:5,retryDelay:100}));
 const workspace=join(dir,'workspace'), plugin=join(dir,'extensions','acp-team');
 await mkdir(workspace);
 await cp(fileURLToPath(new URL('.',import.meta.url)),plugin,{recursive:true});
 const first=join(workspace,'first.md'), second=join(workspace,'second.txt');
 const config=join(dir,'adapters.json'), helper=join(dir,'agent.mjs');
 await writeFile(first,'first fixture');await writeFile(second,'second fixture');
 await writeFile(helper,`
 import {createInterface} from 'node:readline';
 const rl=createInterface({input:process.stdin});
 const send=v=>process.stdout.write(JSON.stringify({jsonrpc:'2.0',...v})+'\\n');
 let turn=0;
 for await(const line of rl){
   const {id,method}=JSON.parse(line);
   if(method==='initialize')send({id,result:{protocolVersion:1,agentInfo:{name:'fixture'}}});
   if(method==='session/new')send({id,result:{sessionId:'fixture'}});
   if(method==='session/prompt'){
     turn++;
     if(turn===2)send({method:'session/update',params:{sessionId:'fixture',update:{sessionUpdate:'tool_call',kind:'edit',toolCallId:'2',status:'completed',locations:[{path:'second.txt'}]}}});
     send({method:'session/update',params:{sessionId:'fixture',update:{sessionUpdate:'agent_message_chunk',content:{type:'text',text:turn===1?'[First](first.md)':'[Download: Cloud brief](https://files.example.org/get?id=example)'}}}});
     send({id,result:{stopReason:'end_turn'}});
   }
 }
 `);
 await writeFile(config,JSON.stringify({'fixture-acp':{command:process.execPath,args:[helper]}}));
 const child=spawn(process.execPath,[join(plugin,'cli.mjs'),'--config',config],{
   cwd:workspace,windowsHide:true,stdio:['pipe','pipe','pipe'],env:{...process.env,
     HERDR_ACP_TERMINAL_SETTINGS:join(dir,'preferences.json'),HERDR_PLUGIN_ID:'local.acp-team',
     HERDR_PLUGIN_ENTRYPOINT_ID:'console',HERDR_SOCKET_PATH:join(dir,'fictional.sock'),
     HERDR_PANE_ID:'w1:p4',HERDR_ACP_TAB_LEAD:'fixture-acp',
   },
 });
 let out='',err='';child.stdout.setEncoding('utf8').on('data',line=>out+=line);
 child.stderr.setEncoding('utf8').on('data',line=>err+=line);

 const exited=new Promise((ok,fail)=>{child.once('error',fail);child.once('close',ok);});
 child.stdin.write('Make first\nMake second\n');
 const bridge=join(dir,'.local-herdr-config','tab-controls');
 let record;
 try{
   for(let attempt=0;attempt<100;attempt++){
     const file=(await readdir(bridge).catch(()=>[])).find(name=>name.endsWith('.outputs.json'));
     if(file)record=JSON.parse(await readFile(join(bridge,file),'utf8'));
     if(record?.turns?.length===2)break;
     if(child.exitCode!==null)break;
     await new Promise(resolve=>setTimeout(resolve,35));
   }
 }finally{child.stdin.end('/quit\n');}
 assert.equal(await exited,0,out+'\n'+err);
 assert.equal(record?.turns?.length,2,'console wrote the two-turn artifact index: '+out+err);
 assert.equal(record.root,await realpath(workspace));
 assert.deepEqual(record.turns,[{number:2,paths:['second.txt'],cloud:[{name:'Cloud brief',url:'https://files.example.org/get?id=example'}]},{number:1,paths:['first.md']}]);
 assert.equal(await readFile(first,'utf8'),'first fixture');
 assert.equal(await readFile(second,'utf8'),'second fixture');
});
