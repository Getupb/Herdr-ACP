import {spawn} from 'node:child_process';
import {isAbsolute} from 'node:path';
import {homedir} from 'node:os';
import {createInterface} from 'node:readline/promises';
import {manage} from './native-manager.mjs';
import {languageOf,readPreferences} from './terminal-preferences.mjs';
import {safe} from './team.mjs';

const prefs=await readPreferences().catch(()=>({}));
const chinese=(languageOf(prefs.language)??'zh-CN')==='zh-CN';
const provider=process.env.HERDR_ACP_LOGIN_PROVIDER;
const label=(en,zh)=>chinese?zh:en;
try{
  // Resolve a fixed vendor-cli recipe inside the PTY. No command or credential
  // is accepted from Settings, the PTY, or the provider-ID environment variable.
  if(!provider)throw Error(label('Choose a CLI in Settings › Connections first.','请先在“设置 → 连接”中选择 CLI。'));
  const action=process.env.HERDR_ACP_ACCOUNT_ACTION==='logout'?'logout':'login';
  const {loginLaunch:plan}=await manage(action,provider);
  if(!plan||!isAbsolute(plan.command)||!Array.isArray(plan.args)||
     plan.args.some(arg=>typeof arg!=='string'||arg.includes('\0'))||
     !['interactive','guided'].includes(plan.mode))throw Error(label('No valid sign-in action was returned.','未找到有效的登录入口。'));
  console.log(plan.instruction);
  if(plan.mode==='guided' && process.stdin.isTTY){
    const guide=createInterface({input:process.stdin,output:process.stdout});
    try{
      await guide.question(label('Press Enter to open the CLI. ','按 Enter 打开 CLI。 '));
    }finally{
      guide.close();
    }
  }
  const env={...process.env};
  delete env.HERDR_ACP_LOGIN_PROVIDER;
  delete env.HERDR_ACP_ACCOUNT_ACTION;
  const code=await new Promise((resolve,reject)=>{
    const child=spawn(plan.command,plan.args,{stdio:'inherit',shell:false,cwd:homedir(),env});
    child.once('error',reject);
    child.once('exit',(code,signal)=>resolve(code??(signal?1:0)));
  });
  if(code!==0)console.error(label('The CLI could not finish the account action.','CLI 未能完成账号操作。'));
  process.exitCode=code;
}catch(error){
  console.error(safe(error?.message??error));
  process.exitCode=1;
}
if(process.stdin.isTTY){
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
