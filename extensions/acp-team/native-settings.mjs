import {normalizeCommunication} from './communication-policy.mjs';
import {catalog,catalogSources,languageOf,preferredLead,readPreferences,updatePreferences} from './terminal-preferences.mjs';
import {identifier,safe} from './team.mjs';
import {manage} from './native-manager.mjs';
import {requestTabControls} from './tab-controls.mjs';

const [action='list',value,...extra]=process.argv.slice(2);
try{
  if(action==='tab-options'||action==='tab-option'){
    const [socketPath,generation,option,value]=extra;
    if(extra.length!==(action==='tab-options'?1:4))throw Error('Invalid ACP tab request');
    const result=await requestTabControls(process.argv[3],socketPath,action==='tab-options'
      ?{operation:'read'}
      :{operation:'set',generation,option,value});
    console.log(JSON.stringify(result));
  }else if(action==='language'){
    // The Herdr UI locale must remain editable even if an ACP catalog is broken.
    const language=languageOf(value);
    if(!language)throw Error('Invalid language');
    const prefs=await updatePreferences({language});
    console.log(JSON.stringify({language,adapter:prefs.adapter??null,adapters:[]}));
  }else if(action==='effort'){
    if(!['default','high'].includes(value)||extra.length)throw Error('Effort must be default or high');
    const prefs=await updatePreferences({effort:value});
    console.log(JSON.stringify({language:languageOf(prefs.language)??'zh-CN',adapter:prefs.adapter??null,adapters:[],effort:prefs.effort}));
  }else if(action==='comm-list'||action==='comm-save'){
    if(extra.length)throw Error('Invalid communication settings request');
    let prefs=await readPreferences();
    const {available,defined}=await catalogSources({prefs});
    const adapter=preferredLead(prefs);
    if(action==='comm-save'){
      let raw=value;
      if(raw===undefined){
        const chunks=[];
        let size=0;
        for await(const chunk of process.stdin){
          size+=chunk.length;
          if(size>1100000)throw Error('Communication draft is too large');
          chunks.push(chunk);
        }
        raw=Buffer.concat(chunks).toString('utf8');
      }
      if(typeof raw!=='string'||raw.length>350000)throw Error('Communication draft is too large');
      const communication=normalizeCommunication(JSON.parse(raw),{strict:true});
      prefs=await updatePreferences({communication});
    }
    const catalogIds=[...new Set([...available.keys(),...defined,adapter])].filter(id=>{
      try{identifier(id);return true;}catch{return false;}
    });
    const communication=normalizeCommunication(prefs.communication);
    const adapters=[...new Set([...catalogIds,...communication.blocked,...Object.keys(communication.agents),
      ...Object.keys(communication.fallbacks),...Object.values(communication.fallbacks).flat()])].sort();
    const {providers}=await manage('inventory');
    console.log(JSON.stringify({communication,adapter,adapters,providers:providers.filter(row=>
      row.cliState==='installed'&&row.loginState==='logged-in')}));
  }else if(action==='choices'){
    // Passive inventory only: never start a model or run a pending login test.
    const {providers,...snapshot}=await manage('inventory');
    console.log(JSON.stringify({...snapshot,providers:providers.filter(row=>
      row.cliState==='installed'&&row.loginState==='logged-in')}));
  }else if(action==='adapter'||action==='list'){
    let prefs=await readPreferences();
    const available=await catalog({prefs});
    if(action==='adapter'){
      const adapter=identifier(value);
      if(!available.has(adapter))throw Error('ACP launcher is unavailable');
      prefs=await updatePreferences({adapter});
    }
    const adapters=[...available.keys()].sort();
    console.log(JSON.stringify({
      language:languageOf(prefs.language)??'zh-CN',
      adapter:preferredLead(prefs),
      adapters,effort:prefs.effort==='high'?'high':'default'
    }));
  }else console.log(JSON.stringify(await manage(action,value,...extra)));
}catch(e){
  console.log(JSON.stringify({error:safe(e?.message??e).slice(0,500)}));
  process.exitCode=1;
}
