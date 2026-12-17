// Bundled in a dedicated Web Worker. Stems stay in this worker, so changing
// compression, solo or levels never schedules the oscillators again.
const {sequence,processMix}=getModule('./sound.cjs');
const {plan,analyse}=getModule('./clock.cjs');
let result, key;
self.onmessage=({data:{score,solo}})=>{
  try {
    const p=plan(score);
    const {seed,bars,bpm,fps,anchors,notes,transpose,tone}=score;
    const next=JSON.stringify([seed,bars,bpm,fps,anchors,notes,transpose,tone,p.performance?.hits]);
    if(key!==next){
      result=sequence(p);
      key=next;
    }
    const {master,reduction,levels}=processMix(p,result.stems,solo);
    const {signals}=analyse(p,master);
    self.postMessage({master,reduction,signals,levels,notes:result.notes},[master.buffer,reduction.buffer]);
  } catch(e) {
    self.postMessage({error:e.message});
  }
};
