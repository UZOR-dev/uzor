async function host(source, slice) {
    // All guest script runs inside an opaque sandbox. Only this wrapper is inspected.
    const audio = source.kind === 'audio'
    const picker = document.querySelector('#transfer')
    let file = picker?.files[0]
    picker?.remove()
    if(source.src==='local' && !file)throw Error('Missing media file')
    if(slice){
        const [start,size,ext]=slice
        if(!file||start<16||size<=0||start+size>file.size)throw Error('Missing chat media')
        const type=({jpg:'jpeg',mp3:'mpeg',m4a:'mp4',m4v:'mp4',oga:'ogg',ogv:'ogg'})[ext]||ext
        file=new File([file.slice(start,start+size)],'clip.'+ext,{type:source.kind+'/'+type})
    }
    const local=file&&URL.createObjectURL(file)
    if(source.kind==='image'){
        const im=new Image()
        im.src=local
        await im.decode()
        const s=Math.min(1,1800/Math.max(im.naturalWidth,im.naturalHeight))
        const canvas=document.createElement('canvas')
        canvas.width=Math.max(1,Math.round(im.naturalWidth*s))
        canvas.height=Math.max(1,Math.round(im.naturalHeight*s))
        canvas.getContext('2d').drawImage(im,0,0,canvas.width,canvas.height)
        const png=canvas.toDataURL('image/png').split(',')[1]
        URL.revokeObjectURL(local)
        window.observe=()=>({png,targets:[],state:{width:im.naturalWidth,height:im.naturalHeight}})
        return
    }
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
        if (!local&&!/^data:(video\/(webm|mp4)|audio\/(ogg|mpeg|wav|webm));base64,/.test(source.src)) throw Error('Local media only')
        el.muted = !audio
        el.loop = true
        el.src = local||source.src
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
    if(file&&el.videoWidth)state={width:el.videoWidth,height:el.videoHeight}
    if(audio&&file&&file.size<8000000&&el.duration<120){
        try{
            const buffer=await new OfflineAudioContext(1,1,16000).decodeAudioData(await file.arrayBuffer())
            const data=buffer.getChannelData(0), bins=new Array(256).fill(0)
            for(let i=0;i<data.length;i++){
                const j=Math.floor(i*256/data.length)
                bins[j]=Math.max(bins[j],Math.abs(data[i]))
            }
            const scale=255/Math.max(0.001,...bins)
            state={peaks:bins.map(v=>Math.round(v*scale))}
        }catch{}
    }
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
