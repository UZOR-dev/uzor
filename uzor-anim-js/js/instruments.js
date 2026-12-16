// Recorder-compatible vector instruments. Time is seekable. No retained
// simulation state, live clock, DOM, or access to a sound device.
// args: four normalized control signals, two 24-bit inks, opacity, rotation.
(function (registry) {
  const tau = Math.PI*2, sin = Math.sin, cos = Math.cos;
  function ink(a, b, t) {
    const ch = n => Math.round(((a>>>n)&255)*(1-t) + ((b>>>n)&255)*t);
    return 'rgb('+ch(16)+','+ch(8)+','+ch(0)+')';
  }
  function instrument(name, draw) {
    registry[name] = function (ctx, t, p) {
      const [bass, mid, air, hit, a, b, opacity, angle] = p.args;
      const size = Math.min(p.w,p.h);
      if (!(size > 0) || opacity <= 0) return;
      ctx.save();
      ctx.translate(p.w/2,p.h/2);
      ctx.rotate(angle || 0);
      ctx.scale(size,size);
      const phase = ((p.seed >>> 0)%997)/997*tau;
      draw(ctx,t,phase,bass,mid,air,hit,a,b,opacity,p.mouse,p.w,p.h);
      ctx.restore();
    };
  }

  // A toroidal spring. Each projected ellipse is the cross section normal
  // to the centreline. Paint the far side first for the woven crossings.
  instrument('coil', (c,t,phase,low,mid,high,hit,a,b,opacity,mouse,w,h) => {
    const count = 104, rings = [];
    const tilt = 0.87 + 0.33*sin(t*0.68+phase) + (mouse ? mouse.y/h-0.5 : 0);
    const turn = t*0.49 + phase + 0.24*mid + (mouse ? mouse.x/w-0.5 : 0);
    const ct = cos(tilt), st = sin(tilt);
    const major = 0.30+0.026*low;
    for (let i=0; i<count; i++) {
      const u = tau*i/count + t*0.115;
      const r = 0.112 + 0.026*cos(3*u-t*2+phase) + 0.021*mid + 0.009*hit;
      const z = major*sin(u)*st, scale = 1/(1-z*0.56);
      // The eigenvectors of M*M^T give the projected axes of the section.
      const xx = cos(u)**2, yy = (sin(u)*ct)**2 + st**2, xy = cos(u)*sin(u)*ct;
      const d = Math.hypot(xx-yy, 2*xy);
      const majorAxis = r*scale*Math.sqrt((xx+yy+d)/2);
      const minorAxis = r*scale*Math.sqrt(Math.max(0.00001,(xx+yy-d)/2));
      rings.push({x:major*cos(u)*scale, y:major*sin(u)*ct*scale, z, majorAxis, minorAxis,
        rot:Math.atan2(2*xy,xx-yy)/2, u});
    }
    rings.sort((v,w) => v.z-w.z);
    c.rotate(turn);
    for (const q of rings) {
      const light = (1+cos(2*q.u-1.6*t+phase))/2;
      const near = (q.z/major+1)/2;
      c.globalAlpha = opacity*(0.24+0.68*near);
      c.lineWidth = 0.0011 + 0.00165*near + high*0.0014;
      c.strokeStyle = ink(a,b,light);
      c.beginPath();
      c.ellipse(q.x,q.y,q.majorAxis,q.minorAxis,q.rot,0,tau);
      c.stroke();
    }
  });

  // Superposed travelling waves, with independently driven harmonics.
  instrument('weave', (c,t,phase,low,mid,high,hit,a,b,opacity) => {
    for (let j=0; j<42; j++) {
      const f = j/41;
      c.globalAlpha = opacity*(0.36+0.55*sin(f*Math.PI));
      c.strokeStyle = ink(a,b,f);
      c.lineWidth = 0.0011 + high*0.0015;
      c.beginPath();
      for (let i=0; i<=180; i++) {
        const x = (i-90)/90;
        const y = (f-0.5)*0.20 + (0.13+0.065*low)*sin(x*4+t*0.78+phase-f*2.7)
          + (0.035+0.058*mid)*sin(x*7-t*1.35+f*3.1)
          + (0.009+0.014*hit)*cos(14*x+f*5+t*1.7);
        if (!i) c.moveTo(x,y); else c.lineTo(x,y);
      }
      c.stroke();
    }
  });

  // Perforated field. Spectral attacks illuminate an outward moving crest.
  instrument('lattice', (c,t,phase,low,mid,high,hit,a,b,opacity,mouse,w,h) => {
    const mx = mouse ? mouse.x/w-0.5 : 0.22*sin(phase+t);
    const my = mouse ? mouse.y/h-0.5 : 0.15*cos(phase+t*0.61);
    for (let y=-16; y<=16; y++) {
      c.fillStyle = ink(a,b,(y+16)/32);
      for (let x=-32; x<=32; x++) {
        const r = Math.hypot(x/32-mx,y/32-my);
        const crest = Math.pow(0.5+0.5*cos(17*r-3*t+phase-0.55*low),4);
        const s = 0.0016 + crest*(0.0025+0.002*hit) + 0.002*high;
        c.globalAlpha = opacity*(0.17+crest*(0.42+0.35*mid));
        c.fillRect(x/32-s/2,y/32-s/2,s,s);
      }
    }
  });

  // Console controls are presentation primitives. The host supplies normalized
  // parameter values in the first channel and live modulation in the others.
  instrument('dial', (c,t,phase,value,mid,high,hit,a,b,opacity) => {
    const v = Math.max(0,Math.min(1,value));
    const arc = (r,start,end,width,color,alpha) => {
      c.beginPath(); c.arc(0,0,r,start,end);
      c.strokeStyle = color; c.lineWidth = width; c.globalAlpha = opacity*alpha; c.stroke();
    };
    const a0=tau*0.375, span=tau*0.75;
    const hot=ink(a,b,0.28+0.55*hit);
    for (let i=0;i<=40;i++) {
      const theta = a0+span*i/40;
      const u = cos(theta), v0 = sin(theta), r = i%5 ? 0.435 : 0.47;
      c.globalAlpha = opacity*(i<=40*v ? 1 : 0.23);
      c.strokeStyle = hot; c.lineWidth = i%5 ? 0.006 : 0.012;
      c.beginPath(); c.moveTo(u*0.402,v0*0.402); c.lineTo(u*r,v0*r); c.stroke();
    }
    arc(0.35,a0,a0+span,0.043,hot,0.16);
    if (v>0) arc(0.35,a0,a0+span*v,0.043,hot,1);
    arc(0.27,0,tau,0.006,hot,0.52);
    const theta=a0+v*span;
    c.beginPath(); c.moveTo(cos(theta)*0.13,sin(theta)*0.13);
    c.lineTo(cos(theta)*0.258,sin(theta)*0.258);
    c.globalAlpha=opacity; c.lineWidth=0.024; c.strokeStyle=hot; c.stroke();
    c.beginPath(); c.arc(0,0,0.045+0.035*mid,0,tau); c.fillStyle=hot; c.fill();
    arc(0.42,0.41*Math.PI,0.59*Math.PI,0.016,hot,0.25+0.75*high);
  });

  instrument('fader', (c,t,phase,value,mid,high,hit,a,b,opacity) => {
    const tint=ink(a,b,0.75);
    const y=0.4-0.8*value;
    c.fillStyle=tint;
    for(let i=0;i<=20;i++) {
      const w=i%5?0.043:0.085;
      c.globalAlpha=opacity*(i<=20*value ? 1 : 0.28);
      c.fillRect(-0.09-w,0.4-i*0.04,w,0.008);
    }
    c.globalAlpha=opacity*0.3; c.fillRect(-0.015,-0.4,0.03,0.8);
    c.globalAlpha=opacity; c.fillRect(-0.015,y,0.03,0.4-y);
    c.fillStyle=ink(a,b,hit); c.fillRect(-0.12,y-0.047,0.24,0.094);
    c.fillStyle='#11131A'; c.fillRect(-0.1,y-0.008,0.2,0.016);
    c.fillStyle=tint;
    for(let i=0;i<20;i++) {
      c.globalAlpha=opacity*(i<mid*20 ? 0.95 : 0.17);
      c.fillRect(0.165,0.36-i*0.04,0.045,0.033);
    }
  });

  // Four rows of momentary pads. The first input is bar phase or a selector.
  instrument('pads', (c,t,phase,position,mid,high,hit,a,b,opacity) => {
    for(let i=0;i<16;i++) {
      const x=(i%4-2)*0.24+0.02, y=(Math.floor(i/4)-2)*0.24+0.02;
      const selected=i===Math.min(15,Math.floor(position*16));
      const level=[mid,high,hit,mid][i%4];
      c.fillStyle=ink(a,b,i/15); c.strokeStyle=ink(a,b,i/15);
      c.globalAlpha=opacity*(selected?1:0.05+level*0.29);
      c.fillRect(x,y,0.2,0.2);
      c.globalAlpha=opacity*(selected?1:0.28); c.lineWidth=0.009;
      c.strokeRect(x,y,0.2,0.2);
    }
  });

  // Mirrored LED envelopes. Each quarter has its own signal.
  instrument('meter', (c,t,phase,low,mid,high,hit,a,b,opacity) => {
    const lanes = [low,mid,high,hit];
    for (let i=0; i<32; i++) {
      const k = Math.floor(i/8), f = (i%8)/8;
      const v = (1-f)*lanes[k] + f*lanes[(k+1)%4];
      const n = Math.round(v*(5+3*sin(i*1.72+phase+t*1.2)**2));
      c.fillStyle = ink(a,b,i/31);
      for (let j=-n; j<=n; j++) {
        c.globalAlpha = opacity*(j === 0 ? 0.55 : 1-0.06*Math.abs(j));
        c.fillRect((i-15.5)/32-0.009,j*0.034-0.012,0.018,0.024);
      }
    }
  });
})(globalThis.uzorAnims = globalThis.uzorAnims || {});
