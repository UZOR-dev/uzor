// Renderer-independent catalogue. All parameter values are in engineering units.
// Device applications are presentation slots. The host supplies window pixels.
'use strict';
const knobs = {
  input:  [-12, 12, 0, 'dB'],
  bass:   [-9, 9, 0, 'dB'],
  mid:    [-9, 9, 0, 'dB'],
  treble: [-9, 9, 0, 'dB'],
  drive:  [0, 1, 0, ''],
  width:  [0, 2, 1, '×'],
  output: [-12, 6, 0, 'dB'],
};
const tracks = ['kick','clap','hat','bell'];
const program = {
  kick:'every(4,0)', clap:'every(8,4)', hat:'euclid(7,2)', bell:'mask(..x...x....x..x.)'
};
const devices = ['phone','tablet','desktop'];
const apps = ['window','amp','drums','code'];
const views = ['art','amp','drums','code',...devices,'empty'];
const switches = ['shade','rotate','wireless','airplane','focus','power'];
const backgrounds = ['clear','rack','tape','notation','mesh'];
// Nominal width and height in a 1600 x 900 design space.
const objects = {
  chat:[456,610], post:[518,276], player:[454,190], timer:[404,174],
  mixer:[450,584], phrase:[530,258], tape:[540,162],
  timeline:[1112,216], panel:[800,450], caption:[800,136],
};
const reactions = {send:'chat',receive:'chat',publish:'post',heart:'post',share:'post',running:'timer'};
const signals = ['low','mid','high','hit','level','drums','bass','chords','lead','fx','reduction'];
const channels = signals.slice(5,10);
const actions = ['view','open','knob','pattern','brightness','background','place','pointer','fader',...Object.keys(reactions),...switches];
module.exports = {knobs,tracks,program,devices,apps,views,switches,actions,objects,backgrounds,reactions,signals,channels};
