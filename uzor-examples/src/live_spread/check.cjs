// Run against the packaged WASM page. No development bridge is required.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const { pathToFileURL } = require("node:url");
const { resolve, join } = require("node:path");
const fs = require("node:fs");

async function check(page, file, output) {
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    page.on("console", m => { if (m.type() === "error") errors.push(m.text()); });
    page.on("request", r => { if (/^https?:/.test(r.url())) errors.push("external request"); });
    await page.goto(pathToFileURL(resolve(file)).href);
    await page.locator("#progress").waitFor({ state: "detached", timeout: 15000 });
    const settle = () => page.evaluate(() => new Promise(resolve => {
        let frames = 5;
        function tick() {
            if (--frames) requestAnimationFrame(tick);
            else resolve();
        }
        requestAnimationFrame(tick);
    }));
    async function capture(name) {
        await settle();
        if (output) await page.screenshot({path: join(output, name + ".png")});
    }
    const click = async (x,y) => {
        await page.mouse.click(x,y);
        // No intervening frame. The release location must survive the move.
        await page.mouse.move(2,2);
        await settle();
    };
    const pixels = (x,y,width,height) => page.evaluate(box => {
        const ctx = document.querySelector("canvas").getContext("2d");
        const data = ctx.getImageData(...box).data;
        let hash = 2166136261;
        for (const byte of data) hash = Math.imul(hash ^ byte, 16777619) >>> 0;
        return hash;
    },[x,y,width,height]);

    await capture("desktop");
    const read = () => page.evaluate(() => Array.from(document.querySelector('canvas').getContext('2d').getImageData(80,115,600,90).data));
    const title = await read();
    // An invalid CSS font made the 54px title reuse the 12px label face.
    const capHeight = await page.evaluate(() => {
        const ctx = document.querySelector("canvas").getContext("2d");
        const {data} = ctx.getImageData(80,115,600,90);
        const rows = new Set();
        for (let i=0; i<data.length; i+=4) if (data[i]<95) rows.add(Math.floor(i/2400));
        return rows.size;
    });
    assert.ok(capHeight > 30, "title lost type size");
    const table = () => pixels(90,460,370,230);
    const chart = () => pixels(640,450,460,230);
    const pair = async () => [await table(),await chart()];
    const initial = await pair();
    await click(998,550);
    const byChart = await pair();
    assert.notEqual(initial[0], byChart[0], "chart did not select a row");
    await click(427,595);
    const byTable = await pair();
    assert.notEqual(byChart[1], byTable[1], "row did not select a mark");
    await click(910,850);
    const edit = await pair();
    assert.notEqual(edit[0],byTable[0], "no table edit");
    assert.notEqual(edit[1],byTable[1], "no chart update");
    await click(990,852);
    assert.deepEqual(await pair(),byTable);
    await click(1100,850);
    assert.deepEqual(await pair(),edit);
    await click(1212,850);
    assert.deepEqual(await pair(),byTable);
    await click(995,850);
    assert.deepEqual(await pair(),edit);
    const now = await read();
    // Repeated Canvas2D readbacks can switch the rasterizer. Bound rounding
    // drift in the untouched illustration independently of the dynamic regions.
    let max = 0;
    for (let i = 0; i < now.length; i++) max = Math.max(max, Math.abs(now[i] - title[i]));
    assert.ok(max <= 2, "unexpected change outside the live objects");
    await capture("edited");
    await page.setViewportSize({width:840,height:660});
    await capture("compact");
    await page.setViewportSize({width:390,height:844});
    await capture("portrait");
    const cells = () => pixels(24,240,264,165);
    const marks = () => pixels(25,480,334,132);
    const before = await marks();
    await click(260,380);
    const selected = await marks();
    assert.notEqual(before,selected);
    await click(73,745);
    assert.notEqual(await marks(),selected);
    await click(143,745);
    assert.equal(await marks(),selected);
    const rows = await cells();
    await click(121,535);
    assert.notEqual(rows,await cells());
    assert.deepEqual(errors,[]);
    console.log("OK offline WASM, title, bidirectional selection, edits, undo/redo/reset, resize and portrait");
}

(async () => {
    const [file, output] = process.argv.slice(2);
    if (!file) throw Error("Provide the offline HTML path");
    if (output) fs.mkdirSync(output,{recursive:true});
    const browser = await chromium.launch({ channel:process.platform === "win32" ? "msedge" : undefined, headless:true });
    try {
        const page = await browser.newPage({offline:true,viewport:{width:1280,height:910},deviceScaleFactor:1});
        await check(page,file,output);
    } finally { await browser.close(); }
})().catch(err => { console.error(err); process.exitCode = 1; });
