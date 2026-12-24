function route(args,importing){
    if(importing)return "boring";
    if(args.get("workspace")==="1"||location.hash==="#hq")return "workspace";
    return args.get("app")||"home";
}
// Only allow bundled offline documents. Hatchery runs in the main Rust canvas.
const pages=new Map();
const guestDocuments=new Map([
    ["workspace",["human-hq.html","Мультиапп"]],
    ["market",["hus-mlc-desktop.html","MyLittleChart"]],
    ["oasis",["oasis-surface.html","Mirage"]],
    ["office",["hus-mlc-journal.html","Журнал"]]
]);
function installGuestInput(window,document){
    /* PEER_BRIDGE */
}
const humanMark=value=>Uint8Array.from(atob(value),c=>c.charCodeAt(0));
let suite,caption,selection,ready=false,showGrip=false,fullPeer=false;
// A transparent backing store lets the live HQ document sit behind the Rust
// popup. Only HUS requests alpha. The independent Boring canvas stays opaque.
const husContext=canvas.getContext("2d",{alpha:true});
canvas.style.background="transparent";
canvas.style.position="relative";
const glass=document.createElement("div");
glass.style.cssText="position:fixed;pointer-events:none;border-radius:19px;backdrop-filter:blur(4px)";
glass.hidden=true;
const workspaceDev=new URLSearchParams(location.search).get("dev")==="1";
const prototypeSlot=new URLSearchParams(location.search).get("prototype");
window.uzorHumanPrototype=key=>prototypeSlot===key;
// Browser DevControl is opt-in. The live document receives ordinary browser
// input directly. Only the local dev bridge forwards synthetic canvas input.
function devDocument(){
    if(!workspaceDev||!ready||!suite||suite.hidden||location.protocol==="file:")return;
    return suite.contentDocument;
}
window.uzorHumanInput=(x,y,inside,down,dx,dy,context)=>{
    devDocument()?.defaultView.uzorPeerPointer?.(x,y,inside,down,dx,dy,context);
};
window.uzorHumanKey=(phase,key)=>devDocument()?.defaultView.uzorPeerKey?.(phase,key);
window.uzorHumanDev=()=>workspaceDev&&location.protocol!=="file:";
window.uzorHumanDocument=key=>suite?.dataset.product===key?devDocument():undefined;
window.uzorHumanCursor=()=>devDocument()?.defaultView.uzorPeerCursor?.()||"default";
function sendCaption(frame){
    if(frame.dataset.ready==="1"&&["market","office"].includes(frame.dataset.product)){
        frame.contentWindow.postMessage({type:"uzor:caption",desktop:frame.dataset.desktop==="true"},
            location.protocol==="file:"?"*":location.origin);
    }
}
function sendSelection(){
    if(!ready||!selection||!suite||suite.hidden||suite.dataset.product!=="workspace")return;
    suite.contentWindow.postMessage(selection,location.protocol==="file:"?"*":location.origin);
    selection=undefined;
}
addEventListener("message",e=>{
    const multi=pages.get("human-hq.html");
    if(!multi||e.source!==multi.contentWindow||(e.origin!==location.origin&&!(location.protocol==="file:"&&e.origin==="null")))return;
    if(e.data?.type==="uzor:workspace-layout"){
        multi.dataset.full=String(e.data.full===true);
        if(multi!==suite)return;
        fullPeer=e.data.full===true;
        caption.hidden=!showGrip||fullPeer;
        return;
    }
    if(e.data?.type!=="uzor:workspace-ready")return;
    multi.dataset.ready="1";
    if(multi===suite){ready=true;sendSelection();}
});
window.uzorHumanSelect=(key,beside)=>{
    selection={type:"uzor:workspace-select",key,beside};
    sendSelection();
};
// Called inside the guest's current Uzor clip and logical transform. The
// window border and the title buttons still belong to the parent canvas.
window.uzorHumanUnderlay=(w,h,desktop)=>{
    const edge=desktop?4:0;
    husContext.clearRect(edge,edge,w-2*edge,h-2*edge);
};
window.uzorHumanPopup=(x,y,w,h,widget,overlay)=>{
    const open=w>0&&h>0;
    // The Uzor Dev cursor is drawn last on this canvas and crosses document
    // boundaries. Only a popup blocks input into the underlying application.
    canvas.style.zIndex=overlay?"1":"auto";
    glass.hidden=!open||!widget;
    if(!glass.hidden){
        const bounds=canvas.getBoundingClientRect();
        Object.assign(glass.style,{left:(bounds.left+x)+"px",top:(bounds.top+y)+"px",width:w+"px",height:h+"px"});
    }
    if(!suite)return;
    suite.style.pointerEvents=caption.style.pointerEvents=open?"none":"auto";
    if(open&&document.activeElement===suite)canvas.focus();
};
window.uzorHumanWorkspace=(x,y,w,h,scale,desktop,key,phone)=>{
    const denied=w&&key!=="hq"&&prototypeSlot!==key;
    if(!w||key==="hq"||denied){
        window.uzorHumanPopup(0,0,0,0,false,false);
        if(suite){
            suite.hidden=caption.hidden=true;
            if(document.activeElement===suite)canvas.focus();
            suite=undefined;
        }
        if(!w||denied){
            for(const frame of pages.values())frame.remove();
            pages.clear();
            selection=undefined;
        }
        ready=fullPeer=false;
        if(denied)throw new Error("Select an explicit HTML prototype for this slot");
        return;
    }
    const [file,title]=key==="market"&&phone?["mlc-chart.html","MyLittleChart"]:guestDocuments.get(key);
    if(!caption){
        caption=document.createElement("div");
        caption.style.cssText="position:fixed;cursor:move;touch-action:none";
        for(const kind of ["pointerdown","pointermove","pointerup","pointercancel"]){
            caption.addEventListener(kind,e=>canvas.dispatchEvent(new PointerEvent(kind,e)));
        }
        document.body.append(caption,glass);
    }
    if(suite&&suite!==pages.get(file))suite.hidden=true;
    if(!pages.has(file)){
        const frame=document.createElement("iframe");
        frame.dataset.product=key;
        frame.title=title+" · HTML prototype";
        frame.style.cssText="position:fixed;border:none;transform-origin:top left;background:#161925";
        if(key!=="workspace")frame.addEventListener("load",()=>{
            if(workspaceDev&&location.protocol!=="file:")installGuestInput(frame.contentWindow,frame.contentDocument);
            frame.dataset.ready="1";
            sendCaption(frame);
            if(suite===frame)ready=true;
        });
        frame.src="./"+file+"?prototype="+Date.now();
        pages.set(file,frame);
        document.body.insertBefore(frame,caption);
    }
    suite=pages.get(file);
    suite.style.outline="2px solid #ffd284";
    if(suite.dataset.desktop!==String(desktop)){
        suite.dataset.desktop=String(desktop);
        sendCaption(suite);
    }
    ready=suite.dataset.ready==="1";
    fullPeer=suite.dataset.full==="true";
    const bounds=canvas.getBoundingClientRect();
    suite.hidden=false;
    // Only the resize edges and the floating system buttons cut into the surface.
    const right=Math.round(w/scale)-138;
    const single=key!=="workspace";
    showGrip=desktop&&w/scale>(single?440:620);
    caption.hidden=!showGrip||fullPeer;
    Object.assign(caption.style,{left:(bounds.left+x+(single?right-76:5)*scale)+"px",top:(bounds.top+y+5*scale)+"px",width:((single?76:148)*scale)+"px",height:((single?24:31)*scale)+"px"});
    suite.style.clipPath=desktop?`polygon(4px 4px,${right}px 4px,${right}px 32px,calc(100% - 4px) 32px,calc(100% - 4px) calc(100% - 4px),4px calc(100% - 4px))`:"none";
    Object.assign(suite.style,{left:(bounds.left+x)+"px",top:(bounds.top+y)+"px",width:Math.round(w/scale)+"px",height:Math.round(h/scale)+"px",transform:"scale("+scale+")"});
    sendSelection();
};
