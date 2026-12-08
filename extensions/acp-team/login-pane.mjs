import {spawn} from 'node:child_process';
import {isAbsolute} from 'node:path';
import {homedir} from 'node:os';
import {createInterface} from 'node:readline/promises';
import {manage,markManualSignIn} from './native-manager.mjs';
import {languageOf,readPreferences} from './terminal-preferences.mjs';
import {safe} from './team.mjs';

const prefs=await readPreferences().catch(()=>({}));
const chinese=(languageOf(prefs.language)??'zh-CN')==='zh-CN';
const provider=process.env.HERDR_ACP_LOGIN_PROVIDER;
const label=(en,zh)=>chinese?zh:en;
const action=process.env.HERDR_ACP_ACCOUNT_ACTION==='logout'?'logout':'login';
try{
  // Resolve a fixed vendor-cli recipe inside the PTY. No command or credential
  // is accepted from Settings, the PTY, or the provider-ID environment variable.
  if(!provider)throw Error(label('Choose a CLI in Settings › Connections first.','请先在“设置 → 连接”中选择 CLI。'));
  const {loginLaunch:plan}=await manage(action,provider);
  if(!plan||!isAbsolute(plan.command)||!Array.isArray(plan.args)||
     plan.args.some(arg=>typeof arg!=='string'||arg.includes('\0'))||
     !(action==='login'?plan.mode==='direct':['interactive','guided'].includes(plan.mode)))
    throw Error(label('No valid CLI account action was returned.','未找到有效的 CLI 账号入口。'));
  if(action==='logout'){
    console.log(plan.instruction);
    if(plan.mode==='guided' && process.stdin.isTTY){
      const guide=createInterface({input:process.stdin,output:process.stdout});
      try{
        await guide.question(label('Press Enter to open the CLI. ','按 Enter 打开 CLI。 '));
      }finally{
        guide.close();
      }
    }
  }
  const env={...process.env};
  delete env.HERDR_ACP_LOGIN_PROVIDER;
  delete env.HERDR_ACP_ACCOUNT_ACTION;
  if(action==='login')await markManualSignIn(provider).catch(()=>{});
  const code=await new Promise((resolve,reject)=>{
    const child=spawn(plan.command,plan.args,{stdio:'inherit',shell:false,cwd:homedir(),env});
    child.once('error',reject);
    child.once('exit',(code,signal)=>resolve(code??(signal?1:0)));
  });
  if(action==='login'&&code===0)await markManualSignIn(provider).catch(()=>{});
  if(code!==0)console.error(label('The CLI could not finish the account action.','CLI 未能完成账号操作。'));
  process.exitCode=code;
}catch(error){
  console.error(safe(error?.message??error));
  process.exitCode=1;
}
if(action==='logout'&&process.stdin.isTTY){
  const input=createInterface({input:process.stdin,output:process.stdout});
  try{
    await input.question(label(
      'Press Enter to finish, then reopen Settings › Connections to refresh sign-in status. ',
      '按 Enter 结束，再打开“设置 → 连接”刷新登录状态。 '
    ));
  }catch{
    // Closing/detaching the terminal must not print a second error.
  }finally{
    input.close();
  }
}
