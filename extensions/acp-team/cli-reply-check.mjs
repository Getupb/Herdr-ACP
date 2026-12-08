import {execFile} from 'node:child_process';
import {randomBytes} from 'node:crypto';
import {readFile,realpath,stat} from 'node:fs/promises';
import {basename,dirname,join} from 'node:path';
import {promisify} from 'node:util';

const exec=promisify(execFile);
const isQoder=id=>id==='qoder-cn'||id==='qoder';
const noMcp=['--strict-mcp-config','--mcp-config','{"mcpServers":{}}'];
const noTools=['--tools','','--no-session-persistence',...noMcp];
const noSettings=['--setting-sources','','--settings','{"disableAllHooks":true}'];

// Deliberately opt in only vetted one-shot CLI commands. Never drive an
// interactive terminal, infer a generic -p flag, or test through ACP.
export function cliProbeArgs(id,prompt){
  switch(id){
    case 'codebuddy':
      return [...noTools,...noSettings,'--permission-mode','dontAsk','--output-format','stream-json','--verbose','-p',prompt];
    case 'claude-acp':
      return [...noTools,...noSettings,'--permission-mode','dontAsk','--output-format','text','-p',prompt];
    case 'qoder-cn':
    case 'qoder':
      return [...noTools,...noSettings,'--permission-mode','dont_ask','--max-turns','1','--output-format','stream-json','-p',prompt];
    case 'agy':
      return ['--sandbox','--disable-slash-commands','--settings',JSON.stringify({
        agentMode:'',toolPermission:'strict',permissions:{deny:['command(*)','read_file(*)','write_file(*)','mcp(*)','read_url(*)','execute_url(*)']}
      }),'--output-format','stream-json','--print-timeout','7s','-p',prompt];
    case 'doubao':
      return ['--permission-mode','ask_always','--output-format','text','-p',prompt];
    case 'deepseek':
      return ['headless','--permission-mode','read-only','--approval-policy','never',prompt];
    case 'codex-acp':
      return ['-a','never','exec','--sandbox','read-only','--ignore-user-config','--ignore-rules',
        '--ephemeral','--skip-git-repo-check','--disable','shell_tool','--disable','apps','--disable','hooks','--json',prompt];
    case 'trae':
      return ['-a','never','exec','--sandbox','read-only','--ignore-user-config','--ignore-rules','--ephemeral','--skip-git-repo-check','--json',prompt];
    default: return null;
  }
}

function echoedResponse(stdout,word,json){
  const output=stdout.replace(/\x1b\[[0-9;]*m/g,'').trim();
  if(!json)return output===word;
  let events;try{events=output.split(/\r?\n/).map(line=>JSON.parse(line));}catch{return false;}
  const items=events.filter(event=>event.type==='item.completed').map(event=>event.item);
  return items.filter(item=>item?.type==='agent_message').length===1&&
    events.filter(event=>event.type?.startsWith('item.'))
      .every(event=>['agent_message','reasoning'].includes(event.item?.type))&&
    items.some(item=>item?.type==='agent_message'&&item.text?.trim()===word)&&
    events.some(event=>event.type==='turn.completed')&&
    !events.some(event=>['error','turn.failed'].includes(event.type));
}

// Classify vendor diagnostics locally. Never forward stdout/stderr (which can
// contain account data), guess based on generic failure, or ask a model to judge.
export function classifyCliFailure({stdout='',stderr=''}={},id){
  const raw=(stderr+'\n'+stdout).replace(/\x1b\[[0-?]*[ -/]*[@-~]/g,'');
  const rules=[
    ['region',/\b(?:unsupported_country_region_territory|region_not_supported|unsupported_region)\b|(?:country|region|territory|location) (?:is )?not supported|not available in (?:your|this) (?:country|region|location)|地区受限|不支持.{0,6}地区|地区不受支持/i],
    ['quota',/\b(?:insufficient_quota|insufficient_credits|insufficient_balance|credit_balance_too_low|quota_exceeded|billing_hard_limit_reached)\b|insufficient (?:credits?|balance|quota)|(?:credit balance|account balance) (?:is )?(?:too low|insufficient)|(?:quota|credits?) (?:has been |have been )?(?:exhausted|exceeded)|(?:余额|积分|额度)不足|额度(?:已用完|耗尽)/i],
    ['unauthenticated',/\b(?:auth_required|login_required|unauthenticated|invalid_authentication|token_expired)\b|(?:^|[\s:])(?:not (?:currently )?logged in|not signed in|please (?:log in|login|sign in)|select login method|your session has expired)(?:\b|$)|请先登录|尚未登录|未登录|登录(?:已过期|过期)|登录状态已失效/i],
    ['model-timeout',/\b(?:model_timeout|inference_timeout|model_request_timeout|model_queue_timeout)\b|(?:model|inference|provider request|queue)(?: request)? (?:has )?(?:timed out|timeout)|(?:模型|推理|排队)(?:请求)?超时/i],
    ['queued',/\b(?:model_queued|model_queueing|model_request_queued|inference_queued|queue_position)\b|(?:model(?: request)?|inference(?: request)?|request) (?:is |was |has been )?(?:currently )?(?:queu(?:ed|eing|ing)|in (?:the )?queue)|(?:waiting|position) in (?:the )?(?:model |inference )?queue|(?:模型|推理|请求)(?:请求)?(?:已|正|正在)?(?:进入队列|排队中|排队等候)|正在排队|排队位置/i],
    ['rate-limit',/\b(?:rate_limit_exceeded|too_many_requests)\b|rate limit exceeded|too many requests|请求过于频繁/i],
    ['network',/\b(?:ENOTFOUND|ECONNREFUSED|ECONNRESET|EAI_AGAIN|ENETUNREACH)\b|failed to connect|network (?:error|unreachable)|网络(?:错误|连接失败)/i]
  ];
  const result=rules.find(([,pattern])=>pattern.test(raw))?.[0];
  if(result)return result;
  // Qoder's vendor CLI maps response code 10605 to model_queued.
  if(['qoder-cn','qoder'].includes(id)&&(
    /["']?code["']?\s*:\s*["']?10605(?:["']|\s|[,}]|$)/i.test(raw)||
    raw.split(/\r?\n/).some(line=>/^(?:queued|排队中)[.!。！]?$/i.test(line.trim()))
  ))return 'queued';
  return 'failed';
}

// Qoder's text print mode omits its model_queue_status events. Inspect the
// vendor's streamed status and result, not model output or previous sessions.
export function qoderProbeResult({stdout='',stderr=''},word,id,{ok=false,timedOut=false}={}){
  let queue=null, terminal=null, resultCount=0;
  const diagnostics=[];
  for(const line of stdout.split(/\r?\n/)){
    if(!line.trim())continue;
    let event;
    try{event=JSON.parse(line);}catch{
      // Ignore truncated JSON rather than treating it as unrelated plain text.
      if(!/^\s*[\[{]/.test(line))diagnostics.push(line);
      continue;
    }
    if(!event||typeof event!=='object')continue;
    if(event.type==='system'&&event.subtype==='model_queue_status'
       &&['queued','ready'].includes(event.status))queue=event.status;
    if(event.type==='result'){
      terminal=event;
      resultCount++;
      if(event.is_error===true||event.subtype!=='success')diagnostics.push(line);
    }
    if(event.type==='error'||(event.type==='system'&&event.level==='error'))diagnostics.push(line);
  }
  if(ok&&!timedOut&&resultCount===1&&terminal?.subtype==='success'&&terminal.is_error===false
     &&typeof terminal.result==='string'&&terminal.result.trim()===word)return 'passed';
  const reason=classifyCliFailure({stdout:diagnostics.join('\n'),stderr},id);
  if(reason!=='failed'&&reason!=='queued')return reason;
  if(queue==='queued'||(queue===null&&reason==='queued'))return 'queued';
  return timedOut?'timeout':'failed';
}

// Read only official result/error fields. Never classify assistant response
// text as a login error or expose stdout, stderr, tokens, or account details.
export function agyProbeResult({stdout='',stderr=''},word,{ok=false,timedOut=false}={}){
  let started=false, terminal=null, count=0, tool=false;
  const diagnostics=[stderr];
  for(const line of stdout.split(/\r?\n/)){
    let event;try{event=JSON.parse(line);}catch{continue;}
    if(event?.event==='init')started=true;
    if(event?.event==='step_update'){
      started=true;
      if(event.step_update?.step_type==='tool')tool=true;
    }
    if(event?.event==='result'&&event.result&&typeof event.result==='object'){
      terminal=event.result;
      count++;
      if(terminal.status!=='SUCCESS'&&typeof terminal.error==='string')diagnostics.push(terminal.error);
    }
  }
  if(ok&&!timedOut&&!tool&&count===1&&terminal.status==='SUCCESS'
     &&typeof terminal.response==='string'&&terminal.response.trim()===word)return 'passed';
  const detail=diagnostics.join('\n');
  if(/\b(?:keychain|credential (?:manager|store)|secure storage)\b.{0,80}\b(?:denied|locked|cannot|unavailable|failed|not accessible)|(?:could not|failed to) (?:read|access|unlock).{0,40}(?:keychain|credential (?:manager|store)|secure storage)/i.test(detail))
    return 'agy-credentials';
  if(/\b(?:authentication required|requires authentication|login required|not authenticated)\b/i.test(detail))return 'unauthenticated';
  if(/\binvalid model selection\b|not recognized as a known model/i.test(detail))return 'agy-model';
  if(/\b(?:GEMINI_API_KEY|application default credentials|AGY_ADC_AUTH)\b.{0,90}\b(?:not set|missing|not found|unavailable|required)\b/i.test(detail))
    return 'agy-config';
  const reason=classifyCliFailure({stderr:detail},'agy');
  if(reason!=='failed')return reason;
  if(timedOut||/\b(?:timed out|timeout|deadline exceeded|time limit)\b/i.test(detail))
    return started?'agy-no-result':'agy-silent';
  return 'failed';
}

// The official CN npm dispatcher synchronously spawns this adjacent file for
// ordinary CLI arguments. Use it only for the bounded probe so killing our
// process also stops its queue poll. Interactive launch remains unchanged.
async function qoderProbePrefix(provider,cli){
  const [launcher]=cli.prefix;
  if(provider.id!=='qoder-cn'||cli.prefix.length!==1||basename(launcher)!=='qodercn-npm-dispatcher.cjs')return cli.prefix;
  try{
    const dir=dirname(launcher);
    const meta=JSON.parse(await readFile(join(dirname(dir),'package.json'),'utf8'));
    if(meta.name!=='@qodercn-ai/qoderclicn'||meta.bin?.qodercn?.replace(/^\.\//,'')!=='bundle/qodercn-npm-dispatcher.cjs')return cli.prefix;
    const expected=join(dir,'qoderclicn.js');
    const bundle=await realpath(expected);
    if(bundle!==expected||!(await stat(bundle)).isFile())return cli.prefix;
    return [bundle];
  }catch{return cli.prefix;}
}

// Only recognize documented protocol events. Never pass their payloads to the UI.
export function modelProbeStage(stdout,{spawned=false}={}){
  let stage=spawned?'process-started':'not-started', end=false;
  let queue=null;
  for(const line of stdout.split(/\r?\n/)){
    let e;try{e=JSON.parse(line);}catch{continue;}
    if(e?.type==='system'&&e.subtype==='init'||e?.event==='init'||e?.type==='thread.started'){
      if(stage==='process-started'||stage==='not-started')stage='session-initialized';
    }
    if(e?.type==='system'&&e.subtype==='model_queue_status'&&['queued','ready'].includes(e.status))queue=e.status;
    if(e?.type==='assistant'||e?.type==='stream_event'||e?.type==='item.completed'&&e?.item?.type==='agent_message')stage='model-output';
    if(e?.type==='result'||e?.event==='result'||e?.type==='turn.completed')end=true;
  }
  return {stage:end?'result-received':queue==='queued'?'queue-reported':stage,queued:queue==='queued'};
}
export async function checkCliReply(provider,cli,cwd,deadline,report=()=>{}){
  const word='herdr-'+randomBytes(8).toString('hex');
  const args=cliProbeArgs(provider.id,'Reply with exactly '+word+' and nothing else. Do not use any tools, read files, or run commands.');
  if(!args)return 'unsupported';
  const qoder=isQoder(provider.id);
  const agy=provider.id==='agy';
  const streamed=qoder||agy||provider.id==='codebuddy';
  const prefix=qoder?await qoderProbePrefix(provider,cli):cli.prefix;
  const timeout=Math.floor(deadline-performance.now());
  if(timeout<1)return 'timeout';
  try{
    const maxBuffer=streamed?384*1024:48*1024;
    const pending=exec(cli.command,[...prefix,...args],{
      cwd,timeout:0,maxBuffer,windowsHide:true,shell:false,
      env:{...process.env,NO_COLOR:'1',FORCE_COLOR:'0',DISABLE_AUTOUPDATER:'1',CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC:'1',
        ...(agy?{AGY_CLI_DISABLE_AUTO_UPDATE:'true'}:{})}
    });
    // Never answer prompts or authorize a tool. No project data is passed.
    pending.child.stdin?.on('error',()=>{});
    pending.child.stdin?.end();
    let spawned=false;
    pending.child.once('spawn',()=>{spawned=true;});
    let timer;
    const captured={stdout:'',stderr:''};
    for(const key of ['stdout','stderr']){
      pending.child[key]?.setEncoding('utf8').on('data',chunk=>{
        captured[key]=(captured[key]+chunk).slice(-maxBuffer);
      });
    }
    const normal=pending.then(value=>({value,ok:true}),value=>({value,ok:false}));
    try{
      const deadlineResult=new Promise(resolve=>{
        timer=setTimeout(()=>{
          // Descendants can keep inherited pipes open after a CLI exits. End
          // our own deadline and pipe reads without terminating unrelated processes.
          resolve({value:{...captured},ok:false,timedOut:true});
          try{pending.child.kill();}catch{}
          pending.child.stdout?.destroy();
          pending.child.stderr?.destroy();
          pending.child.unref();
        },timeout);
      });
      const {value,ok,timedOut}=await Promise.race([normal,deadlineResult]);
      const state={ok,timedOut:timedOut||performance.now()>=deadline};
      report({...modelProbeStage(String(value.stdout??''),{spawned}),timedOut:!!state.timedOut});
      if(streamed)return agy?agyProbeResult(value,word,state):qoderProbeResult(value,word,provider.id,state);
      if(ok&&!state.timedOut&&echoedResponse(value.stdout,word,['codex-acp','trae'].includes(provider.id)))return 'passed';
      const reason=classifyCliFailure(value,provider.id);
      return reason==='failed'&&state.timedOut?'timeout':reason;
    }finally{clearTimeout(timer);}
  }catch(error){
    const reason=classifyCliFailure(error,provider.id);
    return reason!=='failed'?reason:error?.killed||performance.now()>=deadline?'timeout':'failed';
  }
}
