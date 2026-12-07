import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdir,mkdtemp,readFile,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {cliProbeArgs,classifyCliFailure,qoderProbeResult,agyProbeResult,modelProbeStage} from './cli-reply-check.mjs';

const exec=promisify(execFile);
const helper=fileURLToPath(new URL('./native-settings.mjs',import.meta.url));
const fixture=new URL('./native-manager-fixture.mjs',import.meta.url);
const row=(data,id)=>data.providers.find(provider=>provider.id===id);
const missing=path=>readFile(path,'utf8').catch(e=>e.code);
async function home(t){
  const root=await mkdtemp(join(tmpdir(),'herdr-login-refresh-'));
  t.after(()=>rm(root,{recursive:true,force:true,maxRetries:5,retryDelay:100}));
  const file=join(root,'terminal-settings.json'), tools=join(root,'bin');
  const ignored=['PATH','APPDATA','LOCALAPPDATA','USERPROFILE','HOME','HERDR_ACP_PREVIOUS_ROOT','CODEX_HOME','GROK_HOME','NODE_OPTIONS'];
  const env=Object.fromEntries(Object.entries(process.env).filter(([key])=>!ignored.includes(key.toUpperCase())));
  Object.assign(env,{PATH:tools,APPDATA:join(root,'roaming'),LOCALAPPDATA:join(root,'local'),HOME:root,USERPROFILE:root,
    CODEX_HOME:join(root,'codex'),GROK_HOME:join(root,'grok'),HERDR_ACP_TERMINAL_SETTINGS:file,HERDR_PLUGIN_CONFIG_DIR:root});
  await mkdir(tools);
  async function run(...args){
    try{return JSON.parse((await exec(process.execPath,[helper,...args],{env,cwd:root,timeout:24000,windowsHide:true})).stdout);}
    catch(e){return JSON.parse(e.stdout);}
  }
  async function fake(bin,{flags=[],prefix=''}={}){
    const trace=join(root,bin+'-requests.txt');
    const stub=prefix+'\nprocess.argv.push(...'+JSON.stringify(['--trace='+trace,...flags])+');await import('+JSON.stringify(fixture.href)+');';
    let entry;
    if(process.platform==='win32'){
      const pkg='herdr-test-'+bin, dir=join(tools,'node_modules',pkg);
      await mkdir(dir,{recursive:true});
      await writeFile(join(dir,'package.json'),JSON.stringify({name:pkg,bin:{[bin]:'bin.mjs'}}));
      entry=join(dir,'bin.mjs');
      await writeFile(entry,stub);
      await writeFile(join(tools,bin+'.cmd'),'"%dp0%\\node_modules\\'+pkg+'\\bin.mjs" %*');
    }else{
      entry=join(tools,bin);
      await writeFile(entry,'#!'+process.execPath+'\n'+stub,{mode:0o700});
    }
    return {trace,entry};
  }
  return {root,file,env,run,fake};
}

function vendorReply(trace,mode='good'){
  return `if(process.argv.includes('-p')){
    const a=process.argv.slice(2);
    const p=a[a.indexOf('-p')+1];
    const word=p.match(/herdr-[0-9a-f]{16}/)?.[0];
    const fs=await import('node:fs');
    fs.appendFileSync(${JSON.stringify(trace)},JSON.stringify({args:a,cwd:process.cwd()})+'\\n');
    if(!word)process.exit(4);
    if(${JSON.stringify(mode)}==='echo')console.log(p);
    else if(${JSON.stringify(mode)}==='fail'){console.log(word);process.exit(1);}
    else if(process.env.HERDR_TEST_AUTH==='out')console.log('authentication unavailable');
    else if(a.includes('stream-json')){
      console.log(JSON.stringify({type:'system',subtype:'init'}));
      console.log(JSON.stringify({type:'result',subtype:'success',is_error:false,result:word}));
    }else console.log(word);
    process.exit(0);
  }`;
}

test('Sign-in sends one challenge to the stock CLI, never ACP; lead remains a separate operation',async t=>{
  const {run,file,fake,root}=await home(t);
  const requests=join(root,'cli-requests.txt');
  const {trace,entry}=await fake('codebuddy',{prefix:vendorReply(requests)});
  assert.equal(row(await run('scan-cli'),'codebuddy').loginState,'unknown');
  assert.equal(await missing(trace),'ENOENT','passive discovery never starts an adapter');
  assert.equal(await missing(requests),'ENOENT','passive discovery never sends a test message');
  assert.ok((await run('set-lead','codebuddy')).error);
  const refreshed=await run('sign-in','codebuddy');
  assert.equal(row(refreshed,'codebuddy').loginState,'logged-in');
  assert.equal(row(refreshed,'codebuddy').loginSource,'cli-reply');
  assert.equal(refreshed.loginLaunch,undefined);
  const [record]=String(await missing(requests)).trim().split('\n').map(JSON.parse);
  assert.ok(record.args.includes('--strict-mcp-config'));
  assert.ok(!record.args.includes('--acp'));
  assert.match(record.cwd,/herdr-acp-check-/);
  assert.equal(await missing(trace),'ENOENT','no ACP handshake or prompt took place');
  const saved=JSON.parse(await missing(file));
  assert.match(saved.loginChecks.codebuddy.fingerprint,/^[a-f0-9]{64}$/);
  assert.equal(saved.loginChecks.codebuddy.source,'cli-reply');
  assert.equal(saved.adapter,undefined);
  saved.loginChecks.codebuddy.checkedAt='2020-01-01T00:00:00.000Z';
  await writeFile(file,JSON.stringify(saved));
  assert.equal(row(await run('inventory'),'codebuddy').loginState,'logged-in','positive proof does not disappear on elapsed time');
  saved.loginChecks.codebuddy.checkedAt=new Date().toISOString();
  await writeFile(file,JSON.stringify(saved));
  const pending=await run('set-lead','codebuddy');
  assert.equal(pending.proposal.action,'create-lead');
  assert.equal(await missing(trace),'ENOENT');
  const accepted=await run('accept-lead','codebuddy',pending.proposal.command,JSON.stringify(pending.proposal.args));
  assert.equal(accepted.adapter,'codebuddy');
  assert.equal(row(accepted,'codebuddy').acpState,'verified');
  assert.equal(await missing(trace),'initialize\nsession/new\n');
  assert.equal(row(accepted,'codebuddy').loginState,'logged-in','adding an adapter does not invalidate native CLI proof');
  const logout=await run('logout','codebuddy');
  assert.equal(logout.loginLaunch.mode,'guided');
  assert.match(logout.loginLaunch.instruction,/\/logout/);
  assert.equal(row(await run('inventory'),'codebuddy').lastKnownLoginState,'logged-in');
  await writeFile(entry,'changed content');
  assert.equal(row(await run('inventory'),'codebuddy').lastKnownLoginState,undefined);
});

test('Sign-in sends a real test even when vendor status alone reports signed in',async t=>{
  const {run,file,env,fake,root}=await home(t);
  const requests=join(root,'doubao-test.txt');
  const {trace}=await fake('doubao',{prefix:
    "if(process.argv.slice(2).join(' ')==='auth status'){console.log('\\u5df2\\u767b\\u5f55');process.exit(0);}"
    +vendorReply(requests)});
  assert.equal(row(await run('inventory'),'doubao').loginSource,'official');
  const choices=await run('choices');
  assert.ok(choices.providers.some(x=>x.id==='doubao'&&x.loginState==='logged-in'));
  assert.ok(choices.providers.every(x=>x.cliState==='installed'&&x.loginState==='logged-in'));
  assert.equal(await missing(requests),'ENOENT');
  assert.equal(row(await run('sign-in','doubao'),'doubao').loginSource,'cli-reply');
  env.HERDR_TEST_AUTH='out';
  const failed=await run('sign-in','doubao');
  assert.equal(row(failed,'doubao').loginState,'logged-in','official sign-in survives a model failure');
  assert.equal(row(failed,'doubao').modelCheck.outcome,'failed');
  assert.equal(failed.loginProvider,'doubao');
  assert.equal(row(failed,'doubao').canLogin,true);
  assert.equal(failed.message,undefined);
  assert.equal(failed.loginOutcome,'failed');
  assert.equal(await missing(trace),'ENOENT');
  assert.equal(JSON.parse(await missing(file)).loginChecks.doubao.state,'logged-in');
  assert.equal(row(await run('inventory'),'doubao').loginState,'logged-in','generic failures do not revoke confirmed login');
  assert.equal((await missing(requests)).trim().split('\n').length,2);
});

test('Echoed prompts and nonzero exits cannot pass; overrides and unsupported CLIs are not run',async t=>{
  const {root,run,file,fake}=await home(t);
  const request=join(root,'request.txt');
  const {trace}=await fake('codebuddy',{prefix:vendorReply(request,'echo')});
  await fake('qodercn',{prefix:vendorReply(request,'fail')});
  const {trace:unsupported}=await fake('pi');
  const override=join(root,'override.txt');
  await writeFile(file,JSON.stringify({adapters:{codebuddy:{command:process.execPath,args:[fileURLToPath(fixture),'--trace='+override]}}}));
  for(const id of ['codebuddy','qoder-cn','pi']){
    const result=await run('sign-in',id);
    assert.equal(result.loginProvider,id);
    assert.equal(row(result,result.loginProvider).canLogin,true);
  assert.equal(result.message,undefined);
    assert.equal(row(result,id).loginState,'unknown');
  }
  for(const path of [override,trace,unsupported])assert.equal(await missing(path),'ENOENT');
  assert.equal((await missing(request)).trim().split('\n').length,2);
  const unknown=await run('sign-in','custom');
  assert.equal(unknown.loginLaunch,undefined);
});

test('native probe has no generic fallback or privilege-bypass switches',()=>{
  const ids=['codebuddy','qoder-cn','qoder','agy','doubao','codex-acp','claude-acp','trae','deepseek'];
  for(const id of ids){
    const args=cliProbeArgs(id,'challenge');
    assert.equal(args.at(-1),'challenge',id);
    assert.ok(!args.some(arg=>/bypass|dangerously|--acp/.test(arg)),id);
  }
  assert.equal(cliProbeArgs('pi','challenge'),null);
});

test('Windows npm native shim skips the text placeholder and resolves the same-version vendor EXE', {
  skip:process.platform!=='win32'||!['x64','arm64'].includes(process.arch)
},async t=>{
  const {root,run}=await home(t);
  const tools=join(root,'bin');
  const pkg='@anthropic-ai/claude-code';
  const optional='@anthropic-ai/claude-code-win32-'+process.arch;
  const dir=join(tools,'node_modules',pkg);
  const platform=join(dir,'node_modules',optional);
  const exe=join(platform,'claude.exe');
  await mkdir(join(dir,'bin'),{recursive:true});
  await mkdir(platform,{recursive:true});
  await writeFile(join(tools,'claude.cmd'),'"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\bin\\claude.exe" %*');
  await writeFile(join(dir,'bin','claude.exe'),'echo this is a diagnostic stub');
  await writeFile(join(dir,'package.json'),JSON.stringify({name:pkg,version:'1.2.3',bin:{claude:'bin/claude.exe'},optionalDependencies:{[optional]:'1.2.3'}}));
  await writeFile(join(platform,'package.json'),JSON.stringify({name:optional,version:'1.2.3'}));
  const header=Buffer.alloc(68);
  header.write('MZ');
  header.writeUInt32LE(64,60);
  header.writeUInt32LE(0x4550,64);
  await writeFile(exe,header);
  const launch=await run('login','claude-acp');
  assert.equal(launch.loginLaunch.command,exe);
  assert.deepEqual(launch.loginLaunch.args,[]);
  await writeFile(join(platform,'package.json'),JSON.stringify({name:optional,version:'9.9.9'}));
  assert.ok((await run('login','claude-acp')).error);
});
test('Qoder CN times out before ten seconds and offers its original CLI',async t=>{
  const {run,fake,root}=await home(t);
  const queued=join(root,'queued.txt');
  await fake('qodercn',{prefix:'if(process.argv.includes("-p")){await (await import("node:fs/promises")).writeFile('+JSON.stringify(queued)+',"sent");await new Promise(resolve=>setTimeout(resolve,60000));process.exit(0);}'});
  const started=performance.now();
  const result=await run('sign-in','qoder-cn');
  const elapsed=performance.now()-started;
  assert.equal(await missing(queued),'sent');
  assert.ok(elapsed<10000,'must report before 10s; elapsed='+elapsed);
  assert.equal(row(result,'qoder-cn').loginState,'unknown');
  assert.equal(result.loginProvider,'qoder-cn');
  assert.equal(row(result,result.loginProvider).canLogin,true);
  assert.equal(result.message,undefined);
  assert.equal(result.loginOutcome,'timeout');
});

test('vendor failures report evidence without forwarding raw diagnostics or opening unrelated CLI tabs',async t=>{
  const {run,fake,env}=await home(t);
  await fake('codebuddy',{prefix:`if(process.argv.includes('-p')){
    console.error(process.env.TEST_DIAGNOSTIC);process.exit(1);
  }`});
  for(const [raw,expected] of [
    ['Error: Please log in before using the API','unauthenticated'],
    ['{\"error\":{\"code\":\"unsupported_country_region_territory\"}}','region'],
    ['Error: Model request timed out','model-timeout'],
    ['Provider: Model request is currently queued','queued'],
    ['Provider: 模型正在排队，请稍候','queued'],
    ['Error: insufficient_quota','quota'],
    ['Error: ECONNRESET','network'],
    ['Error: request failed','failed']
  ]){
    env.TEST_DIAGNOSTIC=raw+' PRIVATE_TOKEN_TEST';
    const result=await run('sign-in','codebuddy');
    assert.equal(result.loginOutcome,expected);
    assert.equal(row(result,result.loginProvider).canLogin,true);
  assert.equal(result.message,undefined);
    assert.ok(!JSON.stringify(result).includes('PRIVATE_TOKEN_TEST'));
  }
  assert.equal(classifyCliFailure({stderr:'HTTP 403'}),'failed');
  assert.equal(classifyCliFailure({stderr:'{"code":10605}'},'qoder-cn'),'queued');
  assert.equal(classifyCliFailure({stderr:'{"code":10605}'},'codebuddy'),'failed');
  assert.equal(classifyCliFailure({stderr:'排队中'},'qoder-cn'),'queued');
});

test('returning to Connections after a native manual login confirms CodeBuddy once',async t=>{
  const {run,fake,env,root}=await home(t);
  const trace=join(root,'probe.txt'), logged=join(root,'manual');
  await fake('codebuddy',{prefix:`const fs=await import('node:fs');
    if(!process.argv.includes('-p')){fs.writeFileSync(${JSON.stringify(logged)},'yes');process.exit(0);}
    if(!fs.existsSync(${JSON.stringify(logged)})){console.error('Please log in');process.exit(1);}
  `+vendorReply(trace)});
  assert.equal(row(await run('connections'),'codebuddy').loginState,'logged-out');
  const pane=fileURLToPath(new URL('./login-pane.mjs',import.meta.url));
  await exec(process.execPath,[pane],{env:{...env,HERDR_ACP_LOGIN_PROVIDER:'codebuddy'},cwd:root,timeout:12000});
  assert.equal(row(await run('inventory'),'codebuddy').loginState,'logged-out');
  assert.equal(await missing(trace),'ENOENT');
  assert.equal(row(await run('connections'),'codebuddy').loginState,'logged-in');
  assert.equal(row(await run('connections'),'codebuddy').loginState,'logged-in');
  assert.equal((await missing(trace)).trim().split('\n').length,1);
});

test('Connections probes unknown supported CLIs once per install and never opens an interactive pane',async t=>{
  const {run,fake,root}=await home(t);
  const code=join(root,'codebuddy-test.txt'),qoder=join(root,'qoder-test.txt'),confirmed=join(root,'confirmed-test.txt'),pi=join(root,'pi-test.txt');
  const codebuddy=await fake('codebuddy',{prefix:vendorReply(code)});
  const queued=await fake('qodercn',{prefix:vendorReply(qoder,'fail')});
  await fake('doubao',{prefix:"if(process.argv.slice(2).join(' ')==='auth status'){console.log('\\u5df2\\u767b\\u5f55');process.exit(0);}"
    +vendorReply(confirmed)});
  const unsupported=await fake('pi',{prefix:vendorReply(pi)});
  const passive=await run('inventory');
  assert.equal(row(passive,'doubao').loginState,'logged-in');
  assert.equal(row(passive,'codebuddy').loginState,'unknown');
  assert.equal(await missing(code),'ENOENT');
  const after=await run('connections');
  assert.equal(row(after,'codebuddy').loginState,'logged-in');
  assert.equal(row(after,'codebuddy').loginSource,'cli-reply');
  assert.equal(row(after,'qoder-cn').loginState,'unknown');
  assert.equal(after.loginLaunch,undefined);
  assert.equal(await missing(confirmed),'ENOENT');
  assert.equal(await missing(pi),'ENOENT');
  assert.equal(await missing(unsupported.trace),'ENOENT');
  assert.equal(await missing(queued.trace),'ENOENT');
  assert.equal(await missing(codebuddy.trace),'ENOENT');
  const second=await run('connections');
  assert.equal(row(second,'codebuddy').loginState,'logged-in');
  assert.equal(row(second,'qoder-cn').loginState,'unknown');
  assert.equal((await missing(code)).trim().split('\n').length,1);
  assert.equal(row(second,'codebuddy').modelCheck.stage,'result-received');
  assert.equal(row(second,'codebuddy').modelCheck.outcome,'passed');
  assert.equal(row(second,'qoder-cn').modelCheck.outcome,'failed');
  assert.deepEqual(Object.keys(row(second,'qoder-cn').modelCheck).sort(),['elapsedMs','outcome','stage']);
  assert.equal((await missing(qoder)).trim().split('\n').length,1);
  await writeFile(queued.entry,(await readFile(queued.entry,'utf8'))+'\n// simulated new version\n',{mode:0o700});
  await run('connections');
  assert.equal((await missing(qoder)).trim().split('\n').length,2);
});

test('Connections uses a single shared deadline instead of waiting nine seconds per CLI',async t=>{
  const {run,fake,root}=await home(t);
  const first=join(root,'first.txt'),second=join(root,'second.txt');
  const hang=trace=>"if(process.argv.includes('-p')){(await import('node:fs')).writeFileSync("
    +JSON.stringify(trace)+",String(Date.now()));await new Promise(resolve=>setTimeout(resolve,60000));process.exit(1);}";
  // On Windows a wrapper can exit while its child still holds both pipes.
  const pipeOwner="if(process.argv.includes('-p')){(await import('node:fs')).writeFileSync("
    +JSON.stringify(first)+",String(Date.now()));const {spawn}=await import('node:child_process');"
    +"spawn(process.execPath,['-e','setTimeout(()=>{},11000)'],{stdio:['ignore','inherit','inherit'],windowsHide:true}).unref();process.exit(0);}";
  await fake('codebuddy',{prefix:pipeOwner});
  await fake('qodercn',{prefix:hang(second)});
  const started=performance.now();
  const result=await run('connections');
  const elapsed=performance.now()-started;
  assert.ok(elapsed<10000,'must report before 10s; elapsed='+elapsed);
  const timestamps=[Number(await missing(first)),Number(await missing(second))];
  assert.ok(timestamps.every(Number.isFinite));
  assert.ok(Math.abs(timestamps[0]-timestamps[1])<2500,'both checks overlap');
  assert.equal(row(result,'codebuddy').loginState,'unknown');
  assert.equal(row(result,'qoder-cn').loginState,'unknown');
  assert.equal(result.loginLaunch,undefined);
  await run('connections');
  assert.deepEqual([Number(await missing(first)),Number(await missing(second))],timestamps);
});

test('a waiting Qoder CN reports queue only if the CLI emitted queue evidence',async t=>{
  const {run,fake}=await home(t);
  await fake('qodercn',{prefix:"if(process.argv.includes('-p')){if(!process.argv.includes('stream-json'))process.exit(4);console.log(JSON.stringify({type:'system',subtype:'model_queue_status',status:'queued',queue_count:1}));await new Promise(resolve=>setTimeout(resolve,60000));process.exit(0);}"});
  const start=performance.now();
  const result=await run('sign-in','qoder-cn');
  assert.ok(performance.now()-start<10000);
  assert.equal(result.loginOutcome,'queued');
  assert.equal(row(result,result.loginProvider).canLogin,true);
  assert.equal(result.message,undefined);
});

test('Qoder distinguishes an active queue from ready and ignores claims in model output',()=>{
  const check=(events,opts={timedOut:true})=>qoderProbeResult({stdout:events.map(event=>JSON.stringify(event)).join('\n')},'needle','qoder-cn',opts);
  const queued={type:'system',subtype:'model_queue_status',status:'queued'};
  const ready={...queued,status:'ready'};
  const result={type:'result',subtype:'success',is_error:false,result:'needle'};
  assert.equal(check([queued]),'queued');
  assert.equal(check([queued,ready]),'timeout');
  assert.equal(check([{type:'assistant',message:'model_queued'}]),'timeout');
  assert.equal(check([queued,ready,result],{ok:true}),'passed');
  assert.equal(check([queued,ready,{...result,is_error:true}],{ok:true}),'failed');
  assert.equal(check([queued,{type:'result',subtype:'error_during_execution',errors:['insufficient_quota']}]),'quota');
});

test('Antigravity recognizes official failure details without trusting assistant text',()=>{
  const check=(events,stderr='',opts={})=>agyProbeResult({stderr,stdout:events.map(event=>JSON.stringify(event)).join('\n')},'needle',opts);
  const init={event:'init',init:{cwd:'hidden'}};
  const success={event:'result',result:{status:'SUCCESS',response:'needle\n'}};
  const error=what=>({event:'result',result:{status:'ERROR',error:what}});
  assert.equal(check([init,success],'',{ok:true}),'passed');
  assert.equal(check([init,success],'',{ok:false}),'failed');
  assert.equal(check([init,success,{event:'step_update',step_update:{step_type:'tool'}}],'',{ok:true}),'failed');
  assert.equal(check([init,{event:'step_update',step_update:{text_delta:'authentication required'}}],'',{timedOut:true}),'agy-no-result');
  assert.equal(check([],'',{timedOut:true}),'agy-silent');
  assert.equal(check([init,error('context deadline exceeded')]),'agy-no-result');
  assert.equal(check([error('Authentication required')]),'unauthenticated');
  assert.equal(check([error('unsupported_country_region_territory')]),'region');
  assert.equal(check([error('failed to access Windows Credential Manager')]),'agy-credentials');
  assert.equal(check([error('GEMINI_API_KEY is not set')]),'agy-config');
  assert.equal(check([error('invalid model selection')]),'agy-model');
});

test('Antigravity sign-in reads streamed diagnostic and only opens native CLI for confirmed auth',async t=>{
  const {run,fake,env}=await home(t);
  await fake('agy',{prefix:`if(process.argv.includes('-p')){
    const args=process.argv, prompt=args.at(-1);
    if(args[args.indexOf('--output-format')+1]!=='stream-json'||
       args[args.indexOf('--print-timeout')+1]!=='7s'||
       process.env.AGY_CLI_DISABLE_AUTO_UPDATE!=='true')process.exit(4);
    console.log(JSON.stringify({event:'init',init:{}}));
    if(process.env.TEST_AGY==='hang')await new Promise(resolve=>setTimeout(resolve,60000));
    if(process.env.TEST_AGY==='ok'){
      console.log(JSON.stringify({event:'result',result:{status:'SUCCESS',response:prompt.match(/herdr-[a-f0-9]{16}/)[0]}}));
      process.exit(0);
    }
    const error=process.env.TEST_AGY==='auth'?'Authentication required':'GEMINI_API_KEY is not set';
    console.log(JSON.stringify({event:'result',result:{status:'ERROR',error:error+' PRIVATE_CONFIG'}}));
    process.exit(1);
  }`});
  for(const [mode,want] of [['config','agy-config'],['auth','unauthenticated'],['hang','agy-no-result'],['ok','passed']]){
    env.TEST_AGY=mode;
    const start=performance.now();
    const result=await run('sign-in','agy');
    assert.ok(performance.now()-start<10000);
    assert.equal(result.loginOutcome,want);
    assert.equal(result.message,undefined);
    assert.equal(row(result,'agy').loginState,mode==='ok'?'logged-in':mode==='auth'?'logged-out':'unknown');
    assert.ok(!JSON.stringify(result).includes('PRIVATE_CONFIG'));
  }
});

test('probe phase preserves explicit queue and does not infer it from response text',()=>{
  const after=(...values)=>modelProbeStage(values.map(v=>JSON.stringify(v)).join('\n'),{spawned:true});
  assert.deepEqual(after(),{stage:'process-started',queued:false});
  assert.deepEqual(after({type:'system',subtype:'init'}),{stage:'session-initialized',queued:false});
  assert.deepEqual(after({type:'assistant',message:'queued'}),{stage:'model-output',queued:false});
  const queue={type:'system',subtype:'model_queue_status',status:'queued'};
  assert.deepEqual(after(queue),{stage:'queue-reported',queued:true});
  assert.deepEqual(after(queue,{...queue,status:'ready'}),{stage:'process-started',queued:false});
});
