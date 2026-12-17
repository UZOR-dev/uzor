// Canvas prototypes for the Uzor catalogue. Geometry is shared with the
// agent hit map. No application names, images or fonts are embedded.
'use strict';
const {knobs,tracks,apps,devices}=require('../../uzor/js/performance.cjs');
const {scenic}=require('./scenery-paint.cjs');
const tau=Math.PI*2;
const colours=['#ff9376','#ffd26a','#5ce6cc','#b69aff'];
const clamp=x=>Math.max(0,Math.min(1,x));

function draw(c,width,height,s,meters,signals,media,history) {
  const scale=Math.min(width/1600,height/900);
  let transform=[scale,(width-scale*1600)/2,(height-scale*900)/2];
  const targets=[];
  function target(id,x,y,w,h,extra={}){
    const [z,l,t]=transform;
    targets.push({id,rect:[l+x*z,t+y*z,w*z,h*z],...extra});
  }
  function within(x,y,z,fn){
    const prev=transform, [k,a,b]=prev;
    transform=[k*z,a+x*k,b+y*k];
    c.save();c.translate(x,y);c.scale(z,z);fn();c.restore();transform=prev;
  }
  function grad(x,y,u,v,...stops){
    const g=c.createLinearGradient(x,y,u,v);
    stops.forEach((v,i)=>g.addColorStop(i/(stops.length-1),v));
    return g;
  }
  function box(x,y,w,h,r,fill,line,lw=1){
    if(w<=0||h<=0)return;
    c.beginPath();c.roundRect(x,y,w,h,Math.min(r,w/2,h/2));
    if(fill){c.fillStyle=fill;c.fill();}
    if(line){c.lineWidth=lw;c.strokeStyle=line;c.stroke();}
  }
  function dot(x,y,r,fill,stroke,lw=1){
    c.beginPath();c.arc(x,y,r,0,tau);
    if(fill){c.fillStyle=fill;c.fill();}
    if(stroke){c.lineWidth=lw;c.strokeStyle=stroke;c.stroke();}
  }
  function halo(x,y,r,color){
    const g=c.createRadialGradient(x,y,0,x,y,r);
    g.addColorStop(0,color);g.addColorStop(1,color.slice(0,7)+'00');
    c.fillStyle=g;c.fillRect(x-r,y-r,2*r,2*r);
  }
  function line(x,y,x1,y1,color,w=2){
    c.strokeStyle=color;c.lineWidth=w;c.beginPath();c.moveTo(x,y);c.lineTo(x1,y1);c.stroke();
  }
  function type(text,x,y,size,color,align='left',weight=600,mono=false){
    c.font=weight+' '+size+'px '+(mono?'Consolas, monospace':'"Segoe UI", Arial, sans-serif');
    c.textAlign=align;c.textBaseline='middle';c.fillStyle=color;c.fillText(String(text),x,y);
  }
  function bolt(x,y,r=8){
    dot(x,y,r+2,'#090a0d99');dot(x,y,r,grad(x-r,y-r,x+r,y+r,'#ffefe6','#55464d','#cfa6a1'));
    line(x-0.64*r,y+0.32*r,x+0.64*r,y-0.32*r,'#271e28',2);
  }
  function head(x,y,w,h,fill){
    box(x+5,y+22,w,h,32,'#02030566');
    box(x,y,w,h,32,fill,'#ffffff3d',2);
    box(x+6,y+5,w-12,h-11,28,null,'#ffffff1c',1.5);
    for(const i of [x+22,x+w-22])for(const j of [y+22,y+h-22])bolt(i,j,6);
  }
  function knob(key,x,y,r){
    const [lo,hi,,unit]=knobs[key],v=s.amp[key],u=(v-lo)/(hi-lo);
    const start=0.365*tau, span=0.77*tau;
    for(let i=0;i<=24;i++){
      const a=start+span*i/24,k=i%3?1.31:1.39;
      const X=Math.cos(a)*r,Y=Math.sin(a)*r;
      line(x+X*1.21,y+Y*1.21,x+X*k,y+Y*k,i<=u*24?'#702b49':'#83747b',i%3?1.3:2.5);
    }
    halo(x+4,y+11,r*1.43,'#211421c9');
    dot(x+2,y+5,r+2,'#230f1b8c');dot(x,y,r,'#231721','#4e3546',2);
    const face=grad(x-r,y-r,x+r,y+r,'#fff6ed','#c17894','#f4bdcc','#652a48','#efa8b8','#fff0e3');
    dot(x,y-2,r-3,face);
    dot(x,y-3,r*.80,grad(x-r,y+r,x+r,y-r,'#b55c7e','#f7bdce','#fff6f1','#c17692','#e998ae'),'#3b172d77',1.3);
    for(let i=1;i<9;i++)dot(x,y-3,r*i/12,null,'#59203525',0.75);
    const a=start+span*u,X=Math.cos(a)*r,Y=Math.sin(a)*r;
    line(x+X*.44,y-3+Y*.44,x+X*.92,y-3+Y*.92,'#321524',5);
    type(key.toUpperCase(),x,y-r-43,17,'#3f2733','center',700,true);
    type(v.toFixed(unit==='dB'?1:2)+(unit?' '+unit:''),x,y+r+25,17,'#73334f','center',700,true);
    target('knob.'+key,x-r*1.5,y-r*1.55,3*r,3.2*r,{min:lo,max:hi,value:v});
  }
  function stone(x,y,w,h){
    c.save();box(x,y,w,h,12,'#230e38');c.clip();
    const t=s.beat*0.31, n=40, rows=9, mesh=[];
    const shine=signals[1]*.27+signals[3]*.27;
    for(let j=0;j<=rows;j++){
      const row=[];
      for(let i=0;i<=n;i++){
        const a=i*11.57+j*9.739;
        const u=(i+0.42*Math.sin(a+Math.sin(t)*.55))/n;
        const v=(j+0.38*Math.cos(a*0.52-t*.55))/rows;
        row.push([x+w*u,y+h*v,Math.sin(a+t)*.12+
          .37*Math.sin(u*19+v*3+t)+.22*Math.cos(v*10-t*1.3+u*7)+.27*Math.sin(a*.2+v*3)]);
      }
      mesh.push(row);
    }
    function facet(a,b,d,f){
      const k=clamp(.42+(a[2]+b[2]+d[2])*.23+f+shine*.45);
      const violet=clamp((a[1]-y)/h);
      const light=k*k;
      c.beginPath();c.moveTo(a[0],a[1]);c.lineTo(b[0],b[1]);c.lineTo(d[0],d[1]);c.closePath();
      c.fillStyle='rgb('+Math.round(59+150*light+43*(1-violet))+','+
        Math.round(16+78*light+30*violet)+','+Math.round(91+99*light+54*violet)+')';
      c.fill();c.strokeStyle=c.fillStyle;c.lineWidth=1;c.stroke();
    }
    for(let j=0;j<rows;j++)for(let i=0;i<n;i++){
      const a=mesh[j][i],b=mesh[j][i+1],d=mesh[j+1][i],e=mesh[j+1][i+1];
      facet(a,b,d,.035);facet(b,d,e,-.065);
    }
    box(x,y,w,h,0,grad(x,y,x,y+h,'#230e3cc9','#7225733c','#37246750','#16173999','#cf97f5af'));
    halo(x+w*.70,y+h*.63,h*1.8,'#ff7ac451');
    // Oscilloscope ribbons driven independently by the four voices.
    for(let j=0;j<23;j++){
      const v=j/22;
      c.beginPath();
      for(let i=0;i<=150;i++){
        const u=i/150;
        const f=Math.sin(9*u+3*t+2*v)+.36*Math.cos(21*u-4*t-5*v);
        const py=y+h*(.53+(v-.5)*.11+Math.sin(u*Math.PI)*(
          (.10+.14*meters[1])*f+.035*Math.sin(u*58+t*7+v*5)*signals[2]+s.pulses[3]*.05*Math.cos(46*u+t)));
        if(i)c.lineTo(x+w*u,py);else c.moveTo(x,py);
      }
      c.strokeStyle=j===11?'#fff5ff':'rgba(255,221,249,'+(.20+.32*Math.sin(v*Math.PI))+')';
      c.lineWidth=j===11?3:1.1;c.stroke();
    }
    box(x,y,w,h,0,grad(x,y,x+w,y+h,'#ffedff22','#ffffff04','#f9d1ef19','#ffffff00'));
    c.restore();box(x,y,w,h,12,null,'#250e2c99',5);
  }
  function amp(){
    const rose=grad(80,73,80,788,'#ffdee1','#f399af','#e37f9c','#ff97b2','#c85278','#8f224f');
    for(const x of [198,1298])box(x,765,105,43,12,'#08070c');
    box(581,46,438,110,24,'#252029','#64394b',4);
    box(611,66,378,78,15,'#15141c');
    for(const x of [564,965])box(x,56,71,41,7,grad(x,56,x+71,56,'#682136','#ffcad0','#bb5f7c'));
    head(76,88,1448,692,rose);
    box(112,123,1376,617,17,'#7f2348','#ffb8cb',3);
    stone(124,135,1352,296);
    type('S T E R E O   /   0 7',166,175,20,'#fff1f7','left',700,true);
    type('AMP    ·    '+String(s.bar+1).padStart(2,'0')+' / '+String(s.step+1).padStart(2,'0'),1437,175,20,'#ffeaf9','right',600,true);
    for(let k=0;k<2;k++)for(let i=0;i<33;i++){
      const v=k?signals[4]:Math.max(meters[1],meters[0]);
      box(1252+i*6,370+12*k,4,8,1,i<33*v?(i>28?'#ff8b67':'#ffedde'):'#f5c8ff39');
    }
    box(124,429,1352,298,9,grad(124,429,1265,772,'#e5bebc','#fff0e8','#d6c6c0','#fcede1','#c5a59e'),'#fff9f9',2);
    for(let i=0;i<139;i++)line(130,437+i*2,1470,437+i*2,i%3?'#83443c0d':'#fff6e726',1);
    Object.keys(knobs).forEach((key,i)=>knob(key,317+158*i,550,43));
    for(const x of [147,1452])for(const y of [451,704])bolt(x,y,7);
    dot(201,541,23,'#241822','#84566b',4);
    dot(201,541,17,grad(180,530,215,564,'#fffddd','#91636f','#25212d'));
    type('IN',201,467,16,'#3c2232','center',700,true);
    const wire=(dx,dy,color,w)=>{
      c.beginPath();c.moveTo(201+dx,540+dy);c.bezierCurveTo(189+dx,688+dy,75+dx,829+dy,-70+dx,790+dy);
      c.lineCap='round';c.lineWidth=w;c.strokeStyle=color;c.stroke();c.lineCap='butt';
    };
    wire(3,5,'#1d0a1960',20);wire(0,0,'#1b1520',16);wire(-3,0,'#76616a',4);
    dot(1391,543,32,'#5b3948');dot(1391,543,28,'#221921','#fae0dc',2);
    const led=s.power?'#8bffcc':'#ef7659';
    line(1391,524,1391,543,led,3);
    c.beginPath();c.arc(1391,544,15,-.34*Math.PI,1.34*Math.PI);c.strokeStyle=led;c.lineWidth=3;c.stroke();
    type(s.power?'ACTIVE':'BYPASS',1391,605,15,'#70304e','center',600,true);
    target('power',1349,497,84,108);
    box(263,649,1068,59,11,'#3f2a35','#fff4ee',2);
    for(let i=0;i<16;i++){
      const x=275+i*65.6;
      box(x,659,57,38,5,i===s.step?'#ffcad2':s.cells[0][i]?'#e26f82':'#795462','#210f1b',2);
      dot(x+29,678,3,i===s.step?'#863044':'#ffd7dc');
      target('cell.kick.'+i,x,657,58,43);
    }
  }
  function drums(){
    head(71,61,1458,777,grad(71,61,1200,820,'#616568','#303337','#14171d','#27282d'));
    type('RHYTHM   /   16',137,134,39,'#f1ede4','left',800);
    type('STEP     SEQUENCER',140,185,20,'#c7c9c7','left',500,true);
    for(let j=0;j<4;j++){
      const x=670+j*130;
      dot(x,154,42,'#171a20','#737171',2);
      dot(x,154,29,colours[j]+'28');
      dot(x,154,9+s.pulses[j]*17,colours[j]);
      if(s.pulses[j]>.3)halo(x,154,61,colours[j]+'80');
    }
    box(1192,102,265,105,11,'#111819','#625d56',3);
    type(String(s.bar+1).padStart(2,'0')+' . '+String(s.step+1).padStart(2,'0'),1325,156,48,'#ffb88d','center',500,true);
    line(135,242,1465,242,'#ffffff27');
    for(let j=0;j<4;j++){
      const y=323+j*118;
      type(tracks[j].toUpperCase(),139,y+37,23,colours[j],'left',700,true);
      box(140,y+65,95,5,2,'#0c0b0e');box(140,y+65,95*s.pulses[j],5,2,colours[j]);
      for(let i=0;i<16;i++){
        const x=280+i*73+Math.floor(i/4)*9;
        if(!j){
          type(String(i+1).padStart(2,'0'),x+32,276,19,i===s.step?'#fffadf':'#a0a29f','center',600,true);
          box(x+14,297,36,6,3,i===s.step?'#fffbd7':'#101214');
        }
        const v=s.cells[j][i],on=i===s.step&&v;
        box(x-3,y-3,71,99,10,'#101114','#777571',1);
        box(x,y+3,65,88,9,v?colours[j]+'85':'#282b32');
        box(x,y+(on?8:0),65,82,9,v?grad(x,y,x,y+80,on?'#ffffff':colours[j],colours[j]+'d9'):
          grad(x,y,x,y+75,i===s.step?'#777b85':'#51555d','#353841'),v?'#ffffff90':'#ffffff21',2);
        if(on)halo(x+33,y+39,63,colours[j]+'75');
        if(v===2)box(x+18,y+28,28,8,4,'#291f2999');
        target('cell.'+tracks[j]+'.'+i,x-2,y-2,69,97,{value:v});
      }
    }
  }
  function code(){
    head(64,68,1472,764,'#0c1419');
    const ink='#b8f58f';
    type('ƒ  /  PATTERN',123,141,34,ink,'left',600,true);
    type('LOOP     '+String(s.bar+1).padStart(2,'0')+'     /     16 STEPS',1468,141,22,'#adc0c0','right',500,true);
    line(123,195,1476,195,'#334648');
    for(let i=0;i<4;i++){
      const y=255+i*86;
      type('0'+(i+1),122,y,22,'#566973','left',500,true);
      type(tracks[i],188,y,31,colours[i],'left',700,true);
      type('=',290,y,29,'#708489','left',500,true);
      type(s.program[i].replace(/\s/g,''),338,y,29,'#e1e9e7','left',500,true);
      target('pattern.'+tracks[i],160,y-36,600,68,{value:s.program[i]});
      for(let j=0;j<16;j++){
        const x=820+j*41;
        const hot=j===s.step;
        if(hot)box(x-2,y-35,40,70,6,colours[i]+'23');
        const m=s.cells[i][j];
        const h=m?(hot?53:m===2?47:32):6;
        box(x+3,y-h/2,30,h,3,hot?'#fff':m?colours[i]:'#2d4548');
        target('cell.'+tracks[i]+'.'+j,x-1,y-31,39,62,{value:m});
      }
    }
    box(120,590,1360,170,11,'#081012','#273339');
    for(let i=1;i<34;i++)line(120+i*40,592,120+i*40,758,'#25444466',1);
    for(let j=0;j<4;j++){
      c.beginPath();
      for(let i=0;i<=400;i++){
        const u=i/400, x=136+u*1328;
        const v=s.cells[j][Math.min(15,Math.floor(u*16))];
        const y=675+Math.sin((u*(j+2)+s.beat/4)*tau)*
          Math.sin(Math.PI*u)*(28+v*11+s.pulses[j]*20);
        if(i)c.lineTo(x,y);else c.moveTo(x,y);
      }
      c.lineWidth=2.3;c.strokeStyle=colours[j];c.stroke();
    }
    const play=136+(s.beat%4)/4*1328;
    line(play,594,play,757,'#ffffff',2);
  }

  const titles={window:'App',amp:'Amp',drums:'Drums',code:'Code',home:'Home',recent:'Recents'};
  function symbol(k,x,y,r){
    const j=apps.indexOf(k),color=colours[j];
    box(x-r,y-r,r*2,r*2,r*.46,grad(x,y-r,x,y+r,color,color+'a0'),'#ffffff48',1.3);
    if(k==='window'){
      box(x-r*.55,y-r*.42,r*1.1,r*.84,r*.10,null,'#25131a',r*.10);
      line(x-r*.55,y-r*.16,x+r*.55,y-r*.16,'#25131a',r*.08);
    }else if(k==='amp'){
      dot(x,y,r*.54,null,'#2b1d0f',r*.12);line(x,y,x+r*.28,y-r*.27,'#2b1d0f',r*.12);
    }else if(k==='drums'){
      for(const i of [-1,1])for(const j of [-1,1])box(x+i*r*.30-r*.21,y+j*r*.30-r*.21,r*.42,r*.42,r*.07,'#143933');
    }else type('ƒ',x,y,r*1.42,'#2c163d','center',700);
  }
  function fit(x,y,w,h,aspect){
    const W=Math.min(w,h*aspect),H=W/aspect;
    return [x+(w-W)/2,y+(h-H)/2,W,H];
  }
  function windowAt(x,y,w,h){
    const [sx,sy,sw,sh]=s.source;
    const rect=fit(x,y,w,h,width*sw/(height*sh));
    const [dx,dy,dw,dh]=rect;
    if(media){
      const mw=media.videoWidth||media.width,mh=media.videoHeight||media.height;
      if(mw>0 && mh>0)c.drawImage(media,mw*sx,mh*sy,mw*sw,mh*sh,dx,dy,dw,dh);
    }else{
      box(dx,dy,dw,dh,10,'#191a25');
      if(dh>60)type('APP',dx+dw/2,dy+dh/2,Math.min(dh*.17,32),'#8f94ae','center',600,true);
    }
    target('surface.window',...rect,{source:s.source});
  }
  function instrument(name,x,y,w,h){
    if(name==='window')return windowAt(x,y,w,h);
    const [dx,dy,dw]=fit(x,y,w,h,16/9);
    within(dx,dy,dw/1600,()=>({amp,drums,code})[name]());
  }
  function device(){
    const desktop=s.view==='desktop',phone=s.view==='phone';
    let [w,h]=desktop?[1260,820]:phone?[392,811]:[1056,805];
    if(s.rotate && !desktop)[w,h]=[h,w];
    if(h>818){w=w*818/h;h=818;}
    const r=desktop?21:phone?56:39;
    const x=(1600-w)/2,y=(900-h)/2;
    const inset=desktop?6:phone?11:21,dx=x+inset,dy=y+inset,W=w-2*inset,H=h-2*inset;
    if(w<1100 && s.sideMeters){
      const side=(1600-w)/2;
      for(const q of [-1,1]){
        const mid=800+q*(w/2+side/2);
        for(let i=0;i<2;i++){
          const idx=q<0?i:i+2,size=Math.min(250,side*.62);
          within(mid-size/2,450+(i?1:-1)*164-size/2,1,()=>{
            globalThis.uzorAnims[i?'meter':'dial'](c,s.beat/2,{w:size,h:size,seed:123,
              args:[meters[idx],signals[0],meters[3],s.pulses[idx],q<0?0xff7b8f:0x84b9ff,0xf7edd7,.9,0]});
          });
        }
      }
    }
    box(x+5,y+14,w,h,r,'#03061075');
    box(x,y,w,h,r,grad(x,y,x+w,y+h,'#b3b0ae','#292b30','#858899','#121318','#9d99a2'),'#b9b8c2',2);
    box(x+4,y+4,w-8,h-8,r-3,'#08090e');
    if(!desktop){
      box(x-4,y+h*.21,4,50,2,'#777781');
      box(x-4,y+h*.29,4,76,2,'#b1afb4');
      box(x+w,y+h*.23,4,92,2,'#939499');
    }
    c.save();box(dx,dy,W,H,r-inset,grad(dx,dy,dx+W,dy+H,'#273149','#141628','#352134'));c.clip();
    halo(dx+W*.19,dy+H*.24,Math.min(W,H)*.65,'#bf669a55');
    halo(dx+W*.89,dy+H*.75,Math.min(W,H)*.78,'#4697df42');
    const top=dy+50,bottom=dy+H-92,mid=dx+W/2;
    if(desktop){
      box(dx,dy,W,47,0,'#1c1e28');
      for(const [i,name] of ['home','recent',s.lastApp].entries()){
        dot(dx+31+i*30,dy+23,9,['#ff786c','#fcd17b','#72e9b5'][i]);
        target('open.'+name,dx+16+i*30,dy+8,29,30);
      }
      type(titles[s.open],mid,dy+22,18,'#d7dbe6','center');
    }else{
      if(phone && !s.rotate)box(mid-54,dy+9,108,27,15,'#07080c');
      const m=Math.floor(s.frame/s.fps/60),sec=Math.floor(s.frame/s.fps)%60;
      type(String(m).padStart(2,'0')+':'+String(sec).padStart(2,'0'),dx+35,dy+23,18,'#fff');
    }
    for(let i=0;i<4;i++)box(dx+W-113+i*6,dy+29-i*3,4,4+i*3,1,s.airplane?'#69717f':'#e6e9ed');
    dot(dx+W-78,dy+25,6,s.wireless?'#7eefcc':'#6d717a');
    box(dx+W-61,dy+18,26,14,4,null,'#ffffffa8',2);
    box(dx+W-58,dy+21,18,8,2,s.focus?'#f4b599':'#eeeef4');
    target('shade',dx+W-131,dy,126,46);
    if(!desktop)target('shade',dx,dy,W-132,46);
    const bounds=[dx+9,top+3,W-18,bottom-top-6];
    const portrait=W/H<.8;
    if(s.open==='recent'||s.open==='home'){
      const recent=s.open==='recent';
      type(recent?'Recents':'Workspace',mid,top+44,27,'#f3edf6','center',650);
      const cols=portrait?2:4,rows=4/cols;
      const cw=Math.min(228,(W-28)/cols),ch=Math.min(203,(bottom-top-120)/rows);
      for(const [i,k] of apps.entries()){
        const xx=mid+(i%cols-(cols-1)/2)*cw, yy=(top+bottom)/2+18+(Math.floor(i/cols)-(rows-1)/2)*ch;
        if(recent){
          box(xx-cw*.45,yy-ch*.44,cw*.9,ch*.89,20,'#ffffff15','#ffffff3d');
          const start=targets.length;
          instrument(k,xx-cw*.42,yy-ch*.4,cw*.84,ch*.63);
          targets.length=start;
        }else symbol(k,xx,yy-15,Math.min(44,ch*.28));
        type(titles[k],xx,yy+ch*.31,19,'#fff','center');
        target('open.'+k,xx-cw*.46,yy-ch*.45,cw*.92,ch*.91);
      }
    }else if(portrait){
      const [a,b,u,v]=bounds;
      type(titles[s.open],mid,b+34,28,'#fff','center',650);
      if(s.open==='amp'){
        stone(a+9,b+79,u-18,160);
        box(a+9,b+239,u-18,226,9,'#f8dedb');
        ['bass','mid','treble'].forEach((k,i)=>knob(k,a+68+109*i,b+352,29));
      }else if(s.open==='drums'){
        for(let j=0;j<4;j++){
          const y=b+100+j*109;
          type(tracks[j].toUpperCase(),a+18,y,17,colours[j],'left',600,true);
          for(let i=0;i<16;i++){
            const x=a+17+(i%8)*41,Y=y+17+Math.floor(i/8)*35;
            box(x,Y,36,29,6,s.cells[j][i]?colours[j]:'#ffffff22',i===s.step?'#fff':null,2);
            target('cell.'+tracks[j]+'.'+i,x,Y,38,33);
          }
        }
      }else if(s.open==='code'){
        for(let j=0;j<4;j++){
          const y=b+112+103*j;
          type(tracks[j],a+17,y,20,colours[j],'left',700,true);
          type(s.program[j].replace(/\s/g,''),a+17,y+32,20,'#fff','left',500,true);
          target('pattern.'+tracks[j],a+13,y-25,u-26,83,{value:s.program[j]});
        }
      }else windowAt(a,b+75,u,v-220);
      for(let j=0;j<16;j++)box(a+11+j*21,b+v-70,16,36,4,s.step===j?'#fff':s.cells[2][j]?'#ff9aaa':'#ffffff21');
    }else instrument(s.open,...bounds);
    const dock=dy+H-56;
    box(mid-158,dock-34,316,68,24,'#171922dd','#efeff434',1.2);
    for(const [i,k] of apps.entries()){
      const x=mid+(i-1.5)*75;
      symbol(k,x,dock,24);
      if(s.open===k)dot(x,dock+29,2.4,'#fff');
      target('open.'+k,x-33,dock-34,66,68);
    }
    if(!desktop){
      box(mid-57,dy+H-12,114,5,3,'#faf9ff');
      target('open.home',mid-90,dy+H-21,180,21);
    }
    if(s.shade){
      // A shade is modal. The film and the simulator use the same hit policy.
      targets.length=0;
      box(dx,dy,W,H,0,'#06070a9e');target('shade',dx,dy,W,H);
      const panel=Math.min(370,W-22),sx=dx+W-panel-11,sy=dy+42-(s.pull?260*(1-s.transition)**3:0);
      const sh=Math.min(H-67,291);
      box(sx,sy,panel,sh,29,'#292c3bf7','#ffffff55',1.5);
      const keys=desktop?['wireless','airplane','focus']:['wireless','airplane','focus','rotate'];
      keys.forEach((k,i)=>{
        const x=sx+17+(i%2)*(panel-26)/2,y=sy+19+Math.floor(i/2)*68;
        const on=s[k],w=(panel-40)/2;
        box(x,y,w,54,23,on?'#ace8dc':'#414558');
        type(({wireless:'Wi-Fi',airplane:'Flight',focus:'Focus',rotate:'Rotate'})[k],x+w/2,y+26,17,on?'#112e2c':'#f1f3fb','center');
        target(k,x,y,w,54);
      });
      const y=sy+sh-88;
      box(sx+18,y,panel-36,41,20,'#101624');
      box(sx+18,y,(panel-36)*s.brightness,41,20,'#f6dcc8');
      type(Math.round(s.brightness*100)+'%',sx+panel/2,y+20,17,s.brightness>.6?'#151b24':'#e9edf7','center',700,true);
      target('brightness',sx+18,y,panel-36,41,{value:s.brightness,min:0,max:1});
      box(sx+panel/2-34,sy+sh-22,68,5,3,'#ffffffb0');
    }
    if(s.brightness<1)box(dx,dy,W,H,0,'rgba(0,0,0,'+(1-s.brightness)*.73+')');
    c.restore();
  }
  const scene=scenic({c,s,w:width,h:height,media,within,box,line,type,dot,grad,halo,target,
    meters,bands:signals,history});
  c.save();c.translate(transform[1],transform[2]);c.scale(scale,scale);
  scene.background();
  scene.layers('back');
  const u=s.entrance?(1-s.transition)**3:0;
  const [px,py,size]=s.placement,z=size*(1-.067*u);
  within(1600*px-800*z,900*py-450*z,z,()=>{
    if(devices.includes(s.view))device();
    else if(s.view==='art'){
      const [x,y,w,h]=s.source;
      const W=width/scale,H=height/scale,L=800-W/2,T=450-H/2;
      if(media)c.drawImage(media,L,T,W,H);
      target('surface.window',L+x*W,T+y*H,w*W,h*H,{source:s.source});
    }else if(s.view!=='empty')instrument(s.view,0,0,1600,900);
  });
  scene.layers('front');
  c.restore();
  scene.cursor();
  return targets.filter(({rect:[x,y,w,h]})=>x<width&&y<height&&x+w>0&&y+h>0);
}
module.exports={draw};
