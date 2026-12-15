// Load the packaged Rust application directly from disk, with all networking off.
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
 const b=await chromium.launch({channel:'msedge',headless:true});
 try {
  const page=await b.newPage({viewport:{width:1200,height:836},offline:true,hasTouch:true});
  const errors=[];
  page.on('pageerror',err=>errors.push(err.message));
  page.on('request',req=>{if(/^https?:/.test(req.url()))errors.push(req.url());});
  page.on('console',m=>{if(m.type()==='error')errors.push(m.text().slice(0,200));});
  await page.goto(pathToFileURL(join(site,'index.html')).href);
  const settle=ms=>page.waitForTimeout(ms);
  const click=async(x,y)=>{await page.mouse.click(x,y+56);await settle(140);};
  const shot=async(name)=>{
    await page.mouse.move(2,2);
    await settle(260);
    const img=await page.screenshot({path:name?join(out,name+'.png'):undefined});
    return createHash('sha256').update(img).digest('hex');
  };
  async function tab(id) {
    await page.locator('#'+id).click();
    const spot=page.locator('iframe:not([hidden])[src="'+id+'.html"]');
    await spot.waitFor({timeout:3000});
    const frame=spot.contentFrame();
    await frame.locator('canvas').waitFor({state:'visible',timeout:8000});
    await frame.locator('#progress').waitFor({state:'detached',timeout:12000});
    await settle(610);
    assert.equal(await page.locator('#open').getAttribute('href'),pathToFileURL(join(site,id+'.html')).href);
  }
  await tab('line');
  await shot('workshop');
  await click(598,39);await click(238,415);
  const original=await shot('first');
  await page.keyboard.press('8');await page.keyboard.press('5');await page.keyboard.press('Enter');
  const changed=await shot('second');
  assert.notEqual(changed,original,'edit passenger count');
  await click(747,41);
  const final=await shot('result');
  for(const name of ['poster','budget','garden']){await tab(name);await shot('tab-'+name);}
  await tab('calc');
  await click(400,200);
  for(const key of ['3','2','*','4','Enter','1','+','2','Enter'])await page.keyboard.press(key);
  await settle(180);
  const tape=await shot('calc-tape');
  await click(791,245);
  assert.notEqual(await shot('calc-recall'),tape,'recall a result');
  for(const key of ['/','2','Enter'])await page.keyboard.press(key);
  await settle(160);
  const last=await shot('calc-desktop');
  assert.notEqual(last,tape,'continued calculation');
  await page.setViewportSize({width:400,height:855});
  await settle(300);await shot('calc-phone');
  await page.setViewportSize({width:1200,height:836});
  await settle(260);
  await tab('line');
  assert.equal(await shot('returned'),final,'retained edited state');
  await page.locator('#help').click();
  assert.ok(await page.locator('dialog').isVisible());
  await page.keyboard.press('Escape');
  for(const width of [400,320,375,392,393,550,551,618,716,768,797,860,956]){
    await page.setViewportSize({width,height:855});
    await settle(240);
    const fit=await page.evaluate(()=>[document.querySelector('header').scrollWidth,innerWidth]);
    assert.ok(fit[0]<=fit[1],JSON.stringify(fit));
    if(width===400)await shot('workshop-phone');
  }
  assert.deepEqual(errors,[]);
  console.log('Offline tabs, keyboard, edit retention, dialog and toolbar sizes passed.');
 } finally {await b.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
