import assert from 'node:assert/strict';
import {test} from 'node:test';
import {spawn} from 'node:child_process';
import {mkdtemp,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {terminalArgs} from './agent-terminal.mjs';
import {lines} from './team.mjs';

const script=name=>fileURLToPath(new URL(name,import.meta.url));

test('native launch passes a scoped MCP server only to Codex, never runs an ACP command as the visible CLI',()=>{
  const cli={prefix:['/npm/codex.js']};
  const cwd='C:\\Project with spaces';
  const args=terminalArgs({id:'codex-acp'},cli,cwd,{
    HERDR_ACP_TERMINAL_SETTINGS:'C:\\profile with spaces\\terminal-settings.json',
    OPENAI_API_KEY:'never-copy',
  });
  assert.equal(args[0],cli.prefix[0]);
  const value=args.find(arg=>arg.startsWith('mcp_servers.herdr_acp_team.args=')).split('=')[1];
  assert.deepEqual(JSON.parse(value),[script('./mcp.mjs'),'--native-codex',cwd]);
  assert.ok(args.some(arg=>arg.includes('HERDR_ACP_TERMINAL_SETTINGS')));
  assert.ok(!args.some(arg=>arg.includes('never-copy')));
  assert.deepEqual(terminalArgs({id:'trae'},cli,cwd),cli.prefix);
});

test('native Codex MCP dispatches to an actual ACP process and can receive its nested peer notes',async t=>{
  const dir=await mkdtemp(join(tmpdir(),'herdr-native-cli-'));
  const path=join(dir,'settings.json');
  const config={command:process.execPath,args:[script('./fixture.mjs')]};
  await writeFile(path,JSON.stringify({adapters:{'worker-a':config,'worker-b':config,'codex-acp':config}}));
  const child=spawn(process.execPath,[script('./mcp.mjs'),'--native-codex',dir],{
    env:{...process.env,HERDR_ACP_TERMINAL_SETTINGS:path,HERDR_PLUGIN_CONFIG_DIR:dir},
    stdio:['pipe','pipe','inherit'],windowsHide:true,
  });
  const closed=new Promise(resolve=>child.once('close',resolve));
  t.after(async()=>{child.stdin.end();await closed;await rm(dir,{force:true,recursive:true});});
  const pending=new Map();
  let index=0;
  function fail(e){for(const {reject} of pending.values())reject(e);pending.clear();}
  child.once('error',fail);
  child.once('close',()=>fail(Error('MCP server exited')));
  lines(child.stdout,x=>{const slot=pending.get(x.id);if(slot){pending.delete(x.id);slot.resolve(x.result);}},fail);
  const request=(method,params)=>new Promise((resolve,reject)=>{
    const id=++index;
    pending.set(id,{resolve,reject});
    child.stdin.write(JSON.stringify({jsonrpc:'2.0',id,method,params})+'\n');
  });
  const tool=async(name,args={})=>{
    const response=await request('tools/call',{name,arguments:args});
    assert.notEqual(response.isError,true,JSON.stringify(response));
    return JSON.parse(response.content[0].text);
  };
  const init=await request('initialize',{protocolVersion:'2025-06-18'});
  assert.match(init.instructions,/team_dispatch/);
  const roster=await tool('team_roster');
  assert.equal(roster.lead,'main-native');
  assert.ok(roster.agents.some(a=>a.target==='worker-a'&&a.role==='worker'));
  const [answer]=await tool('team_dispatch',{jobs:[{target:'worker-a',text:'ask-peer'}]});
  assert.equal(answer.ok,true,JSON.stringify(answer));
  assert.ok(answer.routes.some(route=>route.target==='worker-b'&&route.status==='complete'));
  const [denied]=await tool('team_dispatch',{jobs:[{target:'codex-acp',text:'loop'}]});
  assert.equal(denied.ok,false);
  assert.match(denied.error,/lead is already handling/);
});
