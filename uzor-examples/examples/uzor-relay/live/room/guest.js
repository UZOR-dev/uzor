// Included only in the arcade's local guest copies.
(()=>{
 if(parent===window)return;
 let active=false,ready=false;
 window.arcadeInactive=true;
 const suspended=new Set();
 const channel='uzor.arcade.guest.v1';
 const reply=event=>parent.postMessage({kind:channel,event},'*');
 window.arcadePrepared=()=>{
   requestAnimationFrame(()=>requestAnimationFrame(()=>{
     ready=true;reply('ready');
   }));
 };
 window.addEventListener('message',e=>{
   if(e.source!==parent||e.data?.kind!==channel)return;
   active=e.data.active===true;window.arcadeInactive=!active;
   if(active){
     for(const video of suspended)video.play().catch(()=>{});
     suspended.clear();
     if(ready)requestAnimationFrame(()=>reply('visible'));
   }else{
     for(const element of document.querySelectorAll('audio,video')){
       if(!element.paused){element.pause();suspended.add(element)}
     }
   }
 });
 window.addEventListener('keydown',e=>{
   if(!active||e.repeat)return;
   const typing=e.target?.isContentEditable||/^(INPUT|TEXTAREA|SELECT)$/.test(e.target?.tagName);
   const toggle=e.code==='F2'||(e.code==='KeyC'&&!typing&&!e.altKey&&!e.shiftKey&&!e.ctrlKey&&!e.metaKey);
   if(e.code==='Escape'||toggle){
     e.preventDefault();e.stopImmediatePropagation();
     reply(toggle?'view':'back')
   }
 },true);
})();
