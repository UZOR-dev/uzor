// Rust owns equipment, inventory, combat timing and the legal choices in both hands.
let hitNote="",hitDeadline=0;
// Preserve offsets through the five original weapons and the paid offer.
// [136,147) grades, [147,235) mods, [235,243) belts, [243,245) selections,
// 245 schema, [246,256) live style and cooldowns. Only gear is persisted.
// [261,283) profile extension, [283,289) clock, style, unlocks and reward type,
// [289,293) card IDs and [293,305) achievement goals.
const combat=new Float32Array(305);
let nextSave=0,unlockNote='',unlockDeadline=0,rewardLater=false,rewardAt=0;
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
 const revision=combat[71],unlockedBefore=combat[287];
 const ptr=wasm.room_battle();
 combat.set(new Float32Array(wasm.memory.buffer,ptr,combat.length));
 if(!hall()||combat[58]===0){rewardLater=false;rewardAt=0}
 if(!dt||!hall())return;
 const bits=combat[70],newUnits=combat[287]&~unlockedBefore;
 if(!physical.replaying&&newUnits&&unlockedBefore){
   unlockNote='Открыт боец · '+unitNames.filter((_,i)=>newUnits&(1<<i)).join(' / ');
   unlockDeadline=performance.now()+3600;
 }
 if(!physical.replaying&&combat[71]!==revision&&(bits&1032||newUnits||performance.now()>=nextSave)){
   persist();nextSave=performance.now()+1200;
 }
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
 const c=combat,health=Math.max(0,Math.ceil(c[56])),t=Math.max(0,Math.ceil(c[284]));
 const clock=Math.floor(t/60)+':'+String(t%60).padStart(2,'0');
 const up=keyName(settings.binding.gear0);
 const toast=['','Вход установлен','Пара связана','Целься в бирюзовую сетку','Награда · '+up,'Золото +1','Время вышло · ◆ +8   ● +1',lootName(c),lootName(c)+' · ◆ +1','Мало здоровья для кровопики','Смотритель призван','Смотритель повержен · оружие на полу'][c[72]];
 const hint=(performance.now()<unlockDeadline?unlockNote:'')||(rewardLater&&c[288]?up+' · Награды отложены':'')||toast||(c[259]?'Подъём':'')||(performance.now()<hitDeadline?hitNote:c[76]?'Трос':c[77]?'Скольжение':s[87]?'Бег по стене':c[288]?up+' · Выбрать награду':'');
 const stamp=[health,t,hint,c[59],c[60],c[1],c[2],c[3],c[4],c[5],c[6],c[7],c[57],c[243],c[244],c[256],Math.ceil(c[257]*100),c[246],c[247],c[249]>0,c[251],settings.swap].join();
  const bar=$('styleBar');
  bar.hidden=c[249]===0;
  if(!bar.hidden)bar.style.setProperty('--chain',Math.min(1,c[249]/3.2));
 hud.style.setProperty('--pain',Math.min(0.65,c[68]*1.3));
 if(hudSignature===stamp)return;
 hudSignature=stamp;
 $('combatLife').textContent=health;
 $('healthLine').style.width=100*health/c[57]+'%';
 $('xpLine').style.width=100*c[5]/c[107]+'%';
 $('combatLoot').textContent='УР '+(1+c[6])+'    ◆ '+c[3]+'   ● '+c[4];
 $('combatTime').textContent=(c[79]?'Выжил · иди к выходу':'К выходу или выживи '+clock)+'   × '+c[59];
 $('combatHint').textContent=hint;
 $('warden').hidden=c[256]!==2;
 $('warden').textContent='СМОТРИТЕЛЬ   '+Math.ceil(c[257]*100)+'%';
 $('warden').style.setProperty('--hp',(100*c[257])+'%');
 $('combatGuns').textContent=[0,1].map(i=>(i?'↕ '+(1+c[244]):leftKey(c[243]))+'  '+handNameAt(i)+' '+gunNames[c[1+i]]).join('    ');
 if(c[249]){
   const rank=['D','C','B','A','S','SS','SSS','SSS+'][c[286]];
   $('styleRank').textContent=rank;
   $('styleCount').textContent='Опыт ×'+String(c[285]).replace('.',',')+'　'+c[247]+' подряд';
   const labels=tricks.filter((name,j)=>c[250]&(1<<j));
   $('styleText').textContent=c[251]?(labels.slice(0,3).join(' · ')||'Серия')+'  +'+c[251]:'Темп снижен';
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
const skills=[
 ['Импульс','При рывке получаешь щит на 0,08 с за ранг.'],
 ['Обратный ток','Каждый отражённый снаряд лечит на 2 ОЗ за ранг.'],
 ['Лебёдка','Крюк тянет сильнее на 6 м/с² за ранг.'],
 ['Фазовый щит','После портала получаешь щит на 0,25 с за ранг.']
];
const goals=['','Победи врагов','Дистанция, м','Убийства взрывом','Убийства в голову','Убийства в ближнем бою','Выживи до конца','Зацепись крюком','Собери души','Убийства в полёте','Собери золото','Отрази снаряды','Бег по стене, м'];
const supplies=[['Запас душ','◆ 20'],['Монета','● 1'],['Малая жатва','◆ 12'],['Тайник','◆ 5   ● 1']];
// Compact silhouettes on a 16 by 16 grid. The same marks identify perks on paid cards.
const marks=[
 'M2 3H6V5H10V3H14V5H16V9H14V11H12V13H10V15H6V13H4V11H2V9H0V5H2Z',
 'M1 4H5L9 8L5 12H1L5 8ZM8 4H12L16 8L12 12H8L12 8Z',
 'M1 2H6V10H10V2H15V12H13V14H3V12H1ZM1 5V6H6V5ZM10 5V6H15V5Z',
 'M6 1H10V6H15V10H10V15H6V10H1V6H6Z',
 'M0 7H2V5H4V3H12V5H14V7H16V9H14V11H12V13H4V11H2V9H0ZM5 5V11H11V5ZM7 7H9V9H7Z',
 'M1 3L8 1L15 3V10L8 16L1 10ZM4 5V9L8 13V4Z',
 'M2 13L12 3H11V1H15V5H13V4L3 15H1V13ZM2 2L8 8L6 10L0 4ZM10 8L15 13V15H13L8 10Z',
 'M0 8L8 0L16 8H11V14H5V8ZM2 15H14V16H2Z',
 'M7 0H10V8H14V12H12V14H10V16H5V14H3V12H1V7L6 10H4V12H10V10H7Z',
 'M0 3L13 1L16 5L10 4L5 7L2 12ZM12 5H14L7 16H4Z',
 'M4 1H12V3H14V5H16V11H14V13H12V15H4V13H2V11H0V5H2V3H4ZM8 4L4 8L8 12L12 8Z',
 'M1 1H10V3H4V13H10V15H1ZM6 7H11V4L16 8L11 12V9H6Z',
 'M9 0L1 10H7L5 16L15 6H9Z',
 'M0 7L6 1V5H14V10H11V8H6V13ZM9 11H15V14H9Z',
 'M2 3H14V5H12V11H14V13H2V11H4V5H2ZM6 5V11H10V5Z',
 'M8 0L10 6L16 8L10 10L8 16L6 10L0 8L6 6Z',
 'M3 1H13L16 6L8 15L0 6ZM5 4L4 6L8 11L12 6L11 4Z',
 'M1 4H15V8H10V11H6V14H2L4 8H1ZM7 8V10H9V8Z',
 'M2 12L12 2H15V5L5 15ZM1 8L8 15H5L1 11Z',
 'M1 1L12 1L14 3L12 5H8L6 10L0 9L3 5ZM8 6L10 5L16 14L14 16Z',
 'M1 1H3V5H6L10 8V5L15 10L10 15V12H7L4 9H1Z',
 'M1 4H4V2H7V4H14V6H16V10H8V8H5L3 14H0L2 8H1Z',
 'M1 3H9L15 7L9 11H1L4 8H0V6H4ZM8 5V9H10V5Z',
 'M7 0H9V5L14 2V5L10 8L15 11V14L9 11V16H7V11L1 14V11L6 8L1 5V2L7 5Z',
 'M8 0L10 5L16 7L11 10L9 16L6 11L0 9L5 6ZM6 7V9H10V7Z',
 'M2 5L5 2H12L15 5V12L12 15H9V9L12 7V5H8L5 8V12H2Z',
 'M1 1H10V3L15 8V14H11L8 10L5 14L1 11L4 8L1 5ZM5 4V7H8V4Z',
 'M1 5L6 0H10L15 5V11L10 16H6L1 11ZM5 6L8 11L11 6Z',
 'M8 0L14 8V12L11 15H5L2 12V8ZM5 8V11H7V8Z',
 'M4 13H6V10H4V6H6L8 0L11 6H13V11H11V13H14V16H2V13ZM7 11H10L9 6Z'
];
function cardModel(kind,id){
 const c=combat,tier=c[264];
 if(kind===2||kind===3){
   const item=kind===2,i=item?id-7:id<7?id-2:id-11;
   const prev=item?c[120+i]:gunGrade(i);
   const [name,info]=item?relics[i]:[gunNames[i],gunInfo[i]];
   return [item?'Реликвия':'Оружие',name,info,prev>=tier?'Повтор　◆ +1':(prev?tierNames[prev]+' → ':'Ранг ')+tierNames[tier],
       tierInk[tier],item?[20,24,27,28,29,26,10,5][i]:[17,21,22,23,18,17,21,22,23,12,28,29,24,19,25,26][i]];
 }
 const k=kind===4?id+4:id;
 if(k>=16)return ['Резерв',...supplies[k-16],'В кошелёк','#ffbd6a',10];
 const group=k<4?0:k<12?1:2;
 const [name,info]=group===0?[statName[k],statDetail[k]]:group===1?boons[k-4]:skills[k-12];
 const prev=group===0?c[8+k]:group===1?c[112+k-4]:c[267+k-12];
 return [['Стат','Перк','Способность'][group],name,info,'Ранг '+prev+' → '+(prev+1),['#77edd4','#ffbf6b','#bfafff'][group],k];
}
const rewardCount=c=>c[7]+Number(!!c[263])+c[13];
function offerReady(){
 // The cooldown uses combat time. Pause, reading, and background tabs cannot consume it.
 return !rewardLater&&combat[288]&&combat[58]>=rewardAt&&(rewardAt>0||(combat[70]&1024));
}
function rewardMenu(){
 const c=combat,kind=c[288];
 if(!kind)return;
 rewardLater=false;
 const cards=Array.from(c.slice(289,293),(id,i)=>{
   const [type,name,info,gain,color,mark]=cardModel(kind,id);
   return '<button data-act="pick:'+i+'" style="--ink:'+color+'"><span><kbd>'+(i+1)+'</kbd>'+type+'</span>'+
     '<svg aria-hidden="true" viewBox="0 0 16 16"><path fill-rule="evenodd" d="'+marks[mark]+'"/></svg>'+
     '<b>'+name+'</b><small>'+info+'</small><strong>'+gain+'</strong></button>';
 }).join('');
 const title=['','Новый уровень','Реликвия','Трофей','Сундук'][kind];
 const pending=rewardCount(c);
 const badge=kind===1?'УР. '+(c[6]-c[7]+2):kind===4?'ОПЛАЧЕНО':'РАНГ '+tierNames[c[264]];
 show('reward',badge+'　/　ВЫБЕРИ 1 ИЗ 4',title,'<div class="rewardGrid">'+cards+'</div>'+
    '<div class="rack">'+(pending>1?'Наград в очереди　'+pending:hall()?'Бой на паузе':'Награда сохранена')+
    '<span>1 – 4　выбор</span>'+(hall()?btn('shelf:weapons','Арсенал'):btn('shelf:shop','Мастерская'))+'</div>');
 $('close').textContent='Позже · Esc';
 $('close').title='Награды можно открыть клавишей '+keyName(settings.binding.gear0);
}
let smithGun=0;
function gearMenu(tab=gearTab){
 const c=combat,points=c[7];
 if(hall()&&!['stats','weapons','relics'].includes(tab))tab='weapons';
 gearTab=tab;
 const titles={loadout:'Боец',weapons:'Оружие',stats:'Характеристики',shop:'Мастерская',perks:'Перки',relics:'Реликвии'};
 const tabs=(hall()?['stats','weapons','relics']:['loadout','weapons','stats','shop','perks','relics']).map(k=>
   btn('shelf:'+k,titles[k]+(k==='stats'&&points?' +'+points:''),k===tab?'primary':'')).join('');
 const head='<div class="armRack tabs">'+tabs+(c[288]?btn('reward','Награды · '+rewardCount(c),'primary'):'')+'</div>';
 const gunLabel=i=>gunNames[i]+rankMark(gunGrade(i));
 const caption=t=>'<p class="rackNote">'+t+'</p>';
 let html='';
 if(tab==='loadout'){
   html='<div class="units">'+unitNames.map((name,i)=>{
      const open=c[287]&(1<<i),progress=c[270+i],goal=c[292+i];
      return btn('unit:'+i,'<i style="background:#'+unitColors[i]+'"></i>'+name+
        (open?'<small>'+unitPerks[i]+'</small>':'<small>'+goals[i]+'　'+progress+'/'+goal+'</small><meter min="0" max="'+goal+'" value="'+progress+'"></meter>'),
        !open?'poor locked':i===c[0]?'equipped':'')
    }).join('')+'</div>'+

      '<div class="armRack"><b>'+gunLabel(c[1])+'　/　'+gunLabel(c[2])+'</b>'+btn('shelf:weapons','Сменить оружие')+'</div>';
 }else if(tab==='weapons'){
   html='<div class="belts">'+[0,1].map(hand=>'<div><b>'+handNameAt(hand)+'</b>'+[0,1,2,3].map(i=>
     btn('belt:'+(hand*4+i),'<small>'+(hand?'↕ '+(i+1):leftKey(i))+'</small>'+gunNames[c[235+hand*4+i]],i===c[243+hand]?'equipped':'')).join('')+'</div>').join('')+'</div>'+
     caption('Выбери ячейку, затем руку рядом с оружием. В бою слева — клавиши, справа — колесо.')+
     '<div class="gunList">'+gunNames.map((name,i)=>'<div><div><b>'+gunLabel(i)+'</b><small>'+gunInfo[i]+'</small></div>'+
       [0,1].map(hand=>btn('equip:'+equipId(hand,i),hand?'П':'Л',i===c[1+hand]?'equipped':'')).join('')+'</div>').join('')+'</div>'+
     caption(keyName(settings.binding.boss0)+' · Вызвать Смотрителя один раз за попытку. За победу — оружие случайного ранга.')+
     caption('Ранг с трофея даёт +8% урона за ступень. Клинок, коса и молот разбивают лёд и отражают снаряды в течение 0,34 с после взмаха. Стиль до SSS+ даёт до ×3 опыта за подобранные души. Урон и пауза между убийствами снижают серию.');
 }else if(tab==='stats'){
   html=caption('До нового уровня　'+(c[107]-c[5])+' опыта　·　Подбор душ даёт опыт и пополняет кошелёк.')+
    '<div class="relicGrid">'+statName.map((n,i)=>'<div><b>'+n+' · '+c[8+i]+'</b><small>'+statDetail[i]+'</small></div>').join('')+
    skills.map(([n,d],i)=>'<div class="'+(c[267+i]?'ownedRelic':'')+'"><b>'+n+' · '+c[267+i]+'</b><small>'+d+'</small></div>').join('')+
    boons.map(([n,d],i)=>c[112+i]?'<div class="ownedRelic"><b>'+n+' · '+c[112+i]+'</b><small>'+d+'</small></div>':'').join('')+'</div>';
 }else if(tab==='shop'){
   const w=smithGun;
   html='<div class="armRack">'+gunNames.map((_,i)=>btn('smith:'+i,gunLabel(i),w===i?'equipped':'')).join('')+'</div>'+
    '<div class="upgrades">'+(meleeGun(w)?swordPerks:mods).map((name,i)=>{
       const slot=w*8+i,n=gunMod(slot),price=(i<2?4:6)+n*3,limit=c[91+i];
       return btn('buy:'+slot,name+'　'+n+'<small>'+(meleeGun(w)?bladeDetail:modDetail)[i]+'</small><b>'+
        (n>=limit?'Максимум':'◆ '+price)+'</b>',n<limit&&price<=c[3]?'':'poor')
    }).join('')+'</div>'+caption('Только за души. Улучшение останется на этой модели при смене бойца и подборе более редкой версии.');
 }else if(tab==='perks'){
   const enough=boons.filter((_,k)=>c[112+k]<10).length>=4;
   html=c[288]?caption('Забери отложенную награду перед покупкой нового сундука.'):
     '<div class="armRack">'+btn('draft:0','Открыть сундук　● 1',c[4]&&enough?'primary':'poor')+
       '<span>'+(enough?'Четыре случайных перка. Выбери один.':'Осталось меньше четырёх доступных перков')+'</span></div>';
   html+='<div class="relicGrid">'+boons.map(([n,d],i)=>c[112+i]?'<div><b>'+n+' × '+c[112+i]+'</b><small>'+d+'</small></div>':'').join('')+'</div>';
 }else{
   html=caption('Ищи тотемы и амулеты у врагов и в ящиках на аренах. Сохраняется лучший ранг от F до S. Повторы дают душу.')+
    '<div class="relicGrid">'+relics.map(([n,d],i)=>'<div class="'+(c[120+i]?'ownedRelic':'')+'"><b>'+rankMark(c[120+i])+n+'</b><small>'+d+'</small></div>').join('')+'</div>';
 }
 show('gear',unitNames[c[0]]+'    /    УРОВЕНЬ '+(1+c[6])+'    /    ◆ '+c[3]+'    ● '+c[4],titles[tab],head+html);
 for(const button of $('body').querySelectorAll('button.poor'))button.disabled=true;
}
function gearAction(id,v){
 if(id==='reward'||id==='gear'&&hall()&&combat[288])return rewardMenu();
 if(id==='gear')return gearMenu(hall()?'weapons':'loadout');
 if(id==='pick'){
   if(modal!=='reward'||!/^[0-3]$/.test(v))return;
   const paid=combat[288]===4;
   step(32,Number(v));hudSignature='';
   // Never chain dialogs. Other offers remain available immediately by hand.
   rewardAt=combat[58]+10;
   if(hall())close();
   else gearMenu(paid?'perks':gearTab);
   return
 }
 if(id==='shelf'){if(modal==='reward')rewardLater=true;if(v==='shop')smithGun=combat[1];return gearMenu(v)}
 if(id==='smith'){smithGun=Number(v);return gearMenu('shop')}
 const cmd={unit:30,equip:31,buy:33,draft:34,belt:35}[id];
 step(cmd,Number(v));hudSignature='';
 if(id==='draft'&&combat[288])return rewardMenu();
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
