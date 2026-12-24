// Only report control keys and geometry, never field values or page text.
(()=>{
    let last='',queued=false
    function update(){
        queued=false
        const vw=innerWidth||1,vh=innerHeight||1
        const value=[]
        let index=0
        const valid=k=>/^[a-zA-Z0-9._-]{1,48}$/.test(k||'')
        for(const el of document.querySelectorAll('[data-uzor],button,input,textarea,select,summary,[role=button]')){
            index++
            if(el.disabled||el.matches('input[type=password],input[type=file],input[type=hidden]')||el.closest('[inert],[aria-disabled=true]'))continue
            const key=valid(el.dataset.uzor)?el.dataset.uzor:valid(el.id)?el.id:el.localName+'-'+index
            const r=el.getBoundingClientRect()
            const l=Math.max(0,r.left),t=Math.max(0,r.top)
            const w=Math.min(vw,r.right)-l,h=Math.min(vh,r.bottom)-t
            if(w<1||h<1||!el.contains(document.elementFromPoint(l+w/2,t+h/2)))continue
            value.push({key,rect:[l/vw,t/vh,w/vw,h/vh]})
            if(value.length>=64)break
        }
        const text=JSON.stringify([vw,vh,value])
        if(text!==last){last=text;parent.postMessage({type:'ade-targets',vw,vh,value},'*')}
    }
    function schedule(){if(!queued){queued=true;requestAnimationFrame(update)}}
    addEventListener('load',schedule)
    addEventListener('scroll',schedule,true)
    addEventListener('resize',schedule)
    new MutationObserver(schedule).observe(document.documentElement,{childList:true,subtree:true,attributes:true})
    if(!window.openai){
        let state=null
        window.openai={
            view:'inline',
            get widgetState(){return state},
            setWidgetState(value){
                const encoded=JSON.stringify(value)
                if(!encoded||encoded.length>4096)return
                state=JSON.parse(encoded)
                parent.postMessage({type:'ade-state',value:encoded},'*')
            },
            subscribeWidgetState(){},
            notifyIntrinsicHeight(){}
        }
    }
})()
