// Companion actions from the local simulator only. No documents, scripts or URLs cross this port.
addEventListener('message',async event=>{
    if(event.source!==parent||parent===window||(event.origin!==location.origin&&!(location.protocol==="file:"&&event.origin==="null")))return;
    const msg=event.data;
    if(msg?.type!=="uzor:workspace-select"||!["market","office","oasis","hq"].includes(msg.key))return;
    await window.hqReady;
    place_surface(msg.key==="hq"?"close":msg.beside?"beside":"show",msg.key,0.48);
});
// The simulator can receive a tray action before this module or the initial HQ frame exists.
addEventListener("load",async()=>{
    if(parent===window)return;
    await window.hqReady;
    const origin=location.protocol==="file:"?"*":location.origin;
    let previous;
    const layout=()=>{
        const full=document.body.dataset.layout==="full";
        if(previous===full)return;
        previous=full;
        parent.postMessage({type:"uzor:workspace-layout",full},origin);
    };
    new MutationObserver(layout).observe(document.body,{attributes:true,attributeFilter:["data-layout"]});
    layout();
    requestAnimationFrame(()=>parent.postMessage({type:"uzor:workspace-ready"},origin));
},{once:true});
