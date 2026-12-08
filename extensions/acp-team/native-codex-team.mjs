import {realpath} from 'node:fs/promises';
import {Coordinator} from './coordinator.mjs';
import {Team} from './team.mjs';
import {catalog,readPreferences,settingsFile} from './terminal-preferences.mjs';
import {createCommunicationStatus} from './communication-policy.mjs';
import {serveNativeOutputs} from './tab-controls.mjs';

export async function createNativeCodexTeam(cwd){
  const repo=await realpath(cwd);
  const prefs=await readPreferences(),status=createCommunicationStatus(settingsFile);
  const team=new Team({communication:prefs.communication,status});
  const output=await serveNativeOutputs(process.env,repo).catch(()=>null);
  if(output){
    team.onOutputPath=path=>output.outputs.record(path);
    team.onOutputText=text=>output.outputs.recordText(text);
  }
  let configs=await catalog({prefs});
  const coordinator=new Coordinator(team,{
    cwd:repo,catalog:()=>[...configs].map(([id,config])=>({id,name:id,config})),
  });
  const id='main-native';
  const adapterId='codex-acp';
  const client={active:false,dead:false,stop(){this.dead=true;}};
  team.members.set(id,{id,adapterId,parent:null,client,inbox:[],cursor:0});
  coordinator.lead={id,adapterId};
  let closed=false;
  return {
    instructions:()=>team.promptContext(id),
    async call(op,params){
      if(closed)throw Error('The native CLI session closed');
      if(!coordinator.round){
        const latest=await readPreferences();
        const candidates=op==='roster'||op==='dispatch'?await catalog({prefs:latest}):null;
        if(!coordinator.round){team.setCommunication(latest.communication);if(candidates)configs=candidates;}
      }
      if(op!=='dispatch'&&op!=='send'&&op!=='register_outputs')return team.gateway(id,op,params);
      return coordinator.withRound(async()=>{
        const outputs=output?.outputs;
        if(op==='register_outputs'){
          if(!outputs)throw Error('The current pane does not have an Outputs sidebar');
          const paths=params?.paths;
          if(!Array.isArray(paths)||paths.length<1||paths.length>32||
             paths.some(path=>typeof path!=='string'||!path.trim()||path.length>2048))throw Error('Provide 1 to 32 workspace-relative file paths');
          outputs.begin();
          for(const path of paths)outputs.record(path);
          const registered=await outputs.finish();
          return {paths:registered?.paths??[]};
        }
        client.active=true;
        if(op==='dispatch')outputs?.begin();
        try{return await team.gateway(id,op,params);}
        finally{
          if(op==='dispatch')await outputs?.finish().catch(()=>{});
          client.active=false;
        }
      });
    },
    close(){if(!closed){closed=true;team.end();void status?.close();void output?.close();}},
  };
}
