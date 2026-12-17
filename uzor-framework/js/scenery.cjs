// A scene is data. Its state can be sought in any order, including during
// export or undo. Time in the score is in beats. Durations on a timer use
// actual frames so changing a tempo anchor cannot change a second.
'use strict';
const {objects,signals,reactions}=require('../../uzor/js/performance.cjs');
const check=(v,why)=>{if(!v)throw Error(why);};
const range=(x,a,b)=>Number.isFinite(x)&&x>=a&&x<=b;
const position=a=>Array.isArray(a)&&a.length===3&&range(a[0],-1,2)&&range(a[1],-1,2)&&range(a[2],.1,4);
const clamp=v=>Math.min(1,Math.max(0,v));
const smooth=t=>t*t*(3-2*t);
const text=(v,n)=>typeof v==='string' && v.trim().length && v.length<=n;
function validateCue({action,key,value}){
  check(typeof key==='string' && /^[a-z][a-z0-9_-]{0,39}$/.test(key),'Invalid object ID');
  if(action==='place')check(position(value),'Use [x,y,scale]');
  else if(['heart','share','running'].includes(action))check(typeof value==='boolean','Expected a switch value');
  else check(text(value,180),'Use 1 to 180 characters');
}
function compileObjects(p,items,events){
  check(Array.isArray(items)&&items.length<=48,'Invalid object list');
  const ids=new Map();
  const end=p.score.bars*4;
  const frame=b=>b===end?p.frames:p.frame(b);
  const fields=['id','kind','start','end','pos','plane','title','subtitle','text','seconds','opacity','bind','pulse','color','crop'];
  for(const entry of items){
    check(entry&&typeof entry==='object'&&Object.keys(entry).every(k=>fields.includes(k)),'Unknown object field');
    const {id,kind,start=0,end:stop=end,pos=[.5,.5,1],plane='front',title,subtitle,text:body,
      seconds=60,opacity=1,bind='hit',pulse=.025,color}=entry;
    check(typeof id==='string' && /^[a-z][a-z0-9_-]{0,39}$/.test(id)&&id!=='stage'&&!ids.has(id),'Invalid or duplicate object ID');
    check(typeof kind==='string'&&Object.hasOwn(objects,kind),'Unknown scene object');
    check(range(start,0,end)&&range(stop,start,end)&&frame(stop)>frame(start),'Invalid object interval');
    check(position(pos)&&['front','back'].includes(plane),'Invalid object placement');
    check(range(seconds,1,5999)&&Number.isInteger(seconds),'Invalid countdown duration');
    check(range(opacity,0,1)&&range(pulse,0,.4)&&signals.includes(bind),'Invalid object response');
    check(color===undefined || typeof color==='string'&&/^#[a-f0-9]{6}$/i.test(color),'Invalid object colour');
    for(const s of [title,subtitle])check(s===undefined||text(s,48),'Invalid object title');
    check(body===undefined||text(body,180),'Invalid object text');
    if(entry.crop!==undefined){
      const a=entry.crop;
      check(kind==='panel'&&Array.isArray(a)&&a.length===4&&a.every(v=>range(v,0,1))&&
        a[2]>0&&a[3]>0&&a[0]+a[2]<=1&&a[1]+a[3]<=1,'Invalid panel crop');
    }
    ids.set(id,{...entry,start,stop,plane,pos,opacity,bind,pulse,seconds,from:frame(start),to:frame(stop),
      moves:[],actions:[]});
  }
  const main={from:0,to:p.frames,pos:[.5,.5,1],moves:[]};
  const path=[];
  for(const e of events){
    if(e.action==='pointer'){
      const f=frame(e.beat);
      if(path.at(-1)?.frame===f)path.pop();
      path.push({frame:f,pos:e.value});
      continue;
    }
    if(e.action!=='place' && !Object.hasOwn(reactions,e.action))continue;
    const obj=e.key==='stage'?main:ids.get(e.key),f=frame(e.beat);
    check(obj && f>=obj.from && f<obj.to,'Object missing or outside its interval');
    if(e.action==='place'){
      if(obj.moves.at(-1)?.frame===f)obj.moves.pop();
      obj.moves.push({frame:f,pos:e.value});
    }else{
      check(reactions[e.action]===obj.kind,'Action does not belong to this object');
      obj.actions.push({frame:f,action:e.action,value:e.value});
    }
  }
  function place(obj,f){
    const i=obj.moves.findLastIndex(k=>k.frame<=f);
    const a=obj.moves[i]||{frame:obj.from,pos:obj.pos},b=obj.moves[i+1];
    if(!b)return a.pos;
    const t=smooth((f-a.frame)/(b.frame-a.frame));
    return a.pos.map((v,j)=>v+(b.pos[j]-v)*t);
  }
  function sample(o,f){
    const {actions,moves,from,to,...spec}=o;
    const fps=p.score.fps;
    const obj={...spec,pos:place(o,f),age:(f-from)/fps,remaining:(to-f)/fps};
    if(o.kind==='chat'){
      const i=actions.findLastIndex(e=>e.frame<=f);
      obj.messages=actions.slice(Math.max(0,i-5),i+1).map(e=>({
        text:e.value,outgoing:e.action==='send',age:(f-e.frame)/fps}));
      const next=actions[i+1];
      if(next && next.frame-f<=.68*fps)obj.typing=next.action;
    }
    if(o.kind==='post'){
      obj.heart=false;obj.share=false;
      for(const e of actions){
        if(e.frame>f)break;
        if(e.action==='publish'){
          obj.text=e.value;obj.heart=false;obj.share=false;obj.sent=(f-e.frame)/fps;
        }else{obj[e.action]=e.value;obj[e.action+'Age']=(f-e.frame)/fps;}
      }
    }
    if(o.kind==='timer'){
      let cursor=from,elapsed=0;
      obj.running=true;
      for(const e of actions){
        if(e.frame>f)break;
        if(obj.running)elapsed+=e.frame-cursor;
        cursor=e.frame;obj.running=e.value;
      }
      obj.left=Math.max(0,o.seconds-(elapsed+(obj.running?f-cursor:0))/fps);
    }
    return obj;
  }
  function pointer(f){
    const i=path.findLastIndex(k=>k.frame<=f);
    if(i<0)return null;
    const a=path[i],b=path[i+1],age=(f-a.frame)/p.score.fps;
    const span=b && (b.frame-a.frame)/p.score.fps;
    const t=b?smooth(clamp(1-(span-age)/Math.min(.5,span))):0;
    const [x,y]=a.pos;
    const opacity=1-clamp((age-1)*3)*(b?clamp((span-age-.5)*3):1);
    return {x:x+t*((b?.pos[0]??x)-x),y:y+t*((b?.pos[1]??y)-y),click:a.pos[2],age,opacity};
  }
  return f=>({placement:place(main,f),pointer:pointer(f),objects:[...ids.values()]
    .filter(o=>f>=o.from&&f<o.to).map(o=>sample(o,f))});
}

function arrange(score,items){
  check(Array.isArray(items),'Expected object list');
  const next=structuredClone(score),kept=new Set(items.map(o=>o.id));
  const events=(next.performance?.events||[]).filter(e=>
    e.action!=='place'&&!Object.hasOwn(reactions,e.action)||e.key==='stage'||kept.has(e.key));
  next.performance={...next.performance,objects:structuredClone(items),events};
  return next;
}
module.exports={compileObjects,validateCue,arrange};
