import {randomBytes} from 'node:crypto';
import {open,readFile,realpath,rename,stat,unlink} from 'node:fs/promises';
import {isAbsolute,relative,resolve,sep} from 'node:path';
import {fileURLToPath} from 'node:url';

function localPath(value){
 if(typeof value!=='string'||!value||value.length>2048||/[\x00-\x1f\x7f]/u.test(value))return null;
 if(/^file:/iu.test(value)){try{
   const url=new URL(value);
   if(url.hostname&&url.hostname!=='localhost')return null;
   const decoded=fileURLToPath(url);
   return /^file:/iu.test(decoded)?null:localPath(decoded);
 }catch{return null;}}
 if(/^[a-z][a-z0-9+.-]*:/iu.test(value)&&!/^[a-z]:[/\\]/iu.test(value))return null;
 if(/^[/\\]{2}/u.test(value)||value.replace(/^[a-z]:/iu,'').includes(':'))return null;
 return value;
}

const artifactExtensions=/\.(?:docx?|xlsx?|pptx?|pdf|zip|7z|tar|gz|csv|tsv|md|txt|json|html?|png|jpe?g|webp|svg|mp[34]|wav|od[tsp]|epub|ipynb|parquet)$/iu;
const displayText=/[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/u;

function cloudArtifact(name,href){
 if(!href.startsWith('https://')||href.length>2048||/[\s\\<>"\x60]/u.test(href))return null;
 try{
   const url=new URL(href);
   if(url.protocol!=='https:'||url.username||url.password||url.port||
      !/^[a-z0-9-]+(?:\.[a-z0-9-]+)+$/iu.test(url.hostname)||
      /^[\d.]+$/u.test(url.hostname)||url.hostname.endsWith('.localhost'))return null;
   const explicit=/^(?:download|下载)\s*[:：]\s*/iu;
   if(!explicit.test(name)&&!artifactExtensions.test(url.pathname))return null;
   const label=name.replace(explicit,'').trim();
   if(!label||label.length>180||displayText.test(label))return null;
   return {name:label,url:url.href};
 }catch{return null;}
}
export function mentionedCloudArtifacts(text){
 const source=typeof text==='string'?text.slice(0,100000):'';
 const artifacts=[];
 // Ignore inline images, code fences, and examples written as inline code.
 const prose=source.replace(/^\s{0,3}(\x60{3,}|~{3,})[^\r\n]*\r?\n[\s\S]*?^(?: {0,3})\1[ \t]*$|(?:\x60[^\x60\r\n]*\x60)/gmu,'');
 for(const match of prose.matchAll(/(?<!!)\[([^\]\r\n]+)\]\((?:<([^>\r\n]+)>|([^()\r\n]+))\)/gu)){
   const item=cloudArtifact(match[1],(match[2]??match[3]).trim());
   if(item)artifacts.push(item);
   if(artifacts.length>=32)break;
 }
 return artifacts;
}

export function mentionedPaths(text){
 const candidates=[];
 const source=typeof text==='string'?text.slice(0,100000):'';
 for(const match of source.matchAll(/\]\((?:<([^>\r\n]+)>|([^()\r\n]+))\)/gu)){
   let value=(match[1]??match[2]).trim();
   if(!/^file:/iu.test(value))try{value=decodeURIComponent(value);}catch{}
   candidates.push(value);
   if(candidates.length>=64)break;
 }
 for(const match of source.matchAll(/\x60([^\x60\r\n]+)\x60/gu)){
   if(/[/\\]/u.test(match[1])||/\.[\p{L}\p{N}]{1,14}$/u.test(match[1]))candidates.push(match[1]);
   if(candidates.length>=128)break;
 }
 return candidates;
}

async function verified(root,value){
 const file=localPath(value);
 if(!file)return null;
 const inside=p=>{
   const rel=relative(root,p);
   return rel&&rel!=='..'&&!rel.startsWith('..'+sep)&&!isAbsolute(rel)?rel:null;
 };
 const candidate=resolve(root,file);
 if(!inside(candidate))return null;
 try{
   const canonical=await realpath(candidate);
   const rel=inside(canonical);
   if(!rel||!(await stat(canonical)).isFile())return null;
   if(rel.split(sep).some(part=>['.git','.local-herdr-config'].includes(part.toLowerCase())||/^\.env(?:\.|$)/iu.test(part)))return null;
   return rel;
 }catch{return null;}
}

export class OutputTurns{
 constructor(root,{outputsFile,token}){
   this.root=root;this.file=outputsFile;this.token=token;
   this.number=0;this.turns=[];this.current=null;
 }
 async reset(){await this.publish();}
 async close(){
   const saved=JSON.parse(await readFile(this.file,'utf8'));
   if(saved.token===this.token)await unlink(this.file);
 }
 begin(){this.number++;this.current=new Set();this.cloud=new Map();}
 recordText(text){
   if(!this.current)return;
   mentionedPaths(text).forEach(path=>this.record(path));
   for(const item of mentionedCloudArtifacts(text)){
     if(this.cloud.size>=32)break;
     this.cloud.set(item.url,item);
   }
 }
 record(path){
   if(this.current?.size<128&&localPath(path))this.current.add(path);
 }
 async finish(text){
   if(!this.current)return;
   this.recordText(text);
   const staged=this.current;const cloud=[...this.cloud.values()];this.current=null;this.cloud=null;
   const found=new Set();
   for(const value of new Set([...mentionedPaths(text),...staged])){
     const path=await verified(this.root,value);
     if(path)found.add(path);
     if(found.size>=32)break;
   }
   if(!found.size&&!cloud.length)return;
   this.turns.unshift({number:this.number,paths:[...found],...(cloud.length?{cloud}: {})});
   this.turns.length=Math.min(this.turns.length,50);
   await this.publish();
   return this.turns[0];
 }
 async publish(){
   const json=()=>JSON.stringify({token:this.token,root:this.root,turns:this.turns});
   let bytes=json();
   while(Buffer.byteLength(bytes)>256*1024&&this.turns.length){this.turns.pop();bytes=json();}
   const temp=this.file+'.'+randomBytes(12).toString('hex')+'.tmp';
   try{
     const f=await open(temp,'wx',0o600);
     try{await f.writeFile(bytes,'utf8');}finally{await f.close();}
     await rename(temp,this.file);
   }finally{await unlink(temp).catch(()=>{});}
 }
}
