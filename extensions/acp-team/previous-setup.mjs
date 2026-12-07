import {realpath,stat} from 'node:fs/promises';
import {isAbsolute,join} from 'node:path';

// Only the launcher/operator can opt in to an existing trusted checkout.
// Do not crawl adjacent repositories and never write into this directory.
export async function previousSetupRoot(env=process.env){
  const candidate=env.HERDR_ACP_PREVIOUS_ROOT;
  if(typeof candidate!=='string'||candidate.length>4096||/[\x00-\x1f\x7f]/.test(candidate)||!isAbsolute(candidate))return null;
  // Avoid touching UNC/device roots when the contract is a local checkout.
  if(process.platform==='win32'&&!/^[A-Za-z]:[\\/]/.test(candidate))return null;
  try{
    const resolved=await realpath(candidate);
    return (await stat(resolved)).isDirectory()?resolved:null;
  }catch{return null;}
}
export async function previousSetupConfig(){
  const root=await previousSetupRoot();
  return root?join(root,'.local-herdr-config'):null;
}
