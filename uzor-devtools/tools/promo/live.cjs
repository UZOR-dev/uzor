// The executable, process and window are fixed at launch. No requests are
// replayed automatically. The child rechecks its own layout revision.
'use strict';
const {spawn}=require('node:child_process');
const readline=require('node:readline');
const path=require('node:path');
function connect(args) {
  const [flag,app,pid,win]=args, exe=process.env.UZOR_PROMO_CLI;
  if(!exe || !path.isAbsolute(exe) || args.length!==4 || flag!=='--live' ||
    !/^[A-Za-z0-9][A-Za-z0-9._-]{0,80}$/.test(app) ||
    !/^[1-9]\d{0,9}$/.test(pid) || +pid>4294967295 || !/^\d{1,15}$/.test(win))
    throw Error('Use uzor-dev promo control SCORE ROOT --live APP PID WINDOW');
  const child=spawn(exe,['--app',app,'--pid',pid,'live','window='+win],
    {windowsHide:true,stdio:['pipe','pipe','pipe']});
  let error='';
  child.on('error',e=>{error=e.message;});
  child.stdin.on('error',e=>{error=e.message;});
  child.stderr.on('data',data=>{error=(error+data).slice(-1024);});
  const replies=readline.createInterface({input:child.stdout})[Symbol.asyncIterator]();
  return {
    async request(body){
      if(!child.stdin.writable)throw Error(error||'Live session ended');
      child.stdin.write(JSON.stringify(body)+'\n');
      const line=await replies.next();
      if(line.done)throw Error(error||'Live session ended');
      return JSON.parse(line.value);
    },
    close(){child.stdin.end();}
  };
}

async function dispatch(call,link,req){
  if(req?.op!=='live'){
    const reply=call(req);
    if(link && req?.op==='describe')reply.result.ops.push('live');
    return reply;
  }
  const {revision,result:{score}}=call({op:'get'});
  try{
    if(!link)throw Error('No live session');
    if(req.revision!==revision)throw Error('Stale revision');
    const view=call({op:'surface',frame:req.frame});
    if(!view.ok)throw Error(view.error);
    const {targets,frame,beat}=view.result;
    const window=targets.find(t=>t.id==='surface.window');
    if(!window)throw Error('Window not on stage');
    const op=req.action;
    if(!['observe','move','click','scroll'].includes(op))throw Error('Unknown live action');
    const body={op};
    let pointer;
    if(op!=='observe'){
      if(!Number.isSafeInteger(req.layout)||req.layout<1||typeof req.id!=='string'||!req.id.trim())
        throw Error('Observe and choose a named widget first');
      body.revision=req.layout;body.id=req.id;
      if(req.move_ms!==undefined){
        if(!Number.isInteger(req.move_ms)||req.move_ms<0||req.move_ms>10000)throw Error('Invalid duration');
        body.move_ms=req.move_ms;
      }
      if(op==='scroll'){
        if(!Number.isFinite(req.dy))throw Error('Missing scroll distance');
        body.dy=req.dy;
      }
      const before=await link.request({op:'observe'});
      if(!before.ok)throw Error(before.error);
      if(before.result.revision!==req.layout)throw Error('Stale layout');
      const {viewport:[x,y,w,h],items}=before.result.map;
      const matches=items.filter(t=>t[0]===req.id);
      if(matches.length!==1)throw Error('Expected one named widget');
      const [,left,top,width,height]=matches[0];
      const [l,t,a,b]=window.rect;
      const X=l+a*(left+width/2-x)/w,Y=t+b*(top+height/2-y)/h;
      const topmost=targets.findLast(({rect:[i,j,m,n]})=>X>=i&&Y>=j&&X<i+m&&Y<j+n);
      if(topmost!==window||!(X>=0&&X<score.width&&Y>=0&&Y<score.height))throw Error('Widget obscured in scene');
      if(req.cursor)pointer={action:'pointer',beat,value:[X/score.width,Y/score.height,op==='click']};
    }
    const reply=await link.request(body);
    if(!reply.ok)throw Error(reply.error);
    const result={frame,beat,live:reply.result};
    if(pointer){
      // The input has already been sent. A full motion lane must never
      // turn this success into a retry of the same application action.
      const edit=call({op:'perform',revision,events:[pointer]});
      if(!edit.ok)result.cursorError=edit.error;
      return {ok:true,revision:edit.revision,result};
    }
    return {ok:true,revision,result};
  }catch(e){return {ok:false,revision,error:e.message};}
}
module.exports={connect,dispatch};
