function renderer(g,stats,modern){
 if(!modern)throw Error('Use Rust for legacy contexts');
 const build=(vs,fs,attrs)=>UzorPresentation.program(g,true,vs,fs,attrs);
 const sky=build(`
 out vec2 uv;
 void main(){uv=vec2((gl_VertexID<<1)&2,gl_VertexID&2)*2.-1.;gl_Position=vec4(uv,1.,1.);}
 `,`
 in vec2 uv;out vec4 pixel;
 uniform vec3 front,side,up;uniform float clock;uniform int style;
 float dice(vec2 p){return fract(sin(dot(mod(p,1000.),vec2(23.271,76.912)))*3271.53);}
 float clouds(vec2 p){
    vec2 k=floor(p),u=fract(p);u=u*u*(3.-2.*u);
    return mix(mix(dice(k),dice(k+vec2(1,0)),u.x),mix(dice(k+vec2(0,1)),dice(k+1.),u.x),u.y);
 }
 void main(){
    vec3 d=normalize(front+side*uv.x+up*uv.y);
    float h=max(0.,d.y);
    bool dusk=style==1,night=style==2,paint=style==3;
    vec3 horizon=night?vec3(.69,.41,.58):dusk?vec3(1.,.72,.35):vec3(1.,.82,.58);
    vec3 zen=night?vec3(.042,.051,.157):dusk?vec3(.69,.143,.26):vec3(.085,.44,.63);
    if(paint){horizon=vec3(1.,.73,.46);zen=vec3(.071,.355,.465);}
    vec3 color=mix(horizon,zen,1.-exp(-h*(night?7.2:paint?6.7:3.75)));
    vec3 sun=normalize(vec3(.098,.166,-1.));
    float l=distance(sun,d);
    vec3 rays=night?vec3(.22,.55,.72):vec3(1.,.53,.145);
    color+=rays*(.32*exp(-5.*l)+.27*exp(-14.*l));
    if(night){
      vec2 p=vec2(atan(d.x,-d.z),d.y)*530.;
      float star=dice(floor(p));
      color+=smoothstep(.988,1.,star)*(1.-smoothstep(.13,.5,distance(fract(p),vec2(.5))))*smoothstep(.02,.2,h)*(.76+.24*cos(star*500.+clock*2.));
    }
    if(dusk){
       float a=atan(d.x-sun.x,d.y-sun.y);
       color+=.09*exp(-l*3.)*step(.987,cos(a*68.));
    }
    float r=night?.044:(dusk?.077:paint?.066:.052);
    vec3 disk=night?vec3(.83,1.,.99):vec3(1.,.984,.735);
    color=mix(color,disk,1.-smoothstep(r-.0006,r+.0006,l));
    color+=.21*rays*exp(-abs(l-r)*72.);
    vec2 p=vec2(atan(d.x,-d.z)*6.+clock*.014,h*45.);
    float n=clouds(p)+clouds(p*2.6)*.34+clouds(p*6.)*.11;
    if(paint){
      vec2 q=vec2(atan(d.x,-d.z),d.y+.04*d.x);
      float stroke=clouds(q*vec2(10.,68.)+.08*clock)+.37*clouds(q*vec2(32.,220.));
      float bank=n*.64+stroke*.39+.13*cos(q.y*56.+q.x*6.);
      color+=vec3(.071,.047,.045)*(stroke-.6);
      color=mix(color,vec3(.80,.51,.42),.34*smoothstep(.72,.80,bank)*smoothstep(.02,.13,h));
      color=mix(color,vec3(1.,.84,.61),.65*smoothstep(.85,.90,bank)*smoothstep(.02,.13,h));
      color+=vec3(.99,.50,.23)*(.07+.17*step(.74,bank))*exp(-l*5.);
    }else{
      color=mix(color,night?vec3(.42,.31,.52):vec3(1.,.86,.68),smoothstep(.905,1.08,n)*.5*smoothstep(0.,.17,h));
    }
    color-=.055*dot(uv,uv);
    pixel=vec4(color,1.);
 }`,[]);
 const vert=`
 layout(location=0) in vec3 position;
 layout(location=1) in vec3 normal;
 layout(location=2) in vec3 surface;
 uniform mat4 projection;
 uniform float clock;
 out vec3 pos,nor,st;
 void main(){
    vec3 p=position;
    if(surface.x==21.||surface.x==22.){
      p.x+=.052*cos(clock*2.+p.z*1.83+p.x)*smoothstep(1.7,3.8,p.y);
      p.y+=.028*sin(clock*1.6+p.z*1.6+p.x)*smoothstep(1.7,3.6,p.y);
    }
    pos=p;nor=normal;st=surface;
    gl_Position=projection*vec4(p,1.);
 }`;
 const attrs=['position','normal','surface'];
 const depth=build(vert,'void main(){}',attrs);
 const scene=build(vert,`
 in vec3 pos,nor,st;
 uniform mat4 sunView;
 uniform sampler2D ink,maps,sunMap;
 uniform vec3 eye,light,rider,lamp;
 uniform int style,detail,figure;
 uniform float clock;
 out vec4 pixel;
 float shadow(vec3 n){
    vec3 q=(sunView*vec4(pos+.013*n,1.)).xyz*.5+.5;
    float edge=max(abs(q.x-.5),abs(q.y-.5));
    if(edge>.497)return 1.;
    float result=0.;
    float bias=.00028+.00045*(1.-abs(dot(n,light)));
    float texel=1./float(textureSize(sunMap,0).x);
    for(int x=-1;x<=1;x++)for(int y=-1;y<=1;y++){
       float d=texture(sunMap,q.xy+vec2(x,y)*texel*.78).r;
       result+=step(q.z-bias,d);
    }
    return mix(result/9.,1.,smoothstep(.41,.498,edge));
 }
 void main(){
    int m=int(st.x+.5);
    bool night=style==2,print=style==1,paint=style==3;
    vec3 col=texelFetch(ink,ivec2(m,0),0).rgb;
    vec3 n=normalize(nor),v=normalize(eye-pos);
    float depth=length(eye-pos);
    if(dot(n,v)<0.)n=-n;
    if(print||paint){
      vec3 flatN=normalize(cross(dFdx(pos),dFdy(pos)));
      n=normalize(mix(n,flatN,paint?.39:.64));
    }
    float sun=shadow(n);
    float key=clamp(dot(n,light),0.,1.)*sun;
    float rim=pow(1.-clamp(dot(n,v),0.,1.),3.);
    vec2 uv=st.yz;
    float occ=clamp(length((pos.xz-rider.xz)*vec2(.66,1.52)),0.,1.);
    bool dune=m==18||m==19;
    bool metal=m==6||m==7;
    bool cloth=(m>=8&&m<=14)||m==30;
    float dye=1.;
    if(m<=2)dye=.69+texture(maps,uv*vec2(2.,2.)).g*.43;
    if(cloth){
        vec4 silk=texture(maps,uv*vec2(1.8,1.));
        dye=.69+.42*silk.b;
        if(m==8||m==30)col=mix(col,vec3(1.,.75,.28),smoothstep(.77,1.,silk.a)*(m==8?.55:.25));
    }
    if(dune||m==20){
        float sand=texture(maps,pos.xz*.19).r;
        dye=.62+.535*sand;
        if(m==18){
          col=mix(col,night?vec3(.45,.3,.5):vec3(.71,.34,.23),smoothstep(.075,.265,-pos.y)*.45);
          dye*=.65+.35*occ;
        }
    }
    vec3 dark=night?vec3(.38,.4,.68):vec3(.54,.325,.396);
    vec3 fill=night?vec3(.11,.06,.22):vec3(.17,.08,.105);
    vec3 warm=night?vec3(.81,1.,1.18):vec3(1.11,1.03,.86);
    float hemi=.5+.5*n.y;
    if(print){
       key=floor((key+.05)*3.2)/3.;
       dark=vec3(.34,.155,.245);
       warm=vec3(1.19,1.04,.91);
    }
    vec3 color=col*dye*(dark+hemi*fill+key*warm*.66);
    vec3 edge=night?vec3(.29,.88,1.):vec3(1.,.725,.3);
    color+=edge*rim*(.12+.6*max(0.,dot(n,normalize(vec3(.29,1.,-.7)))))*sun;
    if(metal)color+=edge*.86*pow(max(0.,dot(n,normalize(v+light))),13.)*sun;
    if(print&&!dune&&m!=27&&m!=29)color=mix(color,vec3(.135,.068,.107),smoothstep(.34,.77,rim)*.84);
    if(paint){
       // Dabs use the skinned mesh's UVs, not the screen. Walls and dunes
       // share a continuous world-space pattern across their triangle edges.
       vec2 page=figure==1?uv:vec2(pos.x+.63*pos.z,pos.y-.22*pos.z)*.22;
       if(m==18)page=pos.xz*.137;
       vec4 wash=texture(maps,page);
       float dry=(m<=2?wash.g:m==18?wash.r:wash.b)-.69;
       float inked=texture(maps,page*vec2(2.1,2.7)).g-.69;
       float stroke=dry+.32*inked;
       float value=dot(n,light)+.19*n.y+.54*stroke;
       float lit=smoothstep(.04,.155,value)*smoothstep(.26,.65,sun+.3*stroke);
       float side=smoothstep(.45,.56,value)*lit;
       float high=smoothstep(.83,.94,value)*lit;
       vec3 under=col*vec3(.48,.295,.46)+vec3(.035,.025,.095);
       vec3 mid=col*vec3(.84,.642,.60)+vec3(.057,.015,.045);
       vec3 bright=col*vec3(1.,.945,.84)+vec3(.064,.021,.0);
       color=mix(under,mid,.29*hemi+.71*lit);
       color=mix(color,bright,.78*side+.22*lit);
       color+=vec3(.113,.094,.061)*high;
       color+=stroke*(.23+.46*color)*vec3(1.05,.87,.8)*(figure==1?1.:.77);
       if(m<=2)color+=vec3(.11,.072,.054)*hemi*(1.-lit);
       color+=vec3(.08,.14,.21)*max(dot(n,vec3(-.75,.7,-.1)),0.)*(1.-lit)*(.52+stroke);
       if(m==18)color*=.60+.40*occ;
       if(m==15)color=vec3(.045,.037,.089)+n.y*.016;
       if(m==8)color=mix(color,vec3(.205,.083,.15),.62*(1.-smoothstep(.23,.36,wash.a)));
       if(!dune){
          float border=smoothstep(.29,.50,rim+.34*stroke);
          float gleam=smoothstep(.08,.39,dot(n,vec3(.56,.68,-.46)));
          color=mix(color,vec3(.128,.065,.132),border*.76);
          color=mix(color,vec3(1.,.826,.39),border*gleam*(.48+.45*sun));
          if(metal){
             float spec=dot(n,normalize(v+light))+.22*stroke;
             color+=vec3(.75,.64,.44)*smoothstep(.84,.87,spec)*sun;
          }
       }
    }
    if(m==27||m==29){
       vec2 q=pos.xz;
       float a=sin(q.x*1.5+q.y*4.6+clock*1.23+1.5*sin(q.y*2.+q.x*.61+clock));
       vec2 swirl=vec2(.21*a,.05*sin(q.x+clock*.82));
       vec4 w=texture(maps,(q+swirl)*vec2(.069,.26)+vec2(.009,-.017)*clock);
       float b=w.g+.32*w.r+.106*a;
       float stripe=smoothstep(1.11,1.25,b);
       float shine=pow(max(0.,dot(normalize(vec3(-.098,.0,1.)),normalize(vec3(v.x,0.,v.z)))),87.);
       vec3 shallow=night?vec3(.095,.49,.59):vec3(.16,.71,.64);
       vec3 pool=mix(col*.82,shallow,smoothstep(.66,.93,b));
       color=pool*(.65+.35*sun)+edge*shine*(.04+stripe*.59)+vec3(.085,.18,.18)*stripe;
       float ripple=sin(q.y*15.+.92*sin(q.x*4.+clock)+clock*2.);
       color+=vec3(1.,.79,.42)*shine*smoothstep(.86,1.,ripple)*smoothstep(.65,.94,b)*.72;
       if(m==29)color=mix(color,edge,.24+stripe*.55);
    }
    if(m==16||m==17||m==28||m==31)color=col*(1.12+.22*sin(clock*4.3+pos.y*3.))+vec3(.11);
    vec3 dl=lamp-pos;
    color+=vec3(1.,.39,.075)*(.28+.035*sin(11.*clock))*max(0.,dot(n,normalize(dl)))/(1.+22.*dot(dl,dl));
    vec3 mist=night?vec3(.5,.32,.58):print?vec3(1.,.56,.31):vec3(1.,.744,.494);
    float haze=1.-exp(-.027*max(0.,depth-8.));
    color=mix(color,mist,haze*.92);
    if(m==19||m==20)color=mix(color,mist,smoothstep(24.,63.,depth)*.41);
    if(paint&&figure!=1){
       float distanceFade=smoothstep(5.,33.,depth);
       vec3 air=mix(vec3(.74,.367,.347),vec3(1.,.741,.455),smoothstep(0.,6.,pos.y));
       color=mix(color,air,.38*distanceFade);
    }
    // Encode only local depth in the offscreen alpha channel. This keeps
    // silhouettes crisp without a second normal buffer or an extra draw pass.
    float z=clamp(.42+(depth-length(eye-rider))*.164,.01,.79);
    pixel=vec4(color,figure==1?z:1.);
 }`,attrs);
 // Two translucent, depth-tested wisps. The moving pipe socket is a bone
 // in the actual rig, so the emitter stays attached in all three views.
 const wisps=build(`
 uniform mat4 projection;
 uniform vec3 bowl,cameraRight,wind;
 uniform float clock;
 out vec2 local;
 void main(){
    float u=float(gl_VertexID/2)/40.,edge=float(gl_VertexID%2)*2.-1.;
    float phase=clock*2.0944+float(gl_InstanceID)*1.75;
    float drift=u*(.044+.065*sin(phase-7.*u)+.038*sin(phase*2.-12.*u));
    vec3 center=bowl+vec3(0.,.005+.67*u,0.)+cameraRight*drift+wind*u*u;
    float width=(.012+.036*u)*(.81+.24*cos(phase-15.*u));
    gl_Position=projection*vec4(center+cameraRight*(edge*width),1.);
    local=vec2(edge,u);
 }`,`
 in vec2 local;out vec4 pixel;
 void main(){
    float strength=(1.-smoothstep(.23,1.,abs(local.x)))*(1.-smoothstep(.06,.9,local.y));
    pixel=vec4(1.,.894,.708,strength*.54);
 }`,[]);
 const post=build(`
 out vec2 tex;
 void main(){vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);tex=p;gl_Position=vec4(p*2.-1.,0.,1.);}
 `,`
 in vec2 tex;out vec4 pixel;uniform sampler2D frame;uniform int style,detail;
 vec3 hot(vec3 c){return c*max(smoothstep(.86,1.,min(c.g,c.b))*.72,smoothstep(.86,1.,min(c.g,c.r))*.47);}
 void main(){
   vec2 px=1./vec2(textureSize(frame,0));vec4 rgba=texture(frame,tex);vec3 c=rgba.rgb;
   if(detail>0){
     vec3 a=texture(frame,tex+vec2(px.x,0)).rgb,b=texture(frame,tex-vec2(px.x,0)).rgb;
     vec3 d=texture(frame,tex+vec2(0,px.y)).rgb,e=texture(frame,tex-vec2(0,px.y)).rgb;
     float x=length(a-b),y=length(d-e);
     c=mix(c,x>y?(d+e)*.5:(a+b)*.5,.4*smoothstep(.25,.72,x+y));
     vec3 bleed=vec3(0.);
     for(int i=0;i<10;i++){
        float f=float(i);
        bleed+=hot(texture(frame,tex+px*vec2(cos(2.4*f),sin(2.4*f))*(2.+f*1.04)).rgb);
     }
     c+=bleed*.056;
   }
   if(style==3){
     vec2 offset=px*clamp(.00172/px.y,1.,2.4);
     float z=rgba.a;
     float k=texture(frame,tex+vec2(offset.x,0.)).a;
     float l=texture(frame,tex-vec2(offset.x,0.)).a;
     float m=texture(frame,tex+vec2(0.,offset.y)).a;
     float n=texture(frame,tex-vec2(0.,offset.y)).a;
     float gap=z-min(min(k,l),min(m,n));
     float line=smoothstep(.014,.054,gap)*.8;
     float inside=max(max(k,l),max(m,n))-z;
     c=mix(c,vec3(.114,.056,.112),line);
     c=mix(c,vec3(.219,.085,.136),.41*smoothstep(.044,.27,inside)*(1.-smoothstep(.49,.85,c.r)));
     c*=vec3(1.02,1.00,1.055);
   }
   vec2 r=tex-.5;
   float grain=fract(52.982*fract(dot(gl_FragCoord.xy,vec2(.06711056,.00583715))))-.5;
   c*=1.06-.46*dot(r,r);
   if(style==1)c=floor(c*21.+.5)/21.;
   pixel=vec4(c+grain*(style==1?.047:style==3?.032:.018),1.);
 }`,[]);
 const tex=(unit,filter,repeat=false)=>{
   const t=g.createTexture();
   g.activeTexture(g.TEXTURE0+unit);g.bindTexture(g.TEXTURE_2D,t);
   for(const axis of [g.TEXTURE_WRAP_S,g.TEXTURE_WRAP_T])g.texParameteri(g.TEXTURE_2D,axis,repeat?g.REPEAT:g.CLAMP_TO_EDGE);
   for(const f of [g.TEXTURE_MIN_FILTER,g.TEXTURE_MAG_FILTER])g.texParameteri(g.TEXTURE_2D,f,filter);
   return t
 };
 const palette=tex(0,g.NEAREST),surface=tex(1,g.LINEAR,true),sun=tex(2,g.NEAREST),frame=tex(3,g.LINEAR);
 const light=g.createFramebuffer(),color=g.createFramebuffer(),z=g.createRenderbuffer();
 let shade=-1,quality=-1,width=0,height=0,shadowSize;
 const arrays=[0,1,2].map(()=>{
    const vao=g.createVertexArray();g.bindVertexArray(vao);
    const v=g.createBuffer(),e=g.createBuffer();
    g.bindBuffer(g.ARRAY_BUFFER,v);
    for(let i=0;i<3;i++){g.enableVertexAttribArray(i);g.vertexAttribPointer(i,3,g.FLOAT,false,36,i*12)}
    g.bindBuffer(g.ELEMENT_ARRAY_BUFFER,e);g.bindVertexArray(null);return {vao,v,e,n:0,cap:0}
 });
 function upload(i){
   const b=arrays[i],n=core.vertex_count(i),count=core.index_count(i);
   g.bindVertexArray(b.vao);
   if(!b.cap||i===2){
     const idx=new Uint32Array(core.memory.buffer,core.indices(i),count);
     g.bufferData(g.ELEMENT_ARRAY_BUFFER,idx,g.STATIC_DRAW);b.n=count
   }
   const data=new Float32Array(core.memory.buffer,core.vertices(i),9*n);
   g.bindBuffer(g.ARRAY_BUFFER,b.v);
   if(data.byteLength>b.cap){g.bufferData(g.ARRAY_BUFFER,data.byteLength,g.DYNAMIC_DRAW);b.cap=data.byteLength;stats.buffers+=b.cap;stats.allocations++}
   if(data.length)g.bufferSubData(g.ARRAY_BUFFER,0,data);
   stats.uploaded+=data.byteLength;g.bindVertexArray(null)
 }
 const sync=(unit,t)=>{g.activeTexture(g.TEXTURE0+unit);g.bindTexture(g.TEXTURE_2D,t)};
 const use=p=>{g.useProgram(p);return name=>g.getUniformLocation(p,name)};
 const draw=figure=>{
    for(const b of arrays)if(b.n){
        if(figure)g.uniform1i(figure,b===arrays[1]?1:0);
        g.bindVertexArray(b.vao);g.drawElements(g.TRIANGLES,b.n,g.UNSIGNED_INT,0)
    }
    g.bindVertexArray(null)
 };
 const check=()=>{if(g.checkFramebufferStatus(g.FRAMEBUFFER)!==g.FRAMEBUFFER_COMPLETE)throw Error('Incomplete scene buffer')};
 return ({w,h,p})=>{
    if(!arrays[0].cap)upload(0);
    upload(1);upload(2);
    if(shade!==style){
       shade=style;sync(0,palette);const ptr=core.palette(style);
       g.texImage2D(g.TEXTURE_2D,0,g.RGBA,32,1,0,g.RGBA,g.UNSIGNED_BYTE,new Uint8Array(core.memory.buffer,ptr,128))
    }
    if(quality!==detail){
       quality=detail;
       const n=[32,128,512][detail],ptr=core.texture(detail);
       sync(1,surface);
       g.texImage2D(g.TEXTURE_2D,0,g.RGBA,n,n,0,g.RGBA,g.UNSIGNED_BYTE,new Uint8Array(core.memory.buffer,ptr,n*n*4));
       g.generateMipmap(g.TEXTURE_2D);
       g.texParameteri(g.TEXTURE_2D,g.TEXTURE_MIN_FILTER,detail?g.LINEAR_MIPMAP_LINEAR:g.NEAREST);
       g.texParameteri(g.TEXTURE_2D,g.TEXTURE_MAG_FILTER,detail?g.LINEAR:g.NEAREST);
       shadowSize=[512,1024,2048][detail];sync(2,sun);
       g.texImage2D(g.TEXTURE_2D,0,g.DEPTH_COMPONENT24,shadowSize,shadowSize,0,g.DEPTH_COMPONENT,g.UNSIGNED_INT,null);
       g.bindFramebuffer(g.FRAMEBUFFER,light);
       g.framebufferTexture2D(g.FRAMEBUFFER,g.DEPTH_ATTACHMENT,g.TEXTURE_2D,sun,0);
       g.drawBuffers([g.NONE]);g.readBuffer(g.NONE);check()
    }
    if(w!==width||h!==height){
       width=w;height=h;sync(3,frame);
       g.texImage2D(g.TEXTURE_2D,0,g.RGBA,w,h,0,g.RGBA,g.UNSIGNED_BYTE,null);
       g.bindRenderbuffer(g.RENDERBUFFER,z);g.renderbufferStorage(g.RENDERBUFFER,g.DEPTH_COMPONENT24,w,h);
       g.bindFramebuffer(g.FRAMEBUFFER,color);
       g.framebufferTexture2D(g.FRAMEBUFFER,g.COLOR_ATTACHMENT0,g.TEXTURE_2D,frame,0);
       g.framebufferRenderbuffer(g.FRAMEBUFFER,g.DEPTH_ATTACHMENT,g.RENDERBUFFER,z);check()
    }
    g.bindFramebuffer(g.FRAMEBUFFER,light);
    g.viewport(0,0,shadowSize,shadowSize);g.enable(g.DEPTH_TEST);
    g.clear(g.DEPTH_BUFFER_BIT);
    let u=use(depth);
    g.uniformMatrix4fv(u('projection'),false,p.subarray(16,32));g.uniform1f(u('clock'),p[53]);draw();
    g.bindFramebuffer(g.FRAMEBUFFER,color);g.viewport(0,0,w,h);g.clear(g.DEPTH_BUFFER_BIT);
    g.disable(g.DEPTH_TEST);u=use(sky);
    g.uniform1i(u('style'),style);g.uniform1f(u('clock'),p[53]);
    ['front','side','up'].forEach((key,i)=>g.uniform3fv(u(key),p.subarray(35+i*3,38+i*3)));
    g.drawArrays(g.TRIANGLES,0,3);
    g.enable(g.DEPTH_TEST);u=use(scene);
    g.uniformMatrix4fv(u('projection'),false,p.subarray(0,16));
    g.uniformMatrix4fv(u('sunView'),false,p.subarray(16,32));
    g.uniform3fv(u('eye'),p.subarray(32,35));g.uniform3fv(u('light'),p.subarray(44,47));
    g.uniform3fv(u('rider'),p.subarray(47,50));g.uniform3fv(u('lamp'),p.subarray(50,53));
    g.uniform1i(u('style'),style);g.uniform1i(u('detail'),detail);g.uniform1f(u('clock'),p[53]);
    g.uniform1i(u('ink'),0);g.uniform1i(u('maps'),1);g.uniform1i(u('sunMap'),2);draw(u('figure'));
    if(detail>0){
       u=use(wisps);
       g.uniformMatrix4fv(u('projection'),false,p.subarray(0,16));
       g.uniform3fv(u('bowl'),p.subarray(60,63));g.uniform1f(u('clock'),p[53]);
       const len=Math.hypot(...p.subarray(38,41));
       g.uniform3f(u('cameraRight'),p[38]/len,p[39]/len,p[40]/len);
       g.uniform3f(u('wind'),-.24-.28*p[54]*Math.cos(p[57]),0.,.28*p[54]*Math.sin(p[57]));
       g.depthMask(false);g.colorMask(true,true,true,false);
       g.enable(g.BLEND);g.blendFunc(g.SRC_ALPHA,g.ONE_MINUS_SRC_ALPHA);
       g.drawArraysInstanced(g.TRIANGLE_STRIP,0,82,2);
       g.disable(g.BLEND);g.depthMask(true);g.colorMask(true,true,true,true)
    }
    g.bindFramebuffer(g.FRAMEBUFFER,null);g.disable(g.DEPTH_TEST);u=use(post);
    g.uniform1i(u('style'),style);g.uniform1i(u('detail'),detail);g.uniform1i(u('frame'),3);
    g.drawArrays(g.TRIANGLES,0,3);
    UzorPresentation.checkGL(g)
 }
}
