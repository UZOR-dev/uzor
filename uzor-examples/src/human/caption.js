// The standalone chart and journal already support a host caption. The host
// has no authority over the app selection or toolbar in this mode.
addEventListener("message",event=>{
    if(event.source!==parent||event.origin!==location.origin||event.data?.type!=="uzor:caption")return;
    const desktop=event.data.desktop===true;
    window.hqChrome={right:desktop?214:0,height:desktop?32:0};
    dispatchEvent(new Event("hq-chrome"));
});
