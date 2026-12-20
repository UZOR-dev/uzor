// Deterministic v12 stress fixture. Loaded only by the private game-live host.
import {createHash} from 'node:crypto';

export function seedArena(script){
 if(window!==top||location.protocol!=='file:')return;
 const gear=Array(190).fill(0);
 gear[8]=60;gear[11]=60;gear[15]=17239;gear[57]=10;gear[71]=7;
 const settings={res:512,retro:false,volume:0,music:0,detailVersion:2};
 if(script==='@keys'){
    settings.binding={slide0:'KeyX',camera0:'KeyV'};
 }
 if(script==='@rewards'){
    settings.binding={slide0:'ControlLeft',slide1:'ControlRight',slide2:'KeyX'};
    gear[3]=20;gear[5]=12;gear[6]=6;gear[7]=3;gear[189]=1;
 }
 if(script==='@stall'){
    // Simulate unsignalled fences inside this new private browser only.
    WebGL2RenderingContext.prototype.clientWaitSync=function(){return this.TIMEOUT_EXPIRED};
 }
 const last=script==='@arena'?5:0;
 localStorage.setItem('uzor.arcade.207.v1',JSON.stringify({gear,settings,unlocked:last,floor:last,openHalls:63}));
}

// Execute in one page task so RAF cannot add frames between the two intervals.
// A readback includes queue drain + transfer. It is not a GPU execution timer.
function measure(count){
 const dev=window.uzorDev, clock=()=>performance.now();
 const stats=graphics.room, gl=stats.backend==='webgl2'?document.querySelector('#view').getContext('webgl2'):null;
 const pixel=new Uint8Array(4);
 const sync=()=>gl?.readPixels(0,0,1,1,gl.RGBA,gl.UNSIGNED_BYTE,pixel);
 const frames=stats.frames,uploaded=stats.uploaded,rows=[];
 sync();
 for(let i=0;i<count;i++){
    const a=clock();
    dev.control({op:'advance',ticks:2});
    const b=clock();
    dev.control({op:'frame'});
    const c=clock();
    sync();
    const d=clock();
    rows.push([b-a,c-b,stats.frameMs,d-c,d-a]);
 }
 if(stats.frames-frames!==count||gl?.isContextLost()||stats.losses||sessionHealth.fault||modal)
    throw Error('Interrupted profile or graphics fault');
 return {rows,bytes:stats.uploaded-uploaded};
}

function summary(values){
 const sorted=[...values].sort((a,b)=>a-b),ms=v=>+v.toFixed(3);
 return {mean:ms(values.reduce((s,n)=>s+n,0)/values.length),
    p50:ms(sorted[Math.ceil(values.length*.5)-1]),p95:ms(sorted[Math.ceil(values.length*.95)-1])}
}
// Exercise the real lock state machine with an isolated, deferred keyboard.
// No host shortcut, fullscreen or keyboard permission is needed by this test.
async function checkLock(){
 let unlocks=0;
 const requests=[];
 const keyboard=gameKeyboard({
   lock:codes=>new Promise((resolve,reject)=>requests.push({codes,resolve,reject})),
   unlock:()=>unlocks++
 });
 const start=()=>keyboard.acquire(settings.binding);
 const first=start();
 await start();
 const codes=requests[0].codes;
 if(requests.length!==1||!['KeyW','ControlLeft','ControlRight','ShiftLeft','ShiftRight','Space','KeyV'].every(k=>codes.includes(k))||
    codes.includes('Escape')||codes.includes('Tab'))throw Error('Incorrect keyboard scope');
 keyboard.release();
 const next=start();
 requests[1].resolve();await next;
 requests[0].resolve();await first;
 if(keyboard.state!=='active'||unlocks!==1)throw Error('Late lock cancelled a new session');
 keyboard.release();keyboard.release();
 if(keyboard.state!=='off'||unlocks!==2)throw Error('Keyboard remained locked');
 const denied=start();
 requests[2].reject(Error('permission denied'));await denied;
 await start();
 if(keyboard.state!=='denied'||requests.length!==3)throw Error('Unexpected lock retry');
 keyboard.release();
 const late=start();
 keyboard.release();requests[3].resolve();await late;
 if(keyboard.state!=='off'||unlocks!==4)throw Error('Late keyboard grant');
 return codes.length;
}

async function checkKeys({command,observe,mode,tap,pump,expect}){
 const down=code=>command({op:'down',code}),up=code=>command({op:'up',code});
 const checkExit=async expected=>{
    const guarded=await observe('!window.dispatchEvent(new Event("beforeunload",{cancelable:true}))');
    if(guarded!==expected)throw Error('Incorrect Ctrl exit guard '+guarded);
 };
 await pump(20);
 if(!await observe("settings.binding.slide0==='ControlLeft'&&settings.binding.slide1==='ControlRight'&&settings.binding.camera0==='KeyV'"))
    throw Error('Legacy binding migration');
 const scope=await observe('('+checkLock.toString()+')()');
 await checkExit(false);
 for(const code of ['ControlLeft','ControlRight']){
    await tap('KeyR');await down('KeyW');await pump(6);await down(code);await pump(4);
    await expect({sliding:true});
    await tap('Space');await pump(12);await tap('Space');await pump(3);
    await expect({hall:true,modal:'',doubleJump:true,sliding:false,virtualLocked:true});
    await checkExit(true);
    const before=await observe('uzorDev.observe()');
    await up('KeyW');
    for(const key of ['KeyW','KeyR','KeyT','KeyB','Digit3','Tab'])await tap(key);
    await pump(3);
    await expect({modal:'',projection:false,leftSlot:before.leftSlot,portalMessage:before.portalMessage});
    if(await observe('uzorDev.observe().combat[58]')<=before.combat[58])throw Error('Ctrl reset the arena');
    await up(code);await checkExit(false);
 }
 await down('ControlLeft');await down('ControlRight');await up('ControlLeft');
 await checkExit(true);await tap('Escape');await checkExit(false);
 await up('ControlRight');await tap('Escape');
 for(const order of [
    ['ControlLeft','ShiftLeft','KeyW'],['ShiftRight','KeyW','ControlRight'],
    ['KeyW','ControlRight','ShiftLeft'],['ControlRight','KeyW','ShiftRight'],
    ['ShiftLeft','ControlRight','KeyW'],['KeyW','ShiftRight','ControlLeft']
 ]){
    for(const key of order)await down(key);
    if(!await observe('keys===(1<<motionBits.forward|1<<motionBits.walk|1<<motionBits.slide)'))throw Error('Missing movement bit for '+order);
    await checkExit(true);
    for(const key of order)await up(key);
    if(!await observe('keys===0'))throw Error('Stuck movement for '+order);
    await checkExit(false);
 }
 await tap('KeyR');await down('ControlLeft');await down('KeyW');await pump(4);
 await expect({sliding:true});
 await tap('Space');await pump(12);await tap('Space');await pump(2);
 await expect({dashing:true,doubleJump:true,virtualLocked:true,pointerLocked:false,modal:''});
 await up('ControlLeft');await up('KeyW');await checkExit(false);
 await tap('Escape');await command({op:'click',id:'settings'});
 const bind=async key=>{
    await command({op:'click',id:'bind:slide0'});await tap(key);
    if(await observe('settings.binding.slide0')!==key)throw Error('Cannot bind '+key);
 };
 await bind('KeyX');await bind('ControlLeft');
 await tap('Escape');await tap('Escape');
 await expect({modal:'',virtualLocked:true});
 const state=await observe('uzorDev.observe()');
 if(state.render.room.backend!==mode||state.render.room.losses||await observe('!!sessionHealth.fault'))
    throw Error('Renderer or script error');
 return {backend:mode,scope,ctrlExits:await observe('sessionHealth.ctrlExits'),dash:state.dashing,double:state.doubleJump};
}

export async function profileArena({command,observe,memorySample,mode,script}){
 const click=id=>command({op:'click',id}),tap=code=>command({op:'tap',code,ms:1});
 const pump=ticks=>command({op:'step',ticks});
 const snapshot=async()=>{
    const s=await observe('uzorDev.observe()');
    const {backend,width,height,losses}=s.render.room;
    if(!s.hall||s.modal||!s.virtualLocked||s.pointerLocked||backend!==mode||width!==512||height!==288||
       s.combat[60]<55||s.guestCount||losses||s.arenaSeconds!==110)throw Error('Incorrect crowd fixture '+JSON.stringify(
         [backend,width,height,s.hall,s.modal,s.virtualLocked,s.combat.slice(56,63),s.arenaSeconds]));
    const entities=await observe('uzorDev.entities()');
    // Slot 107 was padding in v12. The next XP price is a HUD change only.
    const combat=s.combat.slice();
    combat[107]=0;
    const hash=createHash('sha256').update(JSON.stringify([s.x,s.z,s.yaw,s.pitch,combat,entities])).digest('hex');
    return {backend,width,height,seconds:s.combat[58],enemies:s.combat[60],shots:s.combat[61],
       drops:s.combat[62],hash,memory:await memorySample()}
 };
 if(!['cpu','webgl2'].includes(mode))throw Error('Specify cpu or webgl2');
 await command({op:'pause'});
 await click('play');
 const expect=state=>command({op:'expect',state});
 if(script==='@rewards'){
    await expect({pendingLevels:3,nextXp:124,souls:20});
    const cards=await observe('uzorDev.observe().rewardChoices');
    await tap('KeyB');await click('shelf:shop');await click('buy:0');
    await expect({pendingLevels:3,souls:16,modal:'gear'});
    await click('reward');await expect({modal:'reward'});
    if(JSON.stringify(cards)!==await observe('JSON.stringify(uzorDev.observe().rewardChoices)'))
       throw Error('Workshop changed the offer');
    await tap('Digit1');await expect({pendingLevels:2,modal:'gear'});await tap('Escape');
 }
 const floor=script==='@arena'?5:0;
 await tap('KeyM');await click('map:'+(floor*2+1));await click('course:'+floor);
 if(script==='@keys')return checkKeys({command,observe,mode,tap,pump,expect});
 if(script==='@rewards'){
    await pump(20);await tap('KeyB');await tap('Digit4');
    const at=await observe('uzorDev.observe().combat[58]');
    await expect({pendingLevels:1,modal:'',virtualLocked:true});
    await pump(600);await pump(590);await expect({modal:''});
    await command({op:'down',code:'KeyW'});await command({op:'down',code:'ControlLeft'});
    await pump(4);await expect({sliding:true});
    await pump(20);await expect({modal:'reward',virtualLocked:false});
    await command({op:'up',code:'KeyW'});await tap('KeyW');await tap('Digit1');
    await expect({pendingLevels:1,modal:'reward'});
    if(!await observe('!window.dispatchEvent(new Event("beforeunload",{cancelable:true}))&&sessionHealth.ctrlMode==="virtual"'))
       throw Error('Reward lost the Ctrl guard');
    await command({op:'up',code:'ControlLeft'});
    if(!await observe('window.dispatchEvent(new Event("beforeunload",{cancelable:true}))&&keys===0'))
       throw Error('Reward left keys pressed');
    const delay=await observe('uzorDev.observe().combat[58]')-at;
    if(Math.abs(delay-10)>.01)throw Error('Reward spacing '+delay);
    await tap('Escape');await pump(17);await expect({rewardLater:true,modal:''});
    await tap('KeyB');await tap('Digit1');await expect({pendingLevels:0,virtualLocked:true});
    return {delay,weaponRank:await observe('uzorDev.observe().combat[16]')};
 }
 if(script==='@stall'){
    if(mode!=='webgl2')throw Error('Specify webgl2 for the stall test');
    await pump(20);await command({op:'resume'});
    let peak=0;
    for(let i=0;i<80;i++){
       await new Promise(resolve=>setTimeout(resolve,80));
       const s=await observe('uzorDev.observe()'),room=s.render.room;
       peak=Math.max(peak,room.inFlight||0);
       if(peak>2)throw Error('Exceeded the frame budget');
       if(room.backend==='cpu'){
          if(!room.stalled||room.inFlight||!room.deferred||!s.virtualLocked||s.combat[58]<1)
             throw Error('Unexpected fallback');
          await command({op:'pause'});
          return {peak,deferred:room.deferred,seconds:s.combat[58],backend:room.backend};
       }
    }
    throw Error('Stalled queue did not fall back');
 }
 await pump(20);await tap('KeyY');
 for(let i=0;i<17;i++)await pump(600);
 const batch=n=>observe('('+measure.toString()+')('+n+')');
 await batch(12);
 const start=await snapshot(),frames=[];
 let upload=0;
 for(let i=0;i<12;i++){
    const {rows,bytes}=await batch(10);
    frames.push(...rows);upload+=bytes;
 }
 const end=await snapshot();
 if(Math.abs(end.seconds-start.seconds-2)>.001)throw Error('Unexpected game clock');
 const ms=Object.fromEntries(['game','draw','presentWithinDraw','sync','total'].map((key,i)=>
   [key,summary(frames.map(row=>row[i]))]));
 // Check the real RAF path separately. Keep wall-clock input out of the replay hash.
 await command({op:'resume'});
 let peak=0;
 for(let i=0;i<12;i++){
    await command({op:'relative',dx:i<6?38:-38,dy:i%2?7:-7});
    await new Promise(resolve=>setTimeout(resolve,300));
    const room=await observe('uzorDev.observe().render.room');
    peak=Math.max(peak,room.inFlight||0);
    if(room.losses||room.backend!==mode||peak>2)throw Error('Live renderer failed');
 }
 await command({op:'pause'});
 const live=await observe('uzorDev.observe()');
 if(live.combat[58]<=end.seconds||live.modal||await observe('!!sessionHealth.fault'))throw Error('Live game stopped');
 return {seed:17239,frames:frames.length,ticksPerFrame:2,ms,upload,start,end,
    live:{peak,deferred:live.render.room.deferred||0,seconds:live.combat[58],memory:await memorySample()}};
}
