// Window-local DevControl probes. No desktop reads, microphone or OS input.
// GL readback and JPEG encoding happen only on an explicit snapshot.
function createUzorScope(){
 let mix=null,signal=null,samples=[],epoch=0,last=0;
 const tracks=new WeakMap();
 function output(ctx){
   if(!mix){
     mix=ctx.createAnalyser();
     mix.fftSize=2048;
     mix.connect(ctx.destination);
     signal=new Float32Array(mix.fftSize);
   }
   return mix;
 }
 function attach(ctx,element,stage=null){
   if(tracks.has(element))return;
   const source=ctx.createMediaElementSource(element);
   if(stage)source.connect(stage).connect(output(ctx));
   else source.connect(output(ctx));
   tracks.set(element,{source,stage});
 }
 function detach(element){
   const graph=tracks.get(element);
   graph?.source.disconnect();graph?.stage?.disconnect();
   tracks.delete(element);
 }
 function reset(){
   samples=[];epoch=performance.now();last=0;
 }
 function measure(){
   if(!mix||mix.context.state!=='running')return null;
   mix.getFloatTimeDomainData(signal);
   let peak=0,power=0;
   for(const v of signal){peak=Math.max(peak,Math.abs(v));power+=v*v}
   return {peak,rms:Math.sqrt(power/signal.length),clock:mix.context.currentTime};
 }
 function frame(tick,stats,music,track,bytes){
   const now=performance.now(),dt=last?now-last:0;
   last=now;
   const sound=measure(),issues=[];
   if(dt>50)issues.push('slow');
   if(dt>180)issues.push('time-clamp');
   if(sound?.peak>=.999)issues.push('clip');
   const prev=samples.at(-1);
   if(stats.losses>(prev?.losses||0))issues.push('context-loss');
   const item={ms:now-epoch,dt,tick,frame:stats.frames,drawMs:stats.frameMs,
     width:stats.width,height:stats.height,backend:stats.backend,losses:stats.losses,bytes,
     track,offset:music?.currentTime||0,music:!!(music&&!music.paused&&tracks.has(music)),sound,issues};
   samples.push(item);
   if(samples.length>7200)samples.splice(0,600);
   return item;
 }
 function summary(){
   const times=samples.map(p=>p.dt).filter(Boolean).sort((a,b)=>a-b);
   return {frames:samples.length,frameP95:times[Math.floor(times.length*.95)]??null,
     slow:samples.filter(p=>p.dt>50).length,clamps:samples.filter(p=>p.dt>180).length,
     audio:samples.filter(p=>p.sound).length,peak:samples.reduce((m,p)=>Math.max(m,p.sound?.peak||0),0),
     clips:samples.filter(p=>p.issues.includes('clip')).length}
 }
 const probe=document.createElement('canvas');
 probe.width=64;probe.height=36;
 function snapshot(source){
   const g=probe.getContext('2d',{willReadFrequently:true});
   g.drawImage(source,0,0,64,36);
   const p=g.getImageData(0,0,64,36).data;
   const luma=[];
   for(let i=0;i<p.length;i+=4)luma.push((54*p[i]+183*p[i+1]+19*p[i+2])>>8);
   return {image:source.toDataURL('image/jpeg',.92),luma,ms:performance.now()-epoch}
 }
 return {reset,output,attach,detach,frame,snapshot,summary,measure,read:()=>samples};
}
