import {realpath} from 'node:fs/promises';
import {Coordinator} from './coordinator.mjs';
import {Team} from './team.mjs';
import {catalog,readPreferences} from './terminal-preferences.mjs';

export async function createNativeCodexTeam(cwd){
  const team=new Team();
  const repo=await realpath(cwd);
  let configs=await catalog({prefs:await readPreferences()});
  const coordinator=new Coordinator(team,{
    cwd:repo,catalog:()=>[...configs].map(([id,config])=>({id,name:id,config})),
  });
  const id='main-native';
  const adapterId='codex-acp';
  const client={active:false,dead:false,stop(){this.dead=true;}};
  team.members.set(id,{id,parent:null,client,inbox:[],cursor:0});
  coordinator.lead={id,adapterId};
  let closed=false;
  return {
    async call(op,params){
      if(closed)throw Error('The native CLI session closed');
      if(op==='roster'&&!coordinator.round)configs=await catalog({prefs:await readPreferences()});
      if(op!=='dispatch')return team.gateway(id,op,params);
      return coordinator.withRound(async()=>{
        client.active=true;
        try{return await coordinator.dispatch(id,params?.jobs);}
        finally{client.active=false;}
      });
    },
    close(){closed=true;team.end();},
  };
}
