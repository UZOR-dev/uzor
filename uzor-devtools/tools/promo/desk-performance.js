// The same intents drive agent, preview and film. Touch coordinates are
// converted once to the score's native output pixels.
const scoreEngine=getModule('../../../uzor-framework/js/performance.cjs');
const historyKeys=[];
let editingTrack='kick',drag=null;
const viewTitles={art:'Кадр',amp:'Усилитель',drums:'Пэды',code:'Функции',phone:'Телефон',tablet:'Планшет',desktop:'Десктоп',empty:'Сцена'};
function performanceStatus(){
  if(!p.performance || !paint.state)return;
  const s=paint.state;
  el('wall').value=s.background;
  for(const a of el('views').children)a.setAttribute('aria-pressed',a.dataset.view===s.view);
  const j=scoreEngine.catalogue.tracks.indexOf(editingTrack);
  if(document.activeElement!==el('formula'))el('formula').value=s.program[j];
  el('step').textContent=pad(s.bar+1)+' · '+pad(s.step+1);
  el('tools').hidden=!scoreEngine.catalogue.devices.includes(s.view);
  el('turn').disabled=s.view==='desktop';
  el('shade').setAttribute('aria-pressed',s.shade);
  el('revert').disabled=!historyKeys.length;
  const hint=el('tip');
  const inside=el('tools').hidden?s.view:s.open;
  hint.textContent=s.shade?'Вверх — закрыть шторку. Перетащите ползунок яркости.':
    ({amp:'Потяните ручку вверх или вниз. Нижние кнопки меняют ритм бочки.',
      code:'Нажмите на функцию, чтобы изменить её. Клетки переключают шаги.',
      drums:'Нажмите на пэд, чтобы изменить шаг. Shift с нажатием ставит акцент.',
      empty:'Добавьте объект через «Монтаж». Потяните карточку за заголовок.',
      art:'Окно можно двигать за свободное место. Потяните карточку за заголовок.'})[inside]||
    'Смахните вниз для шторки, вверх для обзора или вбок для смены приложения.';
}
function drawPerformance(){
  if(cropping){cropPreview();return;}
  const input=!clip.hidden && clip.readyState>=2?clip:undefined;
  const paused=!source?{...p.performance.at(frame),paused:true,pull:false,entrance:false}:null;
  screenCtx.drawImage(paint(frame,input,paused),0,0);
  performanceStatus();
}
function applyPerformance(next,sound){
  const nextPlan=plan(next);
  score=next;p=nextPlan;paint=stage(p,signals,levels);
  display(frame,true);
  if(sound)remix();
}
function changePerformance(event,atFrame=frame){
  try{
    const next=scoreEngine.atFrame(p,atFrame,event);
    commitScene(next,['pattern','knob','power','fader'].includes(event.action));
    el('message').textContent='Кадр '+atFrame+'  ·  '+(event.key||event.action);
  }catch(e){el('message').textContent=e.message;}
}
function selectTrack(key,focus=false){
  editingTrack=key;el('voice').value=key;
  const i=scoreEngine.catalogue.tracks.indexOf(key);
  el('formula').value=paint.state.program[i];
  if(focus){el('formula').focus();el('formula').select();}
}
function wirePerformance(){
  if(!p.performance)return;
  el('performance').hidden=false;
  el('screen').classList.add('performance');
  wireScene();
  for(const [key,name] of Object.entries(viewTitles)){
    const b=make('button',el('views'),name);b.dataset.view=key;
    b.onclick=()=>changePerformance({action:'view',value:key});
  }
  for(const k of scoreEngine.catalogue.tracks)el('voice').add(new Option(k,k));
  el('voice').onchange=()=>selectTrack(el('voice').value);
  el('apply').onclick=()=>{
    try{
      const value=el('formula').value.trim();
      scoreEngine.pattern(value);
      changePerformance({action:'pattern',key:editingTrack,value});
    }catch{el('message').textContent='Пример ритма — euclid(5,2)';}
  };
  el('formula').onkeydown=e=>{if(e.key==='Enter'){e.preventDefault();el('apply').click();}};
  el('revert').onclick=()=>{
    flushPointer();
    const prev=historyKeys.pop();
    if(prev){applyPerformance({...score,performance:prev.value},prev.sound);if(tab===6)showPanel();el('message').textContent='Правка отменена';}
  };
  for(const [k,id] of Object.entries({startHome:'open.home',recent:'open.recent',turn:'rotate',shade:'shade'}))
    el(k).onclick=()=>changePerformance(scoreEngine.intent(paint.state,id));
  const xy=e=>{
    const r=art.getBoundingClientRect();
    return [(e.clientX-r.left)*art.width/r.width,(e.clientY-r.top)*art.height/r.height];
  };
  const hit=([x,y])=>paint.targets.findLast(({rect:[l,t,w,h]})=>x>=l&&y>=t&&x<l+w&&y<t+h);
  art.onpointerdown=e=>{
    if(drag||!e.isPrimary || e.button!==0)return;
    const pos=xy(e),item=hit(pos);
    drag={pos,item,state:paint.state,frame,old:score.performance,keys:new Map()};
    if(!cropping)tracePointer(pos,true);
    art.setPointerCapture(e.pointerId);
  };
  function dragValue(d,pos){
    const t=d.item;
    const v=t.id==='brightness'?(pos[0]-t.rect[0])/t.rect[2]:
      t.id.includes('.fader.')?(1-(pos[1]-t.rect[1])/t.rect[3])*2:
      t.value+(d.pos[1]-pos[1])*(t.max-t.min)/(art.height*.36);
    return +Math.max(t.min,Math.min(t.max,v)).toFixed(2);
  }
  art.onpointermove=e=>{
    const pos=xy(e);
    if(cropping){if(drag)cropPreview(drag.pos,pos);return;}
    if(source)tracePointer(pos,false);
    if(!drag){
      const item=hit(pos);
      art.style.cursor=item?.id.endsWith('.place')?'grab':item?.id.startsWith('knob.')||item?.id.includes('.fader.')?'ns-resize':item?.id==='brightness'?'ew-resize':
        item && item.id!=='surface.window'?'pointer':'default';
      return;
    }
    const {item,state}=drag;
    const move=placement(drag,pos);
    if(item?.min===undefined&&!move)return;
    const temp={...state,amp:{...state.amp},faders:{...state.faders}};
    let value;
    if(move){
      value=move.value;
      if(move.key==='stage')temp.placement=value;
      else temp.objects=state.objects.map(o=>o.id===move.key?{...o,pos:value}:o);
    }else{
      value=dragValue(drag,pos);
      if(item.id==='brightness')temp.brightness=value;
      else if(item.id.includes('.fader.'))temp.faders[item.id.split('.').at(-1)]=value;
      else temp.amp[item.id.split('.')[1]]=value;
    }
    if(source)drag.keys.set(frame,move||scoreEngine.intent(state,item.id,value));
    screenCtx.drawImage(paint(frame,!clip.hidden&&clip.readyState>=2?clip:undefined,temp),0,0);
    el('message').textContent=(move?.key||item.id)+'   '+value;
  };
  art.onpointercancel=()=>{drag=null;display(frame);};
  art.onpointerup=e=>{
    const d=drag;drag=null;
    if(!d)return;
    if(cropping){finishCrop(d.pos,xy(e));return;}
    if(d.old!==score.performance){display(frame);return;}
    const pos=xy(e), dx=pos[0]-d.pos[0],dy=pos[1]-d.pos[1];
    const id=d.item?.id;
    const deviceView=scoreEngine.catalogue.devices.includes(d.state.view);
    try{
      const move=placement(d,pos);
      if(d.item?.min!==undefined||move){
        const event=move||scoreEngine.intent(d.state,id,dragValue(d,pos));
        if(d.keys.size){
          d.keys.set(frame,event);
          const [[first,initial],...rest]=[...d.keys];
          const base=scoreEngine.atFrame(p,first,initial);
          const events=rest.map(([f,v])=>({...v,beat:p.performance.at(f).beat}));
          commitScene(events.length?scoreEngine.record(base,events):base,['knob','fader'].includes(event.action));
        }else changePerformance(event,d.frame);
      }else if(id?.startsWith('object.')||id?.startsWith('transport.')){
        clickObject(d,pos,e.shiftKey);
      }else if(deviceView && Math.max(Math.abs(dx),Math.abs(dy))>art.height*.065){
        const dir=Math.abs(dx)>Math.abs(dy)?(dx<0?'left':'right'):(dy<0?'up':'down');
        changePerformance(scoreEngine.gesture(d.state,dir),d.frame);
      }else if(id && id===hit(pos)?.id){
        if(id.startsWith('pattern.'))selectTrack(id.split('.')[1],true);
        else if(id==='surface.window')el('message').textContent='Здесь проигрывается запись';
        else changePerformance(scoreEngine.intent(d.state,id,e.shiftKey&&id.startsWith('cell.')?2:undefined),d.frame);
      }
    }catch(e){el('message').textContent=e.message;}
  };
  clip.onseeked=()=>{if(!source)drawPerformance();};
  drawPerformance();
}
