import {test} from 'node:test';
import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import {mkdtemp,mkdir,readFile,realpath,rm,symlink,writeFile} from 'node:fs/promises';
import {join,dirname} from 'node:path';
import {tmpdir} from 'node:os';
import {promisify} from 'node:util';
import {discoverSelectedAdapter} from './team.mjs';

const moduleUrl=new URL('./team.mjs',import.meta.url).href;
const exec=promisify(execFile);
const win=process.platform==='win32';
async function setup(t){
 const temp=await mkdtemp(join(tmpdir(),'herdr-adapter-search-'));
 t.after(()=>rm(temp,{recursive:true,force:true,maxRetries:4,retryDelay:100}));
 const root=await realpath(temp);
 async function file(path,text){
   await mkdir(dirname(path),{recursive:true});
   await writeFile(path,text,{mode:0o700});return realpath(path);
 }
 async function wrapper(place,name,bin,nameInManifest=name){
   const script=await file(join(place,'dist','entry.cjs'),'throw Error("the search must not execute the wrapper");');
   await file(join(place,'package.json'),JSON.stringify({name:nameInManifest,bin:{[bin]:'dist/entry.cjs'}}));
   return script;
 }
 return {root,file,wrapper};
}
test('selected nonstandard folder and exact npm entry resolve to a canonical launch plan',async t=>{
 const {root,file,wrapper}=await setup(t);
 const prefix=join(root,'my custom tools');
 const pkg=join(prefix,'dev','arbitrary prefix','node_modules','@agentclientprotocol','claude-agent-acp');
 const script=await wrapper(pkg,'@agentclientprotocol/claude-agent-acp','claude-agent-acp');
 const expected={command:process.execPath,args:[script]};
 assert.deepEqual(await discoverSelectedAdapter('claude-acp',prefix,'directory'),expected);
 assert.deepEqual(await discoverSelectedAdapter('claude-acp',join(pkg,'dist','entry.cjs'),'file'),expected);
 assert.deepEqual(await discoverSelectedAdapter('claude-acp',pkg,'directory'),expected);
 const other=await file(join(pkg,'dist','unrelated.cjs'),'console.log("not the bin")');
 assert.equal(await discoverSelectedAdapter('claude-acp',other,'file'),null);
 assert.equal(await discoverSelectedAdapter('codex-acp',prefix,'directory'),null);
 assert.equal(await discoverSelectedAdapter('gemini',prefix,'directory'),null);
 assert.equal(await discoverSelectedAdapter('claude-acp','relative/path','directory'),null);
 assert.equal(await discoverSelectedAdapter('claude-acp',win?'\\\\other-machine\\share':'//other-machine/share','directory'),null);
 assert.match(await readFile(script,'utf8'),/must not execute/);
});
test('renamed package directory works, while an escaping manifest/bin and unrecognized package do not',async t=>{
 const {root,file,wrapper}=await setup(t);
 const alias=join(root,'approved','renamed Claude package');
 const script=await wrapper(alias,'@agentclientprotocol/claude-agent-acp','claude-agent-acp');
 assert.deepEqual(await discoverSelectedAdapter('claude-acp',alias,'directory'),{command:process.execPath,args:[script]});
 assert.deepEqual(await discoverSelectedAdapter('claude-acp',script,'file'),{command:process.execPath,args:[script]});
 const escaped=join(root,'bad','node_modules','@agentclientprotocol','codex-acp');
 await file(join(escaped,'package.json'),JSON.stringify({name:'@agentclientprotocol/codex-acp',bin:{'codex-acp':'../../../../outside.cjs'}}));
 await file(join(root,'outside.cjs'),'throw Error("outside")');
 assert.equal(await discoverSelectedAdapter('codex-acp',join(root,'bad'),'directory'),null);
 const invalid=join(root,'other','node_modules','@agentclientprotocol','codex-acp');
 await wrapper(invalid,'@agentclientprotocol/codex-acp','codex-acp','pretend-package');
 assert.equal(await discoverSelectedAdapter('codex-acp',join(root,'other'),'directory'),null);
});
test('selected directory does not traverse a junction or symlink to a different folder',async t=>{
 const {root,wrapper}=await setup(t);
 const chosen=join(root,'selected');
 const outside=join(root,'outside','node_modules','@agentclientprotocol','codex-acp');
 await wrapper(outside,'@agentclientprotocol/codex-acp','codex-acp');
 const link=join(chosen,'node_modules','@agentclientprotocol','codex-acp');
 await mkdir(dirname(link),{recursive:true});
 await symlink(outside,link,win?'junction':'dir');
 assert.equal(await discoverSelectedAdapter('codex-acp',chosen,'directory'),null);
});
test('automatic discovery checks a custom npm prefix without a PATH entry or executing a wrapper',async t=>{
 const {root,file,wrapper}=await setup(t);
 const home=join(root,'home'),bin=join(root,'empty-path');
 const prefix=join(home,'npm alternative');
 await file(join(home,'.npmrc'),'# Only prefix is relevant\nprefix="'+prefix+'"\n');
 await mkdir(bin,{recursive:true});
 const script=await wrapper(join(prefix,'node_modules','@agentclientprotocol','codex-acp'),'@agentclientprotocol/codex-acp','codex-acp');
 const env=Object.fromEntries(Object.entries(process.env).filter(([k])=>!['PATH','APPDATA','LOCALAPPDATA','HOME','USERPROFILE','HERDR_ACP_PREVIOUS_ROOT','NPM_CONFIG_PREFIX','VOLTA_HOME','NVM_SYMLINK','PNPM_HOME','FNM_MULTISHELL_PATH'].includes(k.toUpperCase())));
 Object.assign(env,{PATH:bin,HOME:home,USERPROFILE:home,APPDATA:join(root,'roaming'),LOCALAPPDATA:join(root,'local')});
 if(win) await file(join(prefix,'codex-acp.cmd'),'@echo off\r\nexit /B 7');
 const {stdout}=await exec(process.execPath,['--input-type=module','-e','import {discover} from '+JSON.stringify(moduleUrl)+'; const r=await discover(); console.log(JSON.stringify(r["codex-acp"]));'],{cwd:root,env,windowsHide:true});
 assert.deepEqual(JSON.parse(stdout),{command:process.execPath,args:[script]});
 if(win) assert.deepEqual(await discoverSelectedAdapter('codex-acp',join(prefix,'codex-acp.cmd'),'file'),{command:process.execPath,args:[script]});
});
