
import {homedir,tmpdir} from 'node:os';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {open,readFile,readdir,realpath,stat} from 'node:fs/promises';
import {basename,dirname,extname,isAbsolute,join,relative,resolve,delimiter} from 'node:path';

const win=process.platform==='win32';
// Installation links come from the vendor or the named package publisher.
export const localProviders=[
 {id:'agy',name:'Antigravity',bins:['agy'],local:['agy','bin','agy.exe'],args:['acp'],login:'agy acp --login',doc:'https://antigravity.google/docs/cli/acp/',download:'https://antigravity.google/docs/cli/tutorial/'},
 {id:'trae',name:'Trae',bins:['traex','traecli','trae-cli','trae'],local:['TraeCLI','current','traex.exe'],args:['acp','serve'],login:'traecli login',doc:'https://docs.trae.cn/cli_agent-client-protocol',download:'https://docs.trae.cn/cli_get-started-with-trae-cli-2'},
 {id:'qoder-cn',name:'Qoder CN',bins:['qodercn','qoderclicn'],args:['--acp'],login:'qodercn login',doc:'https://docs.qoder.cn/cli/acp',download:'https://docs.qoder.cn/cli/installation',npm:'@qodercn-ai/qoderclicn'},
 {id:'qoder',name:'Qoder CLI',bins:['qoder','qodercli'],args:['--acp'],login:'qoder login',doc:'https://docs.qoder.com/cli/acp',download:'https://docs.qoder.com/zh/cli/installation',npm:'@qoder-ai/qodercli'},
 {id:'codebuddy',name:'CodeBuudy',bins:['codebuddy'],local:['codebuddy','bin','codebuddy.exe'],args:['--acp'],login:'codebuddy /login',doc:'https://cloud.tencent.com/document/product/1831/137021',download:'https://www.codebuddy.cn/docs/cli/installation',npm:'@tencent-ai/codebuddy-code'},
 {id:'doubao',name:'Boubao',bins:['doubao'],args:['acp','serve'],login:'doubao login',doc:'https://www.npmjs.com/package/@bytedance/doubao-cli',download:'https://www.npmjs.com/package/@bytedance/doubao-cli',npm:'@bytedance/doubao-cli'},
 {id:'copilot',name:'GitHub Copilot CLI',bins:['copilot'],args:['--acp','--stdio'],login:'copilot /login',doc:'https://docs.github.com/en/copilot/reference/copilot-cli-reference/acp-server',download:'https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli',npm:'@github/copilot'},
 {id:'kimi',name:'Kimi Code CLI',bins:['kimi'],home:['.kimi-code','bin','kimi.exe'],args:['acp'],login:'kimi /login',doc:'https://github.com/MoonshotAI/kimi-code/blob/main/docs/en/reference/kimi-acp.md',download:'https://github.com/MoonshotAI/kimi-code/blob/main/docs/en/guides/getting-started.md',npm:'@moonshot-ai/kimi-code'},
 {id:'goose',name:'Goose',bins:['goose'],args:['acp'],login:'goose configure',doc:'https://github.com/aaif-goose/goose/blob/main/documentation/docs/guides/goose-cli-commands.md#acp',download:'https://github.com/aaif-goose/goose/releases'},
 {id:'codex-acp',name:'Codex',bins:['codex'],args:null,doc:'https://github.com/agentclientprotocol/codex-acp',download:'https://github.com/openai/codex#quickstart',npm:'@openai/codex',adapterDownload:'https://github.com/agentclientprotocol/codex-acp/releases',adapterNpm:'@agentclientprotocol/codex-acp'},
 {id:'claude-acp',name:'Claude Code',bins:['claude'],args:null,doc:'https://github.com/agentclientprotocol/claude-agent-acp',download:'https://code.claude.com/docs/en/setup',adapterDownload:'https://github.com/agentclientprotocol/claude-agent-acp/releases',adapterNpm:'@agentclientprotocol/claude-agent-acp'},
 {id:'opencode',name:'OpenCode',bins:['opencode'],args:['acp'],doc:'https://opencode.ai/docs/cli/#acp',download:'https://opencode.ai/docs/'},
 {id:'gemini',name:'Gemini CLI',bins:['gemini'],args:['--experimental-acp'],doc:'https://github.com/google-gemini/gemini-cli/blob/main/docs/ide-integration/index.md',download:'https://github.com/google-gemini/gemini-cli/blob/main/docs/get-started/installation.mdx',npm:'@google/gemini-cli'},
 {id:"pi",name:"Pi",bins:["pi"],args:null,doc:"https://github.com/agentclientprotocol/registry/blob/main/pi-acp/agent.json",download:"https://docs.pi.dev/latest/quickstart",adapterDownload:"https://github.com/agentclientprotocol/registry/blob/main/pi-acp/agent.json",adapterNpm:"pi-acp@0.0.35",adapterCommunity:true},
 {id:"omp",name:"OMP",bins:["omp"],local:["omp","omp.exe"],args:["acp"],doc:"https://github.com/can1357/oh-my-pi/blob/main/docs/cli-reference.md",download:"https://github.com/can1357/oh-my-pi#installation"},
 {id:'deepseek',name:'DeepSeek Harness',bins:['dsh'],args:['--profile','acp'],doc:'https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/acp/acp/README.md',download:'https://www.npmjs.com/package/@deepseek-ai/dsh',npm:'@deepseek-ai/dsh'},
 {id:"devin",name:"Devin",bins:["devin"],args:["acp"],doc:"https://docs.devin.ai/cli/acp/zed",download:"https://docs.devin.ai/work-with-devin/devin-cli"},
 {id:"droid",name:"Droid",bins:["droid"],args:["exec","--output-format","acp-daemon"],doc:"https://github.com/agentclientprotocol/registry/blob/main/factory-droid/agent.json",download:"https://docs.factory.com/droid-cli/quickstart"},
 {id:"kilo",name:"Kilo",bins:["kilo","kilocode","kilo-code"],args:["acp"],doc:"https://kilo.ai/docs/code-with-ai/platforms/cli-reference",download:"https://kilo.ai/install",npm:"@kilocode/cli"},
 {id:"hermes",name:"Hermes",bins:["hermes","hermes-agent"],args:["acp"],doc:"https://hermes-agent.nousresearch.com/docs/user-guide/features/acp",download:"https://hermes-agent.nousresearch.com/docs/getting-started/installation",localPaths:[["hermes","hermes.exe"],["hermes","bin","hermes.exe"],["hermes","Scripts","hermes.exe"]]},
 {id:"qwen",name:"Qwen",bins:["qwen"],args:["--acp"],doc:"https://qwenlm.github.io/qwen-code-docs/en/developers/architecture/",download:"https://qwenlm.github.io/qwen-code-docs/en/users/quickstart/",npm:"@qwen-code/qwen-code"},
 {id:"mastracode",name:"Mastracode",bins:["mastracode"],args:["--acp"],doc:"https://mastra.ai/reference/code-sdk/acp-server",download:"https://code.mastra.ai/",npm:"mastracode"},
 {id:"grok",name:"Grok Build",bins:["grok"],args:["--no-auto-update","agent","stdio"],doc:"https://docs.grok.com/build/cli/reference",download:"https://grok.com/product/download"}
];
export const cliSearchDirs=()=>[...new Set([
 ...(process.env.PATH??'').split(delimiter).map(s=>s.replace(/^"|"$/g,'')),
 ...(win&&process.env.APPDATA?[join(process.env.APPDATA,'npm')]:[]),
 join(homedir(),'.local','bin'),
 ...(win&&process.env.LOCALAPPDATA?[join(process.env.LOCALAPPDATA,'Microsoft','WinGet','Links')]:[])
].filter(isAbsolute))];
const file=async p=>{try{const actual=await realpath(p);if((await stat(actual)).isFile())return actual;}catch{}return null;};
const below=(root,child)=>{const r=relative(root,child);return r!==''&&!isAbsolute(r)&&r.split(/[\\/]/)[0]!=='..';};

async function windowsImage(path){
 try{
   const f=await open(path,'r');
   try{
     const header=Buffer.alloc(64);
     if((await f.read(header,0,64,0)).bytesRead!==64||header.toString('ascii',0,2)!=='MZ')return false;
     const pe=Buffer.alloc(4), offset=header.readUInt32LE(60);
     return (await f.read(pe,0,4,offset)).bytesRead===4&&pe.readUInt32LE(0)===0x00004550;
   }finally{await f.close();}
 }catch{return false;}
}
async function vendorWindowsBin(target,base,root,meta,bin){
 if(await windowsImage(target))return target;
 // Claude's verified platform package can already be installed even when
 // npm left the small diagnostic placeholder instead of copying its EXE.
 if(meta.name!=='@anthropic-ai/claude-code'||bin!=='claude')return null;
 const arch=process.arch;
 if(!['x64','arm64'].includes(arch))return null;
 const name='@anthropic-ai/claude-code-win32-'+arch;
 if(meta.optionalDependencies?.[name]!==meta.version)return null;
 for(const search of [join(root,'node_modules'),base]){
   try{
     const location=await realpath(join(search,name));
     if(!below(base,location))continue;
     const installed=JSON.parse(await readFile(join(location,'package.json'),'utf8'));
     if(installed.name!==name||installed.version!==meta.version)continue;
     const executable=await file(join(location,'claude.exe'));
     if(executable&&below(location,executable)&&await windowsImage(executable))return executable;
   }catch{}
 }
 return null;
}

// Resolve standard npm Windows shims to a declared JS bin. Never run the batch text.
async function npmEntry(cmd){
 const dir=dirname(cmd), bin=basename(cmd,extname(cmd));
 const body=await readFile(cmd,'utf8');
 const match=body.match(/"%dp0%[\\/]node_modules[\\/]((?:@[\w.-]+[\\/])?[\w.-]+)[\\/]([^"\r\n]+)"\s+%\*/i);
 if(!match)return null;
 const base=await realpath(join(dir,'node_modules'));
 const root=await realpath(join(base,match[1]));
 if(!below(base,root))return null;
 const meta=JSON.parse(await readFile(join(root,'package.json'),'utf8'));
 const pkg=match[1].replace(/\\/g,'/');
 if(meta.name!==pkg)return null;
 const rel=typeof meta.bin==='string'&&pkg.split('/').at(-1)===bin?meta.bin:meta.bin?.[bin];
 if(typeof rel!=='string')return null;
 const target=await file(resolve(root,rel));
 const mapped=await file(resolve(root,match[2]));
 if(!target||mapped!==target||!below(root,target))return null;
 // Modern npm packages may declare a native bin (e.g. Claude Code).
 // Apply the same manifest/containment checks, but do not pass an EXE to Node.
 if(/\.exe$/i.test(target)){
   const command=await vendorWindowsBin(target,base,root,meta,bin);
   return command?{command,prefix:[],path:cmd}:null;
 }
 return {command:await file(join(dir,'node.exe'))??process.execPath,prefix:[target],path:cmd};
}
async function resolveFile(path){
 const p=await file(path);
 if(!p)return null;
 if(!win||/\.(exe|com)$/i.test(p))return {command:p,prefix:[],path:p};
 if(/\.cmd$/i.test(p)){try{return await npmEntry(p);}catch{}}
 return null;
}
export async function resolveCli(input){
 if(isAbsolute(input))return resolveFile(input);
 if(!/^[\w.-]+$/.test(input)||input==='.'||input==='..')return null;
 for(const dir of cliSearchDirs())for(const name of win&&!/\.(exe|com|cmd)$/i.test(input)?[input+'.exe',input+'.com',input+'.cmd']: [input]){
   const x=await resolveFile(join(dir,name));if(x)return x;
 }
 return null;
}
export async function localCli(p){
 if(win&&p.home){const x=await resolveFile(join(homedir(),...p.home));if(x)return x;}
 if(win&&process.env.LOCALAPPDATA&&isAbsolute(process.env.LOCALAPPDATA)){
   for(const path of p.localPaths??(p.local?[p.local]:[])){
     const x=await resolveFile(join(process.env.LOCALAPPDATA,...path));if(x)return x;
   }
 }
 for(const bin of p.bins){const x=await resolveCli(bin);if(x)return x;}
 if(win&&p.id==='grok'){
   // The official Windows installer uses GROK_HOME (default ~/.grok).
   // Only grok.exe is proof of this CLI, not a legacy cursor-agent or generic agent.exe.
   const home=process.env.GROK_HOME&&isAbsolute(process.env.GROK_HOME)?process.env.GROK_HOME:join(homedir(),'.grok');
   const x=await resolveFile(join(home,'bin','grok.exe'));if(x)return x;
 }
 if(win&&p.id==='codex-acp'){
   const home=process.env.CODEX_HOME&&isAbsolute(process.env.CODEX_HOME)?process.env.CODEX_HOME:join(homedir(),'.codex');
   const releases=join(home,'packages','standalone','releases');
   const dirs=await readdir(releases,{withFileTypes:true}).catch(()=>[]);
   for(const dir of dirs.filter(x=>x.isDirectory()).sort((a,b)=>b.name.localeCompare(a.name,'en',{numeric:true}))){
     const x=await resolveFile(join(releases,dir.name,'bin','codex.exe'));if(x)return x;
   }
 }
 return null;
}
export async function discoverLocal(){
 const found={};
 await Promise.all(localProviders.filter(p=>p.args!==null).map(async p=>{
   const x=await localCli(p);if(x) found[p.id]={command:x.command,args:[...x.prefix,...p.args]};
 }));
 return found;
}


const statusCommands=new Map([
 ['codex-acp',['login','status']],
 ['claude-acp',['auth','status']], // Anthropic documents JSON as the default
 ['trae',['login','status']],
 ['doubao',['auth','status']] // No --verify: this command reports the local sign-in only
]);

export function parseCliLoginState(id,{code,stdout='',stderr=''}){
 // Never return raw CLI output: some status commands print account details.
 if(!Number.isInteger(code)||![0,1].includes(code))return 'unknown';
 if(id==='claude-acp'){
   try{
     const {loggedIn}=JSON.parse(stdout);
     if(code===0&&loggedIn===true)return 'logged-in';
     if(code===1&&loggedIn===false)return 'logged-out';
   }catch{}
   return 'unknown';
 }
 const lines=(stdout+'\n'+stderr).replace(/\x1b\[[0-9;]*m/g,'').split(/\r?\n/).map(s=>s.trim()).filter(Boolean);
 if(id==='codex-acp'){
   if(code===0&&lines.some(s=>/^Logged in using (?:ChatGPT|(?:personal )?access token|Agent Identity)$/i.test(s)))return 'logged-in';
   if(code===1&&lines.some(s=>/^Not logged in$/i.test(s)))return 'logged-out';
 }
 if(id==='trae'){
   if(code===0&&lines.some(s=>/^Logged in using (?:Trae|PAT|personal access token)$/i.test(s)))return 'logged-in';
   if(lines.some(s=>/^(?:Not logged in|\u672a\u767b\u5f55)[.!。\uFF01]?$/i.test(s)))return 'logged-out';
 }
 if(id==='doubao'){
   const first=lines[0]??'';
   if(code===0&&/^(?:\u767b\u5f55\u6210\u529f[\uFF0C,]\u8d26\u53f7\u5df2.{1,16}|\u5df2\u767b\u5f55)[.!。\uFF01]?$/.test(first))return 'logged-in';
   if(/^(?:\u5f53\u524d)?(?:\u672a\u767b\u5f55|\u5c1a\u672a\u767b\u5f55|\u8bf7\u5148\u767b\u5f55)[.!。\uFF01]?$/.test(first))return 'logged-out';
 }
 return 'unknown';
}

export async function cliLoginState(provider,cli){
 const args=statusCommands.get(provider?.id);
 if(!args||!cli)return 'unknown';
 // Upstream Codex may exchange a workload identity with the server. Leave
 // identity-provider environments unevaluated rather than triggering an exchange.
 if(provider.id==='codex-acp'&&Object.keys(process.env).some(k=>/^OPENAI_.*IDENTITY/i.test(k)))return 'unknown';
 // A bare name "trae" can be the desktop launcher, not the TRAE CLI.
 if(provider.id==='trae'&&!isTraeCli(cli))return 'unknown';
 const result=await promisify(execFile)(cli.command,[...cli.prefix,...args],{
   cwd:tmpdir(),timeout:3500,maxBuffer:16*1024,windowsHide:true,shell:false,
   env:{...process.env,NO_COLOR:'1',DISABLE_AUTOUPDATER:'1',CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC:'1'}
 }).then(r=>({...r,code:0}),e=>e);
 return parseCliLoginState(provider.id,result);
}

// Sign-in opens the normal vendor CLI without account or ACP arguments.
// Sign-out still uses a verified command or manual vendor instructions.
const isTraeCli=cli=>/^trae(?:x|cli|-cli)(?:\.(?:com|cmd|exe))?$/i.test(basename(cli.path));
const logoutPlans=new Map([
 ['agy',{guide:'/logout'}], ['codex-acp',{args:['logout']}], ['trae',{args:['logout']}], ['doubao',{args:['logout']}],
 ['claude-acp',{args:['auth','logout']}], ['opencode',{args:['auth','logout']}],
 ['qoder-cn',{guide:'/logout'}], ['qoder',{guide:'/logout'}], ['codebuddy',{guide:'/logout'}]
]);
export function offeredLoginPlan(provider,cli,action='login'){
 if(!provider||!cli||(provider.id==='trae'&&!isTraeCli(cli)))return null;
 if(action!=='logout')return {command:cli.command,args:[...cli.prefix],mode:'direct'};
 const spec=logoutPlans.get(provider.id)??{note:'account-menu'};
 return {command:cli.command,args:[...cli.prefix,...(spec.args??[])],mode:spec.guide||spec.note==='account-menu'?'guided':'interactive',guide:spec.guide,note:spec.note};
}
