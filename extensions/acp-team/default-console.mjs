import {realpath,stat} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import {probeTabControls,validPane,validTab,validWorkspace} from './tab-controls.mjs';

export const DEFAULT_PANE_TITLE='Agent CLI Terminal';
const PLUGIN_ID='local.acp-team';
const ENTRYPOINT='console';
const TAB_NAME='main';
const pluginDir=fileURLToPath(new URL('.',import.meta.url));
const projectDir=fileURLToPath(new URL('../../',import.meta.url));

async function existingFolder(path) {
  if(typeof path!=='string'||!path.trim())return null;
  try{const folder=await realpath(path);return (await stat(folder)).isDirectory()?folder:null;}catch{return null;}
}

const pathsMatch=(a,b)=>process.platform==='win32'?a.toLowerCase()===b.toLowerCase():a===b;

export async function defaultConsoleCwd({cwd,initial,panes=[],workspace,worktreeCwd,fallback=projectDir}={}) {
  const explicit=await existingFolder(cwd);
  if(explicit)return explicit;
  const plugin=await existingFolder(pluginDir);
  async function usable(value) {
    const folder=await existingFolder(value);
    return folder&&(!plugin||!pathsMatch(folder,plugin))?folder:null;
  }
  const currentTab=panes.find(pane=>pane.focused&&(!workspace||pane.workspace_id===workspace));
  const localWorkspace=workspace??currentTab?.workspace_id;
  const alternatives=localWorkspace?panes.filter(pane=>pane.workspace_id===localWorkspace&&pane!==currentTab)
    .slice().reverse().flatMap(pane=>[pane.foreground_cwd,pane.cwd]):[];
  for(const candidate of [currentTab?.foreground_cwd,currentTab?.cwd,worktreeCwd,...alternatives,initial]){
    const folder=await usable(candidate);
    if(folder)return folder;
  }
  return await existingFolder(fallback)??projectDir;
}

/** A focus response marker proves the pane is really the shared ACP console, not a similarly named shell. */
function isConsole(result) {
  return result?.plugin_pane?.plugin_id===PLUGIN_ID&&result?.plugin_pane?.entrypoint===ENTRYPOINT;
}

export async function focusOrOpenDefaultConsole(call,{
  signal,workspace,cwd,initial,settings=process.env.HERDR_ACP_TERMINAL_SETTINGS,
  previousRoot=process.env.HERDR_ACP_PREVIOUS_ROOT,getSocketPath,probe=probeTabControls,
}={}) {
  const filter=validWorkspace(workspace)?['--workspace',workspace]:[];
  const [listed,tabs]=await Promise.all([call('pane','list',...filter),call('tab','list',...filter)]);
  if(signal?.aborted)return null;
  if(!Array.isArray(listed?.panes)||!Array.isArray(tabs?.tabs))throw Error('Invalid Herdr session view');
  const knownTabs=new Map(tabs.tabs.map(tab=>[tab.tab_id,tab]));
  const candidates=listed.panes.filter(pane=>pane.label===DEFAULT_PANE_TITLE&&validPane(pane.pane_id)&&validTab(pane.tab_id))
    .sort((a,b)=>Number(knownTabs.get(b.tab_id)?.label===TAB_NAME)-Number(knownTabs.get(a.tab_id)?.label===TAB_NAME)||Number(b.focused)-Number(a.focused));
  for(const pane of candidates){
    if(signal?.aborted)return null;
    const result=await call('plugin','pane','focus',pane.pane_id).catch(()=>null);
    if(!isConsole(result))continue;
    // Only a positively identified older shared console can trigger an upgrade.
    // A named main remains reusable even while its model bridge is still loading.
    if(knownTabs.get(pane.tab_id)?.label!==TAB_NAME&&getSocketPath){
      const socket=await Promise.resolve().then(getSocketPath).catch(()=>null);
      const supported=socket?await probe(pane.pane_id,socket).catch(()=>null):null;
      if(supported===false)continue;
    }
    // Never close/rename a legacy or custom user tab to perform the upgrade.
    await call('tab','focus',pane.tab_id).catch(()=>{});
    return result;
  }
  if(signal?.aborted)return null;
  const focusedWorkspace=workspace??listed.panes.find(pane=>pane.focused)?.workspace_id;
  const workspaces=await call('workspace','list').catch(()=>null);
  const worktreeCwd=workspaces?.workspaces?.find(row=>row.workspace_id===focusedWorkspace)?.worktree?.checkout_path;
  const wanted=await defaultConsoleCwd({cwd,initial,panes:listed.panes,workspace:focusedWorkspace,worktreeCwd});
  if(signal?.aborted)return null;
  const result=await call(
    'plugin','pane','open','--plugin',PLUGIN_ID,'--entrypoint',ENTRYPOINT,
    '--placement','tab','--focus',...filter,'--cwd',wanted,
    ...(settings?['--env','HERDR_ACP_TERMINAL_SETTINGS='+settings]:[]),
    ...(previousRoot?['--env','HERDR_ACP_PREVIOUS_ROOT='+previousRoot]:[]),
  );
  if(!isConsole(result)||!validTab(result.plugin_pane.pane?.tab_id))return result;
  const opened=result.plugin_pane.pane.tab_id;
  // Only the freshly created shared tab may receive a persistent title from this launcher.
  await call('tab','rename',opened,TAB_NAME).catch(()=>{});
  await call('tab','focus',opened).catch(()=>{});
  return result;
}
