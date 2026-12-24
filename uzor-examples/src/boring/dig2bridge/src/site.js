// Run in a fresh document's isolated world. Do not copy form contents.
(async()=>{
    await new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(ok)))
    const targets=[],seen=new Map(),W=innerWidth,H=innerHeight
    const path=location.origin+location.pathname
    const a=document.activeElement
    const state={url:path.slice(0,512),title:document.title.slice(0,90),ready:document.readyState!=='loading',
        scroll:Math.round(scrollY),scroll_x:Math.round(scrollX),height:document.documentElement.scrollHeight,width:W,viewport:H,
        blocked:window.uzorDenied===true,focus:a?.localName||null}
    if(a?.matches('input[type="search"],input[name="q"],input[name="query"]')&&a.type!=='password'){
        state.characters=a.value.length
        if(a.selectionStart!=null)state.selection=[a.selectionStart,a.selectionEnd]
    }
    const controls=document.querySelectorAll('a[href],button,input:not([type=hidden]),textarea,select,summary,[role=button]')
    let index=0
    for(const el of controls){
        if(++index>3500||targets.length>=64)break
        if(el.disabled||el.matches('input[type=password],input[type=file]')||el.closest('[inert],[aria-disabled=true]'))continue
        let label=el.localName==='a'?el.pathname?.split('/').filter(Boolean).pop():el.name||el.id||el.type
        label=(label||el.localName).replace(/[^a-zA-Z0-9._-]/g,'-').slice(0,33)
        const key=el.localName+'.'+label
        const n=1+(seen.get(key)||0);seen.set(key,n)
        const r=el.getBoundingClientRect()
        const l=Math.max(0,r.left),t=Math.max(0,r.top)
        const w=Math.min(W,r.right)-l,h=Math.min(H,r.bottom)-t
        if(w<4||h<5||!el.contains(document.elementFromPoint(l+w/2,t+h/2)))continue
        targets.push({key:n===1?key:key+'-'+n,rect:[l/W,t/H,w/W,h/H]})
    }
    return {state,targets}
})()
