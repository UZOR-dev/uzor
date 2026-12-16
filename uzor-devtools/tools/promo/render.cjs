#!/usr/bin/env node
// Offline composition only. Never connects to an application or a display.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const {parseArgs} = require('node:util');
const {spawn, spawnSync, execFileSync} = require('node:child_process');
const {pipeline} = require('node:stream/promises');
const {plan, analyse} = require('./clock.cjs');
const {RATE, compose, buses} = require('./sound.cjs');
const {stage} = require('./stage.cjs');

const local = ['-protocol_whitelist','file,pipe'];
function readMedia(binary, args, maxBuffer = 8388608) {
  return execFileSync(binary, ['-v','error',...args], {windowsHide:true, maxBuffer,
    stdio:['ignore','pipe','pipe']});
}
function media(file) {
  const full = fs.realpathSync(file);
  if (!fs.statSync(full).isFile()) throw Error('Expected local file');
  return full;
}
function probe(file) {
  return JSON.parse(readMedia('ffprobe',[...local,'-show_streams','-of','json',file])).streams;
}
function chapters(file) {
  const {chapters} = JSON.parse(readMedia('ffprobe',[...local,'-show_chapters','-of','json',file]));
  return chapters.map(c => [c.start_time,c.end_time,c.tags?.title]);
}
function truePeak(file) {
  const result = spawnSync('ffmpeg',['-hide_banner','-nostdin',...local,'-i',file,
    '-map','0:a:0','-af','ebur128=peak=true:framelog=verbose','-f','null','-'],
    {windowsHide:true,stdio:['ignore','ignore','pipe'],encoding:'utf8'});
  const db = Number(/Peak:\s+(-?[\d.]+) dBFS/.exec(result.stderr)?.[1]);
  if (result.status !== 0 || !Number.isFinite(db) || db >= 0)
    throw Error('Cannot certify encoded audio peak. Lower the mix or check FFmpeg ebur128.');
  return db;
}
function checkVideo(v, p) {
  const {fps, width, height} = p.score;
  if (!v || v.width !== width || v.height !== height || Number(v.nb_frames) !== p.frames ||
      v.avg_frame_rate !== fps+'/1' || !(Math.abs(Number(v.duration)-p.frames/fps) <= 0.0001))
    throw Error('Video must match the score size, duration, frame rate and frame count');
}
function checkCapture(file, p) {
  const v = probe(file).find(s => s.codec_type === 'video');
  checkVideo(v,p);
  if (v.codec_name !== 'qtrle' || v.pix_fmt !== 'argb')
    throw Error('Use an alpha MOV from the window recorder');
  const times = JSON.parse(readMedia('ffprobe',[...local,'-select_streams','v:0',
    '-show_entries','packet=pts_time','-of','json',file])).packets;
  if (times.length !== p.frames || times.some(({pts_time},i) =>
    !(Math.abs(Number(pts_time)-i/p.score.fps) < 0.00001))) throw Error('Capture is not on the score clock');
}

// Float stems are pre-master, so a hot solo cannot clip in the file.
function writeWav(file, pcm, floating = false) {
  const stride = floating ? 4 : 3;
  const data = Buffer.alloc(44+pcm.length*stride);
  data.write('RIFF',0); data.writeUInt32LE(data.length-8,4); data.write('WAVEfmt ',8);
  data.writeUInt32LE(16,16); data.writeUInt16LE(floating ? 3 : 1,20); data.writeUInt16LE(2,22);
  data.writeUInt32LE(RATE,24); data.writeUInt32LE(RATE*2*stride,28);
  data.writeUInt16LE(2*stride,32); data.writeUInt16LE(stride*8,34);
  data.write('data',36); data.writeUInt32LE(data.length-44,40);
  if (floating) Buffer.from(pcm.buffer,pcm.byteOffset,pcm.byteLength).copy(data,44);
  else for (let i=0; i<pcm.length; i++) data.writeIntLE(Math.round(pcm[i]*8388607),44+3*i,3);
  fs.writeFileSync(file,data,{flag:'wx'});
}
function importMix(file,p) {
  const data = readMedia('ffmpeg',['-nostdin',...local,'-i',file,'-map','0:a:0','-ac','2',
    '-ar',String(RATE),'-f','f32le','pipe:1'], p.samples*8+RATE*8);
  if (data.length !== p.samples*8) throw Error('Imported music must exactly fit the score');
  return new Float32Array(data.buffer.slice(data.byteOffset,data.byteOffset+data.byteLength));
}
async function encode(dir, capture, p, paint) {
  const {width,height,fps} = p.score;
  const files = ['backdrop.mp4'];
  const args = ['-v','error','-n','-nostdin','-f','rawvideo','-pix_fmt','rgba',
    '-video_size',width+'x'+height,'-framerate',String(fps),'-i','pipe:0',
    '-i',path.join(dir,'mix.wav')];
  if (capture) {
    files.push('promo.mp4');
    args.push(...local,'-noautorotate','-i',capture,'-filter_complex_threads','2','-filter_complex',
      '[0:v]split=2[art][base];[2:v:0]split=2[window][mask];' +
      '[mask]format=gbrap,lutrgb=r=0:g=0:b=0:a=val*0.78,gblur=sigma=22:planes=8[shade];' +
      '[base][shade]overlay=y=14:alpha=straight:format=rgb:shortest=1[lit];' +
      '[lit][window]overlay=alpha=straight:format=rgb:shortest=1[composite]');
  }
  for (const [i,name] of files.entries()) {
    args.push('-map',capture ? (i ? '[composite]' : '[art]') : '0:v:0','-map','1:a:0',
      '-map_chapters',i ? '2' : '-1','-c:v','libx264','-threads','3',
      '-crf','15','-preset','veryfast','-pix_fmt','yuv420p','-c:a','aac','-b:a','384k',
      '-movie_timescale',String(RATE),'-movflags','+faststart',path.join(dir,name));
  }
  const ff = spawn('ffmpeg',args,{windowsHide:true,stdio:['pipe','ignore','pipe']});
  let error = '';
  ff.stderr.on('data', chunk => { error = (error+chunk).slice(-4096); });
  const done = new Promise((resolve,reject) => {
    ff.on('error',reject);
    ff.on('close',code => code === 0 ? resolve() : reject(Error(error || 'encoder stopped')));
  });
  async function* frames() {
    // The canvas backing buffer is reused. Each write owns one stable frame.
    for (let i=0;i<p.frames;i++) yield Buffer.from(paint(i).data());
  }
  const [encoded, written] = await Promise.allSettled([done,pipeline(frames(),ff.stdin)]);
  if (written.status === 'rejected' && written.reason.code !== 'EPIPE') throw written.reason;
  if (encoded.status === 'rejected') throw encoded.reason;
  if (written.status === 'rejected') throw written.reason;
  let truePeakDb = -Infinity;
  for (const file of files) {
    const streams = probe(path.join(dir,file));
    checkVideo(streams.find(s => s.codec_type === 'video'),p);
    const audio = streams.find(s => s.codec_type === 'audio');
    if (!audio || +audio.sample_rate !== RATE || audio.channels !== 2 ||
      audio.time_base !== '1/'+RATE || +audio.duration_ts !== p.samples) throw Error('Encoded duration mismatch');
    truePeakDb = Math.max(truePeakDb,truePeak(path.join(dir,file)));
  }
  if (capture && JSON.stringify(chapters(capture)) !== JSON.stringify(chapters(path.join(dir,'promo.mp4'))))
    throw Error('Source chapters were not preserved');
  return {files,truePeakDb};
}

async function main() {
  const {values} = parseArgs({options:{
    score:{type:'string'}, out:{type:'string'}, capture:{type:'string'}, audio:{type:'string'},
    stems:{type:'boolean'}, still:{type:'string'},
  }});
  if (!values.score || !values.out) throw Error('Use --score FILE --out NEW_DIR [--capture MOV] [--audio WAV | --stems] [--still FRAME]');
  if (values.audio && values.stems) throw Error('Imported music has no synth stems');
  const p = plan(JSON.parse(fs.readFileSync(media(values.score),'utf8')));
  const capture = values.capture ? media(values.capture) : null;
  if (capture) checkCapture(capture,p);
  const dir = path.resolve(values.out);
  if (fs.existsSync(dir)) throw Error('Choose a new directory');
  if (values.still !== undefined && (!Number.isInteger(+values.still) || +values.still<0 || +values.still>=p.frames))
    throw Error('Frame outside score');
  const {master,stems,notes,reduction,levels} = values.audio ? {master:importMix(media(values.audio),p)} : compose(p);
  const {peak,signals} = analyse(p,master);
  if (!(peak > 0 && peak < 1)) throw Error('Silent or clipped master');
  const paint = stage(p,signals,levels);
  fs.mkdirSync(dir);
  const write = (name,data) => fs.writeFileSync(path.join(dir,name),data,{flag:'wx'});
  write('score.json',JSON.stringify(p.score,null,2)+'\n');
  if (values.still !== undefined) {
    write('frame.png',paint(Number(values.still)).toBuffer('image/png'));
    return;
  }
  writeWav(path.join(dir,'mix.wav'),master);
  if (values.stems) for (const [k,v] of Object.entries(stems)) writeWav(path.join(dir,k+'.wav'),v,true);
  const {files,truePeakDb} = await encode(dir,capture,p,paint);
  write('report.json',JSON.stringify({version:1,score:p.score,frames:p.frames,fps:p.score.fps,
    rate:RATE,samples:p.samples,peak,truePeakDb,cues:p.cues,signals,files,notes,levels,buses:levels && buses,
    reductionDb:reduction && Array.from(reduction,n=>+n.toFixed(3)),music:values.audio ? 'import' : 'synth'})+'\n');
  console.log(JSON.stringify({dir,files,frames:p.frames,samples:p.samples,peak,truePeakDb}));
}
module.exports = {writeWav};
if (require.main === module) main().catch(e => { console.error(e.message); process.exitCode = 1; });
