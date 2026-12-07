
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdir,mkdtemp,readFile,writeFile,realpath,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath,pathToFileURL} from 'node:url';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
const exec=promisify(execFile);
const helper=fileURLToPath(new URL('native-settings.mjs',import.meta.url));
const fixture=new URL('native-manager-fixture.mjs',import.meta.url).href;
const read=p=>readFile(p,'utf8').catch(e=>e.code);
async function isolated(t) {
  const root=await mkdtemp(join(tmpdir(),'herdr-recipe-test-'));
  t.after(()=>rm(root,{recursive:true,force:true,maxRetries:5,retryDelay:100}));
  const env={...process.env};
  for(const key of Object.keys(env))if([
    'PATH','APPDATA','LOCALAPPDATA','HOME','USERPROFILE','NPM_CONFIG_PREFIX',
    'PNPM_HOME','NVM_SYMLINK','FNM_MULTISHELL_PATH','VOLTA_HOME','HERDR_ACP_PREVIOUS_ROOT'
  ].includes(key.toUpperCase()))delete env[key];
  const bin=join(root,'bin'), config=join(root,'terminal-settings.json');
  Object.assign(env,{PATH:bin,HOME:root,USERPROFILE:root,APPDATA:root,LOCALAPPDATA:root,
    HERDR_ACP_TERMINAL_SETTINGS:config,HERDR_PLUGIN_CONFIG_DIR:root});
  await mkdir(bin);
  const run=async(...args)=>{
    const stdout=await exec(process.execPath,[helper,...args],{env,windowsHide:true})
      .then(r=>r.stdout,e=>e.stdout);
    return JSON.parse(stdout);
  };
  async function fakeCli(name,script) {
    if(process.platform==='win32'){
      const packageName='herdr-test-'+name;
      const pkg=join(bin,'node_modules',packageName);
      await mkdir(pkg,{recursive:true});
      await writeFile(join(pkg,'package.json'),JSON.stringify({name:packageName,bin:{[name]:'cli.mjs'}}));
      await writeFile(join(pkg,'cli.mjs'),script);
      await writeFile(join(bin,name+'.cmd'),'"%dp0%\\node_modules\\'+packageName+'\\cli.mjs" %*');
    }else{
      await writeFile(join(bin,name),'#!'+process.execPath+'\n'+script,{mode:0o700});
    }
  }
  return {root,bin,config,run,fakeCli};
}
const traceScript=(path,flag='')=>
  'process.argv.push('+JSON.stringify('--trace='+path)+','+JSON.stringify(flag)+');await import('+JSON.stringify(fixture)+');';
test('Pi offers a reviewed community install, then reuses an existing recognizable ACP adapter',async t=>{
  const {root,config,run,fakeCli}=await isolated(t);
  await fakeCli('pi','process.exit(1);');
  const initial=(await run('connect-plan','pi')).proposal;
  assert.equal(initial.action,'install-wrapper');
  assert.match(initial.url,/agentclientprotocol\/registry.*pi-acp/);
  const ext=join(root,'existing adapter');
  const packageRoot=join(ext,'node_modules','pi-acp'), entry=join(packageRoot,'bin.mjs'), trace=join(root,'pi-trace');
  await mkdir(packageRoot,{recursive:true});
  await writeFile(join(packageRoot,'package.json'),JSON.stringify({name:'pi-acp',version:'0.0.35',bin:{'pi-acp':'bin.mjs'}}));
  await writeFile(entry,traceScript(trace));
  assert.equal(await read(trace),'ENOENT');
  const plan=(await run('find-adapter','pi','directory',ext)).proposal;
  assert.equal(plan.action,'create-selected');
  assert.equal(plan.args[0],await realpath(entry));
  assert.equal(await read(trace),'ENOENT');
  assert.equal(await read(config),'ENOENT');
  const result=await run('accept-selected',plan.id,plan.selection.kind,plan.selection.path,
    plan.command,JSON.stringify(plan.args),plan.selection.fingerprint);
  assert.equal(result.providers.find(p=>p.id==='pi').acpState,'verified');
  assert.equal(await read(trace),'initialize\nsession/new\n');
});
test('Devin and Hermes use a fixed native ACP launch after review and require a usable session to save',async t=>{
  const {root,config,run,fakeCli}=await isolated(t);
  for(const [name,flag] of [['devin',''],['hermes','--needs-login']]){
    const trace=join(root,name+'-trace');
    const validate='if(process.argv[2]!=="acp")process.exit(1);';
    await fakeCli(name,validate+traceScript(trace,flag));
    const plan=(await run('connect-plan',name)).proposal;
    assert.equal(plan.action,'create');
    assert.equal(plan.args.at(-1),'acp');
    assert.equal(await read(trace),'ENOENT');
    const actual=await run('create',plan.id,plan.command,JSON.stringify(plan.args));
    assert.equal(await read(trace),'initialize\nsession/new\n');
    if(flag) {
      assert.ok(actual.error);
      assert.equal(actual.providers.find(p=>p.id===name).acpState,'broken');
    } else {
      assert.ok(!actual.error);
      assert.equal(actual.providers.find(p=>p.id===name).acpState,'verified');
    }
  }
  const saved=JSON.parse(await read(config));
  assert.ok(saved.adapters.devin);
  assert.equal(saved.adapters.hermes,undefined);
});
