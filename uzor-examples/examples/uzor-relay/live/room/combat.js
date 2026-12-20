// Rust owns equipment, inventory, combat timing and the legal choices in both hands.
let hitNote="",hitDeadline=0;
// Preserve offsets through the five original weapons and the paid offer.
// [136,147) grades, [147,235) mods, [235,243) belts, [243,245) selections,
// 245 schema, [246,256) live style and cooldowns. Only gear is persisted.
const combat=new Float32Array(261);
const gunGrade=i=>combat[i<5?128+i:136+i-5];
const gunMod=i=>combat[i<40?16+i:147+i-40];
const meleeGun=w=>w===4||w>=14;
const equipId=(hand,w)=>w<5?hand*5+w:10+hand*11+w-5;
const leftKey=i=>keyName(settings.binding['slot'+i+'0']);
let savedGear,heldFire=0,hudSignature='',gearTab='loadout';
const unitNames=['Ника','Костяк','Курьер','Кузнец','Ион','Ронин','Бастион','Паук','Ловец','Вампир','Старатель','Страж','Ниндзя'];
const unitPerks=['Пистолет +16% урона','Запас здоровья +32','Бег +10%, темп пулемёта +20%','Ракеты +16% урона','Плазма +16% урона','Клинок +16% урона','Броня −18% урона','Трос +0,65 с','Подбор +2 м','Лечение за убийство','Золото 10%','Отражение +0,11 с','Прыгай к стене и держи движение вперёд, чтобы карабкаться'];
const unitColors=['459590','e1dfb6','e75776','e77931','b56fe7','4981e6','daaa43','4fcfcf','91be53','ab4242','e1b4c3','596687','7676c2'];
const gunNames=['Пистолет','Пулемёт','Ракетница','Бластер','Клинок','Магнум','Дробовик','Триада',
 'Иней','Разряд','Кровопика','Жаровня','Сюрикен','Секира','Коса','Молот'];
const gunInfo=['Быстрый одиночный выстрел','Плотная очередь','Взрыв · разбивает лёд','Плазма навылет','Рубит и отражает пули',
 'Пробивает троих · разбивает лёд','Веер из семи дробин','Три пули за выстрел','Замедляет группу на 2,8 с','Молния на пять целей',
 '−3 ОЗ за бросок · +5 за попадание','Поджог по площади · разбивает лёд','Три лезвия · три рикошета',
 'Бросок по дуге · разбивает лёд','Широкий взмах · отражение','Ударная волна · отражение'];
const soundBank=[[220,62,.11],[175,81,.058],[130,32,.24],[810,123,.14],[525,180,.12],[165,38,.22],[132,42,.19],[270,81,.11],
 [1200,680,.23],[380,1470,.12],[315,60,.19],[280,48,.22],[1730,440,.11],[420,132,.23],[680,156,.21],[134,28,.26]];
const tricks=['В голову','Рассечение','Отражение','Раскол','Слайд','В полёте','Рывок','Цепь','Взрыв','Смена рук'];
const handNameAt=i=>(i===0)!==settings.swap?'ЛКМ':'ПКМ';
const mods=['Урон','Темп','Пробитие','Рикошет','Залп','Поджог','Разрывные пули','Скорость пули'];
const swordPerks=['Урон','Темп','Разрубание','Отражение','Дуга удара','Поджог','Взрыв при гибели','Дальность'];
const statName=['Сердце','Турбины','Магнит','Регенерация'];
const statDetail=['+12 здоровья','+3,2% скорости','+0,72 м подбора','+0,34 здоровья в секунду'];
const combatKeys=action=>hall()&&action==='inspect'?11:hall()&&action==='portal'?12:motionBits[action];
function battleRead(dt){
 const revision=combat[71];
 const ptr=wasm.room_battle();
 combat.set(new Float32Array(wasm.memory.buffer,ptr,combat.length));
 if(!dt||!hall())return;
 if(combat[71]!==revision&&!physical.replaying)persist();
 const bits=combat[70];
 if(bits&448){
   hitNote=bits&256?'Взрывная голова':bits&128?'Критический удар':'В голову';
   hitDeadline=performance.now()+360;
 }
 if(bits&&!physical.replaying)battleSound(bits);
}
function battleSound(bits){
 if(!settings.volume)return;
 try{
  audio??=new AudioContext();
  const t=audio.currentTime,osc=audio.createOscillator(),gain=audio.createGain();
  const [a,b,life]=bits&32?[680,1520,.13]:bits&8?[740,1120,.12]:bits&4?[153,44,.22]:
    bits&16?[240,620,.12]:bits&2?[220,90,.075]:bits&512?[620,1760,.23]:soundBank[combat[combat[66]?1:2]];
  osc.type=bits&40?'sine':bits&4?'sawtooth':'triangle';
  osc.frequency.setValueAtTime(a,t);osc.frequency.exponentialRampToValueAtTime(b,t+life);
  gain.gain.setValueAtTime(settings.volume*.0016,t);
  gain.gain.exponentialRampToValueAtTime(.0001,t+life);
  osc.connect(gain).connect(devSession?devMix():audio.destination);osc.start(t);osc.stop(t+life+.005);
 }catch{}
}
function battleHud(){
 const hud=$('arenaHud');
 hud.hidden=!playing()||!hall()||!!s[89];
 $('cross').classList.toggle('confirm',!hud.hidden&&combat[69]>0);
 if(hud.hidden)return;
 const c=combat,health=Math.max(0,Math.ceil(c[56])),t=Math.max(0,Math.ceil(180-c[58]));
 const clock=Math.floor(t/60)+':'+String(t%60).padStart(2,'0');
 const up=keyName(settings.binding.gear0);
 const toast=['','Вход установлен','Пара связана','Целься в бирюзовую сетку','Характеристика · '+up,'Золото +1','Арена зачищена',lootName(c),lootName(c)+' · ◆ +1','Мало здоровья для кровопики','Смотритель призван','Смотритель повержен · оружие на полу'][c[72]];
 const hint=toast||(c[259]?'Подъём':'')||(performance.now()<hitDeadline?hitNote:c[76]?'Трос':c[77]?'Скольжение':s[87]?'Бег по стене':c[79]?'Чисто':c[7]?up+' · Характеристики':'');
 const stamp=[health,t,hint,c[59],c[60],c[1],c[2],c[3],c[4],c[5],c[6],c[7],c[57],c[243],c[244],c[256],Math.ceil(c[257]*100),c[246],c[247],settings.swap].join();
  const bar=$('styleBar');
  bar.hidden=c[249]===0;
  if(!bar.hidden)bar.style.setProperty('--chain',Math.min(1,c[249]/3.2));
 hud.style.setProperty('--pain',Math.min(0.65,c[68]*1.3));
 if(hudSignature===stamp)return;
 hudSignature=stamp;
 $('combatLife').textContent=health;
 $('healthLine').style.width=100*health/c[57]+'%';
 $('xpLine').style.width=100*c[5]/(5+2*c[6])+'%';
 $('combatLoot').textContent='УР '+(1+c[6])+'    ◆ '+c[3]+'   ● '+c[4];
 $('combatTime').textContent=(t?clock:'00:00')+'    × '+c[59]+'   /   '+c[60]+' в бою';
 $('combatHint').textContent=hint;
 $('warden').hidden=c[256]!==2;
 $('warden').textContent='СМОТРИТЕЛЬ   '+Math.ceil(c[257]*100)+'%';
 $('warden').style.setProperty('--hp',(100*c[257])+'%');
 $('combatGuns').textContent=[0,1].map(i=>(i?'↕ '+(1+c[244]):leftKey(c[243]))+'  '+handNameAt(i)+' '+gunNames[c[1+i]]).join('    ');
 if(c[249]){
   const rank=['D','C','B','A','S','S+'][Math.min(5,Math.floor(c[247]/4))];
   $('styleRank').textContent=rank;
   $('styleCount').textContent='×'+c[247]+'　'+c[246]+' оч.';
   const labels=tricks.filter((name,j)=>c[250]&(1<<j));
   const paid=c[246]%750<c[251];
   $('styleText').textContent=(labels.slice(0,3).join(' · ')||'Серия')+'  +'+c[251]+(paid?'   ◆ +2'+(c[252]%5?'':'  ● +1'):'');
 }
}
const tierNames=['—','F','E','D','C','B','A','S'];
const tierInk=['#ada6b8','#d2c7b8','#9ce998','#72f0da','#8dc3ff','#e1a3ff','#ffbf5b','#ff7560'];
const boons=[
 ['Точный глаз','+5% к шансу критического удара'],['Панцирь','−4,5% входящего урона'],
 ['Стойка','+18 мс к окну отражения'],['Пружина','+0,12 м/с к импульсу прыжка'],
 ['Длинный трос','+1,6 м длины и +0,12 с тяги'],['Жатва','+1 здоровья за убийство'],
 ['Фортуна','+1% к шансу золота'],['Фазовый шаг','−32 мс к задержке портала']
];
const relics=[
 ['Взрывная голова','Крит в голову наносит соседним врагам 50% урона. Ранг расширяет радиус.'],
 ['Осколок льда','Крит замедляет врага на 0,38 с за ранг.'],
 ['Зеркальный оберег','Отбитый снаряд наносит на 12 урона больше за ранг.'],
 ['Амулет истока','Подбор души лечит на 0,45 здоровья за ранг.'],
 ['Пепельная свеча','Горящий враг при гибели наносит вокруг 14 урона за ранг.'],
 ['Тотем огня','Прямое попадание ракеты поджигает цель на 0,48 с за ранг.'],
 ['Двойник','Каждый ранг даёт 7% шанса получить ещё одну душу.'],
 ['Печать тишины','Каждый ранг снижает урон снарядов на 5,7%.']
];
const rankMark=n=>n?'<em class="grade" style="color:'+tierInk[n]+'">'+tierNames[n]+'</em>':'';
const lootName=c=>{
 const k=c[89],name=k>=16?gunNames[k-11]:k>=7&&k<15?relics[k-7][0]:gunNames[k-2];
 return name?name+'  '+tierNames[c[90]]:'';
};
const modDetail=['+19% урона','+10% темпа','Ещё одна цель','Ещё один отскок','Ещё один снаряд','Поджечь цель','Удар по площади','+9% скорости'];
const bladeDetail=['+19% урона','+10% темпа','Ещё одна цель','+9 мс защиты','Шире взмах','Поджечь цель','Взрыв при гибели','+33 см дальности'];
let smithGun=0;
function gearMenu(tab=gearTab){
 const c=combat,points=c[7];
 if(hall()&&!['stats','weapons','relics'].includes(tab))tab='weapons';
 gearTab=tab;
 const titles={loadout:'Боец',weapons:'Оружие',stats:'Характеристики',shop:'Мастерская',perks:'Перки',relics:'Реликвии'};
 const tabs=(hall()?['stats','weapons','relics']:['loadout','weapons','stats','shop','perks','relics']).map(k=>
   btn('shelf:'+k,titles[k]+(k==='stats'&&points?' +'+points:''),k===tab?'primary':'')).join('');
 const head='<div class="armRack tabs">'+tabs+'</div>';
 const gunLabel=i=>gunNames[i]+rankMark(gunGrade(i));
 const caption=t=>'<p class="rackNote">'+t+'</p>';
 let html='';
 if(tab==='loadout'){
   html='<div class="units">'+unitNames.map((name,i)=>btn('unit:'+i,'<i style="background:#'+unitColors[i]+'"></i>'+name,i===c[0]?'equipped':'')).join('')+'</div>'+
      caption('Особенность бойца　·　'+unitPerks[c[0]])+
      '<div class="armRack"><b>'+gunLabel(c[1])+'　/　'+gunLabel(c[2])+'</b>'+btn('shelf:weapons','Сменить оружие')+'</div>';
 }else if(tab==='weapons'){
   html='<div class="belts">'+[0,1].map(hand=>'<div><b>'+handNameAt(hand)+'</b>'+[0,1,2,3].map(i=>
     btn('belt:'+(hand*4+i),'<small>'+(hand?'↕ '+(i+1):leftKey(i))+'</small>'+gunNames[c[235+hand*4+i]],i===c[243+hand]?'equipped':'')).join('')+'</div>').join('')+'</div>'+
     caption('Выбери ячейку, затем руку рядом с оружием. В бою слева — клавиши, справа — колесо.')+
     '<div class="gunList">'+gunNames.map((name,i)=>'<div><div><b>'+gunLabel(i)+'</b><small>'+gunInfo[i]+'</small></div>'+
       [0,1].map(hand=>btn('equip:'+equipId(hand,i),hand?'П':'Л',i===c[1+hand]?'equipped':'')).join('')+'</div>').join('')+'</div>'+
     caption(keyName(settings.binding.boss0)+' · Вызвать Смотрителя один раз за попытку. За победу — оружие случайного ранга.')+
     caption('Ранг с трофея даёт +8% урона за ступень. Клинок, коса и молот разбивают лёд и отражают снаряды в течение 0,34 с после взмаха. Серия даёт 2 души за каждые 750 очков и монету за каждые 3750.');
 }else if(tab==='stats'){
   html=caption(points?'Доступно очков　'+points+'　·　Выбери одну характеристику за уровень.':'До нового уровня　◆ '+(5+c[6]*2-c[5]))+
    '<div class="upgrades">'+statName.map((n,i)=>btn('stat:'+i,n+' · '+c[8+i]+'<small>'+statDetail[i]+'</small>',points&&c[8+i]<60?'equipped':'poor')).join('')+'</div>'+
    caption('Собранные души дают опыт и остаются в кошельке. Траты в мастерской сохраняют накопленный опыт.');
 }else if(tab==='shop'){
   const w=smithGun;
   html='<div class="armRack">'+gunNames.map((_,i)=>btn('smith:'+i,gunLabel(i),w===i?'equipped':'')).join('')+'</div>'+
    '<div class="upgrades">'+(meleeGun(w)?swordPerks:mods).map((name,i)=>{
       const slot=w*8+i,n=gunMod(slot),price=(i<2?4:6)+n*3,limit=c[91+i];
       return btn('buy:'+slot,name+'　'+n+'<small>'+(meleeGun(w)?bladeDetail:modDetail)[i]+'</small><b>'+
        (n>=limit?'Максимум':'◆ '+price)+'</b>',n<limit&&price<=c[3]?'':'poor')
    }).join('')+'</div>'+caption('Только за души. Улучшение останется на этой модели при смене бойца и подборе более редкой версии.');
 }else if(tab==='perks'){
   if(c[13]){
      html=caption('Сундук оплачен. Возьми один перк из трёх. Выбор сохранится, если уйти.')+
        '<div class="upgrades offer">'+[0,1,2].map(j=>{
           const k=c[133+j];
           return btn('draft:'+(j+1),boons[k][0]+'<small>'+boons[k][1]+'</small><b>Взять · '+(c[112+k]+1)+'</b>')
        }).join('')+'</div>';
   }else{
      const enough=boons.filter((_,k)=>c[112+k]<10).length>=3;
      html='<div class="armRack">'+btn('draft:0','Открыть сундук　● 1',c[4]&&enough?'primary':'poor')+
       '<span>'+(enough?'Три случайных перка. Выбери один.':'Коллекция собрана')+'</span></div>';
   }
   html+='<div class="relicGrid">'+boons.map(([n,d],i)=>c[112+i]?'<div><b>'+n+' × '+c[112+i]+'</b><small>'+d+'</small></div>':'').join('')+'</div>';
 }else{
   html=caption('Ищи тотемы и амулеты у врагов и в ящиках на аренах. Сохраняется лучший ранг от F до S. Повторы дают душу.')+
    '<div class="relicGrid">'+relics.map(([n,d],i)=>'<div class="'+(c[120+i]?'ownedRelic':'')+'"><b>'+rankMark(c[120+i])+n+'</b><small>'+d+'</small></div>').join('')+'</div>';
 }
 show('gear',unitNames[c[0]]+'    /    УРОВЕНЬ '+(1+c[6])+'    /    ◆ '+c[3]+'    ● '+c[4],titles[tab],head+html);
 for(const button of $('body').querySelectorAll('button.poor'))button.disabled=true;
}
function gearAction(id,v){
 if(id==='gear')return gearMenu(combat[7]?'stats':hall()?'weapons':'loadout');
 if(id==='shelf'){if(v==='shop')smithGun=combat[1];return gearMenu(v)}
 if(id==='smith'){smithGun=Number(v);return gearMenu('shop')}
 const cmd={unit:30,equip:31,stat:32,buy:33,draft:34,belt:35}[id];
 step(cmd,Number(v));hudSignature='';
 if(id==='stat'&&!combat[7]&&hall()){close();return}
 gearMenu();
}
// PIT RADIO mixes an in-world camera and the live pattern into a local stream.
// The source is always the game. There is no request for a webcam or desktop.
const pads=[0x11,0x44,0xaa,0x91];
let broadcast=null;
function radioWindow(){
 $('local').innerHTML='<section id="pit"><canvas width="848" height="384" id="program"></canvas><div id="mixPads"></div><footer>'+
    '<button id="onAir" data-act="onAir">▶ В эфир</button><button id="recPit" data-act="recPit">Запись</button>'+'<span id="airInfo">Локальный эфир · 124 BPM</span></footer></section>';
 updatePads();paintProgram(performance.now());
 $('local').scrollTop=0;
}
function updatePads(){
 const pad=$('mixPads');
 pad.innerHTML=['Бочка','Малый','Хэт','Бас'].map((n,r)=>'<span>'+n+'</span>'+
   Array.from({length:8},(_,j)=>btn('beat:'+(8*r+j),String(j+1),pads[r]&(1<<j)?'lit':'')).join('')).join('');
}
function radioHit(r,i){
 if(!audio||!broadcast)return;
 const t=audio.currentTime,osc=audio.createOscillator(),v=audio.createGain();
 const pitch=[154,277,6124,[98,123,98,165,196,147,123,82][i]][r];
 const span=[.22,.13,.046,.2][r];
 osc.type=['sine','triangle','square','sawtooth'][r];
 osc.frequency.setValueAtTime(pitch,t);osc.frequency.exponentialRampToValueAtTime([44,118,3343,pitch*.99][r],t+span);
 v.gain.setValueAtTime([.33,.16,.018,.065][r]*settings.volume*.013,t);
 v.gain.exponentialRampToValueAtTime(.00001,t+span);
 osc.connect(v);v.connect(devSession?devMix():audio.destination);
 if(broadcast.mix)v.connect(broadcast.mix);
 osc.start(t);osc.stop(t+span+.01);
}
function pitStop(){
 const b=broadcast;broadcast=null;
 if(!b)return;
 if(b.rec?.state==='recording')b.rec.stop();
 for(const track of b.stream?.getTracks()||[])track.stop();
 b.mix?.disconnect();
 if($('onAir')){$('onAir').textContent='▶ В эфир';$('recPit').textContent='Запись'}
}
function radioAction(id,v){
 if(id==='beat'){
    const n=Number(v),row=n>>3; pads[row]^=1<<(n%8);
    updatePads();paintProgram(performance.now());return;
 }
 if(id==='recPit'){
   if(!broadcast)radioAction('onAir');
   const b=broadcast;
   if(!b?.stream||!window.MediaRecorder){$('airInfo').textContent='Запись недоступна';return}
   if(b.rec?.state==='recording'){b.rec.stop();return}
   try{
     const chunks=[],rec=new MediaRecorder(b.stream,{videoBitsPerSecond:1500000});
     b.rec=rec;
     rec.ondataavailable=e=>{if(e.data.size)chunks.push(e.data)};
     rec.onstop=()=>{
        clearTimeout(deadline);
        if(b===broadcast)$('recPit').textContent='Запись';
        if(!chunks.length)return;
        const a=document.createElement('a');
        a.href=URL.createObjectURL(new Blob(chunks,{type:rec.mimeType}));
        a.download='PIT-207.'+(rec.mimeType.includes('mp4')?'mp4':'webm');
        a.click();setTimeout(()=>URL.revokeObjectURL(a.href),2000)
     };
     rec.start(500);
     const deadline=setTimeout(()=>{if(rec.state==='recording')rec.stop()},30000);
     $('recPit').textContent='■ Сохранить';return;
   }catch{$('airInfo').textContent='Запись недоступна';return}
 }
 if(broadcast){
    pitStop();paintProgram(performance.now());$('airInfo').textContent='Локальный эфир · 124 BPM';return;
 }
 audio??=new AudioContext();audio.resume().catch(()=>{});
 let stream,mix;
 try{
   stream=$('program').captureStream?.(12);
   mix=stream&&audio.createMediaStreamDestination();
 }catch{for(const t of stream?.getTracks()||[])t.stop();stream=null}
 if(mix)stream.addTrack(mix.stream.getAudioTracks()[0]);
 broadcast={stream,mix,start:audio.currentTime,beat:-1,paint:0};
 $('onAir').textContent='■ Стоп';
}
function tickPit(now){
 const b=broadcast;
 if(!b)return;
 const index=Math.floor((audio.currentTime-b.start)*124/30);
 if(b.beat!==index){
   b.beat=index;
   for(let r=0;r<4;r++)if(pads[r]&(1<<(index%8)))radioHit(r,index%8);
   $('airInfo').textContent='● LIVE　'+Math.floor(index*30/124)+' с　/　124 BPM';
 }
 if(now-b.paint>=82){paintProgram(now);b.paint=now}
}
function paintProgram(now){
 const surface=$('program'),g=surface.getContext('2d'),n=broadcast?broadcast.beat%8:-1;
 g.fillStyle='#141329';g.fillRect(0,0,848,384);
 g.font='900 30px Consolas, monospace';g.fillStyle='#fff0c1';g.fillText('PIT RADIO',28,43);
 g.font='bold 17px Consolas, monospace';g.fillStyle=broadcast?'#ff785f':'#a191ae';
 g.fillText(broadcast?'●  LIVE   /   207':'○  PREVIEW',668,40);
 g.fillStyle='#26243b';g.fillRect(24,64,481,276);
 const colors=['#ff7651','#ffbc66','#a4f6df','#af91f5'];
 for(let i=0;i<8;i++){
   for(let r=0;r<4;r++){
     const x=38+57*i,y=88+58*r;
     g.fillStyle=pads[r]&(1<<i)?colors[r]:'#39364e';g.fillRect(x,y,52,53);
     if(n===i){g.strokeStyle='#fffde3';g.lineWidth=3;g.strokeRect(x,y,52,53)}
   }
 }
 g.fillStyle='#fff0ce';g.font='17px Consolas, monospace';g.fillText('01  /  STEP SEQUENCER',26,366);g.fillText('02  /  ROOM CAM',525,366);
 draw(s,now/1000,false,'radio');
 const src=draw.output(),sw=Math.min(src.width,src.height*1.1);
 g.drawImage(src,(src.width-sw)/2,0,sw,src.height,520,64,304,276);
 if(settings.monitor&&!direct)deskLayout();
}
