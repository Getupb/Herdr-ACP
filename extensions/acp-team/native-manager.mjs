import {execFile,spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {checkCliReply,cliProbeArgs} from './cli-reply-check.mjs';
import {mkdir,mkdtemp,open,realpath,stat,rm} from 'node:fs/promises';
import {dirname,isAbsolute,join} from 'node:path';
import {tmpdir} from 'node:os';
import {promisify} from 'node:util';
import {ACP,adapter,discover,discoverSelectedAdapter,identifier,safe} from './team.mjs';
import {cliLoginState,localCli,localProviders,offeredLoginPlan} from './local-clis.mjs';
import {
  catalog,catalogSources,languageOf,preferredLead,
  previousPreferences,readPreferences,resolveSpec,settingsFile,updatePreferences
} from './terminal-preferences.mjs';

const execute=promisify(execFile);
const providers=new Map(localProviders.map(p=>[p.id,p]));
const loginHistoryMs=7*24*60*60*1000;
const manualSignInMs=30*60*1000;
// Leave room for helper startup, validation and sending the UI response.
const connectionsProbeBudgetMs=8000;
const protocolGuide='https://agentclientprotocol.com/get-started/introduction';
const cleanError=e=>safe(e?.message??e).slice(0,500);
const tr=(p,zh,en)=>languageOf(p.language)==='en'?en:zh;
const fullFile=async p=>{
  try{const path=await realpath(p);return (await stat(path)).isFile()?path:null;}catch{return null;}
};
async function npmLauncher(){
  // Use the npm CLI bundled beside Node, not a shell shim on PATH.
  const paths=[join(dirname(process.execPath),'node_modules','npm','bin','npm-cli.js')];
  if(process.platform!=='win32')paths.push(join(dirname(dirname(process.execPath)),'lib','node_modules','npm','bin','npm-cli.js'),'/usr/share/nodejs/npm/bin/npm-cli.js');
  for(const path of paths){const cli=await fullFile(path);if(cli)return cli;}
  return null;
}
async function fingerprint(config){
  const fileVersion=async p=>{
    try{const info=await stat(p);return [info.size,info.mtimeMs];}catch{return null;}
  };
  // An npm shim resolves to node + an absolute program entry, both matter.
  const fileStamps=await Promise.all([config.command,...config.args.filter(isAbsolute)].map(fileVersion));
  return createHash('sha256').update(JSON.stringify([config,fileStamps])).digest('hex');
}
async function inEmptyWorkspace(work){
  const dir=await mkdtemp(join(tmpdir(),'herdr-acp-check-'));
  try{return await work(dir);}finally{await rm(dir,{recursive:true,force:true,maxRetries:4,retryDelay:100}).catch(()=>{});}
}
async function probe(id,config){
  return inEmptyWorkspace(async dir=>{
    const client=new ACP(config,dir);
    try{
      const r=await client.initialize();
      // Codex creates a desktop thread on session/new. Configuration only
      // needs to check the adapter handshake; account status is separate.
      const identity={verifiedAt:new Date().toISOString(),agent:safe(r.agentInfo?.name).slice(0,100)};
      if(id==='codex-acp')return {...identity,handshakeReady:true};
      try{
        await client.start(dir,null);
        return {...identity,sessionReady:true};
      }catch(err){
        // Handshake alone is different from an authenticated, usable session.
        return {...identity,sessionReady:false,error:cleanError(err)};
      }
    }finally{client.stop();}
  });
}
async function loginStamp(cli){
  return createHash('sha256').update(cli.path).update(await fingerprint({command:cli.command,args:cli.prefix})).digest('hex');
}
async function displayLogin(prefs,previous,id,provider,cli,config,nativeStamp){
  if(!cli)return {loginState:'unknown'};
  const checks=prefs.loginChecks??{};
  const receipt=Object.hasOwn(checks,id)?checks[id]:null;
  const matches=receipt?.fingerprint===nativeStamp&&receipt?.source==='cli-reply';
  const official=await cliLoginState(provider,cli);
  if(official!=='unknown')return {loginState:official,loginSource:'official'};
  if(matches&&['logged-in','logged-out'].includes(receipt.state))
    return {loginState:receipt.state,loginSource:'cli-reply',loginCheckedAt:receipt.checkedAt};
  // Earlier previews keyed historical status to both binaries. Preserve
  // that evidence, but never mistake it for a new native test reply.
  const prior=previous.loginChecks??{};
  const possible=[receipt,Object.hasOwn(prior,id)?prior[id]:null]
    .filter(record=>{
      const elapsed=Date.now()-Date.parse(record?.checkedAt);
      return elapsed>=0&&elapsed<loginHistoryMs&&['logged-in','logged-out'].includes(record?.state);
    }).sort((a,b)=>Date.parse(b.checkedAt)-Date.parse(a.checkedAt));
  if(possible.length){
    const native=nativeStamp;
    const legacy=createHash('sha256').update(cli.path).update(await fingerprint({command:cli.command,args:cli.prefix}))
      .update(config?await fingerprint(config):'no-acp').digest('hex');
    const old=possible.find(record=>record.fingerprint===native||record.fingerprint===legacy);
    if(old)return {loginState:'unknown',lastKnownLoginState:old.state,loginCheckedAt:old.checkedAt};
  }
  return {loginState:'unknown'};
}

const modelOutcomes=new Set(['passed','failed','unauthenticated','queued','timeout','model-timeout','region','quota','network','unsupported']);
const modelStages=new Set(['not-started','process-started','session-initialized','queue-reported','model-output','result-received']);
function savedModelCheck(prefs,id,stamp){
  const check=prefs.modelChecks?.[id];
  if(check?.fingerprint!==stamp||!modelOutcomes.has(check.outcome)||!modelStages.has(check.stage)
    ||!Number.isInteger(check.elapsedMs)||check.elapsedMs<0||check.elapsedMs>10000)return null;
  return {outcome:check.outcome,stage:check.stage,elapsedMs:check.elapsedMs};
}

const sameConfig=(left,right)=>!!left&&!!right&&left.command===right.command&&JSON.stringify(left.args)===JSON.stringify(right.args);
async function trustedLocalConfig(id,current){
  if(!current||!providers.has(id))return null;
  // Compare against fresh vetted built-ins, not manual/overridden definitions.
  const recipe=(await discover())[id];
  if(!recipe)return null;
  try{const trusted=await adapter(recipe);return sameConfig(current,trusted)?trusted:null;}catch{return null;}
}
async function retireCliReceipt(prefs,id){
  if(!Object.hasOwn(prefs.loginChecks??{},id)||prefs.loginChecks[id]?.source!=='cli-reply')return prefs;
  return updatePreferences(p=>{
    const old=p.loginChecks?.[id];
    return old?.source==='cli-reply'?{loginChecks:{...p.loginChecks,[id]:{...old,source:'historical'}}}:{};
  });
}

async function openOfficial(url){
  if(typeof url!=='string'||new URL(url).protocol!=='https:')throw Error('Invalid official URL');
  const win=process.platform==='win32';
  const launcher=win?join(process.env.SystemRoot??'C:\\Windows','System32','rundll32.exe'):process.platform==='darwin'?'open':'xdg-open';
  const args=win?['url.dll,FileProtocolHandler',url]:[url];
  await new Promise((resolve,reject)=>{
    const child=spawn(launcher,args,{stdio:'ignore',detached:true,windowsHide:true,shell:false});
    child.once('error',reject);
    child.once('spawn',()=>{child.unref();resolve();});
  });
}

const response=async(prefs,available)=>({
  language:languageOf(prefs.language)??'zh-CN',
  adapter:preferredLead(prefs),
  adapters:[...available.keys()].sort(),effort:prefs.effort==='high'?'high':'default'
});

async function inventory(prefs,{withLogin=true,only=null,loginOverride=null}={}){
  const {available,defined}=await catalogSources({prefs});
  const previous=await previousPreferences();
  const names=new Set([...providers.keys(),...defined,...available.keys()].filter(id=>only===null||id===only));
  const npm=await npmLauncher();
  const entries=await Promise.all([...names].filter(id=>{try{identifier(id);return true;}catch{return false;}}).map(async id=>{
    const provider=providers.get(id);
    const cli=provider?await localCli(provider):null;
    const config=available.get(id);
    const nativeStamp=cli?await loginStamp(cli):null;
    const stamp=config?await fingerprint(config):null;
    const receipt=stamp?[prefs,previous].flatMap(owner=>{
      const checks=owner.acpChecks??{};
      return Object.hasOwn(checks,id)?[checks[id]]:[];
    }).find(saved=>saved?.fingerprint===stamp):null;
    const hasWrapper=!!(provider?.adapterDownload&&config);
    const configured=defined.has(id);
    const native=cli&&provider?.args!==null&&config?.command===cli.command&&
      JSON.stringify(config.args)===JSON.stringify([...cli.prefix,...provider.args]);
    const acpSource=hasWrapper?'adapter':native?'native':config||configured?'manual':'none';
    // A known native flag is only a recipe: locating the CLI by itself
    // neither installs a distinct adapter nor proves the flag/ACP handshake.
    const acpKind=configured?'saved':hasWrapper?'separate-adapter':config?'native-recipe':'none';
    const acpState=receipt?.sessionReady?'verified':receipt?.error?'broken':
      configured?(config?'configured':'broken'):config?'detected':'none';
    return {
      id,name:provider?.name??id,cliPath:cli?.path??null,
      cliState:provider?(cli?'installed':'missing'):'unknown',
      ...(loginOverride?.id===id?loginOverride.state:withLogin?await displayLogin(prefs,previous,id,provider,cli,config,nativeStamp):{loginState:'unknown'}),
      modelCheck:nativeStamp?savedModelCheck(prefs,id,nativeStamp):null,
      canLogin:!!offeredLoginPlan(provider,cli),canLogout:!!offeredLoginPlan(provider,cli,'logout'),
      acpState,acpKind,acpSource,configured,canVerify:!!config,
      canCreate:!configured&&!!((config&&(native||hasWrapper))||(cli&&provider?.adapterDownload)),
      doc:provider?.doc??protocolGuide,download:provider?.download??null,
      downloadMode:provider?.download?(provider.npm&&npm?'npm':'guide'):null,
      adapterDownload:provider?.adapterDownload??null,login:provider?.login??null,
      verifiedAt:receipt?.verifiedAt??null,sessionReady:receipt?.sessionReady??null,
      error:receipt?.error??(acpState==='broken'?tr(prefs,'无法找到已配置的 ACP 可执行文件。','Configured ACP executable cannot be resolved.'):null)
    };
  }));
  return {...await response(prefs,available),providers:entries};
}

async function installVettedPackage(pkg,{allowScripts=true}={}){
  const npm=await npmLauncher();
  if(!npm)throw Error('This Node installation does not include npm; use the official installation guide');
  // pkg is a constant from this module's provider table, never user or model text.
  // Do not run a mutable vendor script downloaded directly into a shell.
  try{
    await inEmptyWorkspace(cwd=>execute(process.execPath,[npm,'install','--global',pkg,'--registry=https://registry.npmjs.org/',
      '--no-audit','--no-fund','--fetch-retries=0',allowScripts?'--foreground-scripts':'--ignore-scripts'],
      {cwd,timeout:120000,maxBuffer:128*1024,windowsHide:true}));
  }catch(e){
    const tail=String(e.stderr??'').trim().split('\n').slice(-3).join(' ');
    throw Error('Package installation failed: '+cleanError(tail||e));
  }
}
async function saveCheck(id,config,result,spec=null,{lead=false}={}){
  const stamp=await fingerprint(config);
  await updatePreferences(p=>({
    ...(spec?{adapters:{...p.adapters,[id]:spec}}:{}),
    ...(lead?{adapter:id}:{}),
    acpChecks:{...p.acpChecks,[id]:{...result,fingerprint:stamp}}
  }));
}

// Read only the built-in vendor documentation. A model cannot supply the
// destination, and only fixed evidence labels (not fetched instructions) are sent.
export async function officialAcpEvidence(url, fetchDoc=globalThis.fetch){
  if(!url)return null;
  const address=new URL(url);
  if(address.protocol!=='https:'||address.username||address.password||address.port)return null;
  try{
    const response=await fetchDoc(address,{redirect:'error',credentials:'omit',signal:AbortSignal.timeout(3000),
      headers:{Accept:'text/html,text/plain,application/xhtml+xml'}});
    const mime=response.headers.get('content-type')??'';
    if(!response.ok||!response.body||!(/^(?:text\/|application\/xhtml\+xml)/i.test(mime)))return null;
    const reader=response.body.getReader(),decoder=new TextDecoder();
    let text='',remaining=256*1024;
    try{
      while(remaining>0){
        const {done,value}=await reader.read();
        if(done)break;
        const bytes=value.subarray(0,remaining);
        remaining-=bytes.length;
        text+=decoder.decode(bytes,{stream:true});
      }
      text+=decoder.decode();
    }finally{await reader.cancel().catch(()=>{});}
    text=text.replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi,' ')
      .replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi,' ').replace(/<[^>]*>/g,' ');
    const facts=[
      [/\bAgent Client Protocol\b|\bACP\b/i,'mentions-acp'],
      [/\bacp\s+serve\b|(?:^|\s)--(?:experimental-)?acp\b/i,'mentions-acp-launch-mode'],
      [/\b(?:stdio|standard input)\b/i,'mentions-stdio'],
    ].filter(([pattern])=>pattern.test(text)).map(([,label])=>label);
    return {source:url,observed:facts};
  }catch{return null;}
}

const providerAcpDocs=new Map([
  ['qwen','https://github.com/QwenLM/qwen-code/blob/main/docs/developers/daemon/01-architecture.md'],
  ['hermes','https://hermes-agent.nousresearch.com/docs/user-guide/features/acp'],
  ['mastracode','https://mastra.ai/reference/code-sdk/acp-server'],
  ['deepseek','https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/cli-help.md']
]);

async function advise(prefs,id,expectedLead){
  const a=await inventory(prefs,{withLogin:false}),row=a.providers.find(x=>x.id===id);
  if(!row)throw Error('No known CLI or ACP for '+id+'; use manual registration for a custom provider');
  if(row.configured)throw Error(tr(prefs,'该 ACP 已经配置，无需重复接入。','This ACP is already configured.'));
  const available=await catalog({prefs});
  const config=available.get(id);
  const provider=providers.get(id);
  // A discovered, built-in native/wrapper launch recipe needs no model.
  // These plans are still proposals; operator review precedes applying either.
  if(config&&['native','adapter'].includes(row.acpSource)){
    return {id,action:'create',source:'built-in',command:config.command,args:config.args};
  }
  if(!config&&row.cliState==='installed'&&provider?.adapterNpm&&provider?.adapterDownload){
    return {id,action:'install-wrapper',source:'built-in',url:provider.adapterDownload};
  }
  if(expectedLead==='--local')throw Error(tr(prefs,
    '没有可用的内置 ACP 配置。请选择主智能体或手动添加。',
    'No built-in ACP recipe is available. Choose a main agent or add the ACP manually.'));
  if(!expectedLead)throw Error(tr(prefs,
    '请先在「设置 → 连接」选择主智能体，再确认请求。',
    'Confirm the selected main agent in Settings > Connections before requesting help.'));
  identifier(expectedLead);
  if(a.adapter!==expectedLead)throw Error(tr(prefs,'主智能体已变更，请重新确认。','The main agent changed. Confirm again.'));
  const active=available.get(expectedLead);
  if(!active)throw Error('Set up the main agent before requesting its help');
  const document=providerAcpDocs.get(id)??provider?.doc??provider?.download;
  const evidence=await officialAcpEvidence(document);
  const manual=providerAcpDocs.has(id)||evidence?.observed.includes('mentions-acp');
  const actions=config?['create','unavailable']
    :row.adapterDownload?['install-wrapper','unavailable']
    :providerAcpDocs.has(id)?['manual-guide','unavailable']
    :row.cliState==='missing'&&row.download?['download','unavailable']
    :manual?['manual-guide','unavailable']:['unavailable'];
  const recommendation=await inEmptyWorkspace(async dir=>{
    const client=new ACP(active,dir);
    try{
      await client.initialize();
      await client.start(dir,null);
      const problem=JSON.stringify({language:languageOf(prefs.language)??'zh-CN',target:provider?id:'custom-acp',cliState:row.cliState,acpState:row.acpState,
        officialEvidence:evidence,publisherAcpGuide:manual?document:null,hasVettedLocalRecipe:!!config,allowedRecommendations:actions});
      const r=await client.prompt('Review the public vendor documentation evidence supplied by Herdr and propose a verified ACP integration action. Return JSON with the action key from allowedRecommendations. For manual-guide also include a short plain-text summary in the UI language explaining that the user should verify the installed CLI version and ACP stdio entry in the publisher guide. If the evidence is insufficient and no vetted integration is available, return {"action":"unavailable"}. Do not browse, run tools or shell commands, read or modify files, access credentials, produce commands/URLs, or apply any change. A separate user review is required before changes.\n'+problem,35000);
      let proposal;try{proposal=JSON.parse(r.text.trim());}catch{}
      if(r.stopReason!=='end_turn'||!actions.includes(proposal?.action))throw Error('Main agent did not return an allowed recommendation; no changes were made');
      return proposal;
    }finally{client.stop();}
  });
  if(recommendation.action==='unavailable')return null;
  if(recommendation.action==='manual-guide'){
    const summary=typeof recommendation.summary==='string'?safe(recommendation.summary).replace(/\s+/g,' ').trim().slice(0,180):'';
    const fallback=tr(prefs,'请对照官方文档核对已安装版本的 ACP 启动方式。','Check the installed version and its ACP startup mode against the official guide.');
    return {id,action:'manual-guide',args:[summary||fallback,document]};
  }
  return {id,action:recommendation.action,...(config?{command:config.command,args:config.args}:{})};
}

function loginActionPlan(prefs,provider,cli,action){
  const plan=offeredLoginPlan(provider,cli,action);
  if(!plan)return null;
  const {guide,note,...loginLaunch}=plan;
  const instruction=action!=='logout'
    ?tr(prefs,'在原厂 CLI 内按需登录。','Sign in inside the vendor CLI if needed.')
    :guide
      ?tr(prefs,'在原厂 CLI 中输入 ','In the vendor CLI, type ')+guide+
        tr(prefs,'，按提示退出登录。',' and follow its sign-out prompts.')
      :note==='account-menu'
        ?tr(prefs,'请在原厂 CLI 的账号设置中退出登录。','Use the account settings in the vendor CLI to sign out.')
        :tr(prefs,'正在通过原厂 CLI 退出登录。','Signing out through the vendor CLI.');
  return {message:instruction,loginProvider:provider.id,loginLaunch:{...loginLaunch,instruction}};
}

async function runStockProbe(provider,cli,stamp,deadline){
  const start=performance.now();
  let phase={stage:'not-started',queued:false,timedOut:false};
  let outcome=await inEmptyWorkspace(dir=>checkCliReply(provider,cli,dir,deadline,value=>{phase=value;}));
  const current=await localCli(provider);
  const unchanged=!!current&&stamp===await loginStamp(current);
  if(!unchanged)outcome='changed';
  else if(outcome==='passed'&&performance.now()>=deadline)outcome='timeout';
  const state=outcome==='passed'?'logged-in':outcome==='unauthenticated'?'logged-out':'unknown';
  const displayedOutcome=outcome==='queued'&&!phase.queued?(phase.timedOut?'timeout':'failed'):
    /^agy-(?:silent|no-result)$/.test(outcome)?'timeout':modelOutcomes.has(outcome)?outcome:'failed';
  const modelCheck={outcome:displayedOutcome,stage:phase.stage,elapsedMs:Math.min(10000,Math.round(performance.now()-start))};
  return {outcome,current,unchanged,state,modelCheck};
}

async function testBeforeSignIn(prefs,id,provider){
  // The UI also enforces its own ten-second deadline.
  const deadline=performance.now()+9000;
  const cli=provider?await localCli(provider):null;
  if(!offeredLoginPlan(provider,cli))throw Error(tr(prefs,
    '此项没有可用的 CLI 登录入口，请查看使用说明。',
    'There is no installed CLI sign-in entry. See the guide.'));
  const stamp=await loginStamp(cli);
  const official=await cliLoginState(provider,cli);
  const {outcome,current,unchanged,state,modelCheck}=await runStockProbe(provider,cli,stamp,deadline);
  if(unchanged)await updatePreferences(p=>({
    modelChecks:{...p.modelChecks,[id]:{...modelCheck,fingerprint:stamp}},
    ...(state==='unknown'||(official!=='unknown'&&official!==state)?{}:{loginChecks:{...p.loginChecks,[id]:{
      state,fingerprint:stamp,checkedAt:new Date().toISOString(),source:'cli-reply'}}})
  }));
  const confirmed=unchanged&&official!=='unknown'?official:state;
  // Keep the probe outcome internal; the native UI presents only success or
  // opens the vendor CLI. Commands are resolved by the login pane, not here.
  return {loginProvider:id,loginOutcome:outcome,providers:[{
    id,cliState:current?'installed':'missing',canLogin:!!offeredLoginPlan(provider,current),
    loginState:confirmed,modelCheck:unchanged?modelCheck:null,
    ...(confirmed!=='unknown'?{loginSource:state===confirmed&&state!=='unknown'?'cli-reply':'official'}:{})
  }]};
}

// A manual login pane can request one additional check, even for this same installation.
// Ordinary inventory and the Communication page never send test prompts.
export async function markManualSignIn(id){
  const provider=providers.get(id);
  if(!cliProbeArgs(id,'')||!provider)return;
  const cli=await localCli(provider);
  if(!cli)return;
  const fingerprint=await loginStamp(cli);
  await updatePreferences(p=>{
    const receipt=p.loginChecks?.[id];
    if(receipt?.source==='cli-reply'&&receipt.state==='logged-in'&&receipt.fingerprint===fingerprint)return {};
    return {manualSignIns:{...p.manualSignIns,[id]:{fingerprint,at:Date.now()}}};
  });
}
// A separate exclusive marker prevents two Herdr clients from sending the same
// fallback probe. It stores no login state, raw output or credentials. The
// fingerprint key allows a replacement installation to be checked on its own.
async function claimAutoSignIn(id,stamp){
  const dir=join(dirname(settingsFile),'auto-login-checks');
  try{
    await mkdir(dir,{recursive:true});
    const lock=await open(join(dir,id+'-'+stamp),'wx',0o600);
    await lock.close();
    return true;
  }catch{return false;}
}
async function inventoryOnConnections(prefs){
  const deadline=performance.now()+connectionsProbeBudgetMs;
  const snapshot=await inventory(prefs);
  const seen=prefs.manualSignIns??{};
  const manual=Object.entries(seen).sort((a,b)=>(b[1]?.at??0)-(a[1]?.at??0))[0];
  const findManual=(id,stamp)=>{
    const attempt=manual?.[1];
    const age=Date.now()-attempt?.at;
    return manual?.[0]===id&&age>=0&&age<manualSignInMs&&attempt.fingerprint===stamp;
  };
  const results=(await Promise.all(snapshot.providers.map(async row=>{
    const {id}=row;
    if(row.cliState!=='installed'||row.loginState==='logged-in'||!cliProbeArgs(id,''))return null;
    if(row.loginState!=='unknown'&&manual?.[0]!==id)return null;
    // Respect the same workload-identity exception as the passive Codex status check.
    if(id==='codex-acp'&&Object.keys(process.env).some(key=>/^OPENAI_.*IDENTITY/i.test(key)))return null;
    const provider=providers.get(id);
    try{
      const cli=provider&&await localCli(provider);
      if(!offeredLoginPlan(provider,cli)||performance.now()>=deadline)return null;
      const stamp=await loginStamp(cli);
      const followUp=findManual(id,stamp);
      if(row.loginState!=='unknown'&&!followUp)return null;
      if(performance.now()>=deadline||(!await claimAutoSignIn(id,stamp)&&!followUp))return null;
      if(performance.now()>=deadline)return null;
      const {state,unchanged,modelCheck}=await runStockProbe(provider,cli,stamp,deadline);
      return unchanged?{id,stamp,state,modelCheck}:null;
    }catch{return null;}
  }))).filter(Boolean);
  if(results.length||manual){
    let updated;
    try{
      updated=await updatePreferences(p=>{
        const checks={...p.loginChecks},pending={...p.manualSignIns},modelChecks={...p.modelChecks};
        if(manual&&pending[manual[0]]?.at===manual[1]?.at)delete pending[manual[0]];
        for(const {id,stamp,state,modelCheck} of results){
          if(JSON.stringify(modelChecks[id])===JSON.stringify(prefs.modelChecks?.[id]))
            modelChecks[id]={...modelCheck,fingerprint:stamp};
          // Never overwrite good login evidence with model delays or concurrent changes.
          if(state==='unknown'||JSON.stringify(checks[id])!==JSON.stringify(prefs.loginChecks?.[id]))continue;
          checks[id]={fingerprint:stamp,checkedAt:new Date().toISOString(),source:'cli-reply',state};
        }
        return {loginChecks:checks,manualSignIns:pending,modelChecks};
      });
    }catch{return snapshot;}
    for(const {id,stamp} of results){
      const row=snapshot.providers.find(r=>r.id===id);
      row.modelCheck=savedModelCheck(updated,id,stamp);
      const receipt=updated.loginChecks?.[id];
      if(row?.loginSource==='official'||receipt?.fingerprint!==stamp||receipt.source!=='cli-reply'||
         !['logged-in','logged-out'].includes(receipt.state))continue;
      row.loginState=receipt.state;
      row.loginSource=receipt.source;
      row.loginCheckedAt=receipt.checkedAt;
      delete row.lastKnownLoginState;
    }
  }
  return snapshot;
}

async function chooseLead(prefs,action,id,extra){
  if(extra.length!==(action==='accept-lead'?2:0))throw Error('Invalid main ACP selection request');
  const snapshot=await inventory(prefs,{only:id});
  const row=snapshot.providers[0];
  const config=(await catalog({prefs})).get(id);
  if(action==='set-lead'&&row?.configured&&config&&row.loginState==='logged-in'&&row.acpState!=='broken'){
    prefs=await updatePreferences({adapter:id});
    return {...await inventory(prefs),message:tr(prefs,'主智能体已保存。','Main agent saved.')};
  }
  const trusted=await trustedLocalConfig(id,config);
  if(!row||row.loginState!=='logged-in'||!trusted)
    throw Error(tr(prefs,
      '需有可用的 ACP 才能设为主智能体。请先登录 CLI，或用「智能体辅助」或手动添加接入 ACP。',
      'A working ACP is needed. Sign in to the CLI or connect ACP with Agent Assist or Add manually first.'));
  if(row.configured)throw Error(tr(prefs,'该 ACP 配置暂不可用，请先修复。','Repair this ACP configuration before choosing it as main.'));
  if(action==='set-lead')return {...await inventory(prefs),proposal:{id,action:'create-lead',source:'built-in',command:trusted.command,args:trusted.args},
    message:tr(prefs,'审核接入方案后才会设为主智能体。','Review the ACP recipe before setting this agent as main.')};
  if(extra[0]!==trusted.command||extra[1]!==JSON.stringify(trusted.args))
    throw Error(tr(prefs,'已审核的 ACP 参数发生变化，请重新确认。','The reviewed ACP configuration changed. Confirm again.'));
  const stamp=await fingerprint(trusted);
  let result;
  try{result=await probe(id,trusted);}
  catch{return {...await inventory(prefs),error:tr(prefs,'未能接入 ACP，未更改主智能体。','ACP connection failed; the main agent is unchanged.')};}
  if(!result.sessionReady&&!result.handshakeReady)
    return {...await inventory(prefs),error:tr(prefs,'未能接入 ACP，未更改主智能体。','ACP connection failed; the main agent is unchanged.')};
  const latest=await readPreferences();
  const entries=await catalogSources({prefs:latest});
  if(entries.defined.has(id)||!sameConfig(entries.available.get(id),trusted)||stamp!==await fingerprint(trusted))
    throw Error(tr(prefs,'接入方案已变化，未更改主智能体。','The ACP recipe changed; the main agent is unchanged.'));
  await saveCheck(id,trusted,result,trusted,{lead:true});
  return {...await inventory(await readPreferences()),message:tr(prefs,'已接入 ACP 并设为主智能体。','ACP connected and set as main.')};
}

export async function manage(action,id,...extra){
  let prefs=await readPreferences();
  if(action==='inventory')return inventory(prefs);
  if(action==='connections')return inventoryOnConnections(prefs);
  if(action==='unset-adapter'){
    if(id!==undefined||extra.length)throw Error('Clearing the main agent takes no arguments');
    prefs=await updatePreferences({adapter:null});
    return {...await inventory(prefs),message:tr(prefs,'已清除主智能体。','Main agent cleared.')};
  }
  if(action==='scan-cli'||action==='check-login'){
    if(id)identifier(id);
    // Even when a CLI cannot report its account state, never create a
    // model conversation as a fallback. Existing evidence may still be shown.
    return {...await inventory(prefs,{only:id??null}),
      message:tr(prefs,'CLI 扫描完成。','CLI scan complete.')};
  }
  if(action==='scan'){
    const available=await catalog({prefs});
    // Scan bundled recipes only by default; an explicit target can select a
    // registered adapter. Never execute a program merely based on a filename.
    if(id)identifier(id);
    const targets=id?[id]:[...providers.keys()].filter(id=>available.has(id));
    const queue=targets.filter(id=>available.has(id));
    if(id&&!queue.length)throw Error('No local ACP executable available for '+id);
    const checks={};let ready=0;
    await Promise.all(Array.from({length:Math.min(queue.length,3)},async()=>{
      for(let id;(id=queue.shift());){
        const config=available.get(id);
        const stamp=await fingerprint(config);
        let result;
        try{result=await probe(id,config);}
        catch(err){result={verifiedAt:new Date().toISOString(),sessionReady:false,error:cleanError(err)};}
        checks[id]={...result,fingerprint:stamp};
        if(result.sessionReady||result.handshakeReady)ready++;
      }
    }));
    if(Object.keys(checks).length)prefs=await updatePreferences(p=>({acpChecks:{...p.acpChecks,...checks}}));
    const count=Object.keys(checks).length;
    return {...await inventory(prefs),message:tr(prefs,'ACP 扫描完成：','ACP scan complete: ')+ready+'/'+count+tr(prefs,' \u4e2a ACP \u901a\u8fc7\u68c0\u67e5\u3002',' adapters passed.')};
  }
  identifier(id);
  const provider=providers.get(id);
  if(action==='sign-in'){
    if(extra.length)throw Error('Sign-in accepts only one CLI ID');
    return testBeforeSignIn(prefs,id,provider);
  }
  if(action==='set-lead'||action==='accept-lead')return chooseLead(prefs,action,id,extra);
  if(action==='login-status'){
    const status=await inventory(prefs,{only:id});
    if(!status.providers.length)throw Error(tr(prefs,'未找到此 CLI 或 ACP。','This CLI or ACP was not found.'));
    return status;
  }
  if(action==='login'||action==='logout'){
    if(extra.length)throw Error(tr(prefs,'此操作只接受 CLI ID。','This action accepts only a CLI ID.'));
    const cli=provider?await localCli(provider):null;
    const result=loginActionPlan(prefs,provider,cli,action);
    if(!result)throw Error(tr(prefs,'没有可安全打开的 CLI 账号入口，请查看使用说明。','There is no supported account launch action for this entry. See its guide.'));
    if(action==='logout'){
      await retireCliReceipt(prefs,id);
      if(Object.hasOwn(prefs.manualSignIns??{},id))await updatePreferences(p=>{
        const next={...p.manualSignIns};delete next[id];return {manualSignIns:next};
      });
    }
    return result;
  }
  if(action==='docs'){
    if(!provider){
      const {defined,available}=await catalogSources({prefs});
      if(!defined.has(id)&&!available.has(id))throw Error('Unknown CLI or ACP entry');
    }
    await openOfficial(provider?.doc??protocolGuide);
    return {...await inventory(prefs),message:tr(prefs,'\u5df2\u6253\u5f00\u5b98\u65b9\u8bf4\u660e\u3002','Opened the official guide.')};
  }
  if(action==='download'||action==='download-guide'){
    if(!provider?.download)throw Error('There is no official download source for this entry');
    if(action==='download'&&provider.npm&&!(await localCli(provider))&&await npmLauncher()){
      await installVettedPackage(provider.npm);
      return {...await inventory(prefs),message:tr(prefs,'\u5b98\u65b9 CLI \u5b89\u88c5\u5df2\u5b8c\u6210\uff1b\u4e0b\u65b9\u5df2\u91cd\u65b0\u626b\u63cf\u3002','Official CLI install completed; the list was rescanned.')};
    }
    await openOfficial(provider.download);
    return {...await inventory(prefs),message:tr(prefs,'\u5df2\u6253\u5f00\u5b98\u65b9\u5b89\u88c5\u9875\uff0c\u5b8c\u6210\u540e\u8bf7\u91cd\u65b0\u626b\u63cf\u3002','Opened the official installer page. Rescan after installing.')};
  }
  if(action==='connect-plan'){
    if(extra.length)throw Error('Connect takes only one CLI ID');
    const proposal=await advise(prefs,id,'--local');
    return {...await inventory(prefs),proposal};
  }
  if(action==='find-adapter'||action==='accept-selected'){
    const [kind,path,command,args,fingerprintAtReview]=extra;
    if(!provider?.adapterNpm||!['directory','file'].includes(kind)||extra.length!==(action==='find-adapter'?2:5))
      throw Error('Invalid existing adapter request');
    const cli=await localCli(provider);
    if(!cli)throw Error(tr(prefs,'找不到对应的 CLI。','The corresponding CLI is not installed.'));
    const selected=await discoverSelectedAdapter(id,path,kind);
    if(!selected)throw Error(tr(prefs,'这里没有识别到该工具的 ACP 适配器，请换一个位置。','No matching ACP adapter was found here. Choose a different location.'));
    const stamp=await fingerprint(selected);
    if(action==='find-adapter')return {proposal:{id,action:'create-selected',...selected,selection:{kind,path,fingerprint:stamp}}};
    if(command!==selected.command||args!==JSON.stringify(selected.args)||fingerprintAtReview!==stamp)
      throw Error(tr(prefs,'适配器在确认前发生了变化，请重新选择。','The adapter changed before confirmation. Select it again.'));
    let result;
    try{result=await probe(id,selected);}catch(error){result={error:cleanError(error)};}
    if(!result.sessionReady&&!result.handshakeReady)
      return {...await inventory(prefs),error:tr(prefs,'已有适配器未通过接入检查，未保存。','The existing adapter did not pass validation and was not saved.')};
    if(stamp!==await fingerprint(selected))throw Error('The adapter changed during validation.');
    await saveCheck(id,selected,result,selected);
    return {...await inventory(await readPreferences()),message:tr(prefs,'已复用本机 ACP 适配器。','Reused the existing local ACP adapter.')};
  }
  if(action==='assistant'){
    if(extra.length>1)throw Error('ACP setup assistance accepts at most one main agent');
    const proposal=await advise(prefs,id,extra[0]);
    const message=proposal?.source==='built-in'
      ?tr(prefs,'找到内置 ACP 配置，请审核确认，尚未修改设置。','Found a built-in ACP recipe. Review it to continue; settings are unchanged.')
      :proposal
      ?tr(prefs,'主智能体已提出方案，请先审阅；尚未修改配置。','The main agent proposed a plan for review; settings are unchanged.')
      :tr(prefs,'主智能体未找到可核实的 ACP 接入方案，未修改配置。','The main agent found no verifiable ACP integration; settings are unchanged.');
    return {...await inventory(prefs),...(proposal?{proposal}:{}),message};
  }
  const {available,defined}=await catalogSources({prefs});
  let spec=null,config;
  if(action==='register'){
    if(extra.length!==2)throw Error('Provide an executable and a JSON string array of arguments');
    if(defined.has(id))throw Error('That ACP ID already exists; choose a new ID to preserve it');
    let args;try{args=JSON.parse(extra[1]);}catch{throw Error('Arguments must be a JSON string array, for example ["--acp"]');}
    if(!Array.isArray(args))throw Error('Arguments must be a JSON string array');
    config=await resolveSpec({command:extra[0],args});
    // Persist the exact executable and arguments that were reviewed and tested.
    spec=config;
  }else if(action==='verify'||action==='create'){
    config=available.get(id);
    if(!config&&action==='create'&&provider?.adapterNpm){
      // Installing an adapter is a separate, explicit confirmation in Settings.
      return {...await inventory(prefs),proposal:{id,action:'install-wrapper',url:provider.adapterDownload},
        message:tr(prefs,'\u6b64 CLI \u9700\u540e\u7eed\u786e\u8ba4\u5b89\u88c5 ACP \u9002\u914d\u5668\u3002','This CLI needs its separate ACP adapter. Confirm installation to continue.')};
    }
    if(!config)throw Error('No local ACP executable available for '+id);
    if(action==='create'){
      if(extra.length&&(
        extra.length!==2||extra[0]!==config.command||extra[1]!==JSON.stringify(config.args)
      ))throw Error(tr(prefs,'已审阅的 ACP 接入参数发生变化，请重新确认。','The reviewed ACP configuration changed. Confirm it again.'));
      spec=config;
    }
  }else if(action==='install-wrapper'){
    if(!provider?.adapterNpm)throw Error('No vetted separate adapter is available for this entry');
    if(!available.has(id)){
      if(!await npmLauncher()){
        await openOfficial(provider.adapterDownload);
        return {...await inventory(prefs),message:tr(prefs,'\u5df2\u6253\u5f00 ACP \u9002\u914d\u5668\u5b98\u65b9\u53d1\u5e03\u9875\u3002','Opened the official ACP adapter release page.')};
      }
      await installVettedPackage(provider.adapterNpm,{allowScripts:!provider.adapterCommunity});
      config=(await catalog({prefs})).get(id);
      if(!config)throw Error('The adapter installed, but its launcher was not detected; restart or register the path manually');
    }else{
      config=await trustedLocalConfig(id,available.get(id));
      if(!config)throw Error('An unreviewed local adapter was detected. Review its path before connecting.');
      return {...await inventory(prefs),proposal:{id,action:'create',source:'built-in',...config}};
    }
    spec=config;
  }else throw Error('Unknown settings operation');
  let result;
  try{result=await probe(id,config);}
  catch(e){result={verifiedAt:new Date().toISOString(),sessionReady:false,error:cleanError(e)};}
  const usable=result.sessionReady||result.handshakeReady;
  if(action!=='register'||usable)await saveCheck(id,config,result,usable?spec:null);
  prefs=await readPreferences();
  return {...await inventory(prefs),...(usable
    ?{message:tr(prefs,'\u5df2\u63a5\u5165 ACP\uff1a','ACP connected: ')+id}
    :{error:tr(prefs,'未能接入 ACP：','Could not connect ACP: ')+(result.error??'ACP session was not ready')})};
}
