import {createServer,connect} from 'node:net';
import {createHash,randomBytes} from 'node:crypto';
import {mkdir,open,readFile,rename,unlink} from 'node:fs/promises';
import {join} from 'node:path';
import {local} from './terminal-preferences.mjs';
import {lines,safe} from './team.mjs';
import {OutputTurns} from './output-turns.mjs';

const maxFrame=512*1024;
// Match Herdr's public base-32 alphabet, not decimal counters.
export const validWorkspace=s=>typeof s==='string'&&/^w[0-9ABCDEFGHJKMNPQRSTVWXYZ]{1,16}$/.test(s);
const validChild=(s,pattern)=>typeof s==='string'&&pattern.test(s)&&validWorkspace(s.split(':')[0]);
export const validPane=s=>validChild(s,/^[^:]+:p[0-9ABCDEFGHJKMNPQRSTVWXYZ]{1,16}$/);
export const validTab=s=>validChild(s,/^[^:]+:t[0-9ABCDEFGHJKMNPQRSTVWXYZ]{1,16}$/);
const descriptor=(socketPath,paneId)=>{
 if(typeof socketPath!=='string'||!socketPath||socketPath.length>4096||!validPane(paneId))throw Error('Invalid ACP tab address');
 const socket=process.platform==='win32'?socketPath.replace(/\//g,'\\').toLowerCase():socketPath;
 const key=createHash('sha256').update(socket+'\0'+paneId).digest('hex');
 return join(local,'tab-controls',key+'.json');
};
const sanitize=s=>safe(s).replace(/[\r\n\t]/g,' ').slice(0,140);
const validValue=s=>typeof s==='string'&&s.length>=1&&s.length<=256&&!/[\x00-\x1f\x7f]/.test(s);

export function modelEffortOptions(client){
 const options=[];
 for(const raw of client.configOptions??[]){
   if(options.length>=8||raw?.type!=='select'||!['model','thought_level','model_config'].includes(raw.category)||!validValue(raw.id))continue;
   const choices=(Array.isArray(raw.options)?raw.options:[])
     .flatMap(x=>Array.isArray(x?.options)?x.options:[x])
     .filter(x=>validValue(x?.value)).slice(0,180).map(x=>({value:x.value,name:sanitize(x.name)||sanitize(x.value)}));
   if(choices.length)options.push({id:raw.id,name:sanitize(raw.name)||sanitize(raw.id),category:raw.category,current:validValue(raw.currentValue)?raw.currentValue:null,choices});
 }
 if(!options.some(x=>x.id==='model'||x.category==='model')&&Array.isArray(client.models?.availableModels)){
   const choices=client.models.availableModels.filter(x=>validValue(x?.modelId)).slice(0,180)
     .map(x=>({value:x.modelId,name:sanitize(x.name)||sanitize(x.modelId)}));
   if(choices.length)options.push({id:'model',name:'Model',category:'model',current:validValue(client.models.currentModelId)?client.models.currentModelId:null,choices});
 }
 return options.sort((a,b)=>Number(b.category==='thought_level')-Number(a.category==='thought_level'));
}

export async function serveTabControls(env,handler){
 if(env.HERDR_PLUGIN_ID!=='local.acp-team'||env.HERDR_PLUGIN_ENTRYPOINT_ID!=='console'||!env.HERDR_SOCKET_PATH||!validPane(env.HERDR_PANE_ID))return null;
 const file=descriptor(env.HERDR_SOCKET_PATH,env.HERDR_PANE_ID),token=randomBytes(32).toString('hex');
 const sockets=new Set();
 const server=createServer(socket=>{
   if(sockets.size>=4){socket.destroy();return;}
   sockets.add(socket);
   socket.setTimeout(70000,()=>socket.destroy());
   socket.on('close',()=>sockets.delete(socket));
   socket.on('error',()=>{});
   let handled=false;
   lines(socket,async request=>{
     if(handled)return;
     handled=true;
     try{
       if(request?.token!==token)throw Error('Not authorized');
       if(request.operation==='ping'){
         socket.end(JSON.stringify({result:{protocol:1}})+'\n');
         return;
       }
       if(request.operation!=='read'&&request.operation!=='set')throw Error('Unknown operation');
       if(request.operation==='set'&&(!validValue(request.option)||!validValue(request.value)||!/^[a-f0-9-]{36}$/.test(request.generation??'')))
         throw Error('Invalid option choice');
       const result=await handler(request);
       socket.end(JSON.stringify({result})+'\n');
     }catch(error){socket.end(JSON.stringify({error:sanitize(error?.message??error)})+'\n');}
   },()=>socket.destroy(),8192);
 });
 await new Promise((ok,fail)=>{
   server.once('error',fail);
   server.listen(0,'127.0.0.1',()=>{server.removeListener('error',fail);ok();});
 });
 server.unref();
 const pending=file+'.'+token.slice(0,16)+'.tmp';
 try{
   await mkdir(join(local,'tab-controls'),{recursive:true,mode:0o700});
   const f=await open(pending,'wx',0o600);
   try{await f.writeFile(JSON.stringify({token,port:server.address().port}),'utf8');}finally{await f.close();}
   await rename(pending,file);
 }catch(e){
   server.close();
   await unlink(pending).catch(()=>{});
   throw e;
 }
 return {
   outputsFile:file.replace(/\.json$/,'.outputs.json'),token,
   close(){
     for(const s of sockets)s.destroy();
     server.close();
     // Another console may already have attached a newer token in this pane.
     return readFile(file,'utf8').then(bytes=>{
       if(JSON.parse(bytes).token===token)return unlink(file);
     }).catch(()=>{});
   }
 };
}

// Rust reads this token-bound descriptor and manifest from the focused terminal.
// No model options server is needed for native CLIs.
export async function serveNativeOutputs(env, root){
 if(!env.HERDR_SOCKET_PATH||!validPane(env.HERDR_PANE_ID))return null;
 const file=descriptor(env.HERDR_SOCKET_PATH,env.HERDR_PANE_ID),token=randomBytes(32).toString('hex');
 const outputs=new OutputTurns(root,{outputsFile:file.replace(/\.json$/,'.outputs.json'),token});
 const pending=file+'.'+token.slice(0,16)+'.tmp';
 await mkdir(join(local,'tab-controls'),{recursive:true,mode:0o700});
 try{
   await outputs.reset();
   const handle=await open(pending,'wx',0o600);
   try{await handle.writeFile(JSON.stringify({token}),'utf8');}finally{await handle.close();}
   await rename(pending,file);
 }catch(error){
   await outputs.close().catch(()=>{});
   throw error;
 }finally{await unlink(pending).catch(()=>{});}
 return {
   outputs,
   async close(){
     await outputs.close().catch(()=>{});
     await readFile(file,'utf8').then(bytes=>{if(JSON.parse(bytes).token===token)return unlink(file);}).catch(()=>{});
   },
 };
}

export async function requestTabControls(paneId,socketPath,request,{timeout=65000}={}){
 const file=descriptor(socketPath,paneId);
 let address;
 try{address=JSON.parse(await readFile(file,'utf8'));}catch{throw Error('The current ACP tab is still starting or has ended.');}
 if(!Number.isInteger(address?.port)||address.port<1||address.port>65535||!/^[a-f0-9]{64}$/.test(address?.token??''))throw Error('Invalid ACP tab connection');
 return new Promise((resolve,reject)=>{
   const s=connect(address.port,'127.0.0.1');
   let done=false;
   const finish=(error,result)=>{
     if(done)return;
     done=true;s.destroy();
     if(error)reject(error);else resolve(result);
   };
   s.setTimeout(timeout,()=>finish(Error('This ACP tab did not respond in time.')));
   s.on('error',()=>finish(Error('The current ACP tab is no longer available.')));
   s.on('end',()=>finish(Error('The ACP tab connection closed.')));
   s.on('connect',()=>s.write(JSON.stringify({token:address.token,...request})+'\n'));
   lines(s,reply=>reply?.error?finish(Error(reply.error)):finish(null,reply?.result),finish,maxFrame);
 });
}

/** true: exact console answers; false: no bridge published; null: inconclusive. */
export async function probeTabControls(paneId,socketPath){
 let file;
 try{file=descriptor(socketPath,paneId);}catch{return null;}
 try{await readFile(file,'utf8');}
 catch(error){return error.code==='ENOENT'?false:null;}
 try{
   const reply=await requestTabControls(paneId,socketPath,{operation:'ping'},{timeout:600});
   return reply?.protocol===1?true:null;
 }catch{return null;}
}
