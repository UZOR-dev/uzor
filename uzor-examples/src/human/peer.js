// Translate Uzor client coordinates within one offline surface. The optional
// nested document is an HQ peer served by the same browser origin.
(()=>{
    let held,over;
    const ipc=window.ipc;
    if(ipc)addEventListener("hq-navigation",e=>ipc.postMessage(e.detail));
    function pick(x,y){
        const el=document.elementFromPoint(x,y);
        if(!ipc&&el?.tagName==="IFRAME"&&el.contentDocument){
            const r=el.getBoundingClientRect();
            const child=el.contentDocument.elementFromPoint(x-r.x,y-r.y);
            if(child)return child;
        }
        return el;
    }
    function point(el,x,y){
        const view=el.ownerDocument.defaultView;
        const r=view===window?null:view.frameElement?.getBoundingClientRect();
        return {clientX:x-(r?.x||0),clientY:y-(r?.y||0),view,bubbles:true,cancelable:true};
    }
    window.uzorPeerPointer=(x,y,inside,down,dx,dy,context)=>{
        const at=inside?pick(x,y):null;
        const el=held||at;
        const send=(node,kind,button=0)=>{
            if(!node?.isConnected)return;
            const common={...point(node,x,y),button,buttons:down?1:0};
            const view=common.view;
            node.dispatchEvent(new view.PointerEvent("pointer"+kind,{...common,pointerType:"mouse",pointerId:21850,isPrimary:true}));
            if(kind!=="enter"&&kind!=="leave")node.dispatchEvent(new view.MouseEvent("mouse"+kind,common));
        };
        if(at!==over){
            send(over,"out");send(over,"leave");
            send(at,"over");send(at,"enter");over=at;
        }
        if(!el?.isConnected){held=null;return;}
        const params=point(el,x,y),view=params.view;
        if(!held&&down){
            if(window.hqMenu&&!window.hqPicker)ipc?.postMessage("dismiss");
            held=el;send(el,"down");
        }else if(held&&!down){
            send(el,"up");
            if(at===held)el.dispatchEvent(new view.MouseEvent("click",params));
            held=null;
        }else send(el,"move");
        if(dx||dy)el.dispatchEvent(new view.WheelEvent("wheel",{...params,deltaX:-dx,deltaY:-dy,deltaMode:1}));
        if(context)el.dispatchEvent(new view.MouseEvent("contextmenu",{...params,button:2}));
        if(ipc)requestAnimationFrame(()=>ipc.postMessage("cursor:"+view.getComputedStyle(el).cursor));
    };
    window.uzorPeerCursor=()=>over?.isConnected?over.ownerDocument.defaultView.getComputedStyle(over).cursor:"default";
    window.uzorPeerKey=(phase,key)=>{
        const doc=over?.ownerDocument||document;
        const el=doc.activeElement;
        const target=el&&el!==doc.body?el:doc.querySelector("canvas")||doc;
        target.dispatchEvent(new doc.defaultView.KeyboardEvent(phase,{key,code:key,bubbles:true,cancelable:true}));
    };
})();
