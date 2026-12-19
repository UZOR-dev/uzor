// Uzor Dev drives only the in-page synthetic input adapter. The private
// browser pipe is used for observations, viewport emulation and frames.
// No global hooks, desktop cursor movement, public socket or arbitrary eval.
import {spawn} from 'node:child_process';
import fs from 'node:fs';
import {resolve,join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {createInterface} from 'node:readline';
import {setTimeout as delay} from 'node:timers/promises';

const [binary,page='Index.html',base='proof',script,mode='auto']=process.argv.slice(2);
const flags={auto:[],cpu:['--disable-gpu','--disable-webgl'],webgl1:['--disable-webgl2'],webgl2:[]};
if(!Object.hasOwn(flags,mode))throw Error('Use auto, cpu, webgl1 or webgl2');
if(!binary)throw Error('node game-live.mjs <chromium-executable> [Index.html] [output-directory] [script.jsonl|-] [auto|cpu|webgl1|webgl2]');
const directory=resolve(base);
fs.mkdirSync(directory,{recursive:true});
const profile=fs.mkdtempSync(join(directory,'session-'));
const chrome=spawn(binary,['--headless','--mute-audio','--no-default-browser-check','--no-first-run',
 '--disable-background-networking',...flags[mode],
 '--user-data-dir='+profile,'--remote-debugging-pipe','about:blank'],
 {windowsHide:true,stdio:['ignore','ignore','pipe','pipe','pipe']});
chrome.stderr.resume();
let seq=0,sessionId='',buffer='';
const pending=new Map();
chrome.stdio[4].setEncoding('utf8');
chrome.stdio[4].on('data',data=>{
 buffer+=data;
 for(let index;(index=buffer.indexOf('\0'))>=0;){
   const msg=JSON.parse(buffer.slice(0,index));buffer=buffer.slice(index+1);
   const p=pending.get(msg.id);
   if(p){
     clearTimeout(p.timer);pending.delete(msg.id);
     if(msg.error)p.reject(Error(msg.error.message));else p.resolve(msg.result);
   }
 }
});
const rpc=(method,params={},session=sessionId)=>new Promise((resolve,reject)=>{
 const id=++seq,timer=setTimeout(()=>{pending.delete(id);reject(Error(method+' timeout'))},45000);
 pending.set(id,{resolve,reject,timer});
 chrome.stdio[3].write(JSON.stringify({id,method,params,...(session?{sessionId:session}:{})})+'\0');
});
chrome.on('exit',()=>{for(const p of pending.values()){clearTimeout(p.timer);p.reject(Error('browser closed'))}pending.clear()});
async function observe(expression){
 const reply=await rpc('Runtime.evaluate',{expression,returnByValue:true});
 if(reply.exceptionDetails)throw Error(reply.exceptionDetails.exception?.description||'page error');
 return reply.result.value;
}
const point=m=>{
 if(![m.x,m.y].every(n=>Number.isFinite(n)&&n>=0&&n<=4096))throw Error('invalid viewport coordinate');
 return {x:m.x,y:m.y};
};
const nap=n=>delay(Math.max(0,Math.min(15000,n|0)));
let pos={x:640,y:360},mods=0;
const inject=m=>observe("uzorDev.input("+JSON.stringify({...m,modifiers:mods})+")");
const symbols={ControlLeft:[17,'Control'],ShiftLeft:[16,'Shift'],Space:[32,' '],Escape:[27,'Escape'],
 Enter:[13,'Enter'],ArrowUp:[38,'ArrowUp'],ArrowLeft:[37,'ArrowLeft'],ArrowDown:[40,'ArrowDown'],ArrowRight:[39,'ArrowRight'],F2:[113,'F2'],F8:[119,'F8']};
async function press(code,down){
 const name=/^(Key[A-Z]|Digit[0-9])$/.test(code)?code.at(-1):'';
 const [v,key]=Object.hasOwn(symbols,code)?symbols[code]:name?[name.charCodeAt(0),name.toLowerCase()]:[];
 if(!v)throw Error('unknown key');
 const bit=code==='ControlLeft'?2:code==='ShiftLeft'?8:0;
 mods=down?mods|bit:mods&~bit;
 await inject({op:'key',code,key,down});
}
async function move(to,ms){
 const start=pos,n=Math.max(1,Math.min(200,Math.ceil((ms||0)/16)));
 for(let i=1;i<=n;i++){
   const k=i/n;
   const next={x:Math.round(start.x+(to.x-start.x)*k),y:Math.round(start.y+(to.y-start.y)*k)};
   await inject({op:'move',...next});
   pos=next;
   if(ms)await nap(ms/n);
 }
}
async function mouseDown(down,clickCount=1,button='left'){
 await inject({op:down?'down':'up',...pos,right:button==='right',count:clickCount});
}
async function command(m){
 switch(m.op){
 case 'wait':await nap(m.ms);break;
 case 'resize':await rpc('Emulation.setDeviceMetricsOverride',{width:Math.max(320,Math.min(2400,m.width|0)),height:Math.max(320,Math.min(1800,m.height|0)),mobile:false,deviceScaleFactor:1});break;
 case 'cursor':return inject({op:'cursor',visible:m.visible});
 case 'move':await move(point(m),m.move_ms??m.ms);break;
 case 'click':case 'drag':case 'double':{
    const p=m.id?(await observe('uzorDev.observe().targets')).find(t=>t[0]===m.id):null;
    if(m.id&&!p)throw Error('Target unavailable');
    await move(p?point({x:p[1],y:p[2]}):point(m),m.move_ms??m.moveMs);
    for(let i=1;i<=(m.op==='double'?2:1);i++){
      const button=m.right?'right':'left';await mouseDown(true,i,button);
      if(m.op==='drag')await move(point(m.to),m.ms||400);
      await nap(m.hold_ms??m.holdMs??25);await mouseDown(false,i,button);
    }
    break;
 }
 case 'scroll':case 'wheel':await inject({op:'wheel',...point(m),dy:m.dy|0});break;
 case 'touch':{
    const p=point(m),target=m.to?point(m.to):p;
    const touch=(type,at=target)=>inject({op:({touchStart:'down',touchMove:'move',touchEnd:'up'})[type],touch:true,...at});
    await touch('touchStart',p);
    if(m.to)for(let i=1;i<=18;i++){
      await touch('touchMove',{x:p.x+(target.x-p.x)*i/18,y:p.y+(target.y-p.y)*i/18});await nap((m.ms||330)/18);
    }
    await nap(m.holdMs||25);await touch('touchEnd');break;
 }
 case 'down':case 'up':case 'tap':
    await press(m.code,m.op!=='up');
    if(m.op==='tap'){await nap(m.ms||56);await press(m.code,false)}
    break;
 case 'frame':case 'export':{
    if(!/^[a-zA-Z0-9_-]{1,60}$/.test(m.name))throw Error('invalid evidence name');
    const file=join(directory,m.name+(m.op==='frame'?'.png':'.json'));
    const bytes=m.op==='frame'?Buffer.from((await rpc('Page.captureScreenshot',{format:'png'})).data,'base64'):
      JSON.stringify(await observe('uzorDev.dump()'));
    fs.writeFileSync(file,bytes);return {file};
 }
 case 'record':case 'stop':case 'replay':case 'metrics':case 'pause':case 'resume':case 'seek':
    return observe('uzorDev.control('+JSON.stringify({op:m.op,index:m.index|0})+')');
 case 'render':return observe('uzorDev.observe().render');
 case 'observe':break;
 default:throw Error('unsupported live request');
 }
 if(m.after_ms||m.afterMs)await nap(m.after_ms??m.afterMs);
 return observe('uzorDev.observe()');
}
try{
 const {targetInfos}=await rpc('Target.getTargets');
 const tab=targetInfos.find(t=>t.type==='page');
 sessionId=(await rpc('Target.attachToTarget',{targetId:tab.targetId,flatten:true})).sessionId;
 await rpc('Page.enable');await rpc('Runtime.enable');
 await rpc('Emulation.setDeviceMetricsOverride',{width:1280,height:720,mobile:false,deviceScaleFactor:1});

 const url=pathToFileURL(resolve(page));
 if(mode.startsWith('webgl'))url.searchParams.set('renderer',mode);
 await rpc('Page.navigate',{url:url.href});
 let ready=false;
 for(let i=0;i<160&&!ready;i++){await nap(200);ready=await observe('!!window.uzorDev')}
 if(!ready)throw Error('DevControl unavailable');
 const input=createInterface({input:script&&script!=='-'?fs.createReadStream(script):process.stdin,crlfDelay:Infinity});
 for await(const line of input){
   if(!line.trim())continue;
   try{const req=JSON.parse(line);const result=await command(req);console.log(JSON.stringify({op:req.op,result}))}
   catch(e){console.log(JSON.stringify({error:e.message}))}
 }
}finally{
 await rpc('Browser.close',{},'').catch(()=>{});
}
