import assert from 'node:assert/strict';
import test from 'node:test';
import {realpath} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import {DEFAULT_PANE_TITLE,defaultConsoleCwd,focusOrOpenDefaultConsole} from './default-console.mjs';

const pluginDir=fileURLToPath(new URL('.',import.meta.url));
const root=fileURLToPath(new URL('../../',import.meta.url));
const existing={pane_id:'w1:p2',tab_id:'w1:t2',workspace_id:'w1',label:DEFAULT_PANE_TITLE,focused:true,cwd:pluginDir};
const pluginReply=(pane,type='plugin_pane_focused')=>({type,plugin_pane:{plugin_id:'local.acp-team',entrypoint:'console',pane}});
function recording(panes,tabs,answer){
  const calls=[];
  return {calls,call:async (...args)=>{
    calls.push(args);
    if(args[0]==='pane'&&args[1]==='list')return {panes};
    if(args[0]==='tab'&&args[1]==='list')return {tabs};
    return answer(args);
  }};
}
test('reopening prioritizes and verifies main, preserving old and custom tab titles',async()=>{
  const main={...existing,pane_id:'wA:pC',tab_id:'wA:tC',focused:false};
  const t=recording([existing,main],[{tab_id:existing.tab_id,label:'Personal'},{tab_id:main.tab_id,label:'main'}],args=>{
    if(args[0]==='plugin'&&args[2]==='focus')return pluginReply(main);
    if(args[0]==='tab'&&args[1]==='focus')return {};
    throw Error('Unexpected mutation: '+args.join(' '));
  });
  const r=await focusOrOpenDefaultConsole(t.call);
  assert.equal(r.plugin_pane.pane.pane_id,main.pane_id);
  assert.deepEqual(t.calls.slice(2),[['plugin','pane','focus','wA:pC'],['tab','focus','wA:tC']]);
});
test('a fresh shared console is labeled main in the focused workspace cwd only',async()=>{
  const opened={...existing,pane_id:'w1:p4',tab_id:'w1:t4'};
  const t=recording([{...existing,label:'ordinary shell',foreground_cwd:root}],[],args=>{
    if(args[0]==='workspace')return {workspaces:[]};
    if(args[0]==='plugin'&&args[2]==='open')return pluginReply(opened,'plugin_pane_opened');
    return {};
  });
  await focusOrOpenDefaultConsole(t.call,{workspace:'w1',settings:'/fixture/settings.json'});
  const req=t.calls.find(args=>args[0]==='plugin'&&args[2]==='open');
  assert.equal(req[req.indexOf('--cwd')+1],await realpath(root));
  assert.equal(req[req.indexOf('--workspace')+1],'w1');
  assert.deepEqual(t.calls.slice(-2),[['tab','rename','w1:t4','main'],['tab','focus','w1:t4']]);
});
test('recognizes the exact plugin directory placeholder but honors explicit cwd',async()=>{
  const inferred=await defaultConsoleCwd({panes:[existing],initial:pluginDir,fallback:root});
  assert.equal(inferred,await realpath(root));
  const explicit=await defaultConsoleCwd({cwd:pluginDir,panes:[existing],fallback:root});
  assert.equal(explicit,await realpath(pluginDir));
});

test('missing controls in a confirmed legacy ACP pane create main once without closing anything', async()=>{
  const focused={...existing,focused:true};
  const fresh={...existing,pane_id:'w1:p4',tab_id:'w1:t4',focused:true};
  const oldTabs=[{tab_id:focused.tab_id,label:'1'}];
  const calls=[];
  const probe=async (pane,socket)=>{
    calls.push([pane,socket]);
    return false;
  };
  const t=recording([focused],oldTabs,args=>{
    if(args[0]==='workspace')return {workspaces:[]};
    if(args[0]==='plugin'&&args[2]==='focus')return pluginReply(focused);
    if(args[0]==='plugin'&&args[2]==='open')return pluginReply(fresh,'plugin_pane_opened');
    return {};
  });
  const result=await focusOrOpenDefaultConsole(t.call,{getSocketPath:()=>'/exact/socket',probe});
  assert.equal(result.plugin_pane.pane.pane_id,fresh.pane_id);
  assert.deepEqual(calls,[[focused.pane_id,'/exact/socket']]);
  assert.deepEqual(t.calls.filter(args=>args[1]==='rename'),[['tab','rename',fresh.tab_id,'main']]);
  assert.ok(t.calls.every(args=>!args.includes('close')));
  const reopened=recording([focused,fresh],[...oldTabs,{tab_id:fresh.tab_id,label:'main'}],args=>{
    if(args[0]==='plugin'&&args[2]==='focus')return pluginReply(fresh);
    if(args[0]==='tab'&&args[1]==='focus')return {};
    throw Error('Unexpected mutation: '+args.join(' '));
  });
  await focusOrOpenDefaultConsole(reopened.call,{getSocketPath:()=>'/exact/socket',probe});
  assert.equal(calls.length,1);
  const ambiguous=recording([focused],oldTabs,args=>{
    if(args[0]==='plugin'&&args[2]==='focus')return pluginReply(focused);
    if(args[0]==='tab'&&args[1]==='focus')return {};
    throw Error('Unexpected mutation: '+args.join(' '));
  });
  await focusOrOpenDefaultConsole(ambiguous.call,{getSocketPath:()=>null,probe});
  assert.equal(calls.length,1);
});

test('legacy plugin cwd inherits a usable pane in the same workspace only',async()=>{
 const elsewhere=fileURLToPath(new URL('../',import.meta.url));
 const pane={...existing,focused:false,cwd:root};
 const other={...pane,workspace_id:'w2',cwd:elsewhere};
 const cwd=await defaultConsoleCwd({panes:[existing,pane,other],workspace:'w1',initial:elsewhere});
 assert.equal(cwd,await realpath(root));
});
