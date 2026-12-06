import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,mkdir,realpath,readFile,rm,symlink,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {OutputTurns} from './output-turns.mjs';
import {ACP} from './team.mjs';

test('turns list only existing workspace artifacts, isolated by console token',async t=>{
 const temp=await mkdtemp(join(tmpdir(),'herdr-output-test-'));
 t.after(()=>rm(temp,{recursive:true,force:true}));
 const workspace=join(temp,'workspace');await mkdir(workspace);
 const root=await realpath(workspace);
 const paths={outputsFile:join(temp,'pane.outputs.json'),token:'first'};
 const output=new OutputTurns(root,paths);
 const read=async()=>JSON.parse(await readFile(paths.outputsFile,'utf8'));
 await output.reset();
 await writeFile(join(root,'report one.md'),'output');
 await writeFile(join(root,'second.pdf'),'output');
 await writeFile(join(temp,'private.txt'),'outside');
 try{await symlink(temp,join(root,'escape'),process.platform==='win32'?'junction':'dir');}catch(e){if(e.code!=='EPERM')throw e;}
 output.begin();
 await output.finish('[a](missing.md) [b](../private.txt) [c](escape/private.txt) [d](https://example.invalid)');
 output.begin();
 await output.finish('[Report](report%20one.md)');
 output.begin();output.record('second.pdf');
 await output.finish(String.fromCharCode(96)+'report one.md'+String.fromCharCode(96));
 assert.deepEqual(await read(),{token:'first',root,turns:[
   {number:3,paths:['report one.md','second.pdf']},{number:2,paths:['report one.md']}
 ]});
 await new OutputTurns(root,{...paths,token:'second'}).reset();
 assert.deepEqual(await read(),{token:'second',root,turns:[]});
});

test('cloud downloads are grouped by operator turn without fetching links',async t=>{
 const root=await mkdtemp(join(tmpdir(),'herdr-cloud-outputs-'));
 t.after(()=>rm(root,{recursive:true,force:true}));
 const outputsFile=join(root,'pane.outputs.json');
 const output=new OutputTurns(root,{outputsFile,token:'test'});
 output.begin();
 output.recordText('[下载: Worker report](https://cloud.example.org/get?signature=private)');
 await output.finish('[Slides](https://cloud.example.org/slides.pdf) [Guide](https://cloud.example.org/help) [Bad](http://cloud.example.org/a.pdf) [Bad credentials](https://user@cloud.example.org/a.pdf) [Bad local](https://127.0.0.1/a.pdf) [Fake](sandbox:/mnt/data/result.pdf)');
 output.begin();await output.finish('ordinary chat');
 const index=JSON.parse(await readFile(outputsFile,'utf8'));
 assert.deepEqual(index.turns,[{number:1,paths:[],cloud:[
   {name:'Worker report',url:'https://cloud.example.org/get?signature=private'},
   {name:'Slides',url:'https://cloud.example.org/slides.pdf'}
 ]}]);
});

test('only completed ACP edits contribute tool-reported paths',()=>{
 const found=[];
 const client={writeTools:new Map(),onOutputPath:path=>found.push(path)};
 const update=x=>ACP.prototype.trackWrite.call(client,x);
 update({toolCallId:'read',kind:'read',status:'completed',locations:[{path:'read.md'}]});
 update({toolCallId:'a',kind:'edit',status:'pending',locations:[{path:'write.md'}]});
 update({toolCallId:'b',kind:'edit',status:'failed',locations:[{path:'fail.md'}]});
 assert.deepEqual(found,[]);
 update({toolCallId:'a',status:'completed'});
 assert.deepEqual(found,['write.md']);
});
