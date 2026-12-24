// Local verification after building the WASM example and native tool.
import fs from 'node:fs';
import {join,resolve,relative,dirname} from 'node:path';
import {createHash} from 'node:crypto';
import {execFileSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';

const [id]=process.argv.slice(2);
if(!/^[a-z0-9][a-z0-9-]{0,47}$/.test(id??''))throw Error('Supply a new local verification name');
function directory(name){
 const value=process.env[name];
 if(!value)throw Error('Set '+name+' to an existing local directory');
 return resolve(value);
}
const worker=resolve(dirname(fileURLToPath(import.meta.url)),'../../../../..');
const target=directory('CARGO_TARGET_DIR');
const store=directory('UZOR_BIN_ROOT');
const home=directory('UZOR_ROOM_ROOT');
const assets=join(home,'inputs10');
const out=join(home,'local',id);
const run=join(store,'run',id);
function local(path){
 const real=fs.realpathSync.native(path);
 if(!/^C:[\\/]/i.test(real)||relative(resolve(path),real))throw Error('Unexpected worker path '+real);
 return real
}
const source=dirname(local(fileURLToPath(import.meta.url)));
if(relative(local(worker),source).startsWith('..'))throw Error('Use the simulation worktree');
for(const folder of [target,store,home,assets])local(folder);
if(fs.existsSync(out)||fs.existsSync(run))throw Error('Choose a new verification name');
const free=fs.statfsSync(home);
if(free.bavail*free.bsize<1024**3)throw Error('Less than 1 GiB free on the working volume');
const digest=bytes=>createHash('sha256').update(bytes).digest('hex');
const hash=file=>digest(fs.readFileSync(local(file)));
const input=local(join(target,'wasm32-unknown-unknown/debug/examples/room_core.wasm'));
const tool=local(join(target,'debug/examples/uzor-relay.exe'));
const exports=WebAssembly.Module.exports(new WebAssembly.Module(fs.readFileSync(input)));
for(const name of ['room_arena_extras','room_step','room_battle','sw_layer']){
 if(!exports.some(e=>e.name===name&&e.kind==='function'))throw Error('Missing room export '+name);
}
function directory(path){
 fs.mkdirSync(path,{recursive:true});
 return local(path)
}
function materialize(src,name){
 const sha=hash(src);
 const object=join(directory(join(store,'objects',sha)),name);
 if(!fs.existsSync(object))fs.copyFileSync(src,object,fs.constants.COPYFILE_EXCL);
 if(hash(object)!==sha)throw Error('Worker object mismatch');
 const dest=join(run,name);
 fs.copyFileSync(object,dest,fs.constants.COPYFILE_EXCL);
 if(hash(dest)!==sha)throw Error('Worker copy mismatch');
 return {file:dest,sha}
}
directory(run);
const module=materialize(input,'room_core.wasm');
const relay=materialize(tool,'uzor-relay.exe');
const entry=join(directory(out),'Index.html');
execFileSync(relay.file,['--room',assets,entry,'--wasm',module.file],{
 cwd:run,windowsHide:true,stdio:['ignore','pipe','pipe']
});
const html=fs.readFileSync(entry,'utf8');
const template=fs.readFileSync(join(source,'Index.html'),'utf8');
for(const part of [...template.split(/__[A-Z_]+__/),
    ...['combat.js','combat.css'].map(name=>fs.readFileSync(join(source,name),'utf8'))]){
 if(part&&!html.includes(part))throw Error('Stale Relay template. Rebuild uzor-relay in the simulation worker.');
}
const inline=/const ROOM='([a-zA-Z0-9+/=]+)'/.exec(html);
if(!inline||digest(Buffer.from(inline[1],'base64'))!==module.sha||
   hash(join(out,'room_core.wasm'))!==module.sha)throw Error('Room module mismatch');
const report={entry,worker,target,module,relay,html:hash(entry)};
fs.writeFileSync(join(run,'verification.json'),JSON.stringify(report,null,2),{flag:'wx'});
console.log(JSON.stringify(report));
