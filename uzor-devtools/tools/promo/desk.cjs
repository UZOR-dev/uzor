#!/usr/bin/env node
// Bundle a local, self-contained score editor. Only checked-in modules become
// script. Score and optional alpha preview are data in the generated file.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const {plan} = require('./clock.cjs');
const [, , file, dest, preview] = process.argv;
if (!file || !dest) throw Error('Use desk.cjs SCORE.json NEW.html [ALPHA.webm]');
const score = JSON.parse(fs.readFileSync(file,'utf8'));
plan(score);
const load = name => fs.readFileSync(path.join(__dirname,name),'utf8');
const source = name => {
  const script=load(name+'.cjs');
  if (/<\/script/i.test(script)) throw Error('Unexpected script tag');
  return 'modules["./'+name+'.cjs"] = (function(module,require){\n'+script+
    '\nreturn module.exports;})({},getModule);';
};
const engine = [
  'const modules = Object.create(null);',
  'function getModule(id){return modules[id];}',
  source('../../../uzor/js/performance'),
  "modules['../../uzor/js/performance.cjs']=modules['./../../../uzor/js/performance.cjs'];",
  source('../../../uzor-framework/js/scenery'),
  "modules['./scenery.cjs']=modules['./../../../uzor-framework/js/scenery.cjs'];",
  source('../../../uzor-framework/js/performance'),
  "modules['../../../uzor-framework/js/performance.cjs']=modules['./../../../uzor-framework/js/performance.cjs'];",
  ...['sound','clock'].map(source),
].join('\n');
const program = [
  engine,
  'const synthWorker='+JSON.stringify(engine+'\n'+load('desk-worker.js')).replaceAll('<','\\u003c')+';',
  "modules['@napi-rs/canvas']={createCanvas:(width,height)=>Object.assign(document.createElement('canvas'),{width,height})};",
  load('../../../uzor-anim-js/js/instruments.js'),
  source('../../../uzor/js/scenery-paint'),
  "modules['./scenery-paint.cjs']=modules['./../../../uzor/js/scenery-paint.cjs'];",
  source('../../../uzor/js/performance-paint'),
  "modules['../../../uzor/js/performance-paint.cjs']=modules['./../../../uzor/js/performance-paint.cjs'];",
  source('stage'),
  'const project=JSON.parse('+JSON.stringify(JSON.stringify(score)).replaceAll('<','\\u003c')+');',
  'const footage="'+(preview ? fs.readFileSync(preview).toString('base64') : '')+'";',
].join('\n');
fs.writeFileSync(dest,load('desk.html').replace('/* BUNDLE */',()=>program)
  .replace('/* PERFORMANCE */',()=>load('desk-performance.js'))
  .replace('/* SCENERY */',()=>load('desk-scene.js')),{flag:'wx'});
