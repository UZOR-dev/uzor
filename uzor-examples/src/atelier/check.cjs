// Pass both local HTML paths in one folder. Requires Edge and Playwright.
const {chromium}=require('playwright');
const {join,resolve}=require('node:path');
const {pathToFileURL}=require('node:url');
const {createHash}=require('node:crypto');
const {mkdirSync}=require('node:fs');
const {strict:assert}=require('node:assert');
const site=resolve(process.argv[2]);
const out=resolve(process.argv[3]);
mkdirSync(out,{recursive:true});
(async()=>{
const browser=await chromium.launch({channel:'msedge',headless:true});
try {
  for(const name of ['poster','budget']){
    const ctx=await browser.newContext({viewport:{width:1200,height:780},offline:true,hasTouch:true});
    const p=await ctx.newPage();
    const errors=[];
    p.on('pageerror',err=>errors.push(err.message));
    p.on('request',req=>{if(/^https?:/.test(req.url()))errors.push(req.url());});
    p.on('console',m=>{if(m.type()==='error')errors.push(m.text().slice(0,200));});
    await p.goto(pathToFileURL(join(site,name+'.html')).href);
    await p.locator('#progress').waitFor({state:'detached',timeout:12000});
    const shot=async label=>{
      await p.mouse.move(1,1);
      await p.waitForTimeout(210);
      if(label) await p.screenshot({path:join(out,name+'-'+label+'.png')});
      // History controls legitimately change from disabled to enabled on undo.
      const {width,height}=p.viewportSize();
      const img=await p.screenshot({clip:{x:0,y:69,width,height:height-69}});
      return createHash('sha256').update(img).digest('hex');
    };
    const click=async(x,y)=>{await p.mouse.click(x,y);await p.waitForTimeout(120);};
    const base=await shot('desktop');
    if(name==='poster') {
      await click(1030,627);
      assert.notEqual(await shot(),base,'palette');
      await click(1030,28);
      assert.equal(await shot(),base,'undo palette');
      await click(1075,28);
      assert.notEqual(await shot(),base,'redo palette');
      await click(300,375);
      await click(1155,515);
      await click(1155,515);
      await click(1154,388);
    } else {
      // The fourth band crosses (376, 536). Blank space between
      // bands near their end must not select a different row.
      await click(376,536);
      const picked=await shot();
      assert.notEqual(picked,base,'ribbon selection');
      await click(672,567);
      assert.equal(await shot(),picked,'gap');
      await click(960,535);
      assert.equal(await shot(),picked,'same row on the right');
      await click(960,472);
      await click(763,714);
      await click(763,714);
      await click(1132,155);
      await click(1110,274);
    }
    const edited=await shot('edited');
    assert.notEqual(edited,base,'edited');
    await p.setViewportSize({width:400,height:820});
    const mobile=await shot('phone');
    await p.touchscreen.tap(name==='poster'?320:363,name==='poster'?781:659);
    assert.notEqual(await shot('touch'),mobile,'touch');
    await p.setViewportSize({width:1200,height:780});
    await p.waitForTimeout(270);
    await click(name==='poster'?1136:1112,31);
    if(name==='budget') {await click(1038,275);await click(876,349);}
    if(name==='poster') await click(1000,329);
    assert.equal(await shot('reset'),base,'round trip reset');
    assert.deepEqual(errors,[]);
    console.log(name, 'passed',base.slice(0,12), edited.slice(0,12), mobile.slice(0,12));
    await ctx.close();
  }
} finally {await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
