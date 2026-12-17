// Editing commands use the same event and property validation as JSONL.
const objectNames={chat:'Чат',post:'Пост',player:'Плеер',timer:'Таймер',mixer:'Микшер',phrase:'Код ритма',
  tape:'Дорожка',timeline:'Монтажная линейка',panel:'Фрагмент окна',caption:'Титр'};
const wallNames={clear:'По партитуре',rack:'Ручки',notation:'Код и шаги',tape:'Дорожки',mesh:'Объёмная сетка'};
let selectedObject='stage',recording=false,cropping=false;
const pointerKeys=new Map();
const notice=msg=>el('message').textContent=msg;
function commitScene(next,sound=false){
  const previous={value:score.performance,sound};
  if(pointerKeys.size)next=scoreEngine.record(next,[...pointerKeys.values()]);
  applyPerformance(next,sound);
  pointerKeys.clear();
  historyKeys.push(previous);
  if(historyKeys.length>128)historyKeys.shift();
  performanceStatus();
}
function tracePointer(pos,click){
  if(!recording || (pointerKeys.get(frame)?.value[2] && !click))return;
  const unit=n=>+Math.min(1,Math.max(0,n)).toFixed(5);
  pointerKeys.set(frame,{beat:p.performance.at(frame).beat,action:'pointer',
    value:[unit(pos[0]/art.width),unit(pos[1]/art.height),click]});
}
function flushPointer(){
  if(!pointerKeys.size)return;
  try{commitScene(score);notice('Траектория записана');}
  catch(e){notice(e.message);}
}
function resetScene(){
  pointerKeys.clear();recording=cropping=false;selectedObject='stage';
  el('record').setAttribute('aria-pressed',false);
  el('region').textContent='Вырезать панель';
}
function placement(d,pos){
  const id=d.item?.id;
  if(!id?.endsWith('.place') && id!=='surface.window')return;
  if(id==='surface.window' && d.state.view!=='art')return;
  const key=id==='surface.window'?'stage':id.split('.')[1];
  const base=key==='stage'?d.state.placement:d.state.objects.find(o=>o.id===key).pos;
  const z=Math.min(art.width/1600,art.height/900);
  if(Math.hypot(pos[0]-d.pos[0],pos[1]-d.pos[1])<4*z)return;
  const value=base.map((v,i)=>i===2?v:+Math.min(2,Math.max(-1,v+(pos[i]-d.pos[i])/([1600,900][i]*z))).toFixed(4));
  return {action:'place',key,value};
}
function openScene(id){
  selectedObject=id;tab=6;showPanel();plot();
}
function clickObject(d,pos,accent){
  const id=d.item.id,parts=id.split('.');
  const key=parts[1],action=parts[2];
  if(parts.includes('transport')){
    const name=parts.at(-1);
    if(name==='play')el('play').click();
    else if(name==='seek'){
      const [x,,w]=d.item.rect;seek(Math.round((pos[0]-x)/w*(p.frames-1)));
    }else seek(p.cues[scene+(name==='prev'?-1:1)]?.frame??0);
  }else if(['place','receive','send','publish'].includes(action)){
    openScene(key);
    if(action!=='place'){
      el('bodyText').focus();
      notice('Введите текст и выберите действие в панели монтажа');
    }
  }else if(action==='pattern')selectTrack(parts[3],true);
  else changePerformance(scoreEngine.intent(d.state,id,accent && action==='cell'?2:undefined),d.frame);
  flushPointer();
}
function setObjects(list,selectId){
  try{
    commitScene(scoreEngine.arrange(score,list));
    openScene(selectId);
    notice('Композиция сохранена в проекте');
  }catch(e){notice(e.message);}
}
function addObject(kind,crop){
  const list=score.performance.objects||[];
  let n=1;
  while(list.some(o=>o.id===kind+n))n++;
  const id=kind+n,start=p.performance.at(frame).beat;
  const item={kind,id,start,title:objectNames[kind],pos:[.5,.5,1]};
  if(crop)item.crop=crop;
  if(kind==='timer')item.seconds=Math.max(1,Math.ceil((p.frames-frame)/score.fps));
  if(['mixer','timeline','panel','caption'].includes(kind))item.pulse=0;
  setObjects([...list,item],id);
}
function cropPreview(a,b){
  const c=screenCtx;
  c.fillStyle='#0c0e16';c.fillRect(0,0,art.width,art.height);
  if(clip.readyState>=2)c.drawImage(clip,0,0,art.width,art.height);
  if(!a)return;
  c.fillStyle='#ffae7625';c.fillRect(...a,b[0]-a[0],b[1]-a[1]);
  c.strokeStyle='#ffbc88';c.lineWidth=4;c.strokeRect(...a,b[0]-a[0],b[1]-a[1]);
}
function endCrop(){
  cropping=false;
  el('region').textContent='Вырезать панель';
  art.style.cursor='default';drawPerformance();
}
function finishCrop(a,b){
  const [x,y]=a.map((v,i)=>Math.min(1,Math.max(0,v/[art.width,art.height][i])));
  const [u,v]=b.map((v,i)=>Math.min(1,Math.max(0,v/[art.width,art.height][i])));
  endCrop();
  if(Math.abs(x-u)<.01||Math.abs(y-v)<.01){notice('Область слишком мала');return;}
  addObject('panel',[Math.min(x,u),Math.min(y,v),Math.abs(u-x),Math.abs(v-y)]);
}
function wireScene(){
  el('mount').hidden=false;
  for(const [key,name] of Object.entries(wallNames))el('wall').add(new Option(name,key));
  el('wall').value=paint.state.background;
  el('wall').onchange=()=>changePerformance({action:'background',value:el('wall').value});
  el('composition').onclick=()=>openScene(selectedObject);
  el('record').onclick=()=>{
    recording=!recording;
    el('record').setAttribute('aria-pressed',recording);
    if(!recording)flushPointer();
    notice(recording?'Запись курсора включена. Запустите сцену и двигайте мышью в кадре.':'Запись курсора выключена');
  };
  el('save').addEventListener('click',flushPointer,true);
  el('region').hidden=!footage;
  el('region').onclick=()=>{
    if(cropping){endCrop();return;}
    if(clip.readyState<2){notice('Дождитесь загрузки записи');return;}
    stop();cropping=true;art.style.cursor='crosshair';el('region').textContent='Отмена';
    notice('Обведите фрагмент исходного окна мышью. Esc — выход.');
    cropPreview();
  };
}
function scenePanel(){
  const list=score.performance.objects||[];
  const items=make('div',panel,'','edit');
  const catalogue=select(items,Object.entries(objectNames),'chat',()=>{});
  catalogue.setAttribute('aria-label','Тип объекта');
  make('button',items,'Добавить','primary').onclick=()=>addObject(catalogue.value);
  const obj=list.find(o=>o.id===selectedObject);
  if(!obj)selectedObject='stage';
  const options=[['stage','Основной кадр'],...list.map(o=>[o.id,objectNames[o.kind]+' / '+o.id])];
  const chosen=select(items,options,selectedObject,openScene);
  chosen.className='wide';chosen.setAttribute('aria-label','Объект');
  const state=paint.state;
  const live=obj?state.objects.find(o=>o.id===obj.id):null;
  if(obj && !live){
    make('button',items,'К началу объекта','wide').onclick=()=>{seek(p.frame(obj.start||0),false);showPanel();};
  }
  const input=(name,value,wide=false,numeric=false)=>{
    const label=make('label',items,name,wide?'wide':'');
    const field=make('input',label);field.value=value;
    if(numeric){field.type='number';field.step='any';}
    return field;
  };
  const key=selectedObject;
  const initial=obj?(live?.pos||obj.pos||[.5,.5,1]):state.placement;
  const scale=input('Масштаб',initial[2],false,true);
  make('button',items,'Ключ размера').onclick=()=>{
    const now=obj?paint.state.objects.find(o=>o.id===key)?.pos:paint.state.placement;
    if(!now){notice('Перейдите к объекту на линейке');return;}
    changePerformance({action:'place',key,value:[now[0],now[1],+scale.value]});
  };
  if(!obj){
    make('p',panel,'Добавьте чат, вырезку окна, титр или рабочий прибор. Перетащите объект за фон или заголовок. Перемещения пишутся на текущей доле.');
    return;
  }
  const start=input('Вход · доля',obj.start??0,false,true);
  const end=input('Выход · доля',obj.end??score.bars*4,false,true);
  const plane=select(items,[['front','Перед окном'],['back','За окном']],obj.plane||'front',()=>{});
  const bind=select(items,scoreEngine.catalogue.signals.map(k=>[k,labels[k]]),obj.bind||'hit',()=>{});
  plane.setAttribute('aria-label','План');bind.setAttribute('aria-label','Сигнал движения');
  const pulse=input('Отклик · 0–0.4',obj.pulse??.025,false,true);
  const opacity=input('Видимость · 0–1',obj.opacity??1,false,true);
  let title,subtitle,body,seconds;
  if(!['timer','panel'].includes(obj.kind))title=input('Название',obj.title||'',true);
  if(['player','chat','post'].includes(obj.kind))subtitle=input('Подпись',obj.subtitle||'',true);
  if(obj.kind==='timer')seconds=input('Секунды',obj.seconds??60,true,true);
  if(['chat','post','caption'].includes(obj.kind)){
    body=input('Текст',obj.kind==='caption'?obj.text||'':'',true);body.id='bodyText';body.maxLength=180;
    const actions=obj.kind==='chat'?[['receive','Входящее'],['send','Отправить']]:
      obj.kind==='post'?[['publish','Пост в кадр']]:[];
    for(const [action,name] of actions){
      make('button',items,name).onclick=()=>{
        if(!body.value.trim()){notice('Введите текст');return;}
        const before=score.performance;
        changePerformance({action,key,value:body.value.trim()});
        if(before!==score.performance)body.value='';
      };
    }
  }
  make('button',items,'Применить','primary').onclick=()=>{
    const value={...obj,start:+start.value,end:+end.value,plane:plane.value,bind:bind.value,
      pulse:+pulse.value,opacity:+opacity.value};
    for(const [k,field] of [['title',title],['subtitle',subtitle],['text',obj.kind==='caption'?body:null]]){
      if(field?.value.trim())value[k]=field.value.trim();else if(field)delete value[k];
    }
    if(seconds)value.seconds=+seconds.value;
    setObjects(list.map(o=>o.id===key?value:o),key);
  };
  make('button',items,'Удалить').onclick=()=>setObjects(list.filter(o=>o.id!==key),'stage');
  make('p',panel,'Перетаскивайте карточку за заголовок. «Ключ размера» ставит точку анимации. Кнопки в кадре работают. Сообщения и реакции остаются в проекте.');
}
