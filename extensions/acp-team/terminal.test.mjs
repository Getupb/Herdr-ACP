import {test} from 'node:test';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm,realpath} from 'node:fs/promises';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {fileURLToPath} from 'node:url';
const file=name=>fileURLToPath(new URL('./'+name,import.meta.url));
async function run(config,settings,commands,env={},cwd){
 const child=spawn(process.execPath,[file('cli.mjs'),'--config',config],{
  env:{...process.env,HERDR_ACP_TERMINAL_SETTINGS:settings,...env},cwd,stdio:'pipe',windowsHide:true
 });
 let out='',err='';
 child.stdout.setEncoding('utf8').on('data',s=>out+=s);
 child.stderr.setEncoding('utf8').on('data',s=>err+=s);
 child.stdin.end(commands.join('\n')+'\n');
 const code=await new Promise((ok,fail)=>{child.once('error',fail);child.once('close',ok);});
 assert.equal(code,0,out+'\n'+err);return out;
}
test('native console persists the lead, sets reported reasoning effort and coordinates peers',async t=>{
 const tmp=await mkdtemp(join(tmpdir(),'herdr-terminal-'));
 t.after(()=>rm(tmp,{recursive:true,force:true,maxRetries:5,retryDelay:100}));
 const config=join(tmp,'adapters.json'),settings=join(tmp,'settings.json');
 const fixture={command:process.execPath,args:[file('fixture.mjs')]};
 await writeFile(config,JSON.stringify(Object.fromEntries(['test-lead','worker-a','worker-b'].map(x=>[x,fixture]))));
 const first=await run(config,settings,['/main test-lead','/options','/strong','/options','flow','check-peer','parallel','fallback','/quit']);
 assert.equal(JSON.parse(await readFile(settings,'utf8')).adapter,'test-lead');
 assert.match(first,/当前会话推理档已生效：high/);
 assert.match(first,/answer-b/);assert.match(first,/peer note from worker a/);
 assert.match(first,/alpha/);assert.match(first,/beta/);assert.match(first,/fallback-answer/);
 const second=await run(config,settings,['/main','/compose','first line','second line','/send','/quit']);
 assert.match(second,/当前主 Agent：test-lead/);assert.match(second,/first line\\nsecond line/);
 const menu=await run(config,settings,['/lang','/lang en','/main','/status','/quit']);
 assert.match(menu,/简体中文/);assert.match(menu,/Current lead agent: test-lead/);
 assert.match(menu,/"members"/);
 assert.deepEqual(JSON.parse(await readFile(settings,'utf8')),{adapter:'test-lead',language:'en'});
 const switched=await run(config,settings,['/lang','/lang zh-CN','/help','/quit']);
 assert.match(switched,/Herdr ACP Team Console · Lead agent: test-lead/);
 assert.match(switched,/已切换到简体中文/);assert.match(switched,/高级命令/);
 assert.deepEqual(JSON.parse(await readFile(settings,'utf8')),{adapter:'test-lead',language:'zh-CN'});
 await writeFile(config,JSON.stringify({'plain-lead':{...fixture,args:[...fixture.args,'--no-mcp']},'worker-b':fixture}));
 const plain=await run(config,settings,['/main plain-lead','fallback','/quit']);
 assert.match(plain,/fallback-answer/);
});

test('no-MCP leader and peers communicate by adapter keys without manual links',async t=>{
 const tmp=await mkdtemp(join(tmpdir(),'herdr-relay-'));
 t.after(()=>rm(tmp,{recursive:true,force:true,maxRetries:5,retryDelay:100}));
 const config=join(tmp,'adapters.json'),settings=join(tmp,'settings.json');
 const plain={command:process.execPath,args:[file('fixture.mjs'),'--no-mcp']};
 await writeFile(config,JSON.stringify({'plain-lead':plain,'worker-a':plain,'worker-b':plain,dead:{command:process.execPath,args:['--definitely-invalid-flag']}}));
 const out=await run(config,settings,['/main plain-lead','plain-relay','respond-to-cycle','bad-target','/lang en','partial','/status','/quit']);
 assert.match(out,/unsolicited-note/);
 assert.match(out,/routes/);
 assert.match(out,/delivered/);
 assert.match(out,/worker-b/);
 assert.match(out,/lead is already handling this round/);
 assert.doesNotMatch(out,/worker-plain-lead/);
 assert.match(out,/Unknown delegate: absent/);
 assert.match(out,/good/);
 assert.match(out,/Agent exited/);
 assert.match(out,/"target": "absent",\s*"status": "failed"/);
 assert.match(out,/"lastDispatches"/);
 assert.match(out,/"target": "dead",\s*"status": "failed"/);
 assert.match(out,/"target": "worker-a",\s*"status": "complete"/);
});

test('picked tabs keep their own lead, actual workspace and clean startup in both languages',async t=>{
 const tmp=await mkdtemp(join(tmpdir(),'herdr-tab-'));
 t.after(()=>rm(tmp,{recursive:true,force:true,maxRetries:5,retryDelay:100}));
 const config=join(tmp,'adapters.json'),settings=join(tmp,'settings.json');
 const fixture={command:process.execPath,args:[file('fixture.mjs')]};
 await writeFile(config,JSON.stringify({'default-lead':fixture,'picked-lead':fixture}));
 const scoped={HERDR_PLUGIN_ID:'local.acp-team',HERDR_PLUGIN_ENTRYPOINT_ID:'console',HERDR_ACP_TAB_LEAD:'picked-lead',ACP_TEAM_CWD:'invalid-ignored-inherited-workspace'};
 await writeFile(settings,JSON.stringify({adapter:'default-lead',language:'en',effort:'high'}));
 const picked=await run(config,settings,['/options','/main default-lead','/main','/quit'],scoped,tmp);
 assert.match(picked,/Agent for this tab: picked-lead/);
 assert.ok(picked.includes('Workspace: '+await realpath(tmp)));
 assert.match(picked,/"current": "high"/);
 assert.match(picked,/Changed agent for this tab only: default-lead/);
 assert.doesNotMatch(picked,/\/lang|\/strong|\/help/);
 assert.deepEqual(JSON.parse(await readFile(settings,'utf8')),{adapter:'default-lead',language:'en',effort:'high'});
 const ordinary=await run(config,settings,['/options','/quit'],{HERDR_PLUGIN_ID:'',HERDR_PLUGIN_ENTRYPOINT_ID:'',ACP_TEAM_CWD:tmp,HERDR_ACP_TAB_LEAD:'picked-lead'},tmp);
 assert.match(ordinary,/Lead agent: default-lead/);
 await writeFile(settings,JSON.stringify({adapter:'default-lead',language:'zh-CN',effort:'default'}));
 const zh=await run(config,settings,['/options','/quit'],scoped,tmp);
 assert.match(zh,/本标签页 Agent：picked-lead/);
 assert.match(zh,/"当前": "medium"/);
 assert.doesNotMatch(zh,/\/lang|\/strong|\/help/);
});

test('an idle Codex tab does not create a session, and its turns reuse one session',async t=>{
 const tmp=await mkdtemp(join(tmpdir(),'herdr-codex-session-'));
 t.after(()=>rm(tmp,{recursive:true,force:true,maxRetries:5,retryDelay:100}));
 const config=join(tmp,'adapters.json'),settings=join(tmp,'settings.json'),trace=join(tmp,'methods.txt');
 const fixture={command:process.execPath,args:[file('native-manager-fixture.mjs'),'--trace='+trace,'--echo']};
 await writeFile(config,JSON.stringify({'codex-acp':fixture}));
 const unbound=await run(config,settings,['/lang en','/main','/status','/quit'],{},tmp);
 assert.match(unbound,/Current lead agent: Not set/);
 assert.equal(await readFile(trace,'utf8').catch(e=>e.code),'ENOENT');
 await writeFile(settings,JSON.stringify({adapter:'codex-acp',language:'en'}));
 await run(config,settings,['/options','one','two','/quit'],{},tmp);
 assert.deepEqual((await readFile(trace,'utf8')).trim().split('\n'),['initialize','session/new','session/prompt','session/prompt']);
});
