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
  const page=await b.newPage({viewport:{width:1200,height:780},offline:true,hasTouch:true});
  const errors=[];
  page.on('pageerror',err=>errors.push(err.message));
  page.on('request',req=>{if(/^https?:/.test(req.url()))errors.push(req.url());});
  page.on('console',m=>{if(m.type()==='error')errors.push(m.text().slice(0,200));});
  await page.goto(pathToFileURL(join(site,'line.html')).href);
  await page.locator('#progress').waitFor({state:'detached',timeout:12000});
  const settle=ms=>page.waitForTimeout(ms);
  const click=async(x,y)=>{await page.mouse.click(x,y);await settle(140);};
  const key=async(k)=>{await page.keyboard.press(k);await settle(125);};
  const shot=async(name,clip)=>{
    await page.mouse.move(2,2);
    await settle(180);
    const img=await page.screenshot({path:name?join(out,'line-'+name+'.png'):undefined,clip});
    return createHash('sha256').update(img).digest('hex');
  };
  const initial=await shot('route');
  await settle(260);
  assert.equal(await shot(),initial,'stationary illustration');
  await click(523,399);  // the train itself
  await settle(635);
  const mid=await shot('moving');
  assert.notEqual(mid,initial,'play');
  await settle(390);
  assert.notEqual(await shot(),mid,'train advances');
  await click(736,710);
  await shot('paused');
  // Give the host a frame for pointer leave. Compare the train and playhead
  // together, without unrelated toolbar hover transitions.
  const scene={x:0,y:370,width:1200,height:260};
  const paused=await shot(null,scene);
  await settle(600);
  assert.equal(await shot(null,scene),paused,'pause holds a frame');
  await key('Space');await settle(400);
  assert.notEqual(await shot(null,scene),paused,'keyboard resumes motion');
  await click(902,596);await settle(580);
  assert.notEqual(await shot('station'),initial,'station');
  await click(940,705);
  const p5=await shot('passengers');
  await click(230,412);
  const a3=await shot('series');
  assert.notEqual(a3,p5,'column');
  await click(1030,390);
  const a5=await shot('point');
  assert.notEqual(a5,a3,'point');
  await click(230,513);
  assert.equal(await shot(),a5,'chart and table');
  const content={x:0,y:80,width:1200,height:552};
  const before=await shot(null,content);
  await click(635,689);
  assert.notEqual(await shot('dial'),a5,'open keypad');
  await key('2');await key('5');await key('Enter');
  const changed=await shot('edited');
  const after=await shot(null,content);
  assert.notEqual(after,before,'typed change');
  await click(955,690);assert.equal(await shot(null,content),before,'undo');
  await click(1062,690);assert.equal(await shot(null,content),after,'redo');
  await key('ArrowRight');
  const revenue=await shot('revenue');
  assert.notEqual(revenue,changed,'next slide');
  await click(1062,260);
  assert.notEqual(await shot('curve'),revenue,'line');
  await click(1118,260);assert.equal(await shot(),revenue,'bars');
  await click(1020,39);
  const pause=await shot('still');
  assert.notEqual(pause,revenue,'still mode');
  await click(237,324);await key('ArrowUp');assert.equal(await shot(),pause,'still mode locks input');
  await click(1035,39);assert.equal(await shot(),revenue,'resume');
  await click(272,706);     // trace E5 -> C5 on another slide
  const dep=await shot('trace');
  assert.notEqual(dep,revenue,'cross-slide source');
  await click(331,707);     // C5 -> A5
  await shot('source');
  assert.notEqual(await shot(null,content),before,'source input after edit');
  assert.equal(await shot(null,content),after,'same source via the dependency graph');
  await click(635,689);
  await click(719,436);     // plus key
  await click(477,499);     // digit one
  await shot('calculation');
  await click(651,630);
  assert.notEqual(await shot(null,content),after,'calculator write');
  await click(955,690);assert.equal(await shot(null,content),after,'calculator undo');
  await key('ArrowRight');
  await page.setViewportSize({width:400,height:824});await settle(370);
  const phone=await shot('phone');
  await page.touchscreen.tap(244,306);
  const lastTariff=await shot('tariff');
  assert.notEqual(lastTariff,phone,'touch column');
  await page.touchscreen.tap(122,776);
  const keypad=await shot('phone-keypad');
  await page.touchscreen.tap(158,403);
  assert.notEqual(await shot(),keypad,'touch digit');
  await page.touchscreen.tap(89,653);await settle(200);
  assert.equal(await shot(),lastTariff,'cancel edit');
  await page.touchscreen.tap(65,79);await settle(250);
  await shot('phone-route');
  await page.touchscreen.tap(200,80);await settle(250);
  await shot('phone-grid');
  assert.deepEqual(errors,[]);
  console.log('Offline show, reversible input, navigation, touch, freeze and chart linkage passed.');
 } finally {await b.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
