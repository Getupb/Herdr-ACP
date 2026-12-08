
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {cp,mkdir,mkdtemp,readFile,readdir,realpath,rm,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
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

test('native Codex MCP publishes actual worker files and explicitly registered local lead files',{timeout:15000},async t=>{
 const dir=await mkdtemp(join(tmpdir(),'herdr-native-outputs-'));
 t.after(()=>rm(dir,{recursive:true,force:true,maxRetries:5,retryDelay:100}));
 const workspace=join(dir,'workspace'),plugin=join(dir,'extensions','acp-team');
 await mkdir(workspace);
 await cp(fileURLToPath(new URL('.',import.meta.url)),plugin,{recursive:true});
 const config=join(dir,'preferences.json'),agent=join(dir,'write-output.mjs');
 const workerPath='CodeBuddy/\u6d4b\u8bd5.txt',leadPath='Trae/\u6d4b\u8bd5.txt';
 await writeFile(agent,[
   "import {createInterface} from 'node:readline';",
   "import {mkdir,writeFile} from 'node:fs/promises';",
   "const send=v=>process.stdout.write(JSON.stringify({jsonrpc:'2.0',...v})+'\\n');",
   "for await(const line of createInterface({input:process.stdin})){",
   " const {id,method}=JSON.parse(line);",
   " if(method==='initialize')send({id,result:{protocolVersion:1,agentInfo:{name:'fixture'}}});",
   " if(method==='session/new')send({id,result:{sessionId:'fixture'}});",
   " if(method==='session/prompt'){",
   "  await mkdir('CodeBuddy',{recursive:true});",
   "  const path="+JSON.stringify(workerPath)+";",
   "  await writeFile(path,'worker output');",
   "  send({method:'session/update',params:{sessionId:'fixture',update:{sessionUpdate:'tool_call',kind:'edit',toolCallId:'1',status:'completed',locations:[{path}]}}});",
   "  send({method:'session/update',params:{sessionId:'fixture',update:{sessionUpdate:'agent_message_chunk',content:{type:'text',text:'[Local output]('+path+')'}}}});",
   "  send({id,result:{stopReason:'end_turn'}});",
   " }",
   "}",
 ].join('\n'));
 await writeFile(config,JSON.stringify({adapters:{codebuddy:{command:process.execPath,args:[agent]}}}));
 const child=spawn(process.execPath,[join(plugin,'mcp.mjs'),'--native-codex',workspace],{
   cwd:workspace,windowsHide:true,stdio:['pipe','pipe','inherit'],env:{...process.env,
     HERDR_ACP_TERMINAL_SETTINGS:config,HERDR_PLUGIN_CONFIG_DIR:dir,
     HERDR_SOCKET_PATH:join(dir,'native-test.sock'),HERDR_PANE_ID:'w1:p7',
   },
 });
 const closed=new Promise((resolve,reject)=>{child.once('error',reject);child.once('close',resolve);});
 const rl=createInterface({input:child.stdout});
 const replies=rl[Symbol.asyncIterator]();
 let id=0;
 const request=async(method,params={})=>{
   child.stdin.write(JSON.stringify({jsonrpc:'2.0',id:++id,method,params})+'\n');
   const {value,done}=await replies.next();
   assert.equal(done,false,'native MCP server exited before sending result');
   const reply=JSON.parse(value);
   assert.equal(reply.id,id);
   return reply.result;
 };
 const tool=async(name,args)=>{
   const result=await request('tools/call',{name,arguments:args});
   assert.notEqual(result.isError,true,JSON.stringify(result));
   return JSON.parse(result.content[0].text);
 };
 const bridge=join(dir,'.local-herdr-config','tab-controls');
 try{
   const init=await request('initialize',{protocolVersion:'2025-06-18'});
   assert.match(init.instructions,/team_register_outputs/);
   assert.ok((await request('tools/list')).tools.some(x=>x.name==='team_register_outputs'));
   const aliases=await readdir(bridge);
   assert.equal(aliases.length,2);
   const manifest=aliases.find(name=>name.endsWith('.outputs.json'));
   const read=async()=>JSON.parse(await readFile(join(bridge,manifest),'utf8'));
   const descriptor=JSON.parse(await readFile(join(bridge,manifest.replace('.outputs.json','.json')),'utf8'));
   assert.equal(descriptor.token,(await read()).token);
   const [result]=await tool('team_dispatch',{jobs:[{target:'codebuddy',text:'Create one test deliverable'}]});
   assert.equal(result.ok,true,JSON.stringify(result));
   assert.deepEqual((await read()).turns,[{number:1,paths:[join('CodeBuddy','\u6d4b\u8bd5.txt')]}]);
   assert.equal(await readFile(join(workspace,workerPath),'utf8'),'worker output');
   await writeFile(join(dir,'private.txt'),'not a workspace file');
   await mkdir(join(workspace,'Trae'));
   await writeFile(join(workspace,leadPath),'lead output');
   assert.deepEqual(await tool('team_register_outputs',{paths:[leadPath,'../private.txt','missing.txt']}),
     {paths:[join('Trae','\u6d4b\u8bd5.txt')]});
   assert.deepEqual((await read()).turns,[
     {number:2,paths:[join('Trae','\u6d4b\u8bd5.txt')]},
     {number:1,paths:[join('CodeBuddy','\u6d4b\u8bd5.txt')]},
   ]);
 }finally{
   rl.close();child.stdin.end();assert.equal(await closed,0);
 }
 assert.deepEqual(await readdir(bridge),[],'output bridge is retired with its native console');
});
