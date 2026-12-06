import {test} from 'node:test';
import assert from 'node:assert/strict';
import {fileURLToPath} from 'node:url';
import {ACP,Team,adapter,discover} from './team.mjs';
const cfg={command:process.execPath,args:[fileURLToPath(new URL('./fixture.mjs',import.meta.url))]};
const parse=r=>{const m=JSON.parse(r.text);return [m.isError??false,JSON.parse(m.isError?'null':m.content[0].text)??m.content[0].text];};
test('discovers without launch and validates executable configuration',async()=>{
 assert.equal(typeof await discover(),'object');
 await assert.rejects(adapter({command:'sh -c',args:[]}),/absolute/);
 assert.equal((await adapter(cfg)).args[0],cfg.args[0]);
 const a=new ACP(cfg,process.cwd());
 try{assert.equal((await a.initialize()).protocolVersion,1);}finally{a.stop();}
});
test('ACP session lifecycle, hierarchy, token-bound MCP identity and peer revocation',async(t)=>{
 const team=new Team();t.after(()=>team.end());
 await team.add('lead',cfg,process.cwd());
 await team.add('worker',cfg,process.cwd(),'lead');
 await team.add('peer',cfg,process.cwd());
 assert.equal(team.server.address().address,'127.0.0.1');
 assert.deepEqual(parse(await team.run('lead','agents')),[false,[{id:'worker',relation:'worker'}]]);
 assert.equal(parse(await team.run('worker','to lead status ready'))[0],false);
 assert.equal(team.inbox('lead')[0].from,'worker');
 assert.equal(parse(await team.run('peer','to-forged worker pretend'))[0],true);
 team.link('worker','peer');
 assert.equal(parse(await team.run('peer','to worker review ready'))[0],false);
 assert.equal(parse(await team.run('worker','inbox'))[1][0].from,'peer');
 team.unlink('worker','peer');
 assert.equal(parse(await team.run('peer','to worker after revoke'))[0],true);
 assert.throws(()=>team.setLead('lead','worker'),/cycle/);
 team.setLead('peer','worker');
 assert.equal(team.relation('peer','worker'),'lead');
 team.setLead('peer',null);
 assert.equal(team.relation('peer','worker'),null);
 team.close('lead');
 assert.equal(team.require('worker').parent,null);
 assert.equal(team.allowed('worker').length,0);
});
