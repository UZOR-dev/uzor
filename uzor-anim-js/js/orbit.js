// Example: a ring of triangles orbiting a turning centre in fake 3D. It uses the
// recorder subset every script can rely on: straight-line paths, fill and stroke,
// alpha, the transform stack and the `p` fields (size, mouse).
(globalThis.uzorAnims = globalThis.uzorAnims || {}).orbit = function (ctx, t, p) {
  let cx = p.w / 2, cy = p.h / 2;
  const R = Math.min(p.w, p.h) * 0.36;
  const tilt = 0.38 + 0.08 * Math.sin(t * 0.7);
  const pulse = 1 + 0.06 * Math.sin(t * 2.1);
  if (p.mouse) { cx += (p.mouse.x - cx) * 0.05; cy += (p.mouse.y - cy) * 0.05; }
  function poly(x, y, r, n, rot) {
    ctx.beginPath();
    for (let i = 0; i < n; i++) {
      const a = rot + i * 2 * Math.PI / n, px = x + r * Math.cos(a), py = y + r * Math.sin(a);
      if (i === 0) ctx.moveTo(px, py); else ctx.lineTo(px, py);
    }
    ctx.closePath();
  }
  const items = [];
  for (let i = 0; i < 8; i++) {
    const a = t * 0.9 + i * Math.PI / 4, z = Math.sin(a);
    items.push({ x: cx + R * pulse * Math.cos(a), y: cy + R * pulse * tilt * z, z, rot: -t * 1.3 + i });
  }
  items.sort((u, v) => u.z - v.z);
  function drawTri(it) {
    const s = 0.75 + 0.25 * (it.z + 1) / 2;
    ctx.globalAlpha = 0.45 + 0.55 * (it.z + 1) / 2;
    poly(it.x, it.y, R * 0.22 * s, 3, it.rot);
    ctx.fillStyle = "#1d2a3a"; ctx.fill();
    ctx.strokeStyle = "#f2a93b"; ctx.lineWidth = 2 * s; ctx.stroke();
  }
  let k = 0;
  for (; k < items.length && items[k].z < 0; k++) drawTri(items[k]);
  ctx.globalAlpha = 1;
  // The centre: a twelve-sided disc, turning and breathing.
  ctx.save();
  ctx.translate(cx, cy); ctx.rotate(t * 0.6); ctx.scale(pulse, pulse);
  poly(0, 0, R * 0.45, 12, 0);
  ctx.fillStyle = "#ffcf5a"; ctx.fill();
  ctx.restore();
  for (; k < items.length; k++) drawTri(items[k]);
  ctx.globalAlpha = 1;
};
