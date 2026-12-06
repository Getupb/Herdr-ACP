import {spawn} from 'node:child_process';
import {lines} from './team.mjs';
let service, n=0, managed=false;
const configOptions=[{id:'effort',name:'Thinking',category:'thought_level',type:'select',currentValue:'medium',options:[{value:'medium',name:'Medium'},{value:'high',name:'High'}]}];
configOptions.push({id:'model',name:'Model',category:'model',type:'select',currentValue:'fixture-latest',options:[{value:'fixture-latest',name:'Fixture Latest'},{value:'fixture-fast',name:'Fixture Fast'}]});
const pending=new Map();
function request(method,args){
 const id=++n;
 service.stdin.write(JSON.stringify({jsonrpc:'2.0',id,method,params:args})+'\n');
 return new Promise((res,rej)=>pending.set(id,{res,rej}));
}
const send=x=>process.stdout.write(JSON.stringify({jsonrpc:'2.0',...x})+'\n');
lines(process.stdin,async m=>{
 if(m.method==='initialize')return send({id:m.id,result:{protocolVersion:1,agentCapabilities:{},agentInfo:{name:'fixture',version:'1'}}});
 if(m.method==='session/new'){
   if(process.argv.includes('--no-mcp')){
     if(m.params.mcpServers.length)return send({id:m.id,error:{code:-32603,message:'MCP server startup failed'}});
     managed=true;
     return send({id:m.id,result:{sessionId:'fixture-session',configOptions}});
   }
   const {command,args,env}=m.params.mcpServers[0];
   managed=env.some(e=>e.name==='ACP_TEAM_MANAGED'&&e.value==='1');
   service=spawn(command,args,{env:{...process.env,...Object.fromEntries(env.map(e=>[e.name,e.value]))},stdio:['pipe','pipe','inherit'],windowsHide:true});
   lines(service.stdout,res=>{const p=pending.get(res.id);if(p){pending.delete(res.id);res.error?p.rej(Error(res.error.message)):p.res(res.result);}},e=>{throw e;});
   await request('initialize',{protocolVersion:'2024-11-05',capabilities:{},clientInfo:{name:'fixture',version:'1'}});
   const listed=await request('tools/list',{});
   if(listed.tools.length!==(managed?5:3))throw Error('Missing MCP tools');
   return send({id:m.id,result:{sessionId:'fixture-session',configOptions}});
 }
 if(m.method==='session/set_config_option'){
   configOptions.find(x=>x.id===m.params.configId).currentValue=m.params.value;
   return send({id:m.id,result:{configOptions}});
 }
 if(m.method==='session/prompt'){
   const prompt=m.params.prompt[0].text;
   if(managed){
     const call=async(name,args={})=>{const r=await request('tools/call',{name,arguments:args});if(r.isError)throw Error(r.content[0].text);return JSON.parse(r.content[0].text);};
     const part=prompt.split('\n').find(line=>line.startsWith('Operator input: ')||line.startsWith('Delegated input from '));
     const val=JSON.parse(part.slice(part.indexOf(': ')+2));
     let out={answer:val};
     const nonce=prompt.match(/"herdr":"([a-f0-9-]+)"/)?.[1];
     const batch=JSON.parse(prompt.split('\nLocal message batch: ').at(-1));
     if(val==='plain-relay')out={herdr:nonce,jobs:[{target:'worker-a',text:'plain-peer'}]};
     else if(val==='plain-peer')out={herdr:nonce,jobs:[{target:'worker-b',text:'plain-note'}]};
     else if(val==='plain-note')out={herdr:nonce,send:{to:'plain-lead',text:'unsolicited-note'}};
     else if(val==='cycle')out={herdr:nonce,jobs:[{target:'plain-lead',text:'should not launch'}]};
     else if(val==='respond-to-cycle')out={herdr:nonce,jobs:[{target:'worker-a',text:'cycle'}]};
     else if(val==='bad-target')out={herdr:nonce,jobs:[{target:'absent',text:'no'}]};
     else if(val==='partial')out={herdr:nonce,jobs:[{target:'worker-a',text:'good'},{target:'dead',text:'bad'},{target:'absent',text:'bad'}]};
     else if(val==='parallel')out=await call('team_dispatch',{jobs:[{target:'worker-a',text:'alpha'},{target:'worker-b',text:'beta'}]});
     else if(val==='flow'){
       const list=await call('team_roster');
       out=await call('team_dispatch',{jobs:[{target:'worker-a',text:'ask-peer'}]});
       if(!list.agents.some(x=>x.target==='worker-b'))throw Error('Roster missing worker-b');
     }else if(val==='ask-peer'){
       out=await call('team_dispatch',{jobs:[{target:'worker-b',text:'answer-b'}]});
       const peer=out.find(x=>x.ok)?.session;
       if(peer)await call('team_send',{to:peer,text:'peer note from worker a'});
     }else if(val==='check-peer')out=await call('team_dispatch',{jobs:[{target:'worker-b',text:'read-peer'}]});
     else if(val==='read-peer')out=await call('team_inbox');
     else if(val==='fallback'){
       const nonce=prompt.match(/"herdr":"([a-f0-9-]+)"/)[1];
       out={herdr:nonce,jobs:[{target:'worker-b',text:'fallback-answer'}]};
     }
     if(batch.some(m=>m.text==='unsolicited-note'))out={answer:out,delivered:batch};
     send({method:'session/update',params:{sessionId:m.params.sessionId,update:{sessionUpdate:'agent_message_chunk',content:{type:'text',text:JSON.stringify(out)}}}});
     return send({id:m.id,result:{stopReason:'end_turn'}});
   }
   const match=prompt.match(/Operator input: "(to(?:-forged)? [^ ]+ [^"\n]+|inbox|agents)"/);
   const val=match?.[1]??'inbox';
   let result;
   if(val.startsWith('to')){
     const [method,to,...words]=val.split(' ');
     result=await request('tools/call',{name:'team_send',arguments:{to,text:words.join(' '),...(method==='to-forged'?{from:'lead'}:{})}});
   }else result=await request('tools/call',{name:val==='agents'?'team_agents':'team_inbox',arguments:{}});
   send({method:'session/update',params:{sessionId:m.params.sessionId,update:{sessionUpdate:'agent_message_chunk',content:{type:'text',text:JSON.stringify(result)}}}});
   return send({id:m.id,result:{stopReason:'end_turn'}});
 }
},()=>process.exit(1));
process.stdin.on('end',()=>{service?.kill();process.exit(0);});
