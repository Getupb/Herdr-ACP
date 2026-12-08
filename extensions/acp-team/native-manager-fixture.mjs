import {createInterface} from 'node:readline';
import {appendFileSync} from 'node:fs';
const rl=createInterface({input:process.stdin});
const send=v=>process.stdout.write(JSON.stringify({jsonrpc:'2.0',...v})+'\n');
for await(const line of rl){
  const req=JSON.parse(line);
  const trace=process.argv.find(arg=>arg.startsWith('--trace='))?.slice(8);
  if(trace)appendFileSync(trace,req.method+'\n');
  switch(req.method){
    case 'initialize':
      send({id:req.id,result:{protocolVersion:1,agentInfo:{name:'manager-test'}}});break;
    case 'session/new':
      if(process.argv.includes('--needs-login')){
        send({id:req.id,error:{code:-32000,message:'Please log in before starting a session'}});break;
      }
      send({id:req.id,result:{sessionId:'manager-test'}});break;
    case 'session/prompt':{
      // Verify the assistant sees only status, never the local adapter's path.
      const request=req.params.prompt[0].text;
      if(request.startsWith('Reply with exactly hello-')){
        const text=request.match(/hello-[a-f0-9]{12}/)?.[0];
        if(process.argv.includes('--active-login-tool'))
          send({method:'session/update',params:{sessionId:'manager-test',update:{sessionUpdate:'tool_call',title:'should not be counted'}}});
        send({method:'session/update',params:{sessionId:'manager-test',update:{sessionUpdate:'agent_message_chunk',content:{type:'text',text}}}});
        send({id:req.id,result:{stopReason:'end_turn'}});
        break;
      }
      const input=process.argv.includes('--echo')?{allowedRecommendations:['response']}:JSON.parse(request.split('\n').at(-1));
      const attack=process.argv.includes('--unsafe-proposal');
      const result=attack?{action:'powershell -NoProfile -Command bad'}:{action:process.argv.includes('--no-evidence')?'unavailable':input.allowedRecommendations[0],command:'do-not-use'};
      send({method:'session/update',params:{sessionId:'manager-test',update:{sessionUpdate:'agent_message_chunk',content:{type:'text',text:JSON.stringify(result)}}}});
      send({id:req.id,result:{stopReason:'end_turn'}});break;
    }
  }
}
