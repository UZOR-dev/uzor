async function host(source) {
    // All guest script runs inside an opaque sandbox. Only this wrapper is inspected.
    const audio = source.kind === 'audio'
    const el = document.createElement(audio ? 'audio' : source.kind === 'video' ? 'video' : 'iframe')
    document.body.style.cssText = 'background:#191819;margin:0;overflow:hidden'
    el.style.cssText = 'width:100%;height:100%;position:fixed;inset:0;border:0;object-fit:contain'
    let state = null, targets = []
    const video = audio || el.tagName === 'VIDEO'
    const ready = new Promise((ok,fail) => {
        el.addEventListener(video ? 'loadeddata' : 'load',ok,{once:true})
        el.addEventListener('error',fail,{once:true})
    })
    if (video) {
        if (!/^data:(video\/(webm|mp4)|audio\/(ogg|mpeg|wav|webm));base64,/.test(source.src)) throw Error('Local media only')
        el.muted = !audio
        el.loop = true
        el.src = source.src
    } else {
        const csp = "default-src 'none'; script-src " + (source.scripts ? "'unsafe-inline'" : "'none'") +
            "; style-src 'unsafe-inline'; img-src data:; font-src data:; form-action 'none'; base-uri 'none'"
        el.setAttribute('sandbox',source.scripts ? 'allow-scripts' : '')
        el.referrerPolicy = 'no-referrer'
        el.srcdoc = '<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="'+csp+'">'+
            '<style>body{margin:0;color:#f1f1f2;background:#191819;font:14px/1.5 system-ui}*{box-sizing:border-box}button,input{font:inherit}</style>'+
            (source.scripts ? '<script>'+source.bridge+'</script>' : '') + source.html
        addEventListener('message',e=>{
            if (e.source!==el.contentWindow || e.origin!=='null') return
            const m=e.data
            if (m?.type==='ade-state'&&typeof m.value==='string'&&m.value.length<=4096) {
                try {state=JSON.parse(m.value)} catch {}
            }
            if (m?.type==='ade-targets'&&Array.isArray(m.value)&&m.value.length<=64&&JSON.stringify(m.value).length<12288) targets=m.value
        })
    }
    document.body.append(el)
    await ready
    window.control = async ([op,arg])=>{
        if (!video) return
        if (op==='play'&&arg) await el.play()
        else {
            el.pause()
            if (op==='seek'&&Number.isFinite(arg)) {
                el.currentTime = arg/1000
                if(el.seeking)await new Promise(ok=>el.addEventListener('seeked',ok,{once:true}))
            }
        }
    }
    window.observe = async ()=>{
        await new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(ok)))
        return {state,targets,at:video?Math.round(el.currentTime*1000):0,
            duration:video?Math.round(el.duration*1000):0,running:video&&!el.paused}
    }
}
