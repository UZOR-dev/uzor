// Scene objects share the canvas transform and hit map of the device views.
// The only textures come from the host. No DOM snapshots or network calls.
'use strict';
const {objects,signals,channels,tracks,knobs}=require('../../uzor/js/performance.cjs');
const tau=Math.PI*2;
const clamp=t=>Math.max(0,Math.min(1,t));
const pad=n=>String(n).padStart(2,'0');
const time=n=>pad(Math.floor(n/60))+':'+pad(Math.floor(n%60));
const tones=['#ff977d','#f7d489','#92f2cf','#c9afff','#85cdff'];
const ink='#fff8ee',quiet='#c4bfc5';
function scenic({c,s,w,h,media,within,box,line,type,dot,grad,halo,target,meters,bands,history}){
  const values=[...bands,...meters], progress=s.frame/(history.frames-1||1);
  function polygon(pts,fill,stroke,width=1){
    c.beginPath();pts.forEach(([x,y],i)=>i?c.lineTo(x,y):c.moveTo(x,y));c.closePath();
    if(fill){c.fillStyle=fill;c.fill();}
    if(stroke){c.lineWidth=width;c.strokeStyle=stroke;c.stroke();}
  }
  function card(x,y,W,H,r,color){
    box(x+3,y+11,W,H,r,'#02010962');
    const rim=grad(x,y,x+W,y+H,'#fff7e29c','#ffd7c623','#ffffff34','#e2f8ff95');
    box(x,y,W,H,r,grad(x,y,x+.72*W,y+H,'#34303be6','#181820e8','#15141bea'),rim,1.8);
    c.save();c.clip();halo(x+.05*W,y,Math.max(W,H)*.83,color+'35');
    box(x+3,y+3,W-6,H-6,r-3,null,'#ffffff14',1.8);c.restore();
  }
  function words(value,width,size,lines=4){
    c.font='500 '+size+'px "Segoe UI", Arial, sans-serif';
    const result=[];
    let current='';
    for(const word of value.trim().split(/\s+/)){
      const candidate=current?current+' '+word:word;
      if(c.measureText(candidate).width<=width){current=candidate;continue;}
      if(current)result.push(current);
      current='';
      for(const ch of word){
        if(c.measureText(current+ch).width>width){result.push(current);current='';}
        current+=ch;
      }
    }
    if(current)result.push(current);
    if(result.length>lines){
      result.length=lines;
      result[lines-1]=Array.from(result[lines-1]).slice(0,-2).join('')+'…';
    }
    return result;
  }
  function avatar(x,y,r,col){
    dot(x,y,r,grad(x-r,y-r,x+r,y+r,'#fff2c3',col,'#554169','#191926'),'#ffffffa0',1.4);
    c.save();c.clip();
    for(let i=0;i<5;i++){
      c.beginPath();c.arc(x-r*.5,y+r*1.22,r*(1.15+i*.13),tau*.53,tau);
      c.lineWidth=r*.09;c.strokeStyle='#251331aa';c.stroke();
    }
    dot(x+r*.36,y-r*.36,r*.17,ink);c.restore();
  }
  function head(o,W,col){
    avatar(52,52,29,col);
    type(words(o.title||o.id,W-143,26,1)[0],97,39,26,ink);
    type(words(o.subtitle||'• • •',W-143,17,1)[0],97,71,17,quiet,'left',400);
    for(let i=0;i<3;i++)dot(W-59+i*10,49,2.4,quiet);
  }
  function chat(o,W,H,col,hit){
    head(o,W,col);
    line(24,104,W-24,104,'#ffffff24',1);
    c.save();box(14,118,W-28,H-215,12,'#00000001');c.clip();
    const typing=o.typing==='receive';
    let y=H-101-(typing?66:0);
    if(typing){
      box(22,y+12,101,49,25,'#ffffff24');
      for(let j=0;j<3;j++)dot(50+j*22,y+37-4*Math.sin(s.beat*9-j*1.5),4.8,ink);
    }
    for(const m of [...o.messages].reverse()){
      const rows=words(m.text,W-114,23,6);
      const h=34+rows.length*30+(m.outgoing?19:0);
      const w=Math.min(W-64,Math.max(109,...rows.map(v=>c.measureText(v).width+44)));
      const t=s.paused?1:1-(1-clamp(m.age*3.9))**3;
      y-=h*t;
      const x=m.outgoing?W-20-w:20;
      c.save();c.globalAlpha*=.22+.78*t;
      c.translate(x+(m.outgoing?21:-21)*(1-t),y);
      box(0,0,w,h,25,m.outgoing?grad(0,0,w,h,col,'#f9d1c5'):'#ffffff21','#ffffff29',1);
      const color=m.outgoing?'#231623':ink;
      rows.forEach((v,j)=>type(v,21,31+j*30,23,color,'left',500));
      if(m.outgoing)for(let i=0;i<(m.age>.4?2:1);i++){
        const a=w-42+i*7,b=h-19;
        line(a,b,a+5,b+5,color,2);line(a+5,b+5,a+15,b-7,color,2);
      }
      c.restore();y-=13;
    }
    c.restore();
    box(18,H-80,W-36,61,31,'#09091180','#ffffff26');
    line(38,H-49,59,H-49,quiet);line(48,H-60,48,H-38,quiet);
    type(o.typing==='send'?'•••':'Message',79,H-50,21,quiet,'left',400);
    dot(W-50,H-50,23,col);
    line(W-50,H-39,W-50,H-61,'#24151d',3);
    for(const d of [-1,1])line(W-50,H-61,W-50+d*10,H-51,'#24151d',3);
    hit('receive',23,H-77,W-110,55);hit('send',W-78,H-78,56,56);
  }
  function post(o,W,H,col,hit){
    head(o,W,col);
    const t=s.paused?1:clamp((o.sent??1)*4);
    c.save();c.globalAlpha*=.22+.78*t;
    const rows=words(o.text||'…',W-55,24,3);
    rows.forEach((v,i)=>type(v,27,118+31*i+12*(1-t),24,ink,'left',500));c.restore();
    line(24,H-72,W-24,H-72,'#ffffff32',1);
    const y=H-36;
    c.save();c.translate(49,y);
    const z=1+Math.sin(clamp((o.heartAge??1)*3.2)*Math.PI)*.52;c.scale(z,z);
    c.beginPath();c.moveTo(0,12);
    c.bezierCurveTo(-31,-7,-9,-22,0,-10);c.bezierCurveTo(9,-22,31,-7,0,12);
    c.strokeStyle=o.heart?col:quiet;c.lineWidth=2.3;c.stroke();
    if(o.heart){c.fillStyle=col;c.fill();}c.restore();
    type(o.heart?'1':'0',78,y,20,o.heart?col:quiet);
    const accent=o.share?'#83efc4':quiet;
    for(const n of [-1,1]){
      const x=172+13*n;
      line(x,y+5*n,x,y-9*n,accent);
      line(x,y-9*n,x-20*n,y-9*n,accent);
      line(x,y+5*n,x-6*n,y-n,accent);line(x,y+5*n,x+6*n,y-n,accent);
    }
    type(o.share?'1':'0',204,y,20,accent);
    type('Post  ↗',W-28,y,20,col,'right');
    hit('heart',20,H-66,99,60);hit('share',137,H-66,105,60);hit('publish',W-142,H-66,123,60);
  }
  function transport(x,y,hit){
    for(const n of [-1,1]){
      const a=x+n*68;
      polygon([[a+n*9,y],[a-n*9,y-12],[a-n*9,y+12]],ink);
      box(a+n*12-1.6,y-12,3.2,24,1,ink);
    }
    if(s.paused)polygon([[x+14,y],[x-8,y-15],[x-8,y+15]],ink);
    else for(const n of [-1,1])box(x+n*6-3.5,y-14,7,28,2,ink);
    if(hit){
      hit('transport.prev',x-96,y-24,55,48);
      hit('transport.play',x-27,y-24,54,48);
      hit('transport.next',x+41,y-24,55,48);
    }
  }
  function wave(x,y,width,height,count,col,channel=-1){
    for(let i=0;i<count;i++){
      const n=Math.floor(i*history.frames/count);
      const v=channel<0?history.signals[n][4]:history.levels?.[n]?.[channel]||0;
      const h=2+height*Math.min(1,v);
      box(x+width*i/count,y-h*.5,Math.max(1,width/count*.65),h,1.5,i/count<=progress?col:col+'60');
    }
    box(x+width*progress-1,y-height/2-3,2,height+6,1,ink);
  }
  function player(o,W,H,col,hit){
    c.save();box(20,21,86,86,17,'#12101c');c.clip();
    halo(45,33,83,col+'de');
    for(let i=0;i<13;i++)dot(63,83+5*Math.sin(i*.42+s.beat*.4),12+i*3.5,null,i%3?col:'#fff3df',1.3);
    c.restore();
    type(words(o.title||o.id,W-174,26,1)[0],129,46,26,ink);
    type(words(o.subtitle||time(s.frame/s.fps),W-174,19,1)[0],129,80,19,quiet,'left',400);
    for(let i=0;i<4;i++){const a=5+meters[i]*32;box(W-52+7*i,60-a/2,4,a,2,col);}
    wave(25,145,131,32,31,col);hit('transport.seek',23,120,136,51);
    transport(296,145,hit);
  }
  function timer(o,W,H,col,hit){
    const t=Math.ceil(o.left);
    box(26,22,W-52,28,14,'#03030769','#ffffff36');
    const x=42+(W-84)*o.left/o.seconds;
    box(37,32,x-32,8,4,col);dot(x,36,11,ink);
    type(time(t),W/2,102,90,ink,'center',400,true);
    type(o.running?'Ⅱ':'▶',W-38,106,20,col,'center');
    hit('running',17,56,W-34,H-66);
  }
  function mixer(o,W,H,col,hit){
    type(o.title||'Mixer',26,44,28,ink);
    type(pad(s.bar+1)+' · '+pad(s.step+1),W-25,45,21,col,'right',500,true);
    line(23,84,W-23,84,'#ffffff2e',1);
    for(const [i,name] of channels.entries()){
      const x=61+i*82,y=105,v=s.faders[name],a=tones[i];
      box(x-37,y,75,322,11,'#090910b8','#ffffff1c');
      type(name.toUpperCase(),x,y+26,15,ink,'center',600,true);
      box(x-10,y+56,7,203,3,'#050508','#ffffff29',1);
      const sy=y+255-v*97;
      for(let j=0;j<=32;j++){
        const Y=y+59+j*6.2;
        line(x-27,Y,x-(j%4===0?16:21),Y,'#dedbe966',1.4);
        box(x+16,Y,10,4,0,1-j/32<=meters[i]?(j<4?'#ff8b74':a):'#35383d');
      }
      box(x-23,sy-13,33,26,3,grad(x,sy-13,x,sy+13,'#fff6df','#8a8386','#47424b','#e2dce4'),'#0b0a0c',2);
      line(x-20,sy,x+7,sy,a,3);
      type(Math.round(v*100)+'%',x,y+293,18,a,'center',600,true);
      hit('fader.'+name,x-36,y+40,72,232,{value:v,min:0,max:2});
    }
    for(const [i,k] of ['LOW','MID','HIGH','HIT'].entries()){
      const y=463+i*28;
      type(k,29,y,15,quiet,'left',600,true);
      box(105,y-3,W-142,7,3,'#ffffff17');
      box(105,y-3,(W-142)*bands[i],7,3,tones[i]);
    }
  }
  function phrase(o,W,H,col,hit){
    type(o.title||'Sequence',22,36,23,ink);
    type('16 / '+pad(s.step+1),W-22,37,18,col,'right',500,true);
    for(const [i,name] of tracks.entries()){
      const y=84+i*45;
      type(name,22,y,18,tones[i],'left',600,true);
      type(s.program[i].replace(/\s/g,''),92,y,16,ink,'left',400,true);
      hit('pattern.'+name,18,y-18,274,36,{value:s.program[i]});
      for(let j=0;j<16;j++){
        const x=303+j*12.6,h=j===s.step?26:s.cells[i][j]?17:4;
        box(x,y-h/2,9,h,2,j===s.step?ink:s.cells[i][j]?tones[i]:'#ffffff42');
        hit('cell.'+name+'.'+j,x-1,y-16,12,32);
      }
    }
  }
  function timeline(o,W,H,col,hit){
    transport(119,39,hit);
    type(time(s.frame/s.fps)+' · '+pad(s.frame%s.fps),245,39,21,ink,'left',500,true);
    for(const [i,name] of ['art','amp','drums','code'].entries()){
      const x=450+92*i;
      box(x,19,84,38,7,s.view===name?col+'55':'#ffffff09',s.view===name?col:'#ffffff3b');
      type(name==='art'?'APP':name.toUpperCase(),x+42,38,16,ink,'center',600,true);
      hit('view.'+name,x,19,84,38);
    }
    type(words(o.title||'Sequence',238,20,1)[0],W-23,39,20,quiet,'right');
    const width=W-48;
    wave(24,93,width,43,265,col);
    for(const [i,cue] of history.cues.entries()){
      const x=24+width*cue.frame/history.frames;
      const cw=width*((history.cues[i+1]?.frame??history.frames)-cue.frame)/history.frames;
      const active=cue.frame<=s.frame && s.frame<(history.cues[i+1]?.frame??history.frames);
      box(x,131,cw-3,56,7,active?col+'55':'#ffffff10',active?col:'#ffffff2b');
      box(x,131,cw-3,4,2,tones[i%5]);
      if(cw>30)type(pad(i+1),x+cw/2,160,17,active?ink:quiet,'center',500,true);
    }
    const play=24+progress*width;
    line(play,65,play,192,ink,2);
    polygon([[play-6,64],[play+6,64],[play,72]],ink);
    hit('transport.seek',24,64,width,128);
  }
  function panel(o,W,H,col,hit){
    const crop=o.crop||s.source,[sx,sy,sw,sh]=crop;
    const z=Math.min(W/(w*sw),H/(h*sh));
    const a=w*sw*z,b=h*sh*z,x=(W-a)/2,y=(H-b)/2;
    box(x+2,y+9,a,b,15,'#07071180');
    c.save();box(x,y,a,b,15,'#1a1923');c.clip();
    if(media){
      const mw=media.videoWidth||media.width,mh=media.videoHeight||media.height;
      if(mw>0&&mh>0)c.drawImage(media,mw*sx,mh*sy,mw*sw,mh*sh,x,y,a,b);
    }else type(o.title||'Capture',W/2,H/2,29,quiet,'center');
    c.restore();box(x,y,a,b,15,null,col+'bf',2);
    hit('place',x,y,a,b,{crop});
  }
  function caption(o,W,H,col){
    box(0,0,W,H,24,grad(0,0,W,H,'#0e0a14ed','#1c1720df'));
    box(19,22,6,H-44,3,col);
    const rows=words(o.text||o.title||o.id,W-81,35,2);
    rows.forEach((v,i)=>type(v,48,H/2+(i-(rows.length-1)/2)*44,35,ink));
  }
  function tape(o,W,H,col,hit){
    type(o.title||'Master',25,37,21,ink);
    type(time(s.frame/s.fps),W-24,37,19,col,'right',500,true);
    wave(25,98,W-50,67,103,col);
    hit('transport.seek',25,57,W-50,82);
  }
  const widgets={chat,post,mixer,phrase,player,timer,tape,timeline,panel,caption};
  function layers(plane){
    for(const o of s.objects){
      if(o.plane!==plane || o.opacity===0)continue;
      const [W,H]=objects[o.kind],col=o.color||'#ffb688';
      const [a,b,size]=o.pos,amount=values[signals.indexOf(o.bind)];
      const life=s.paused?1:1-(1-clamp(Math.min(o.start===0?1:o.age+.045,o.remaining)*4.4))**3;
      const z=size*(1+o.pulse*amount)*(.94+.06*life);
      within(a*1600-W*z/2,b*900-H*z/2+23*(1-life)-7*o.pulse*amount,z,()=>{
        c.globalAlpha*=o.opacity*life;
        const hit=(key,...args)=>target('object.'+o.id+'.'+key,...args);
        if(o.kind!=='panel')hit('place',0,0,W,H,{pos:o.pos});
        if(!['panel','caption'].includes(o.kind))card(0,0,W,H,Math.min(38,H*.24),col);
        widgets[o.kind](o,W,H,col,hit);
      });
    }
  }
  function cursor(){
    const a=s.pointer;
    if(!a || !a.opacity)return;
    const t=clamp(a.age*2.35);
    c.save();c.translate(a.x*w,a.y*h);c.scale(Math.min(w/1600,h/900),Math.min(w/1600,h/900));
    c.globalAlpha*=a.opacity;
    if(a.click){
      c.save();c.globalAlpha*=1-t;
      dot(0,0,10+t*36,'#ffb07044','#ffb881',3);c.restore();
      const k=1-.19*Math.sin(Math.PI*t);c.scale(k,k);
    }
    const pts=[[0,0],[11,38],[17,24],[31,22]];
    c.lineJoin='round';
    polygon(pts,'#1b1420','#0f0d1a96',8);polygon(pts,'#221926',ink,3.8);c.restore();
  }
  function background(){
    const mode=s.background;
    if(mode==='clear')return;
    c.save();
    const rack=mode==='rack',mesh=mode==='mesh';
    const palette=rack?['#321e20','#100e13','#492c29']:mesh?['#21122c','#0c1123','#1e394a']:['#16232b','#0c0f17','#29202e'];
    box(-1600,-1600,4800,4100,0,grad(0,0,1380,960,...palette));
    halo(315+Math.cos(s.beat*.27)*90,125,760,(rack?'#ea8969':'#7865db')+'3c');
    halo(1340,842,880,(rack?'#763733':'#317f86')+'46');
    if(rack){
      const keys=Object.keys(knobs);
      for(const row of [0,1,2]){
        for(let i=0;i<7;i++){
          const x=89+237*i,y=130+row*314,key=keys[i];
          const [lo,hi]=knobs[key],v=s.amp[key],u=(v-lo)/(hi-lo);
          const light=meters[(i+row)%5];
          halo(x+2,y+5,126,'#07040bde');
          for(let j=0;j<=32;j++){
            const a=tau*(.37+.76*j/32),X=Math.cos(a),Y=Math.sin(a);
            line(x+X*86,y+Y*86,x+X*96,y+Y*96,j/32<=light?'#ffc68b':'#ffe4d92e',3.3);
          }
          dot(x+1,y+7,75,'#0e0a0c');
          dot(x,y,72,grad(x-70,y-70,x+75,y+50,'#967a67','#54413b','#0d0b10','#694d3e'));
          dot(x,y-2,64,grad(x-26,y-80,x+61,y+66,'#715144','#241f20','#1c191b'),'#dcc5a231',2);
          const a=tau*(.37+.76*u);
          line(x+19*Math.cos(a),y+19*Math.sin(a),x+59*Math.cos(a),y+59*Math.sin(a),'#ffd6a9',5);
          type(key.toUpperCase(),x,y+113,18,'#d7b597','center',500,true);
          target('knob.'+key,x-78,y-78,156,156,{min:lo,max:hi,value:v});
        }
      }
    }else if(mesh){
      // Parametric torus with a travelling ripple and a perspective camera.
      // Sort segments back to front and attenuate distant edges.
      const segments=[],a=s.beat*.13,ca=Math.cos(a),sa=Math.sin(a);
      function project(u,v){
        const r=115+38*Math.sin(5*u+3*v+a*3)+63*bands[0];
        const d=499+r*Math.cos(v),x=d*Math.cos(u),y=r*Math.sin(v),z=d*Math.sin(u);
        const b=.57+.38*Math.cos(a*.74);
        const Y=y*Math.cos(b)-z*Math.sin(b),Z=y*Math.sin(b)+z*Math.cos(b);
        const k=1490/(1530+Z);
        return [800+k*(x*ca-Y*sa),450+k*(Y*ca+x*sa),Z];
      }
      const cols=88,rows=22;
      const grid=Array.from({length:cols},(_,i)=>Array.from({length:rows},(_,j)=>project(tau*i/cols,tau*j/rows)));
      for(let i=0;i<cols;i++)for(let j=0;j<rows;j++){
        const a=grid[i][j];segments.push([a,grid[(i+1)%cols][j],i]);
        if(i%2===0)segments.push([a,grid[i][(j+1)%rows],i]);
      }
      segments.sort((a,b)=>b[0][2]-a[0][2]);
      for(const [[x,y,z],[X,Y],i] of segments){
        c.globalAlpha=clamp(.45-z/1620+bands[2]*.18);
        line(x,y,X,Y,i<cols/2?'#ffaf99':'#8becdc',1.45);
      }
    }else if(mode==='tape'){
      for(let j=0;j<5;j++){
        const y=90+181*j;
        box(-60,y-84,1720,168,12,tones[j]+'0c',tones[j]+'23');
        for(let i=0;i<=32;i++)line(i*50,y-67,i*50,y+67,'#ffffff0d',2);
        wave(8,y,1584,148,300,tones[j],j);
        type(channels[j].toUpperCase(),26,y-59,17,tones[j],'left',600,true);
      }
      target('transport.seek',0,0,1600,900);
    }else{
      for(let j=0;j<8;j++){
        const i=j%4,y=54+j*113;
        line(0,y+54,1600,y+54,'#ffffff15',1);
        type(pad(j+1),31,y,23,'#9891aa','left',500,true);
        type(tracks[i],115,y,32,tones[i],'left',600,true);
        type('= '+s.program[i].replace(/\s/g,''),242,y,28,ink,'left',400,true);
        target('pattern.'+tracks[i],105,y-45,540,90,{value:s.program[i]});
        for(let k=0;k<16;k++){
          const x=683+56*k,active=s.step===k,t=s.cells[i][k];
          box(x,y-34,47,68,6,active?'#ffffff30':'#ffffff09',active?ink:'#ffffff0c');
          if(t)box(x+7,y-14,33,28,3,active?ink:tones[i]);
          target('cell.'+tracks[i]+'.'+k,x-2,y-35,52,70);
        }
      }
    }
    c.restore();
  }
  return {background,layers,cursor};
}
module.exports={scenic};
