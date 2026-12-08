import {readFile,mkdir,writeFile,rename,rm} from 'node:fs/promises';
import {randomUUID} from 'node:crypto';
import {dirname,join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {adapter,discover,identifier} from './team.mjs';
import {resolveCli} from './local-clis.mjs';
import {previousSetupConfig} from './previous-setup.mjs';

export const root=fileURLToPath(new URL('../../',import.meta.url));
export const local=join(root,'.local-herdr-config');
export const settingsFile=process.env.HERDR_ACP_TERMINAL_SETTINGS??join(local,'terminal-settings.json');
export async function readObject(path,{optional=true}={}){
 try{
   const data=JSON.parse(await readFile(path,'utf8'));
   if(!data||Array.isArray(data)||typeof data!=='object')throw Error('Expected a settings object');
   return data;
 }catch(e){if(optional&&e.code==='ENOENT')return {};throw e;}
}
export async function previousPreferences(){
 const base=await previousSetupConfig();
 if(!base)return {};
 try{return await readObject(join(base,'terminal-settings.json'));}catch{return {};}
}
// Previous installations supply discovery and historical evidence only.
export async function readPreferences(){return readObject(settingsFile);}
export async function updatePreferences(update){
 const current=await readObject(settingsFile);
 const next={...current,...(typeof update==='function'?update(current):update)};
 await mkdir(dirname(settingsFile),{recursive:true});
 const temp=settingsFile+'.'+randomUUID()+'.tmp';
 try{await writeFile(temp,JSON.stringify(next,null,2)+'\n',{flag:'wx',mode:0o600});await rename(temp,settingsFile);}
 finally{await rm(temp,{force:true}).catch(()=>{});}
 return next;
}
export function languageOf(value){
 const key=String(value??'').trim().toLowerCase();
 if(['zh-cn','zh','简体中文','中文'].includes(key))return 'zh-CN';
 if(['en','en-us','english','英文'].includes(key))return 'en';
 return null;
}
export function preferredLead(prefs){
 try{return identifier(prefs.adapter);}catch{return null;}
}
export async function resolveSpec(spec){
 if(typeof spec?.command!=='string'||!spec.command.trim()||/[\x00-\x1f]/.test(spec.command)||!Array.isArray(spec.args))throw Error('Invalid ACP command or arguments');
 const c=await resolveCli(spec.command.trim().replace(/^"([^"]+)"$/,'$1'));
 if(!c)throw Error('ACP launch executable or npm entry not found');
 return adapter({command:c.command,args:[...c.prefix,...spec.args]});
}
export async function catalogSources({prefs={},explicit=null,warn=()=>{}}={}){
 const all=new Map(explicit?[]:Object.entries(await discover()));
 const defined=new Set();
 const file=explicit??join(process.env.HERDR_PLUGIN_CONFIG_DIR??join(local,'herdr','plugins','config','local.acp-team'),'adapters.json');
 async function combine(records,resolve){
   for(const [key,spec] of Object.entries(records)){
     // Settings also lists saved entries whose executable no longer resolves.
     defined.add(key);
     try{all.set(identifier(key),await resolve(spec));}catch(e){warn(key,e);}
   }
 }
 if(!explicit){
   const old=await previousSetupConfig();
   if(old){
     for(const dir of ['herdr-dev','herdr']){
       try{
         const plugin=join(old,dir,'plugins','config','local.acp-team','adapters.json');
         await combine(await readObject(plugin),adapter);
       }catch(e){warn('previous ACP plugin settings',e);}
     }
     try{await combine(await readObject(join(old,'dashboard-adapters.json')),resolveSpec);}
     catch(e){warn('previous ACP dashboard settings',e);}
     await combine((await previousPreferences()).adapters??{},resolveSpec);
   }
 }
 await combine(await readObject(file,{optional:!explicit}),adapter);
 if(!explicit)try{
   await combine(await readObject(join(local,'dashboard-adapters.json')),resolveSpec);
 }catch(e){warn('existing ACP settings',e);}
 await combine(prefs.adapters??{},resolveSpec);
 return {available:all,defined};
}
export async function catalog(options){
 return (await catalogSources(options)).available;
}
