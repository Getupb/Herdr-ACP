import {createInterface} from 'node:readline';
import {stat,realpath} from 'node:fs/promises';
import {resolve} from 'node:path';
import {randomUUID} from 'node:crypto';
import {modelEffortOptions,serveTabControls} from './tab-controls.mjs';
import {OutputTurns} from './output-turns.mjs';
import {ACP,Team,identifier,adapter,safe} from './team.mjs';
import {Coordinator} from './coordinator.mjs';
import {createCommunicationStatus} from './communication-policy.mjs';
import {createHerdrStatus} from './herdr-status.mjs';
import {catalog,languageOf,preferredLead,readPreferences,settingsFile,updatePreferences} from './terminal-preferences.mjs';

const show=x=>process.stdout.write(typeof x==='string'?safe(x)+'\n':JSON.stringify(x,null,2)+'\n');
const advancedHelp='Advanced: discover | register <adapter> <JSON> | probe <adapter> | new <agent> <adapter> [lead] | agents | lead <worker> <lead>|--none | link <a> <b> | unlink <a> <b> | send <to> <text> | inbox <agent> [after] | run <agent> [operator prompt] | close <agent> | help | exit';
let prefs={},prefsError=null;
try{prefs=await readPreferences();}catch(e){prefsError=e;}
let locale=languageOf(prefs.language)??'zh-CN';
const tr=(zh,en)=>locale==='zh-CN'?zh:en;
const explicit=process.argv[2]==='--config'?process.argv[3]:null;
const warn=(id,e)=>show(tr('跳过 ','Skipped ')+id+': '+e.message);
const runtime=new Map();
const isPluginConsole=process.env.HERDR_PLUGIN_ID==='local.acp-team'&&process.env.HERDR_PLUGIN_ENTRYPOINT_ID==='console';
let cwd=process.argv[2]==='--cwd'?process.argv[3]:isPluginConsole?process.cwd():process.env.ACP_TEAM_CWD;
if(!cwd&&process.env.HERDR_PLUGIN_CONTEXT_JSON){
  try{
    const c=JSON.parse(process.env.HERDR_PLUGIN_CONTEXT_JSON);
    cwd=c.pane?.cwd??c.worktree?.path??c.workspace?.cwd;
  }catch{}
}
cwd=await realpath(resolve(cwd??process.cwd()));
if(!(await stat(cwd)).isDirectory())throw Error('Workspace must be a directory');
let configs=await catalog({prefs,explicit,warn});
const choose=id=>{const c=configs.get(identifier(id));if(!c)throw Error(tr('未找到 ACP 入口：'+id+'。可用 /acp 查看。','Unknown ACP adapter: '+id+'; use /acp to list adapters.'));return c;};
const args=(s,n)=>{const a=s.trim().split(/\s+/);if(a.length!==n||!a[0])throw Error(tr('参数数量不正确','Wrong number of arguments'));return a.map(identifier);};
const head=s=>{const m=s.match(/^(\S+)(?:\s+([\s\S]*))?$/);if(!m)throw Error(tr('缺少参数','Missing argument'));return [identifier(m[1]),m[2]??''];};
const communicationStatus=createCommunicationStatus(settingsFile);
const t=new Team({communication:prefs.communication,status:communicationStatus});
const status=createHerdrStatus();
const coordinator=new Coordinator(t,{cwd,catalog:()=>[...configs].map(([id,config])=>({id,config,name:id}))});
const shortcutHelp=()=>tr('/lang 语言  /main <ACP> 主 Agent  /acp 入口  /options 模型/推理  /strong 高推理  /help 帮助','/lang Language  /main <ACP> Lead agent  /acp Adapters  /options Model/effort  /strong High effort  /help Help');
let multiline=null;
if(prefsError)show(tr('设置读取失败：','Could not read settings: ')+prefsError.message);
let tabLead=null;
if(isPluginConsole&&process.env.HERDR_ACP_TAB_LEAD){
 tabLead=identifier(process.env.HERDR_ACP_TAB_LEAD);
 if(!configs.has(tabLead))throw Error(tr('所选 Agent 已不可用，请在设置 → 连接中检查。','The selected agent is unavailable. Check Settings → Connections.'));
}
const main=()=>tabLead??preferredLead(prefs);
async function applyPreferences(next){
 const app=JSON.stringify(next.adapters??{})!==JSON.stringify(prefs.adapters??{});
 if(app){
   const before=prefs.adapters??{},after=next.adapters??{};
   if([coordinator.lead?.adapterId,...coordinator.workers.keys()].some(id=>id&&JSON.stringify(before[id])!==JSON.stringify(after[id])))coordinator.reset();
   configs=await catalog({prefs:next,explicit,warn});
   for(const entry of runtime)configs.set(...entry);
 }
 prefs=next;
 t.setCommunication(next.communication);
 locale=languageOf(prefs.language)??'zh-CN';
}
const ready=()=>{const id=main();if(!id||!configs.has(id))throw Error(tr('请在左侧“设置 → 菜单 → 连接”接入 ACP 并选择主 Agent。终端也可用 /acp 和 /main。','Connect an ACP and choose a lead in the left sidebar: Settings → Menu → Connections. The /acp and /main commands also work.'));return id;};
async function saveMain(id){
  choose(id);
  if(tabLead){
    tabLead=id;
    void status.publish(id,'idle');
    return show(tr('仅此标签页的 Agent 已切换：','Changed agent for this tab only: ')+id);
  }
  await applyPreferences(await updatePreferences({adapter:id}));
  void status.publish(id,'idle');
  show(tr('主 Agent 已保存：'+id+'。直接输入任务。','Lead agent saved: '+id+'. Type a task to begin.'));
}
const compactOptions=client=>{
 const all=client.configOptions.filter(x=>x.type==='select'&&['model','thought_level','model_config'].includes(x.category)).map(x=>({id:x.id,[tr('名称','name')]:x.name,[tr('当前','current')]:x.currentValue,[tr('可选','choices')]:x.options?.flatMap(y=>Array.isArray(y.options)?y.options:[y]).map(y=>({[tr('值','value')]:y.value,[tr('名称','name')]:y.name}))??[]}));
 if(!all.some(x=>x.id==='model'||client.configOptions.find(y=>y.id===x.id)?.category==='model')&&client.models)all.push({id:'model',[tr('名称','name')]:tr('模型','Model'),[tr('当前','current')]:client.models.currentModelId,[tr('可选','choices')]:client.models.availableModels.map(y=>({[tr('值','value')]:y.modelId,[tr('名称','name')]:y.name}))});
 return all;
};
const highRank=v=>({veryhigh:6,max:6,maximum:6,xhigh:5,extrahigh:5,high:4,medium:3,normal:3,low:2,minimal:1})[String(v).toLowerCase().replace(/[^a-z]/g,'')]??0;
async function strong(client,quiet=false){
 const pref=client.configOptions.find(x=>x.type==='select'&&x.category==='thought_level');
 const values=pref?.options?.flatMap(x=>x.options??[x])??[];
 const best=values.map(x=>({value:x.value,rank:Math.max(highRank(x.value),highRank(x.name))})).sort((a,b)=>b.rank-a.rank)[0];
 if(!best||best.rank<4)return !quiet&&show(tr('这个主 Agent 没有公开可识别的高推理档。用 /options 查看模型，或在供应商 CLI 里设置。','No known high-effort option was advertised. Check /options or the provider CLI.'));
 if(best.value===pref.currentValue||best.rank<highRank(pref.currentValue))return !quiet&&show(tr('当前已是高推理档：','Already using high effort: ')+pref.currentValue);
 const actual=await client.setOption(pref.id,best.value);
 return !quiet&&show(actual===best.value?tr('当前会话推理档已生效：','Session effort set to: ')+actual:tr('未确认推理档变更；用 /options 查看当前值。','Effort change not confirmed; check /options.'));
}
const initialized=new WeakSet();
async function connect(id){
 const client=await coordinator.connect(id);
 if(!initialized.has(client)){
   initialized.add(client);
   if(prefs.effort==='high'){
     try{await strong(client,true);}
     catch{show(tr('此会话无法应用高推理，继续使用供应商默认值。','High effort could not be applied; using the provider default.'));}
   }
 }
 return client;
}
// Model controls run against this console's lead client, never a second ACP session.
let busyAction=false,controlTask=null;
const generations=new WeakMap();
const tabControls=await serveTabControls(process.env,async request=>{
 if(busyAction||controlTask)throw Error(tr('当前标签页正在处理任务，请稍后重试。','This tab is working; try again when it is idle.'));
 const task=(async()=>{
   await applyPreferences(await readPreferences());
   const adapter=ready();
   const client=await connect(adapter);
   if(!generations.has(client))generations.set(client,randomUUID());
   const generation=generations.get(client);
   let options=modelEffortOptions(client);
   if(request.operation==='set'){
     if(request.generation!==generation)throw Error(tr('当前 ACP 会话已不同，请重新打开模型选项。','The ACP session changed. Reopen Model/effort to get its current options.'));
     const option=options.find(row=>row.id===request.option);
     if(!option?.choices.some(choice=>choice.value===request.value))
       throw Error(tr('供应商不提供该选项。','The provider did not advertise that option.'));
     const actual=await client.setOption(request.option,request.value);
     if(actual!==request.value)throw Error(tr('供应商没有确认本次更改。','The provider did not confirm this change.'));
     options=modelEffortOptions(client);
   }
   return {adapter,generation,options};
 })();
 controlTask=task;
 try{return await task;}finally{controlTask=null;}
}).catch(()=>null);
const outputs=tabControls?new OutputTurns(cwd,tabControls):null;
await outputs?.reset().catch(()=>{});
t.onOutputPath=path=>outputs?.record(path);
if(outputs)t.onOutputText=text=>outputs.recordText(text);
const updatePrompt=()=>{
 const badge=tabControls?tr('[模型]','[Model]')+'  ':'';
 rl.setPrompt(badge+(multiline?tr('续 > ','more > '):(main()??'acp')+' > '));
 rl.prompt();
};
async function submit(text){
 if(!text.trim())return;
 const id=ready();
 show('['+id+'] '+tr('正在处理，可以按需调用其他 ACP…','Working; may call other ACP agents as needed…'));
 const working=status.publish(id,'working');
 let r;
 try{
   outputs?.begin();
   await connect(id);
   r=await coordinator.run(id,text);
 }catch(error){
   await working;
   void status.publish(id,'blocked');
   await outputs?.finish().catch(()=>{});
   throw error;
 }
 await working;
 await outputs?.finish(r.text).catch(()=>{});
 void status.publish(id,'idle');
 show('\n'+(r.text||tr('主 Agent 未返回文字。','The lead returned no text.')));
 const failed=r.delegations.filter(d=>d.status==='failed');
 if(failed.length)show(tr('未能完成的协作：','Delegation failed: ')+failed.map(d=>d.target).join(tr('、',', ')));
}
const action=async(line)=>{
 if(multiline){
   if(line.trim()==='/cancel'){multiline=null;return show(tr('已取消草稿。','Draft discarded.'));}
   if(line.trim()==='/send'){const text=multiline.join('\n');multiline=null;return submit(text);}
   if(multiline.length>=100||multiline.join('\n').length+line.length>11999)throw Error(tr('草稿已达长度限制；用 /send 或 /cancel。','Draft limit reached; use /send or /cancel.'));
   multiline.push(line);return;
 }
 const [,cmd='',rest='']=line.trim().match(/^(\S+)?(?:\s+([\s\S]*))?$/)??[];
 switch(cmd){
  case '/lang':case '/language':case '/语言':{
    if(!rest)return show(tr('当前语言：','Current language: ')+locale+'\n1. 简体中文  /lang zh-CN\n2. English  /lang en');
    const to=languageOf(rest==='1'?'zh-CN':rest==='2'?'en':rest);
    if(!to)throw Error(tr('可选语言：/lang zh-CN 或 /lang en。','Choose /lang zh-CN or /lang en.'));
    await applyPreferences(await updatePreferences({language:to}));
    return show(tr('已切换到简体中文。','Switched to English.'));
  }
  case '/help':case 'help':return show(shortcutHelp()+'\n'+tr('直接输入任务。/compose 多行草稿，/send 提交，/cancel 丢弃。/set <选项ID> <值> 设置当前会话，/status 查看团队，/quit 退出。','Type a task directly. /compose drafts multiple lines; /send submits and /cancel discards. /set <option> <value> configures the current session. /status shows the team; /quit exits.')+'\n'+tr('高级命令：','Advanced: ')+advancedHelp.slice(10));
  case '/main':return rest?saveMain(rest):show(tr('当前主 Agent：','Current lead agent: ')+(main()??tr('未设置','Not set')));
  case '/acp':return show([...configs.keys()].map(id=>id+(id===main()?tr(' · 主 Agent',' · Lead agent'):'' )).join('\n')||tr('没有可用的 ACP 入口。','No ACP launchers found.'));
  case '/status':return show({[tr('\u6700\u8fd1\u6d3e\u5355','lastDispatches')]:coordinator.lastDispatches.map(d=>({[tr('\u53d1\u8d77\u4f1a\u8bdd','from')]:d.from,[tr('\u76ee\u6807','target')]:d.target,[tr('\u72b6\u6001','status')]:d.status==='complete'?tr('\u5df2\u5b8c\u6210','complete'):tr('\u672a\u5b8c\u6210','failed')})),[tr('主Agent','lead')]:main(),[tr('成员','members')]:[...t.members.values()].map(m=>({[tr('会话','session')]:m.id,[tr('状态','status')]:m.client.dead?tr('已关闭','closed'):m.client.active?tr('工作中','working'):tr('已连接','connected')}))});
  case '/options':{const values=compactOptions(await connect(ready()));return show(values.length?values:tr('此 ACP 未公开模型或推理选项。','This ACP adapter did not advertise model or effort options.'));}
  case '/set':{const match=rest.match(/^(\S+)\s+(.+)$/);if(!match)throw Error(tr('用法：/set <选项ID> <值>','Usage: /set <option> <value>'));const [,id,value]=match;const c=await connect(ready());const actual=await c.setOption(id,value);return show(tr('当前会话 ','Current session ')+id+' = '+(actual??tr('未能确认','not confirmed')));}
  case '/strong':return strong(await connect(ready()));
  case '/compose':multiline=[];return show(tr('输入多行任务，单独一行 /send 提交，或 /cancel 取消。','Enter multiple lines. Then type /send to submit or /cancel to discard.'));
  case 'discover':return show([...configs].map(([id,c])=>({id,command:c.command,args:c.args,verified:false})));
  case 'register':{const [id,json]=head(rest),cfg=await adapter(JSON.parse(json));runtime.set(id,cfg);configs.set(id,cfg);return show({registered:id,scope:'this console'});}
  case 'probe':{
    const [id]=args(rest,1),c=new ACP(choose(id),cwd);
    try{const r=await c.initialize();return show({id,verified:true,protocolVersion:r.protocolVersion,agent:r.agentInfo?.name??null});}finally{c.stop();}
  }
  case 'new':{const ids=rest.split(/\s+/);if(ids.length<2||ids.length>3)throw Error('Usage: new <agent> <adapter> [lead]');return show(await t.add(identifier(ids[0]),choose(ids[1]),cwd,ids[2]?identifier(ids[2]):null,{adapterId:identifier(ids[1])}));}
  case 'agents':return show([...t.members.values()].map(m=>({id:m.id,parent:m.parent,alive:!m.client.dead,links:t.allowed(m.id)})));
  case 'lead':{
    const [worker,target]=head(rest), lead=target==='--none'?null:identifier(target);
    t.setLead(worker,lead);return show({worker,lead});
  }
  case 'link':{const [a,b]=args(rest,2);t.link(a,b);return show({linked:[a,b]});}
  case 'unlink':{const [a,b]=args(rest,2);t.unlink(a,b);return show({unlinked:[a,b]});}
  case 'send':{const [to,text]=head(rest);return show(t.send(null,to,text));}
  case 'inbox':{const [id,after]=head(rest);return show(t.inbox(id,after?Number(after):0));}
  case 'run':{const [id,text]=head(rest);const result=await t.run(id,text);show(result);return;}
  case 'close':{const [id]=args(rest,1);t.close(id);return show({closed:id});}
  case 'exit':case '/quit':return false;
  case '':return;
  default:if(cmd.startsWith('/'))throw Error(tr('未知命令，请用 /help。','Unknown command. Use /help.'));return submit(line);
 }
};
const rl=createInterface({input:process.stdin,output:process.stdout,terminal:process.stdin.isTTY,prompt:'acp> '});
let signalExit=false;
const end=()=>{if(signalExit)return;signalExit=true;t.end();rl.close();};
for(const sig of ['SIGINT','SIGTERM'])process.on(sig,end);
rl.on('SIGINT',end);
show((tabLead?tr('Herdr ACP 团队控制台 · 本标签页 Agent：','Herdr ACP Team Console · Agent for this tab: '):tr('Herdr ACP 团队控制台 · 主 Agent：','Herdr ACP Team Console · Lead agent: '))+(main()??tr('未设置','Not set')));
show(tr('工作目录：','Workspace: ')+cwd);show(main()?tr('直接输入任务，主 Agent 自动启动成员、派发并收回结果。','Type a task. The lead starts agents, delegates, and collects their results.')
  :tr('未绑定主智能体。请为标签页选择智能体，或到「设置 → 连接」选择主智能体。','No main agent is bound. Choose an agent for a tab, or select a main agent in Settings > Connections.'));
void status.publish(main(),'idle');
if(process.stdin.isTTY)updatePrompt();
try{
 for await(const line of rl){
   if(signalExit)break;
   if(controlTask)await controlTask.catch(()=>{});
   busyAction=true;
   try{await applyPreferences(await readPreferences());if(await action(line)===false)break;}catch(e){show(tr('错误：','Error: ')+e.message);if(!process.stdin.isTTY)process.exitCode=1;}finally{busyAction=false;}
   if(process.stdin.isTTY)updatePrompt();
 }
}finally{end();await outputs?.close().catch(()=>{});await tabControls?.close();await communicationStatus?.close();await status.release();}
