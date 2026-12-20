// Browser surface adapter for offline WASM hosts. The host owns the
// simulation, its camera and geometry. No probing outside the canvas.
const UzorPresentation=(()=>{
function dimensions(width,height,limit,software,detail=false){
 const x=Math.max(1,width||1),y=Math.max(1,height||1);
 // Larger software surfaces must be explicitly supported by the WASM core.
 const side=software?(detail?832:512):(detail?2560:1440);
 const area=software?(detail?832*480:152000):(detail?2560*1440:1350000);
 const ratio=Math.min(window.devicePixelRatio||1,Math.min(side,limit)/x,(detail?Math.min(side,limit):side)/y,Math.sqrt(area/(x*y)));
 return [Math.max(1,Math.floor(x*ratio)),Math.max(1,Math.floor(y*ratio))];
}
function sizeCanvas(c,w,h){
 if(c.width!==w)c.width=w;
 if(c.height!==h)c.height=h;
}
function create(target,core,factory,policy=()=>null,invalidate=()=>{}){
 const stats={backend:'',reason:'',frames:0,losses:0,uploaded:0,
   buffers:0,allocations:0,width:0,height:0,frameMs:0,scale:1};
 let version='',gpu=null,overlay=null,ctx=null,image=null,fault='',requested,slow=0,fast=0,last=0;
 target.addEventListener('webglcontextlost',event=>{
    event.preventDefault();stats.losses++;fault='context-lost';gpu=null;invalidate();
 });
 target.addEventListener('webglcontextrestored',()=>{
   // Recreate every buffer, shader and texture before using the restored surface.
   if(stats.losses===1){fault='';requested=null;invalidate()}
 });
 let heavy=0;
 const select=()=>{
    const value=policy();
    const force=['webgl1','webgl2','cpu'].includes(value)?value:'auto';
    if(force!==requested){
      if(requested==='cpu'&&fault==='slow-device')fault='';
      requested=force;
      if(force!=='cpu'&&!gpu&&!fault){
        try{
          const attr={alpha:false,antialias:false,preserveDrawingBuffer:true,failIfMajorPerformanceCaveat:force==='auto'};
          const tryContext=key=>{try{return target.getContext(key,attr)}catch{return null}};
          const v2=force!=='webgl1'&&tryContext('webgl2');
          const gl=v2||tryContext('webgl');
          if(!gl)fault='webgl-unavailable';
          else{
            stats.buffers=0;
            gpu=factory(gl,stats,!!v2);
            version=v2?'webgl2':'webgl1';
            checkGL(gl);
          }
        }catch(e){gpu=null;fault='gpu-init';console.warn('GPU initialization',e.message)}
      }
    }
    const sw=force==='cpu'||!!fault||!gpu;
    if(sw!==(stats.backend==='cpu')){slow=fast=heavy=0;stats.scale=1;last=0}
    stats.backend=sw?'cpu':version;stats.reason=force==='cpu'?'manual':fault;
    if(overlay)overlay.hidden=!sw;
    return sw
 };
 function present(packet,paint){
    const now=performance.now(),dt=now-last;last=now;
    // Use a sustained overload signal. Ignore idle intervals in the menus.
    const floor=packet.minScale??.55;
    const adapt=!packet.idle&&!packet.fixedSize&&dt>0&&dt<350;
    if(!adapt)slow=fast=heavy=0;
    if(adapt){
      slow=dt>40?slow+1:0;fast=dt<21?fast+1:0;
      if(slow>=(packet.detail?18:8)){stats.scale=Math.max(floor,stats.scale-.1);slow=0}
      if(fast>=140){stats.scale=Math.min(1,stats.scale+.05);fast=0}
    }
    if(adapt&&dt>78&&stats.scale<=floor+.01&&stats.backend!=='cpu'&&requested==='auto'){
      if(++heavy>=12){fault='slow-device';select()}
    }else heavy=0;
    stats.frames++;stats.width=packet.w;stats.height=packet.h;
    if(stats.backend!=='cpu'){
       try{gpu(packet);stats.frameMs=performance.now()-now;return}
       catch(e){gpu=null;fault='gpu-draw';console.warn('GPU submission',e.message);select()}
    }
    if(!overlay){
       overlay=document.createElement('canvas');
       overlay.setAttribute('aria-hidden','true');overlay.style.pointerEvents='none';
       overlay.className=target.className;
       ctx=overlay.getContext('2d',{alpha:false});
       if(!ctx)throw Error('Canvas 2D unavailable');
    }
    if(target.nextSibling!==overlay)target.after(overlay);
    overlay.style.imageRendering=packet.smooth?'auto':'pixelated';
    const side=packet.detail?832:512;
    if(packet.w>side||packet.h>side||packet.w*packet.h>(packet.detail?832*480:152000))
       [packet.w,packet.h]=dimensions(packet.w,packet.h,side,true,packet.detail);
    const {w,h}=packet;stats.width=w;stats.height=h;
    sizeCanvas(overlay,w,h);
    const ptr=core.sw_frame(w,h,packet.mode);
    if(!ptr)throw Error('Unsupported software surface size');
    paint(packet);
    if(!image||image.width!==w||image.height!==h)image=ctx.createImageData(w,h);
    image.data.set(new Uint8Array(core.memory.buffer,ptr,w*h*4));
    ctx.putImageData(image,0,0);
    stats.frameMs=performance.now()-now;
 }
 return {select,present,stats,output:()=>stats.backend==='cpu'?overlay:target}
}
function checkGL(gl){
 if(gl.isContextLost()||gl.getError()!==gl.NO_ERROR)throw Error('WebGL resource unavailable')
}

// The 1.0 path accepts the shared GLSL subset with one fragment output.
function program(gl,v2,vertex,fragment,attributes){
 const program=gl.createProgram();
 function attach(stage,code){
   const pixel=stage===gl.FRAGMENT_SHADER;
   if(!v2){
     code=code.replace(/layout\s*\(location=\d+\)\s*in\b/g,'attribute')
       .replace(/out vec4 pixel;/g,'').replace(/\bpixel\b/g,'gl_FragColor')
       .replace(pixel?/\bin\b/g:/\bout\b/g,'varying')
       .replace(/\btexture\(/g,'texture2D(');
   }
   const shader=gl.createShader(stage);
   gl.shaderSource(shader,(v2?'#version 300 es\n':'')+'precision highp float;precision highp int;\n'+code);
   gl.compileShader(shader);
   if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(shader));
   gl.attachShader(program,shader);gl.deleteShader(shader);
 }
 attach(gl.VERTEX_SHADER,vertex);attach(gl.FRAGMENT_SHADER,fragment);
 attributes.forEach((value,i)=>gl.bindAttribLocation(program,i,value));
 gl.linkProgram(program);
 if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
 gl.useProgram(program);gl.enable(gl.DEPTH_TEST);
 return program
}
return {create,dimensions,sizeCanvas,checkGL,program}
})();
