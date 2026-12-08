import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, readFile,readdir,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import {normalizeCommunication,createCommunicationStatus} from './communication-policy.mjs';
import {entry,lines,Team} from './team.mjs';
import {spawn} from 'node:child_process';
import {Coordinator} from './coordinator.mjs';

function fake(policy,scenario={}){
  const events=[],called=[],opened=[];
  const team=new Team({communication:policy,status:{record:(...args)=>events.push(args)}});
  const ids=['main','primary','second','third','peer'];
  const c=new Coordinator(team,{cwd:process.cwd(),catalog:()=>ids.map(id=>({id,name:id,config:{}}))});
  c.lead={id:'lead',adapterId:'main'};
  team.members.set('lead',{id:'lead',adapterId:'main',client:{active:true,dead:false,stop(){}},inbox:[],cursor:0,parent:null});
  c.open=async(session,adapterId,parent,deadline)=>{
    opened.push({adapterId,deadline});
    if(scenario[adapterId]==='startup')throw Error('Executable unavailable');
    if(scenario[adapterId]==='auth')throw Error('Authentication required');
    team.members.set(session,{id:session,adapterId,parent,inbox:[],cursor:0,client:{
      dead:false,active:false,teamTools:false,stop(){this.dead=true;},
      async prompt(text){
        called.push({adapterId,text});
        if(scenario[adapterId]==='timeout')throw Error('Prompt timed out');
        if(scenario[adapterId]==='cancelled')return {text:'',stopReason:'cancelled'};
        if(scenario[adapterId]==='pause')await scenario.resume;
        if(['unable','unsafe-unable'].includes(scenario[adapterId])){
          const nonce=text.match(/"herdr":"([a-f0-9-]+)"/)?.[1];
          return {text:JSON.stringify({herdr:nonce,unable:{notStarted:true}}),stopReason:'end_turn',toolActivity:scenario[adapterId]==='unsafe-unable'};
        }
        return {text:adapterId+' answered',stopReason:'end_turn'};
      }
    }});
  };
  const dispatch=()=>c.withRound(()=>c.dispatch('lead',[{target:'primary',text:'test task'}]).then(r=>r[0]));
  return {c,team,events,called,opened,dispatch};
}

test('communication settings validate, preserve order, cap input and ignore retired formatting',()=>{
  assert.throws(()=>normalizeCommunication({blocked:'x'},{strict:true}),/list/);
  assert.throws(()=>normalizeCommunication({fallbacks:{first:['first']}},{strict:true}),/self/);
  assert.throws(()=>normalizeCommunication({agents:{a:{secret:'x'}}},{strict:true}),/Unknown/);
  const p=normalizeCommunication({blocked:['a','a'],fallbacks:{one:['three','two','one']},format:'legacy {text}',rules:'x\x1by'});
  assert.deepEqual(p,{blocked:['a'],fallbacks:{one:['three','two']},agents:{},rules:'xy'});
  assert.equal('format' in p,false);
});

test('blocking is bidirectional and queued peer notes remain filtered after a change',async()=>{
  const {c,team,events}=fake({});
  c.workers.set('primary','worker-primary');
  await c.open('worker-primary','primary','lead');
  team.send('lead','worker-primary','queued peer text');
  assert.equal(team.inbox('worker-primary').length,1);
  team.setCommunication({blocked:['primary']});
  assert.equal(team.inbox('worker-primary').length,0);
  assert.equal(team.allowed('lead').length,0);
  assert.throws(()=>team.send('worker-primary','lead','reply'),/blocked/);
  assert.throws(()=>team.send('lead','worker-primary','new request'),/blocked/);
  assert.ok(!c.roster('lead').agents.some(x=>x.target==='primary'));
  const [r]=await c.withRound(()=>c.dispatch('lead',[{target:'primary',text:'blocked task'}]));
  assert.equal(r.ok,false);
  assert.ok(events.some(e=>e[0]==='main'&&e[1]==='primary'&&e[2]==='blocked'));
  assert.ok(events.some(e=>e[0]==='primary'&&e[1]==='main'&&e[2]==='blocked'));
});
test('the active managed lead can keep its own context when blocked bidirectionally',async()=>{
  const f=fake({agents:{main:{identity:'chosen lead',memory:'private lead note'},primary:{memory:'other note'}},rules:'Stay in scope'});
  f.c.workers.set('primary','operator');
  await f.c.open('operator','primary','lead');
  f.team.send('operator','lead','pending peer note');
  f.team.send('lead','operator','pending lead note');
  f.team.send(null,'lead','actual operator note');
  const policy=f.team.communication;
  f.team.setCommunication({...policy,blocked:['main']});
  assert.deepEqual(f.team.inbox('lead').map(x=>x.text),['actual operator note']);
  assert.deepEqual(f.team.inbox('operator'),[]);
  await f.c.withRound(()=>{
    f.team.members.get('operator').client.active=true;
    assert.throws(()=>f.c.message('operator','main','reply'),/blocked/);
    assert.throws(()=>f.c.message('lead','primary','request'),/blocked/);
  });
  const dispatch=await f.dispatch();
  assert.equal(dispatch.ok,false);
  assert.match(dispatch.error,/blocked/);
  assert.deepEqual(f.c.roster('lead').ownOperatorPreferences,{identity:'chosen lead',memory:'private lead note',rules:'Stay in scope'});
  assert.doesNotMatch(f.team.promptContext('lead'),/other note|pending peer note/);
  assert.match(f.team.promptContext('lead'),/private lead note.*Stay in scope/);
});

test('fallback uses configured order and never sends a blocked or self target',async()=>{
  const f=fake({blocked:['second'],fallbacks:{primary:['main','second','third']}},{primary:'startup'});
  const r=await f.dispatch();
  assert.equal(r.fulfilledBy,'third');
  assert.deepEqual(r.attempts,['primary','third']);
  assert.deepEqual(f.called.map(x=>x.adapterId),['third']);
  assert.equal(f.opened[0].deadline,f.opened[1].deadline);
  assert.ok(f.events.some(e=>e[1]==='third'&&e[2]==='handoff'));
});
test('fallback honors an explicit unstarted receipt but never replays ambiguous or possibly mutating work',async()=>{
  for(const scenario of ['unable','unsafe-unable','timeout','auth']){
    const f=fake({fallbacks:{primary:['second']}},{primary:scenario});
    const r=await f.dispatch();
    if(scenario==='unable'){
      assert.equal(r.ok,true);
      assert.equal(r.fulfilledBy,'second');
    }else{
      assert.equal(r.ok,false);
      assert.equal(r.retrySuppressed,true);
      assert.ok(!f.opened.some(o=>o.adapterId==='second'));
    }
  }
});
test('adapter cancellation is marked, never replayed, and a subsequent operator dispatch can complete',async()=>{
  const scenario={primary:'cancelled'};
  const f=fake({fallbacks:{primary:['third']}},scenario);
  const cancelled=await f.dispatch();
  assert.equal(cancelled.retrySuppressed,true);
  assert.match(cancelled.error,/cancelled/);
  assert.ok(f.events.some(e=>e[0]==='main'&&e[1]==='primary'&&e[2]==='failed'&&e[3]==='cancelled'));
  assert.ok(!f.opened.some(o=>o.adapterId==='third'));
  scenario.primary='ready';
  assert.equal((await f.dispatch()).ok,true);
  assert.equal(f.events.at(-1)[2],'complete');
});
test('a duplicate request does not replace the original live route status',async()=>{
  let resume;
  const scenario={primary:'pause',resume:new Promise(resolve=>{resume=resolve;})};
  const f=fake({},scenario);
  await f.c.withRound(async()=>{
    const request=f.c.dispatch('lead',[{target:'primary',text:'first task'}]);
    const duplicate=await f.c.dispatch('lead',[{target:'primary',text:'duplicate task'}]);
    try{assert.equal(duplicate[0].ok,false);assert.match(duplicate[0].error,/already running/);}
    finally{resume();}
    assert.equal((await request)[0].ok,true);
  });
  assert.deepEqual(f.events.map(e=>e[2]),['queued','working','complete']);
});

test('per-adapter context stays with that adapter and legacy format does not change inbox keys or content',async()=>{
  const f=fake({format:'{from} -> {to}: {text}',agents:{primary:{identity:'my identity',memory:'my memory'},third:{memory:'not shared'}},rules:'Follow this task'});
  f.c.workers.set('primary','worker-primary');
  await f.c.open('worker-primary','primary','lead');
  f.team.send('lead','worker-primary','hi');
  assert.deepEqual(f.c.roster('lead').ownOperatorPreferences,{rules:'Follow this task'});
  assert.deepEqual(f.c.roster('worker-primary').ownOperatorPreferences,{identity:'my identity',memory:'my memory',rules:'Follow this task'});
  assert.doesNotMatch(JSON.stringify(f.c.roster('lead')),/my memory|not shared/);
  assert.deepEqual(f.team.gateway('worker-primary','inbox',{}),[{seq:1,from:'lead',to:'worker-primary',text:'hi'}]);
  const r=await f.dispatch();
  assert.equal(r.ok,true);
  assert.match(f.called[0].text,/my identity.*my memory.*Follow this task/);
  assert.match(f.called[0].text,/never authorize new work/);
  assert.doesNotMatch(f.called[0].text,/not shared/);
  assert.match(f.called[0].text,/"text":"hi"/);
  assert.doesNotMatch(f.called[0].text,/main -> primary: hi/);
});
test('status files are atomic bounded metadata and removed only for their owner',async t=>{
  const temp=await mkdtemp(join(tmpdir(),'herdr-comm-status-'));
  t.after(()=>rm(temp,{recursive:true,force:true,maxRetries:3,retryDelay:80}));
  const env={HERDR_SOCKET_PATH:'test-socket',HERDR_PANE_ID:'w1:p2'};
  const a=createCommunicationStatus(join(temp,'prefs.json'),env);
  const b=createCommunicationStatus(join(temp,'prefs.json'),env);
  assert.ok(a&&b);
  const scope=join(temp,'communication-status');
  for(let i=0;i<100;i++)a.record('main','member','working',{prompt:'never write'});
  a.record('secret text','member','complete');
  b.record('main','other','message');
  b.record('main','other','failed','cancelled');
  b.record('main','last','failed','arbitrary private error');
  let snapshots=[];
  for(let i=0;i<60;i++){
    const files=(await readdir(scope).catch(()=>[])).filter(n=>/^[0-9a-f]{32}\.json$/.test(n));
    snapshots=await Promise.all(files.map(n=>readFile(join(scope,n),'utf8').then(t=>JSON.parse(t))));
    if(snapshots.length===2)break;
    await wait(50);
  }
  assert.equal(snapshots.length,2);
  const row=snapshots.find(s=>s.events.length===80);
  assert.equal(row.socket,env.HERDR_SOCKET_PATH);
  assert.equal(row.pane,env.HERDR_PANE_ID);
  assert.deepEqual(Object.keys(row.events[0]),['from','target','state','at']);
  assert.doesNotMatch(JSON.stringify(snapshots),/never write|secret text|arbitrary private error/);
  const other=snapshots.find(s=>s.events.length===3).events;
  assert.equal(other[1].reason,'cancelled');
  assert.equal(other[2].reason,undefined);
  await a.close();
  assert.equal((await readdir(scope)).length,1);
  await b.close();
  assert.deepEqual(await readdir(scope),[]);
});

test('native Codex protocol gets its own profile at initialization and freshly configured roster only',async t=>{
  const temp=await mkdtemp(join(tmpdir(),'herdr-native-communication-'));
  const settings=join(temp,'terminal-settings.json');
  const original={agents:{'codex-acp':{identity:'planner',memory:'own note'},worker:{memory:'other private note'}},rules:'check scope'};
  const settingsFor=()=>({adapter:'another-main',communication:original,
    adapters:{worker:{command:process.execPath,args:[]}}});
  await writeFile(settings,JSON.stringify(settingsFor()));
  const child=spawn(process.execPath,[entry,'--native-codex',temp],{cwd:temp,windowsHide:true,
    env:{...process.env,HERDR_ACP_TERMINAL_SETTINGS:settings,HERDR_PLUGIN_CONFIG_DIR:temp},stdio:'pipe'});
  const closed=new Promise(resolve=>child.once('close',resolve));
  t.after(async()=>{child.stdin.end();await closed;await rm(temp,{recursive:true,force:true,maxRetries:3,retryDelay:80});});
  child.stderr.resume();
  const pending=new Map();
  function fail(error){for(const p of pending.values())p.reject(error);pending.clear();}
  child.once('error',fail);child.once('close',()=>fail(Error('Synthetic server closed')));
  lines(child.stdout,value=>{const p=pending.get(value.id);if(p){pending.delete(value.id);p.resolve(value.result);}},fail);
  const send=(id,method,params)=>new Promise((resolve,reject)=>{
    pending.set(id,{resolve,reject});
    child.stdin.write(JSON.stringify({jsonrpc:'2.0',id,method,params})+'\n');
  });
  const init=await send(1,'initialize',{protocolVersion:'2025-06-18'});
  assert.match(init.instructions,/planner.*own note.*check scope/);
  assert.doesNotMatch(init.instructions,/other private note/);
  original.agents['codex-acp'].memory='new own note';
  original.blocked=['codex-acp'];
  await writeFile(settings,JSON.stringify(settingsFor()));
  const response=await send(2,'tools/call',{name:'team_roster',arguments:{}});
  const roster=JSON.parse(response.content[0].text);
  assert.deepEqual(roster.ownOperatorPreferences,{identity:'planner',memory:'new own note',rules:'check scope'});
  assert.doesNotMatch(JSON.stringify(roster),/other private note/);
  assert.deepEqual(roster.agents,[]);
  const denied=await send(3,'tools/call',{name:'team_send',arguments:{to:'worker',text:'do not queue'}});
  assert.equal(denied.isError,true);
  assert.match(denied.content[0].text,/blocked/);
  const blocked=await send(4,'tools/call',{name:'team_dispatch',arguments:{jobs:[{target:'worker',text:'do not start'}]}});
  assert.match(JSON.parse(blocked.content[0].text)[0].error,/blocked/);
});
