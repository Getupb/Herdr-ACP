import {execFile,spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {mkdtemp,realpath,stat,rm} from 'node:fs/promises';
import {dirname,isAbsolute,join} from 'node:path';
import {tmpdir} from 'node:os';
import {promisify} from 'node:util';
import {ACP,identifier,safe} from './team.mjs';
import {cliLoginState,localCli,localProviders,offeredLoginPlan} from './local-clis.mjs';
import {
  catalog,catalogSources,languageOf,legacyLead,preferredLead,
  readPreferences,resolveSpec,updatePreferences
} from './terminal-preferences.mjs';

const execute=promisify(execFile);
const providers=new Map(localProviders.map(p=>[p.id,p]));
const loginReceiptMs=24*60*60*1000;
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
async function loginStamp(cli,config){
  return createHash('sha256').update(cli.path).update(await fingerprint({command:cli.command,args:cli.prefix}))
    .update(await fingerprint(config)).digest('hex');
}
async function displayLogin(prefs,id,provider,cli,config){
  const official=await cliLoginState(provider,cli);
  if(official!=='unknown'||!cli||!config)return official;
  const saved=Object.hasOwn(prefs.loginChecks??{},id)?prefs.loginChecks[id]:null;
  const age=Date.now()-Date.parse(saved?.checkedAt);
  if(!(age>=0&&age<loginReceiptMs)||!['logged-in','logged-out'].includes(saved?.state))return 'unknown';
  return saved.fingerprint===await loginStamp(cli,config)?saved.state:'unknown';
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
  adapter:preferredLead(prefs,available,await legacyLead()),
  adapters:[...available.keys()].sort(),effort:prefs.effort==='high'?'high':'default'
});

async function inventory(prefs,{withLogin=true,only=null}={}){
  const {available,defined}=await catalogSources({prefs});
  const names=new Set([...providers.keys(),...defined,...available.keys()].filter(id=>only===null||id===only));
  const npm=await npmLauncher();
  const entries=await Promise.all([...names].filter(id=>{try{identifier(id);return true;}catch{return false;}}).map(async id=>{
    const provider=providers.get(id);
    const cli=provider?await localCli(provider):null;
    const config=available.get(id);
    const stored=Object.hasOwn(prefs.acpChecks??{},id)?prefs.acpChecks[id]:null;
    const receipt=config&&stored?.fingerprint===await fingerprint(config)?stored:null;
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
      loginState:withLogin?await displayLogin(prefs,id,provider,cli,config):'unknown',
      canLogin:!!offeredLoginPlan(provider,cli),
      acpState,acpKind,acpSource,configured,canVerify:!!config,
      canCreate:!!(config||provider?.adapterDownload),
      doc:provider?.doc??null,download:provider?.download??null,
      downloadMode:provider?.download?(provider.npm&&npm?'npm':'guide'):null,
      adapterDownload:provider?.adapterDownload??null,login:provider?.login??null,
      verifiedAt:receipt?.verifiedAt??null,sessionReady:receipt?.sessionReady??null,
      error:receipt?.error??(acpState==='broken'?tr(prefs,'无法找到已配置的 ACP 可执行文件。','Configured ACP executable cannot be resolved.'):null)
    };
  }));
  return {...await response(prefs,available),providers:entries};
}

async function installOfficial(pkg){
  const npm=await npmLauncher();
  if(!npm)throw Error('This Node installation does not include npm; use the official installation guide');
  // pkg is a constant from this module's provider table, never user or model text.
  // Do not run a mutable vendor script downloaded directly into a shell.
  try{
    await inEmptyWorkspace(cwd=>execute(process.execPath,[npm,'install','--global',pkg,'--registry=https://registry.npmjs.org/',
      '--no-audit','--no-fund','--fetch-retries=0','--foreground-scripts'],
      {cwd,timeout:120000,maxBuffer:128*1024,windowsHide:true}));
  }catch(e){
    const tail=String(e.stderr??'').trim().split('\n').slice(-3).join(' ');
    throw Error('Official package installation failed: '+cleanError(tail||e));
  }
}
async function saveCheck(id,config,result,spec=null){
  const stamp=await fingerprint(config);
  await updatePreferences(p=>({
    ...(spec?{adapters:{...p.adapters,[id]:spec}}:{}),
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
  identifier(expectedLead);
  const a=await inventory(prefs,{withLogin:false}),row=a.providers.find(x=>x.id===id);
  if(!row)throw Error('No known CLI or ACP for '+id+'; use manual registration for a custom provider');
  if(a.adapter!==expectedLead)throw Error(tr(prefs,'主智能体已变更，请重新确认。','The main agent changed. Confirm again.'));
  const available=await catalog({prefs});
  const active=available.get(expectedLead);
  if(!active)throw Error('Set up the main agent before requesting its help');
  const config=available.get(id);
  if(row.configured)throw Error(tr(prefs,'该 ACP 已经配置，无需重复接入。','This ACP is already configured.'));
  const provider=providers.get(id);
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

export async function manage(action,id,...extra){
  let prefs=await readPreferences();
  if(action==='inventory')return inventory(prefs);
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
  if(action==='login-status'){
    const status=await inventory(prefs,{only:id});
    if(!status.providers.length)throw Error(tr(prefs,'未找到此 CLI 或 ACP。','This CLI or ACP was not found.'));
    return status;
  }
  if(action==='login'||action==='logout'){
    if(extra.length!==0)throw Error(tr(prefs,'登录入口只接受 CLI ID。','The sign-in action accepts only a CLI ID.'));
    if(!provider)throw Error(tr(prefs,'未知的 CLI 或手动添加的 ACP，请在对应 CLI 中登录。','For a custom CLI or ACP, sign in from its own CLI.'));
    const cli=await localCli(provider);
    if(!cli)throw Error(tr(prefs,'未检测到 CLI，请先安装。','Install the CLI before signing in.'));
    if(action==='logout'){
      const status=await inventory(prefs,{only:id});
      if(status.providers[0]?.loginState!=='logged-in')throw Error(tr(prefs,'登录状态已变化，请刷新 CLI 清单。','Sign-in status changed. Refresh the CLI list.'));
    }
    const plan=offeredLoginPlan(provider,cli,action);
    if(!plan)throw Error(tr(prefs,'此程序没有已知的 CLI 登录入口。','This executable has no known CLI sign-in entry.'));
    const {guide,note,...loginLaunch}=plan;
    let instruction;
    if(action==='logout')instruction=note==='account-menu'
      ?tr(prefs,'请在原厂 CLI 的账号设置中退出登录。','Use the account settings in the vendor CLI to sign out.')
      :tr(prefs,'正在通过原厂 CLI 退出登录。','Signing out through the vendor CLI.');
    else if(note==='account-menu')instruction=tr(prefs,'请在原厂 CLI 的账号设置中登录。','Use the account settings in the vendor CLI to sign in.');
    else if(guide)instruction=tr(prefs,'在打开的 CLI 中输入 ','In the CLI, type ')+guide+
      tr(prefs,'，并按提示完成登录。',' and follow its sign-in prompts.');
    else if(note==='goose')instruction=tr(prefs,'在 Goose 中选择模型供应商，并按提示配置认证。','Choose the model provider in Goose and follow its authentication prompts.');
    else if(note==='opencode')instruction=tr(prefs,'在 OpenCode 中选择模型供应商，并按提示完成登录。','Choose the model provider in OpenCode and complete its sign-in prompts.');
    else instruction=tr(prefs,'请在原厂 CLI 或它打开的浏览器中完成登录。','Complete sign-in in the vendor CLI or the browser it opens.');
    return {message:instruction,loginProvider:id,loginLaunch:{...loginLaunch,instruction}};
  }
  if(action==='docs'){
    if(!provider?.doc)throw Error('There is no official guide for this entry');
    await openOfficial(provider.doc);
    return {...await inventory(prefs),message:tr(prefs,'\u5df2\u6253\u5f00\u5b98\u65b9\u8bf4\u660e\u3002','Opened the official guide.')};
  }
  if(action==='download'||action==='download-guide'){
    if(!provider?.download)throw Error('There is no official download source for this entry');
    if(action==='download'&&provider.npm&&!(await localCli(provider))&&await npmLauncher()){
      await installOfficial(provider.npm);
      return {...await inventory(prefs),message:tr(prefs,'\u5b98\u65b9 CLI \u5b89\u88c5\u5df2\u5b8c\u6210\uff1b\u4e0b\u65b9\u5df2\u91cd\u65b0\u626b\u63cf\u3002','Official CLI install completed; the list was rescanned.')};
    }
    await openOfficial(provider.download);
    return {...await inventory(prefs),message:tr(prefs,'\u5df2\u6253\u5f00\u5b98\u65b9\u5b89\u88c5\u9875\uff0c\u5b8c\u6210\u540e\u8bf7\u91cd\u65b0\u626b\u63cf\u3002','Opened the official installer page. Rescan after installing.')};
  }
  if(action==='assistant'){
    if(extra.length!==1)throw Error('Confirm the selected main agent before requesting assistance');
    const proposal=await advise(prefs,id,extra[0]);
    const message=proposal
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
    if(!provider?.adapterNpm)throw Error('No official separate adapter is available for this entry');
    if(!available.has(id)){
      if(!await npmLauncher()){
        await openOfficial(provider.adapterDownload);
        return {...await inventory(prefs),message:tr(prefs,'\u5df2\u6253\u5f00 ACP \u9002\u914d\u5668\u5b98\u65b9\u53d1\u5e03\u9875\u3002','Opened the official ACP adapter release page.')};
      }
      await installOfficial(provider.adapterNpm);
      config=(await catalog({prefs})).get(id);
      if(!config)throw Error('The adapter installed, but its launcher was not detected; restart or register the path manually');
    }else{config=available.get(id);}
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
