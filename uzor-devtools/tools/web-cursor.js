// A window-local Uzor Dev pointer for WASM hosts. Only injected events
// change this pointer. No native input injection or browser cursor APIs.
function createUzorPointer(){
 const injected=new WeakSet();
 const state={x:0,y:0,buttons:0,visible:false,positioned:false,locked:false};
 let held=null,prior=null,mark=null,lockedTo=null;
 function lock(target){
   if(target===lockedTo)return;
   lockedTo=target;
   state.locked=!!target;
   state.buttons=0;held=prior=null;paint()
 }
 function paint(){
   if(state.locked||!state.visible||!state.positioned){mark?.remove();mark=null;return}
   if(!mark){
     mark=document.createElement('span');mark.setAttribute('aria-hidden','true');
     mark.style.cssText='position:fixed;left:0;top:0;width:17px;height:24px;pointer-events:none;z-index:2147483647;filter:drop-shadow(1px 2px 1px #12101d)';
     mark.innerHTML='<svg width="17" height="24" viewBox="0 0 17 24"><path d="M1 1L15 14L9 14L13 21L9 23L6 15L1 20Z" fill="currentColor" stroke="#1b1630" stroke-width="1.5"/></svg>';
     document.body.append(mark);
   }
   mark.style.transform='translate('+state.x+'px,'+state.y+'px)';
   mark.style.color=state.buttons?'#ffbf6a':'#effaf2'
 }
 function send(target,event){
   injected.add(event);
   target.dispatchEvent(event)
 }
 function input(m){
   if(m.op==='cursor'){
     if(typeof m.visible==='boolean')state.visible=m.visible;
     paint();return {...state}
   }
   if(m.op==='key'){
     const target=document.activeElement||document.body;
     send(target,new KeyboardEvent(m.down?'keydown':'keyup',{
       bubbles:true,cancelable:true,code:m.code,key:m.key,repeat:!!m.repeat,ctrlKey:!!(m.modifiers&2),shiftKey:!!(m.modifiers&8)
     }));return
   }
   if(m.op==='relative'){
     if(!lockedTo||![m.dx,m.dy].every(Number.isFinite))throw Error('Relative input requires a virtual lock and finite deltas');
     send(lockedTo,new PointerEvent('pointermove',{pointerId:7001,pointerType:'mouse',isPrimary:true,
       bubbles:true,cancelable:true,clientX:state.x,clientY:state.y,buttons:state.buttons,
       movementX:Math.round(m.dx),movementY:Math.round(m.dy)}));
     return {...state}
   }
   if(!['move','down','up','wheel','cancel'].includes(m.op))throw Error('Unsupported pointer input');
   const px=state.x,py=state.y;
   if(!Number.isFinite(m.x)||!Number.isFinite(m.y))throw Error('Invalid virtual coordinates');
   state.x=Math.min(Math.max(0,innerWidth-1),Math.max(0,m.x));
   state.y=Math.min(Math.max(0,innerHeight-1),Math.max(0,m.y));
   state.positioned=true;
   const hit=(!m.touch&&lockedTo)||document.elementFromPoint(state.x,state.y);
   const button=m.right?2:0;
   const init={pointerId:7001,pointerType:m.touch?'touch':'mouse',isPrimary:true,
     bubbles:true,cancelable:true,clientX:state.x,clientY:state.y,movementX:state.x-px,movementY:state.y-py,
     detail:m.count||1,button,buttons:state.buttons,ctrlKey:!!(m.modifiers&2),shiftKey:!!(m.modifiers&8)};
   if(m.op==='down'){held=hit;state.buttons=button===2?2:1}
   if(m.op==='up'||m.op==='cancel')state.buttons=0;
   init.buttons=state.buttons;
   const at=held||hit;
   if(m.op==='wheel'){
     if(hit)send(hit,new WheelEvent('wheel',{...init,deltaY:m.dy||0}));
   }else if(at){
     if(m.op==='move'&&!held&&prior!==hit){
       if(prior?.isConnected)send(prior,new PointerEvent('pointerleave',{...init,bubbles:false}));
       prior=hit;
       if(hit)send(hit,new PointerEvent('pointerenter',{...init,bubbles:false}));
     }
     send(at,new PointerEvent('pointer'+m.op,init));
     if(m.op==='up'&&held===hit&&!button&&at.isConnected){
       send(at,new MouseEvent('click',init));
       if(m.count===2)send(at,new MouseEvent('dblclick',init));
     }
   }
   if(m.op==='up'||m.op==='cancel')held=null;
   paint();return {...state}
 }
 return {input,lock,get locked(){return !!lockedTo},isInjected:e=>injected.has(e)}
}
