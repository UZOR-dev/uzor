// Uzor Dev drives only the in-page synthetic input adapter. The private
// browser pipe is used for observations, viewport emulation and frames.
// No global hooks, desktop cursor movement, public socket or arbitrary eval.
import {spawn,execFileSync} from 'node:child_process';
import fs from 'node:fs';
import {resolve,join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {createInterface} from 'node:readline';
import {setTimeout as delay} from 'node:timers/promises';

const [binary,page='Index.html',base='proof',script,mode='auto']=process.argv.slice(2);
const flags={auto:[],cpu:['--disable-gpu','--disable-webgl'],webgl1:['--disable-webgl2'],webgl2:[]};
if(!Object.hasOwn(flags,mode))throw Error('Use auto, cpu, webgl1 or webgl2');
if(!binary)throw Error('node game-live.mjs <chromium-executable> [Index.html] [output-directory] [script.jsonl|-] [auto|cpu|webgl1|webgl2]');
const benchmark=['@arena','@rewards','@stall','@keys'].includes(script)?await import('./arena-profile.mjs'):null;
const directory=resolve(base);
fs.mkdirSync(directory,{recursive:true});
const profile=fs.mkdtempSync(join(directory,'session-'));
const chrome=spawn(binary,['--headless','--mute-audio','--no-default-browser-check','--no-first-run',
 '--disable-background-networking','--autoplay-policy=no-user-gesture-required',...flags[mode],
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
 const reply=await rpc('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});
 if(reply.exceptionDetails)throw Error(reply.exceptionDetails.exception?.description||'page error');
 return reply.result.value;
}
// Host permissions are replaced before navigation, including in child frames.
const guard=`(()=>{
 let calls=0;
 Object.defineProperty(globalThis,'__uzorHostAttempts',{get:()=>calls});
 const ports=[[Element.prototype,'requestPointerLock'],[Document.prototype,'exitPointerLock'],
 [Element.prototype,'requestFullscreen'],[Document.prototype,'exitFullscreen']];
 if(navigator.keyboard)ports.push([navigator.keyboard,'lock'],[navigator.keyboard,'unlock']);
 for(const [proto,name] of ports){
    Object.defineProperty(proto,name,{value:()=>{calls++;throw Error('Host input forbidden in DevControl')}});
 }
})();`;

// Attach a bounded recorder to the game's existing AudioNode in this private
// page. The destination contains game output only. No media devices are opened.
function gameAudio(){
 if(typeof MediaRecorder==='undefined'||!MediaRecorder.isTypeSupported('audio/webm;codecs=opus')||
    !devSession||typeof audio==='undefined'||audio.state!=='running')return null;
 const bus=devMix(),sink=audio.createMediaStreamDestination();
 const mime='audio/webm;codecs=opus';
 const recording=new MediaRecorder(sink.stream,{mimeType:mime,audioBitsPerSecond:96000});
 const chunks=[];
 const done=new Promise(resolve=>{
    recording.ondataavailable=event=>{if(event.data.size)chunks.push(event.data)};
    recording.onstop=()=>{
      clearTimeout(limit);bus.disconnect(sink);
      sink.stream.getTracks().forEach(t=>t.stop());
      if(!chunks.length){resolve(null);return}
      const file=new FileReader();
      file.onload=()=>resolve(file.result);
      file.onerror=()=>resolve(null);
      file.readAsDataURL(new Blob(chunks,{type:'audio/webm'}));
    };
 });
 const stop=()=>{if(recording.state==='recording')recording.stop();return done};
 const limit=setTimeout(stop,180000);
 bus.connect(sink);recording.start(1000);
 return stop;
}
let track=null,recording=false;
async function endAudio(){
 if(!recording)return;
 track=await observe('window.__endGameAudio?.()||null');
 recording=false;
}

const shots=[];
async function take(label){
 if(shots.length>=96)throw Error('Storyboard limit is 96 frames');
 const s=await observe('uzorDev.snapshot()');
 if(s.hostLocked)throw Error('Unexpected browser lock');
 const previous=shots.at(-1),issues=[];
 const diff=s.luma.map((v,i)=>Math.abs(v-(previous?.luma[i]??v)));
 const delta=diff.reduce((a,b)=>a+b,0)/diff.length;
 const luma=s.luma.reduce((a,b)=>a+b,0)/s.luma.length;
 const comparable=previous&&s.scene===previous.scene&&s.floor===previous.floor&&s.pov===previous.pov&&s.camera.orbit===previous.camera.orbit;
 if(luma<3||luma>252)issues.push('exposure');
 if(comparable&&delta>65)issues.push('image-cut');
 if(comparable&&s.tick>previous.tick&&delta<.01&&Math.hypot(s.x-previous.x,s.z-previous.z)>.1)issues.push('frozen');
 if(s.losses>(previous?.losses||0))issues.push('context-loss');
 const bone=s.joints.slice(1).map(({p},i)=>Math.hypot(...p.map((x,j)=>x-s.joints[i].p[j])));
 if(![...s.joints.flatMap(j=>j.p),s.speed,...s.camera.eye].every(Number.isFinite))issues.push('invalid-pose');
 if(bone.some((v,i)=>Math.abs(v-[.274,.253][i])>.002))issues.push('arm-length');
 if(s.sound?.peak>=.999)issues.push('clip');
 const title=String(label||s.scene).slice(0,60);
 shots.push({...s,bone,delta,lumaMean:luma,issues,title});
 return {index:shots.length-1,tick:s.tick,ms:s.ms,title,delta,issues};
}
const point=m=>{
 if(![m.x,m.y].every(n=>Number.isFinite(n)&&n>=0&&n<=4096))throw Error('invalid viewport coordinate');
 return {x:m.x,y:m.y};
};
const nap=n=>delay(Math.max(0,Math.min(15000,n|0)));
let pos={x:640,y:360},mods=0;
const heldModifiers=new Map();
const inject=m=>observe("uzorDev.input("+JSON.stringify({...m,modifiers:mods})+")");
const symbols={Tab:[9,'Tab'],ControlRight:[17,'Control'],ShiftRight:[16,'Shift'],ControlLeft:[17,'Control'],ShiftLeft:[16,'Shift'],Space:[32,' '],Escape:[27,'Escape'],
 Enter:[13,'Enter'],ArrowUp:[38,'ArrowUp'],ArrowLeft:[37,'ArrowLeft'],ArrowDown:[40,'ArrowDown'],ArrowRight:[39,'ArrowRight'],F2:[113,'F2'],F8:[119,'F8']};
async function press(code,down){
 const name=/^(Key[A-Z]|Digit[0-9])$/.test(code)?code.at(-1):'';
 const [v,key]=Object.hasOwn(symbols,code)?symbols[code]:name?[name.charCodeAt(0),name.toLowerCase()]:[];
 if(!v)throw Error('unknown key');
 const bit=code.startsWith('Control')?2:code.startsWith('Shift')?8:0;
 if(bit){
    if(down)heldModifiers.set(code,bit);else heldModifiers.delete(code);
    mods=0;
    for(const mask of heldModifiers.values())mods|=mask;
 }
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
// Sample only the isolated browser that belongs to this run. Working set
// includes shared pages. Never add WASM, V8 and process counters together.
async function memorySample(){
 const heap=await rpc('Runtime.getHeapUsage'),dom=await rpc('Memory.getDOMCounters');
 const render=await observe('uzorDev.observe().render');
 const result={wasmBytes:render.wasmBytes,meshBytes:render.room.buffers,guests:render.guests,
   windows:render.windows,preparing:render.preparing,musicPlayers:render.musicPlayers,
   jsHeapBytes:heap.usedSize,backingBytes:heap.backingStorageSize??null,documents:dom.documents,
   nodes:dom.nodes,listeners:dom.jsEventListeners,processes:null};
 if(process.platform!=='win32')return result;
 const {processInfo}=await rpc('SystemInfo.getProcessInfo',{},'');
 const ids=processInfo.map(p=>p.id).filter(id=>Number.isSafeInteger(id)&&id>0);
 if(!ids.includes(chrome.pid))throw Error('Missing private browser process');
 const ps='Get-Process -Id '+ids.join(',')+' -ErrorAction SilentlyContinue | '+
   "ForEach-Object { Write-Output ($_.Id.ToString()+' '+$_.PrivateMemorySize64+' '+$_.WorkingSet64) }";
 try{
    const rows=execFileSync(join(process.env.SystemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe'),
       ['-NoProfile','-NonInteractive','-Command',ps],{stdio:['ignore','pipe','pipe'],windowsHide:true,encoding:'utf8',timeout:12000});
    const samples=rows.trim().split(/\r?\n/).map(line=>line.split(' ').map(Number));
    if(samples.some(([id,bytes,rss])=>!ids.includes(id)||!(bytes>=0&&rss>=0)))return result;
    result.processes={count:samples.length,privateBytes:0,workingSetBytes:0,byType:{}};
    for(const [id,bytes,rss] of samples){
       const type=processInfo.find(p=>p.id===id).type;
       result.processes.privateBytes+=bytes;result.processes.workingSetBytes+=rss;
       const types=result.processes.byType;
       types[type]=(types[type]||0)+bytes;
    }
 }catch{ /* Process counters are optional on restricted Windows hosts. */ }
 return result
}
async function command(m){
 switch(m.op){
 case 'expect':{
    if(!m.state||!Object.keys(m.state).length)throw Error('Specify expected fields');
    const state=await observe('uzorDev.observe()');
    for(const [key,value] of Object.entries(m.state??{})){
       if(!Object.hasOwn(state,key)||state[key]!==value)throw Error(key+' expected '+value+', got '+state[key]);
    }
    return true;
 }
 case 'repeat':{
    if(m.code!=='Escape')throw Error('Use down/up for game input');
    return inject({op:'key',code:'Escape',key:'Escape',repeat:true,down:true});
 }
 case 'wait':await nap(m.ms);break;
 case 'resize':await rpc('Emulation.setDeviceMetricsOverride',{width:Math.max(320,Math.min(2400,m.width|0)),height:Math.max(320,Math.min(1800,m.height|0)),mobile:false,deviceScaleFactor:1});break;
 case 'relative':return inject({op:'relative',dx:m.dx,dy:m.dy});
 case 'cursor':return inject({op:'cursor',visible:m.visible});
 case 'move':await move(point(m),m.move_ms??m.ms);break;
 case 'click':case 'drag':case 'double':{
    if(m.id)await inject({op:'reveal',id:m.id});
    const p=m.id?(await observe('uzorDev.observe().targets')).find(t=>t[0]===m.id):null;
    if(m.id&&!p)throw Error('Target unavailable');
    const locked=(await inject({op:'cursor'})).locked;
    if(!locked)await move(p?point({x:p[1],y:p[2]}):point(m),m.move_ms??m.moveMs);
    else if(m.op==='drag')pos=point(m);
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
 case 'orbit':return observe('uzorDev.control('+JSON.stringify({op:'orbit',angle:m.angle??null})+');true');
 case 'step':return observe('uzorDev.control('+JSON.stringify({op:'step',ticks:m.ticks|0})+');uzorDev.observe().elapsed');
 case 'take':return take(m.label);
 case 'series':{
    const frames=Math.max(1,Math.min(96,m.frames|0)),result=[];
    if(shots.length+frames>96)throw Error('Storyboard limit is 96 frames');
    for(let i=0;i<frames;i++){
       if(m.ticks)await command({op:'step',ticks:m.ticks});
       else await nap(m.ms??100);
       result.push(await take(m.label));
    }
    return result;
 }
 case 'storyboard':{
    if(!/^[a-zA-Z0-9_-]{1,60}$/.test(m.name)||!shots.length)throw Error('Name the storyboard and capture frames first');
    await endAudio();
    const trace=await observe('uzorDev.dump()');
    const attempts=await observe('__uzorHostAttempts');
    if(attempts)throw Error('Host boundary violation');
    const file=join(directory,m.name+'.html');
    fs.writeFileSync(file,report(shots,trace,track));
    return {file,frames:shots.length,flags:shots.flatMap(s=>s.issues),quality:trace.quality,audioBytes:track?Buffer.byteLength(track.split(',')[1],'base64'):0,hostAttempts:attempts};
 }
 case 'frame':case 'export':{
    if(!/^[a-zA-Z0-9_-]{1,60}$/.test(m.name))throw Error('invalid evidence name');
    const file=join(directory,m.name+(m.op==='frame'?'.png':'.json'));
    const bytes=m.op==='frame'?Buffer.from((await rpc('Page.captureScreenshot',{format:'png'})).data,'base64'):
      JSON.stringify(await observe('uzorDev.dump()'));
    fs.writeFileSync(file,bytes);return {file};
 }
 case 'mark':case 'record':{
    await endAudio();track=null;shots.length=0;
    recording=await observe('uzorDev.control('+JSON.stringify({op:m.op})+');try{window.__endGameAudio=('+
       gameAudio.toString()+')()}catch{window.__endGameAudio=null}!!window.__endGameAudio');
    return {recording};
 }
 case 'stop':await observe('uzorDev.control({op:"stop"});true');await endAudio();return {audio:!!track};
 case 'replay':{
    const replay=await observe('uzorDev.control({op:"replay"})');
    if(m.verify&&(!replay.frames||replay.maxError!==0))throw Error('Replay mismatch '+JSON.stringify(replay));
    return replay;
 }
 case 'metrics':case 'pause':case 'resume':case 'seek':
    return observe('uzorDev.control('+JSON.stringify({op:m.op,index:m.index|0})+')');
 case 'memory':return memorySample();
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
 url.searchParams.set('uzor-dev','1');
 if(mode.startsWith('webgl'))url.searchParams.set('renderer',mode);
 const fixture=benchmark?'('+benchmark.seedArena.toString()+')('+JSON.stringify(script)+');':'';
 await rpc('Page.addScriptToEvaluateOnNewDocument',{source:guard+fixture});
 await rpc('Page.navigate',{url:url.href});
 let ready=false;
 for(let i=0;i<160&&!ready;i++){await nap(200);ready=await observe('!!window.uzorDev')}
 if(!ready)throw Error('DevControl unavailable');
 await inject({op:'cursor',visible:true});
 if(benchmark){
    const result=await benchmark.profileArena({command,observe,memorySample,mode,script});
    console.log(JSON.stringify({op:script.slice(1),result}));
 }else{
    const input=createInterface({input:script&&script!=='-'?fs.createReadStream(script):process.stdin,crlfDelay:Infinity});
    for await(const line of input){
      if(!line.trim())continue;
      try{const req=JSON.parse(line);const result=await command(req);console.log(JSON.stringify({op:req.op,result}))}
      catch(e){process.exitCode=1;console.log(JSON.stringify({error:e.message}))}
    }
 }
 if(await observe('__uzorHostAttempts||!!document.pointerLockElement||!!document.fullscreenElement'))throw Error('DevControl must remain isolated');
}finally{
 await rpc('Browser.close',{},'').catch(()=>{});
}

// The viewer works offline. A clip keeps both simulation ticks and wall time.
// Audio samples stay on wall time when a fixed-step run freezes the solver.
function report(shots,trace,track){
 const data=JSON.stringify({shots,ticks:trace.ticks,display:trace.display,quality:trace.quality,stats:trace.stats}).replaceAll('<','\\u003c');
 return `<!doctype html><html lang="ru"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>lvl 207 • Uzor Dev</title><style>
*{box-sizing:border-box}body{margin:0 auto;padding:24px 3vw 36px;background:#10111b;color:#f1e9d8;max-width:1550px;font:15px/1.45 system-ui}
header,.row,nav{display:flex;align-items:center;gap:14px;flex-wrap:wrap}header{justify-content:space-between;margin-bottom:17px}
h1{font-size:21px;letter-spacing:.02em;margin:0}b,#position{color:#70e1cb}small,output,button,.tag,span{font:13px/1.5 Consolas,monospace}
small,footer{color:#a7adcd}small{display:block}audio{width:100%;height:34px;margin-top:8px}.tag{color:#ffbe7a;letter-spacing:.12em}
main{display:grid;grid-template-columns:minmax(0,2.4fr) minmax(270px,1fr);gap:20px}
#scene{position:relative;background:#181b2a}#photo{display:block;width:100%;height:auto}#bones{position:absolute;inset:0;width:100%;height:100%}
button{color:#eff1fc;background:#292d42;padding:7px 12px;border:1px solid #444865;cursor:pointer}
button:hover,button[aria-pressed=true]{color:#111522;background:#83e5d3;border-color:#83e5d3}
nav{margin:12px 0}nav input{flex:1;min-width:80px;accent-color:#ffbb77}#rail{scrollbar-color:#586685 #1b2034;scrollbar-width:thin;display:flex;gap:8px;overflow-x:auto;padding:8px 0 10px}
#rail button{flex:none;padding:3px 3px 4px;font-size:12px}#rail img{height:58px;display:block;margin-bottom:3px}
#rail .bad{border-color:#ff846d}aside{min-width:0}#detail{white-space:pre-line;margin-top:8px;display:block}
#map,#diff{width:100%;display:block;background:#191c29;margin:7px 0 12px}#map{height:144px}#diff{image-rendering:pixelated;height:111px}
#time{width:100%;height:136px;cursor:crosshair;display:block}footer{margin-top:14px;font-size:13px}#issues{color:#ffb57d}
@media(max-width:850px){main{grid-template-columns:1fr}#rail img{height:55px}body{padding:10px}}
</style>
<header><div><div class="tag">UZOR DEV &nbsp; / &nbsp; FLOOR 207 &nbsp; · &nbsp; 120 Hz</div><h1>Раскадровка движения</h1></div><output id="summary"></output></header>
<main><section><div id="scene"><img id="photo" alt="Кадр игры"><canvas id="bones"></canvas></div>
<nav><button id="prev" title="Назад">←</button><button id="next" title="Вперёд">→</button><input id="seek" aria-label="Кадр" type="range" min="0" value="0">
<button id="rig" aria-pressed="true">Суставы</button><button id="heat" aria-pressed="false">Разница</button></nav>
<div class="row"><b id="name"></b><output id="position"></output></div><div id="rail"></div>
<small>Пик и RMS микса &nbsp; · &nbsp; Время кадра &nbsp; · &nbsp; Белые штрихи отмечают кадры</small>
<canvas id="time" width="1000" height="148"></canvas><output id="audio"></output>${track?'<audio id="mix" preload="metadata" controls src="'+track+'"></audio>':''}</section>
<aside><div class="tag">ДВИЖЕНИЕ &nbsp; / &nbsp; КОНТАКТЫ</div><canvas id="map" width="400" height="180"></canvas>
<small>Бирюзовый след движения, оранжевые точки контакта</small>
<output id="detail"></output><p id="issues"></p>
<div class="tag">ИЗМЕНЕНИЕ ЯРКОСТИ</div><canvas id="diff" width="64" height="36"></canvas>
<small>Разница с предыдущим кадром. Светлее при большем изменении.</small></aside></main>
<footer>Стрелки листают кадры. Нажми на график, чтобы перейти к ближайшему кадру. Время физики идёт по тактам, звук и длительность кадров измеряются по реальным часам, включая паузы и затраты на захват. Сигналы требуют проверки.</footer>
<script>(${viewer.toString()})(${data})</script></html>`;
}

function viewer({shots,ticks,display,quality:q,stats}){
 const el=id=>document.getElementById(id);
 const ctx=id=>el(id).getContext('2d');
 const fmt=(n,d=2)=>Number.isFinite(n)?n.toFixed(d):'—';
 const ms=v=>fmt(v,1)+' мс';
 const duration=Math.max(shots.at(-1).ms,display.at(-1)?.ms||0,1);
 const rail=el('rail'),seek=el('seek'),mix=el('mix');
 let i=0;
 const index=el('position');
 el('summary').textContent=shots.length+' кадров   /   '+ticks.length+' тактов   /   захват p95 '+ms(q.frameP95)+'   /   >50 мс  '+q.slow+'   /   Δt >180 мс  '+q.clamps;
 function line(g,x,y,x2,y2,c,w=1){
    g.beginPath();g.strokeStyle=c;g.lineWidth=w;g.moveTo(x,y);g.lineTo(x2,y2);g.stroke();
 }
 function dot(g,x,y,r,c){g.fillStyle=c;g.beginPath();g.arc(x,y,r,0,Math.PI*2);g.fill()}
 function compare(s){
    const g=ctx('diff'),pixels=g.createImageData(64,36),prev=shots[Math.max(i-1,0)];
    s.luma.forEach((v,j)=>{
       const d=Math.min(1,Math.abs(v-prev.luma[j])/62);
       pixels.data.set([18+d*242,23+d*d*186,38+d*48,255],j*4)
    });
    g.putImageData(pixels,0,0);
    const c=el('bones');c.width=s.width;c.height=s.height;
    const a=ctx('bones');a.lineCap='round';
    if(el('heat').ariaPressed==='true'){
       a.globalAlpha=.6;a.drawImage(el('diff'),0,0,s.width,s.height);a.globalAlpha=1;
    }
    if(el('rig').ariaPressed!=='true')return;
    const points=s.joints.map(j=>[j.uv[0]*s.width,j.uv[1]*s.height,j.uv[2]]);
    const w=Math.max(2,s.width/330);
    for(let k=1;k<points.length;k++){
       if(points[k][2]<.01||points[k-1][2]<.01)continue;
       for(const pen of [['#121628',2*w],['#fff1c8',w]])line(a,...points[k-1].slice(0,2),...points[k].slice(0,2),...pen);
    }
    points.forEach(([x,y,z],j)=>{if(z>.01){dot(a,x,y,w*2.7,'#151826');dot(a,x,y,w*2,['#6bf6d9','#ffbc78','#fb7a9a'][j])}});
 }
 function plot(s){
    const g=ctx('time'),x=t=>t*998/duration+1;
    g.fillStyle='#1b1e2e';g.fillRect(0,0,1000,148);
    line(g,0,42,1000,42,'#415266');
    const scale=35/Math.max(.01,q.peak);
    for(let j=0;j<display.length;j++){
       const p=display[j],u=x(p.ms),w=Math.max(1,Math.min(16,x(display[j+1]?.ms??p.ms)-u));
       if(p.sound)for(const [v,c] of [[p.sound.peak,'#397e88'],[p.sound.rms,'#99f5dc']]){
          line(g,u,42-v*scale,u,42+v*scale,c,w)
       }
       line(g,u,143,u,143-Math.min(55,p.dt*.45),p.dt>50?'#ff8c70':'#728cbb',w)
    }
    for(const frame of shots)line(g,x(frame.ms),79,x(frame.ms),88,'#fff2dc',2);
    line(g,x(s.ms),0,x(s.ms),148,'#ffc075',3);
 }
 function map(s){
    const g=ctx('map');
    g.clearRect(0,0,400,180);
    const area=s.scene==='ring'?ticks.find(t=>t.area>=100)?.area:(s.floor-207)*2+Number(s.scene==='hall');
    const samples=ticks.filter(t=>t.area===area);
    const distance=samples.reduce((d,p)=>Math.max(d,-p.z),Math.max(7,-s.z));
    const project=p=>s.scene==='ring'?[200+(48+p.x)*Math.cos(p.z/48)*1.5,90-(48+p.x)*Math.sin(p.z/48)*1.5]:
      s.scene==='hall'?[20+360*(-p.z)/distance,90+19*p.x]:
      [200+p.x*39,90+p.z*21];
    for(let j=0;j<400;j+=20)line(g,j,0,j,180,'#292e44');
    for(let j=0;j<180;j+=20)line(g,0,j,400,j,'#292e44');
    for(const p of samples)dot(g,...project(p),2,p.tick<=s.tick?'#70dfce6b':'#57728360');
    for(const p of samples)if(p.impact>.3)dot(g,...project(p),Math.min(9,3+p.impact*.55),'#ff915f90');
    dot(g,...project(s),6,'#ffe8ab');dot(g,...project(s),3,'#151427');
    return samples.find(t=>t.tick===s.tick);
 }
 function show(n,follow=false){
    i=Math.max(0,Math.min(shots.length-1,n));seek.value=i;
    const s=shots[i],p=map(s);
    if(!follow&&mix&&mix.readyState)mix.currentTime=s.ms/1000;
    el('photo').src=s.image;compare(s);plot(s);
    [...rail.children].forEach((b,j)=>b.setAttribute('aria-pressed',String(j===i)));
    const b=rail.children[i];rail.scrollLeft=b.offsetLeft-rail.offsetLeft-rail.clientWidth/2+b.offsetWidth/2;
    el('name').textContent=(i+1)+' / '+shots.length+'   '+s.title;
    index.textContent='Такт '+s.tick+'  ·  '+fmt(s.tick/120,3)+' с  ·  Захват '+fmt(s.ms/1000,3)+' с';
    el('detail').textContent=[s.backend.toUpperCase()+'   '+s.width+' × '+s.height+'   '+fmt(s.bytes/1048576,1)+' МиБ',
      s.floor+'  /  '+s.scene+'  /  '+(s.camera.orbit==null?s.pov:'орбита '+s.camera.orbit+'°'),
      'Позиция  '+fmt(s.x)+'   '+fmt(s.z)+' м',
      s.acoustics?.playing?'Источник  '+fmt(s.acoustics.metres)+' м   L/R '+fmt(s.acoustics.pan):'','Скорость  '+fmt(s.speed)+' м/с',
      'Ускорение  '+(p?fmt(Math.hypot(p.ax,p.az)):'—')+' м/с²  ·  Δv '+fmt(p?.impact),
      'Ввод  '+(s.input||'—')+'  ·  '+(s.virtualLocked?'Uzor Dev':'свободно'),
      s.bone.length?'Плечо → локоть → кисть\n'+s.bone.map(v=>fmt(v*100,1)).join('  /  ')+' см':'',
      'Δ яркости  '+fmt(s.delta)+'  /  255','Контакты за запись  '+stats.contacts].filter(Boolean).join('\n');
    const prev=shots[i-1]?.ms??0;
    const issues=[...new Set([...s.issues,...display.filter(p=>p.ms>prev&&p.ms<=s.ms).flatMap(p=>p.issues)])];
    el('issues').textContent=issues.length?'Проверить   '+issues.map(v=>({slow:'долгий кадр','time-clamp':'интервал > 180 мс',clip:'пик звука',exposure:'яркость',frozen:'зависание','context-loss':'сбой WebGL','arm-length':'длина руки','invalid-pose':'координаты','image-cut':'скачок кадра'})[v]||v).join('  ·  '):'Сигналов нет';
    el('audio').textContent=(s.track||'—')+'   '+fmt(s.offset,3)+' с    Пик  '+fmt(s.sound?.peak,4)+'    RMS  '+fmt(s.sound?.rms,4)+'   Клиппинг  '+q.clips;
 }
 seek.max=shots.length-1;
 shots.forEach((s,j)=>{
   const b=document.createElement('button'),pic=new Image();pic.src=s.image;pic.alt=s.title;
   b.append(pic,document.createTextNode(fmt(s.tick/120,3)+' с'));if(s.issues.length)b.className='bad';
   b.onclick=()=>show(j);rail.append(b);
 });
 seek.oninput=()=>show(+seek.value);
 el('prev').onclick=()=>show(i-1);el('next').onclick=()=>show(i+1);
 for(const id of ['rig','heat'])el(id).onclick=()=>{el(id).setAttribute('aria-pressed',String(el(id).ariaPressed!=='true'));show(i)};
 el('time').onclick=e=>{
   const t=e.offsetX/el('time').clientWidth*duration;
   show(shots.reduce((a,f,j)=>Math.abs(f.ms-t)<Math.abs(shots[a].ms-t)?j:a,0));
 };
 document.onkeydown=e=>{
   if(e.key==='ArrowRight'||e.key==='ArrowLeft'){e.preventDefault();show(i+(e.key==='ArrowRight'?1:-1))}
 };
 if(mix)mix.ontimeupdate=()=>{
   if(mix.paused)return;
   const t=mix.currentTime*1000;
   let j=0;while(j+1<shots.length&&shots[j+1].ms<=t)j++;
   if(j!==i)show(j,true);
 };
 show(0);
}
