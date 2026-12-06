import {catalog,languageOf,legacyLead,preferredLead,readPreferences,updatePreferences} from './terminal-preferences.mjs';
import {identifier,safe} from './team.mjs';
import {manage} from './native-manager.mjs';
import {requestTabControls} from './tab-controls.mjs';
import {localProviders} from './local-clis.mjs';
const names=new Map(localProviders.map(({id,name})=>[id,name]));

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
  }else if(action==='adapter'||action==='list'||action==='choices'){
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
      adapter:preferredLead(prefs,available,await legacyLead()),
      adapters,effort:prefs.effort==='high'?'high':'default',
      ...(action==='choices'?{providers:adapters.map(id=>({id,name:names.get(id)??id}))}:{})
    }));
  }else console.log(JSON.stringify(await manage(action,value,...extra)));
}catch(e){
  console.log(JSON.stringify({error:safe(e?.message??e).slice(0,500)}));
  process.exitCode=1;
}
