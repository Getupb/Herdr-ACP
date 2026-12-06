import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {isAbsolute} from 'node:path';
import {focusOrOpenDefaultConsole} from './default-console.mjs';

const binary=process.env.HERDR_BIN_PATH??'herdr';
let context={};
try{context=JSON.parse(process.env.HERDR_PLUGIN_CONTEXT_JSON??'{}');}catch{}
const run=promisify(execFile);
const call=async(...args)=>{
  const {stdout}=await run(binary,args,{encoding:'utf8',shell:false,windowsHide:true,timeout:2500});
  const response=JSON.parse(stdout);
  if(response.error)throw Error(response.error.message??'Herdr API unavailable');
  return response.result;
};
const result=await focusOrOpenDefaultConsole(call,{
  workspace:context.workspace_id??process.env.HERDR_ACTIVE_WORKSPACE_ID,
  cwd:process.env.ACP_TEAM_CWD,
  initial:context.focused_pane_cwd??context.workspace_cwd,
  getSocketPath:()=>{
    const socket=process.env.HERDR_SOCKET_PATH;
    return socket&&isAbsolute(socket)?socket:null;
  },
});
if(result)console.log(JSON.stringify(result));
