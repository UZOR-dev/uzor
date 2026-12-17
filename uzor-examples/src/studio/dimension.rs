//! Tidal clock. A sixteen-step instrument over a tidal inlet.
//! The four feeds share a camera, score, pad geometry and hit projection.
//! A feed only changes the sampling, materials and lighting of that world.
use super::*;
use std::f32::consts::TAU;
use std::ops::{Add, Mul, Sub};

const W: f32 = 1440.;
const H: f32 = 810.;
const SEA: f32 = 584.;
const STEP: f32 = TAU / 16.;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Era { Pixel, Facets, Shaded, Chrome }

#[derive(Clone, Copy, Default)]
struct V(f32, f32, f32);

impl Add for V {
    type Output = Self;
    fn add(self, b: Self) -> Self { V(self.0 + b.0, self.1 + b.1, self.2 + b.2) }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, b: Self) -> Self { V(self.0 - b.0, self.1 - b.1, self.2 - b.2) }
}
impl Mul<f32> for V {
    type Output = Self;
    fn mul(self, k: f32) -> Self { V(self.0 * k, self.1 * k, self.2 * k) }
}
impl V {
    fn dot(self, b: V) -> f32 { self.0 * b.0 + self.1 * b.1 + self.2 * b.2 }
    fn cross(self, b: V) -> V {
        V(self.1*b.2 - self.2*b.1, self.2*b.0 - self.0*b.2, self.0*b.1 - self.1*b.0)
    }
    fn unit(self) -> V { self * self.dot(self).max(1e-8).sqrt().recip() }
    fn mix(self, b: V, k: f32) -> V { self + (b - self) * k.clamp(0., 1.) }
}

const WHITE: V = V(255., 250., 235.);
const DARK: V = V(6., 9., 25.);
const Z: V = V(0., 0., 1.);

fn random(i: u32) -> f32 {
    let a = (i ^ (i >> 16)).wrapping_mul(0x7feb_352d);
    let b = (a ^ (a >> 15)).wrapping_mul(0x846c_a68b);
    (b ^ (b >> 16)) as f32 * (1. / 4294967296.)
}

fn stripe(d: f32, width: f32) -> f32 { (1. - d.abs() / width).max(0.) }

#[derive(Clone, Copy)]
struct Palette {
    zenith: V,
    sky: V,
    mist: V,
    sun: V,
    rock: V,
    metal: V,
    light: V,
}

impl Era {
    fn palette(self) -> Palette {
        // Each transfer has a different dominant temperature. Maintain a
        // warm key and cold contour so the silhouette survives a hard cut.
        let [zenith, sky, mist, sun, rock, metal, light] = match self {
            Self::Pixel => [
                V(23., 15., 71.), V(169., 51., 141.), V(255., 141., 83.),
                V(255., 237., 145.), V(38., 21., 78.), V(94., 49., 126.), V(50., 255., 234.),
            ],
            Self::Facets => [
                V(19., 19., 72.), V(91., 101., 195.), V(255., 179., 130.),
                V(255., 228., 170.), V(25., 30., 80.), V(44., 48., 113.), V(183., 255., 77.),
            ],
            Self::Shaded => [
                V(4., 7., 35.), V(41., 50., 149.), V(209., 123., 180.),
                V(255., 169., 144.), V(10., 17., 65.), V(48., 67., 123.), V(24., 233., 255.),
            ],
            Self::Chrome => [
                V(5., 12., 27.), V(30., 84., 106.), V(241., 173., 124.),
                V(255., 171., 94.), V(10., 30., 47.), V(74., 103., 116.), V(122., 255., 225.),
            ],
        };
        Palette { zenith, sky, mist, sun, rock, metal, light }
    }

    fn width(self, scale: f64) -> usize {
        match self {
            Self::Pixel => 288,
            Self::Facets => 480,
            Self::Shaded => if scale < 0.45 { 480 } else { 720 },
            Self::Chrome => if scale < 0.45 { 640 } else if scale < 0.75 { 864 } else { 1152 },
        }
    }
}

// Positive z points towards the camera. Preserve the reciprocal depth for
// interpolation and use the exact same projection for hit boxes and paint.
#[derive(Clone, Copy)]
struct Camera {
    center: V,
    axis: [V; 3],
}

impl Camera {
    fn new(center: V, yaw: f32, tilt: f32, roll: f32) -> Self {
        let (s, c) = yaw.sin_cos();
        let (u, v) = tilt.sin_cos();
        let (a, b) = roll.sin_cos();
        let x = V(c, 0., -s);
        let y = V(s*u, v, c*u);
        Self { center, axis: [x*b + y*a, y*b - x*a, x.cross(y)] }
    }
    fn rotate(self, p: V) -> V { self.axis[0]*p.0 + self.axis[1]*p.1 + self.axis[2]*p.2 }
    fn project(self, p: V) -> V {
        let q = self.rotate(p);
        let inv = 1080. / (1080. - q.2);
        V(self.center.0 + q.0*inv, self.center.1 - q.1*inv, inv)
    }
}

fn radial(a: f32) -> V {
    let (sin, cos) = a.sin_cos();
    V(sin, cos, 0.)
}

#[derive(Clone, Copy)]
struct Pad {
    outer: f32,
    front: f32,
    color: V,
    power: f32,
}

struct Scene {
    era: Era,
    ink: Palette,
    beat: f32,
    orbit: f32,
    drive: f32,
    kick: f32,
    lead: f32,
    camera: Camera,
    pads: [Pad; 16],
    cells: [[u8; 16]; 4],
    step: usize,
    play_hot: bool,
}

impl Scene {
    fn from_score(s: &Studio, shot: &Shot, era: Era) -> Self {
        let ink = era.palette();
        let beat = s.time.beat(s.frame) as f32;
        let phase = beat * TAU / 16.;
        let step = (s.time.step(s.frame) % 16) as usize;
        let orbit = s.live_param(8) as f32 - 0.5;
        let drive = 0.35 + 1.3 * s.live_param(9) as f32;
        let levels = s.mix.levels[s.frame as usize];
        let kick = levels[0] * drive;
        let lead = levels[3] * drive;
        let center = V(754. + 38. * phase.sin() + orbit * 72.,
            308. - 10. * (2. * phase).sin() - 7. * kick, 0.);
        let camera = Camera::new(center, 0.36 * (phase + 0.55).sin() + 0.91 * orbit,
            0.17 * (phase * 2.).cos() - 0.07, 0.19 * phase.cos() + orbit * TAU - phase * 0.5);
        let row = s.deck.voice;
        let pads = std::array::from_fn(|i| {
            let on = shot.cells[row][i] as f32 * 0.5;
            let density = shot.cells.iter().map(|r| r[i] as f32).sum::<f32>() * 0.125;
            let now = if i == step { (1. - (beat * 4.).fract()).powi(2) } else { 0. };
            let punch = drive * now * (0.32 + levels[row] * on);
            Pad {
                outer: 202. + 19. * on + 16. * density + 17. * punch + 5. * kick,
                front: 5. + 15. * on + 10. * density - 16. * punch,
                color: if i == step { WHITE } else if i % 4 == 0 { ink.sun } else { ink.light },
                power: if i == step { 1.3 + punch } else { 0.07 + on * 0.89 },
            }
        });
        Self { era, ink, beat, orbit, drive, kick, lead, camera, pads,
            cells: shot.cells, step, play_hot: false }
    }

    fn controls(&mut self, d: &mut Canvas<'_>, voice: usize) {
        d.hit(Action::Deck(Op::Live(8)), 0., 0., 350., 810.);
        d.hit(Action::Deck(Op::Live(9)), 1100., 0., 340., 810.);
        let center = self.camera.center;
        self.play_hot = d.hit(Action::Play, center.0 as f64 - 56., center.1 as f64 - 72., 112., 144.);
        let centers: [V; 16] = std::array::from_fn(|i| {
            let pad = self.pads[i];
            self.camera.project(radial(STEP*i as f32) * ((pad.outer + 149.) * 0.5) + Z*pad.front)
        });
        for (i, &p) in centers.iter().enumerate() {
            let mut size = 58.;
            for (j, q) in centers.iter().enumerate() {
                if i != j {
                    let dist = (q.0 - p.0).abs().max((q.1 - p.1).abs());
                    size = f32::min(size, 0.94 * dist);
                }
            }
            if d.hit(Action::Pad(voice, i), (p.0 - size*0.5) as f64,
                (p.1 - size*0.5) as f64, size as f64, size as f64)
            {
                self.pads[i].color = WHITE;
                self.pads[i].power = 2.;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Vertex { p: V, rgb: V }

struct Film {
    w: usize,
    h: usize,
    scale: f32,
    color: Vec<V>,
    depth: Vec<f32>,
    era: Era,
}

impl Film {
    fn new(w: usize, era: Era) -> Self {
        let h = w * 9 / 16;
        Self { w, h, era, scale: w as f32 / W, color: vec![DARK; w*h], depth: vec![0.; w*h] }
    }

    fn vertex(&self, p: V, rgb: V) -> Vertex {
        let pix = |v: f32| {
            let at = v * self.scale;
            if self.era <= Era::Facets { at.round() } else { at }
        };
        Vertex { p: V(pix(p.0), pix(p.1), p.2), rgb }
    }

    fn triangle(&mut self, a: Vertex, b: Vertex, c: Vertex) {
        let (p, q, r) = (a.p, b.p, c.p);
        let e = q - p;
        let f = r - p;
        let det = e.0*f.1 - e.1*f.0;
        if det.abs() < 0.00001 { return; }
        let x0 = p.0.min(q.0).min(r.0) as usize;
        let y0 = p.1.min(q.1).min(r.1) as usize;
        let x1 = (p.0.max(q.0).max(r.0).ceil() as usize).min(self.w);
        let y1 = (p.1.max(q.1).max(r.1).ceil() as usize).min(self.h);
        let (du, dv) = (f.1 / det, -e.1 / det);
        let rgb = [a.rgb*p.2, b.rgb*q.2, c.rgb*r.2];
        for y in y0..y1 {
            let (dx, dy) = (x0 as f32 + 0.5 - p.0, y as f32 + 0.5 - p.1);
            let mut u = (dx*f.1 - dy*f.0) / det;
            let mut v = (dy*e.0 - dx*e.1) / det;
            for x in x0..x1 {
                let w = 1. - u - v;
                if u >= -0.0001 && v >= -0.0001 && w >= -0.0001 {
                    let k = y*self.w + x;
                    let z = p.2 + e.2*u + f.2*v;
                    if z > self.depth[k] {
                        self.depth[k] = z;
                        self.color[k] = if self.era <= Era::Facets {
                            a.rgb*w + b.rgb*u + c.rgb*v
                        } else {
                            (rgb[0]*w + rgb[1]*u + rgb[2]*v) * z.recip()
                        };
                    }
                }
                u += du;
                v += dv;
            }
        }
    }

    fn quad(&mut self, v: [Vertex; 4]) {
        self.triangle(v[0], v[1], v[2]);
        self.triangle(v[0], v[2], v[3]);
    }

    // Additive lights use screen-space extent. Geometry can occlude the
    // emitter, so a hidden lamp does not shine through the other pads.
    fn glow(&mut self, p: V, rx: f32, ry: f32, tint: V) {
        let x = p.0 * self.scale;
        let y = p.1 * self.scale;
        let a = (rx*self.scale).max(0.85);
        let b = (ry*self.scale).max(0.85);
        let x0 = (x - a) as usize;
        let y0 = (y - b) as usize;
        let x1 = ((x + a).ceil() as usize).min(self.w);
        let y1 = ((y + b).ceil() as usize).min(self.h);
        for j in y0..y1 {
            let q = 1. - ((j as f32 + 0.5 - y) / b).powi(2);
            for i in x0..x1 {
                let k = j*self.w + i;
                if self.depth[k] > p.2 + 0.015 { continue; }
                let intensity = (q - ((i as f32 + 0.5 - x) / a).powi(2)).max(0.);
                self.color[k] = self.color[k] + tint * (intensity * intensity);
            }
        }
    }

    fn glint(&mut self, p: V, radius: f32, tint: V) {
        self.glow(p, radius*0.25, radius*0.25, tint);
        self.glow(p, radius, 2., tint);
        self.glow(p, 2., radius*0.67, tint);
    }

    fn blit(self, d: &mut Canvas<'_>) {
        // ImagePainter uses bilinear filtering. Expand the two coarse grids
        // by exact integer replication first to keep pixel edges intact.
        const BAYER: [f32; 16] = [
            0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.,
        ];
        let ratio = if self.era <= Era::Facets { W as usize / self.w } else { 1 };
        let w = self.w * ratio;
        let h = self.h * ratio;
        let mut pixels = vec![0u8; 4*w*h];
        for y in 0..self.h {
            let offset = y * ratio * 4 * w;
            for x in 0..self.w {
                let p = self.color[y*self.w + x];
                let rgb = if self.era <= Era::Facets {
                    let step = if self.era == Era::Pixel { 17. } else { 8. };
                    let threshold = (BAYER[(y%4)*4 + x%4] - 7.5) * 0.036;
                    [p.0, p.1, p.2].map(|v| ((v / step + threshold).round() * step) as u8)
                } else {
                    [p.0 as u8, p.1 as u8, p.2 as u8]
                };
                let k = offset + 4*ratio*x;
                for out in pixels[k..k + 4*ratio].chunks_exact_mut(4) {
                    out.copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
                }
            }
            for j in 1..ratio {
                pixels.copy_within(offset..offset + 4*w, offset + 4*w*j);
            }
        }
        if let Some(target) = d.c.image_painter() {
            target.draw_image_rgba(&pixels, w as u32, h as u32, 0., 0., W as f64, H as f64);
        }
    }
}

impl Scene {
    fn sky(&self, out: &mut Film) {
        let c = self.ink;
        let t = self.beat;
        let sun = V(289. - self.orbit*153. + 33.*(t*0.16).sin(), 369. + 16.*(t*0.09).sin(), 0.);
        let radius = if self.era == Era::Pixel { 127. } else { 107. + 5. * self.lead };
        let inv = 1. / out.scale;
        let end = (SEA * out.scale).ceil() as usize;
        for j in 0..end {
            let y = (j as f32 + 0.5) * inv;
            let f = y / SEA;
            let sky = c.zenith.mix(c.sky, f * 1.49).mix(c.mist, (f - 0.47)*2.);
            let dy = (y - sun.1) / radius;
            let disk = c.sun.mix(c.mist, dy*0.83 + 0.18);
            let band = self.era != Era::Pixel || dy < -0.07 || y % 21. > 2. + 9.*dy;
            for x in 0..out.w {
                let dx = ((x as f32 + 0.5) * inv - sun.0) / radius;
                let d = dx*dx + dy*dy;
                let col = if d < 1. && band {
                    disk + WHITE * (0.32 - 0.24*dy)
                } else {
                    let light = 1. / (0.78 + d);
                    sky + c.sun*(0.66*light) + c.mist*(light*light*0.17)
                };
                out.color[j*out.w + x] = col;
            }
        }
        // Wind-driven streaks and a sparse star field sit at different depths.
        for i in 0..73 {
            let y = 225. + random(81*i+11)*214.;
            let x = (random(45*i+70)*1840. + t*(1. + y*0.005) - 70.*self.orbit)
                .rem_euclid(1840.) - 200.;
            let spread = 30. + random(i+920)*220.;
            let thickness = 1. + random(i+442)*5.;
            let tint = if i % 4 == 0 { c.rock * -0.5 } else { c.sun*0.12 };
            out.glow(V(x, y, 0.), spread, thickness, tint);
        }
        for i in 0..160 {
            let x = (W*random(2351+i) - 91.*self.orbit + t*0.87).rem_euclid(W);
            let y = 245.*random(i+319);
            let r = 0.8 + random(i+553)*1.6;
            let tint = WHITE * (0.48 + 0.23 * (t*1.41 + i as f32).sin()) * (1. - y/345.);
            let p = V(x, y, 0.);
            if i % 19 == 0 { out.glint(p, 8. + r*2., tint); }
            else { out.glow(p, r, r, tint); }
        }
        // A second, much smaller moon on the dark side of the inlet.
        let moon = V(1173. - self.orbit*100., 159. - 19.*(0.13*t).cos(), 0.);
        out.glow(moon, 102., 102., c.light*0.15);
        for j in ((moon.1-38.)*out.scale) as usize..((moon.1+39.)*out.scale) as usize {
            for i in ((moon.0-38.)*out.scale) as usize..((moon.0+39.)*out.scale) as usize {
                let dx = (i as f32 + 0.5)*inv - moon.0;
                let dy = (j as f32 + 0.5)*inv - moon.1;
                if dx*dx + dy*dy < 1369. {
                    let k = j*out.w + i;
                    let light = ((dx-11.).powi(2) + (dy+5.).powi(2) - 1100.) / 675.;
                    out.color[k] = (out.color[k]*0.64).mix(WHITE, light);
                }
            }
        }
    }

    fn cliffs(&self, out: &mut Film, bins: &[f64; 30]) {
        let c = self.ink;
        let inv = 1. / out.scale;
        let edge = (SEA*out.scale).ceil()*inv;
        for layer in 0..4 {
            let l = layer as f32;
            let width = 32. + l * 14.;
            let shift = (self.beat*0.095).sin()*(20. + l*10.) + self.orbit*(70. + l*69.);
            let point = |out: &Film, j: u32| {
                let x = (j as f32 - 7.) * width + shift;
                let side = ((x - 724.) / 770.).abs();
                let wave = 33.*(x*0.012+l*5.2).sin() + 21.*(x*0.035-l).sin();
                let noise = (random(j + layer*71) - 0.5)*56.;
                let y = SEA - (82. - 13.*l + side*119. + wave + noise).max(15.);
                let lit = (0.58 - l*0.15) + 0.045*noise/25.;
                let base = c.rock.mix(c.mist, lit);
                let top = out.vertex(V(x, y, 0.04+l*0.04), base);
                let bottom = out.vertex(V(x-18.-noise, edge, 0.04+l*0.04), base.mix(c.sky, 0.41-l*0.09));
                (top, bottom)
            };
            for i in 0..(W/width) as u32 + 15 {
                let (p, a) = point(out, i);
                let (q, b) = point(out, i+1);
                let shade = if p.p.1 < q.p.1 { 0.86 } else { 1.04 };
                let vertex = |v: Vertex| Vertex { rgb: v.rgb*shade, ..v };
                out.triangle(vertex(p), vertex(q), vertex(a));
                out.triangle(q, b, a);
            }
        }

        // Every bin is a basalt column. Recessed faces sample colder light,
        // the thin edge above each wall carries its current band magnitude.
        for (i, &band) in bins.iter().enumerate() {
            let side = if i < 15 { -1. } else { 1. };
            let j = if i < 15 { i } else { 29-i };
            let x = W*0.5 + side*(731. - j as f32*32.) + self.orbit*55.;
            let h = (16.-j as f32)*8.8 + 6. + random(831+i as u32)*64.;
            let signal = band as f32 * self.drive;
            let y = SEA - h*(1. + signal*0.67);
            let depth = 0.31 + random(67+i as u32)*0.32;
            let dx = 21. + random(i as u32+19)*29.;
            let lean = side*(SEA-y)*0.13;
            let point = |u: f32, v: f32, rgb: V| out.vertex(V(x+u, v, depth), rgb);
            let face = c.rock*0.56 + c.metal*(0.13 + 0.28*signal);
            let cap = face.mix(c.light, 0.09 + 0.30*signal);
            let a = point(-dx, y+14., cap);
            let b = point(-dx*0.2, y, cap);
            let k = point(dx, y+6., cap);
            let p = point(dx*0.31, y+23., cap);
            let l = point(lean-dx, edge, DARK);
            let r = point(lean+dx, edge, DARK);
            let m = point(lean+dx*0.31, edge, DARK);
            out.quad([a, b, k, p]);
            out.quad([Vertex {rgb: face*1.3, ..a}, Vertex {rgb: face*1.3, ..p}, m, l]);
            out.quad([Vertex {rgb: face*0.56, ..p}, Vertex {rgb: face*0.56, ..k}, r, m]);
            if signal > 0.35 {
                out.glow(V(x, y+9., depth), dx*1.4, 17., c.light * (signal - 0.35) * 0.42);
            }
        }
    }
}

impl Scene {
    // The pixel and polygon passes light entire facets. Later passes use
    // vertex normals and an analytic reflection of the horizon and two lamps.
    fn metal(&self, n: V, view: V, base: V) -> V {
        let c = self.ink;
        let key = n.dot(V(-0.67, 0.64, 0.37)).max(0.);
        let fill = n.dot(V(0.82, -0.21, 0.53)).max(0.);
        let lit = base*(0.39 + 0.72*key) + c.sun*(key*0.41) + c.light*(0.15*fill);
        if self.era <= Era::Facets { return lit; }
        let v = view.unit();
        let facing = n.dot(v).abs().min(1.);
        let r = n * (2.*n.dot(v)) - v;
        let rim = (1.-facing).powi(3);
        if self.era == Era::Shaded {
            let shine = r.dot(V(-0.52, 0.73, 0.44)).max(0.).powi(9);
            return lit + c.light*(rim*0.64) + WHITE*(shine*0.92);
        }
        let horizon = r.1 + 0.19*r.0 - 0.07;
        let soft = stripe(horizon-0.15, 0.46);
        let sun = stripe(horizon+0.07, 0.13) * stripe(r.0+0.38, 0.92);
        let panel = stripe(r.0-0.62, 0.13) * stripe(r.1-0.16, 0.9);
        let edge = stripe(horizon+0.34, 0.05) + stripe(horizon-0.55, 0.07);
        lit*0.61 + base*0.23 + c.light*(0.15*soft + 0.46*rim)
            + c.sun*(sun*0.87) + WHITE*(0.33*soft + panel + 0.88*edge + rim*0.35)
    }

    fn ring(&self, out: &mut Film) {
        let cam = self.camera;
        let ink = self.ink;
        let cuts = match self.era {
            Era::Pixel => 1,
            Era::Facets => 2,
            Era::Shaded => 4,
            Era::Chrome => 8,
        };
        for (i, pad) in self.pads.iter().enumerate() {
            let theta = i as f32 * STEP;
            let (r, z) = (pad.outer, pad.front);
            let base = ink.metal.mix(pad.color, (pad.power-0.18)*0.27);
            let lit = pad.color * pad.power + base * 0.22;
            let rim = ink.metal.mix(ink.light, 0.16 + 0.14*pad.power);
            let a = theta - STEP*0.458;
            let sweep = STEP*0.916;
            for k in 0..cuts {
                let t0 = a + sweep*(k as f32 / cuts as f32);
                let t1 = a + sweep*((k+1) as f32 / cuts as f32);
                let dir = [radial(t0), radial(t1)];
                let middle = radial((t0+t1)*0.5);
                let metal = |out: &Film, j: usize, radius: f32, h: f32, slope: V, color: V| {
                    let p = dir[j]*radius + Z*h;
                    let smooth = if self.era >= Era::Shaded { dir[j] } else { middle };
                    let n = cam.rotate(smooth*slope.0 + Z*slope.2).unit();
                    let view = Z*1080. - cam.rotate(p);
                    out.vertex(cam.project(p), self.metal(n, view, color))
                };
                // Sweep a closed, bevelled section along the pad arc.
                for (ra, za, rb, zb, normal, color) in [
                    (148., -36., 148., z-7., V(-1.,0.,0.), base*0.66),
                    (148., z-7., 155., z, V(-1.,0.,1.), rim),
                    (155., z, r-7., z, V(0.,0.,1.), base),
                    (r-7., z, r, z-7., V(1.,0.,1.), rim),
                    (r, z-7., r, -36., V(1.,0.,0.), base*0.56),
                    (r, -36., 148., -36., V(0.,0.,-1.), DARK),
                    (126., -16., 134., -16., Z, ink.metal*0.91),
                    (126., -27., 126., -16., V(-1.,0.,0.), ink.rock),
                ] {
                    out.quad([
                        metal(out, 0, ra, za, normal, color), metal(out, 1, ra, za, normal, color),
                        metal(out, 1, rb, zb, normal, color), metal(out, 0, rb, zb, normal, color),
                    ]);
                }
                let stripe = |out: &mut Film, inner: f32, outer: f32, h: f32, color: V| {
                    let at = |v: V, r: f32| out.vertex(cam.project(v*r + Z*h), color);
                    let panel = [at(dir[0], inner), at(dir[1], inner), at(dir[1], outer), at(dir[0], outer)];
                    out.quad(panel);
                };
                stripe(out, r-20., r-11., z+1., lit);
                stripe(out, 137., 142., -14., if self.step == i { WHITE } else { lit*0.78 });
                if self.era >= Era::Shaded {
                    stripe(out, 155., 157., z+1., rim*1.35);
                }
            }

            // Close both ends. The rear bevel is left dark like an enamel key.
            for (end, sign) in [(a, -1.), (a+sweep, 1.)] {
                let radial = radial(end);
                let normal = cam.rotate(radial.cross(Z)*sign);
                let color = self.metal(normal, Z, base*0.65);
                let at = |v: f32, h: f32| out.vertex(cam.project(radial*v + Z*h), color);
                let faces = [
                    [at(148., -36.), at(r, -36.), at(r, z-7.), at(148., z-7.)],
                    [at(148., z-7.), at(r, z-7.), at(r-7., z), at(155., z)],
                ];
                for quad in faces { out.quad(quad); }
            }

            // The four recessed indicators show the actual rows, independent
            // of which one is currently bound to this sector's hit target.
            for (row, cells) in self.cells.iter().enumerate() {
                let center = theta + (row as f32-1.5)*0.067;
                let mark = match cells[i] {
                    0 => DARK,
                    1 => ink.light*0.72,
                    _ => ink.sun*1.13,
                };
                let at = |a: f32, d: f32| out.vertex(cam.project(radial(a)*d + Z*(z+1.)), mark);
                let u = center-0.022;
                let v = center+0.022;
                let lamp = [at(u, 164.), at(v, 164.), at(v, 173.), at(u, 173.)];
                out.quad(lamp);
            }
        }
        for (i, pad) in self.pads.iter().enumerate() {
            let source = radial(i as f32*STEP) * (pad.outer - 15.) + Z*(pad.front+2.);
            let p = cam.project(source);
            if self.era >= Era::Shaded {
                out.glow(p, 61., 55., pad.color*(pad.power*0.24));
            }
            if self.step == i {
                out.glint(p, 23. + 24.*self.kick, WHITE*0.97);
            }
        }
    }

    fn crystal(&self, out: &mut Film) {
        let c = self.ink;
        let angle = self.beat*TAU/8. + self.orbit*TAU;
        let pose = Camera::new(self.camera.center, angle, 0.22*(angle*0.5).sin(),
            0.16*angle.sin() - self.orbit*0.5);
        let sides = match self.era { Era::Pixel => 5, Era::Facets => 6, _ => 9 };
        let light = if self.play_hot { WHITE } else { c.light };
        let radius = 52. + 10.*self.kick + 9.*self.lead;
        for i in 0..sides {
            let a = i as f32 * TAU / sides as f32;
            let b = (i+1) as f32 * TAU / sides as f32;
            let ring = |u: f32, r: f32, y: f32| V(u.cos()*r, y, u.sin()*r);
            let p = ring(a, radius, 6.);
            let q = ring(b, radius, 6.);
            let r = ring(a+0.32, radius*0.78, -21.);
            let s = ring(b+0.32, radius*0.78, -21.);
            let top = V(0., radius*1.63, 0.);
            let bottom = V(0., -radius*1.58, 0.);
            for (u, v, w, base) in [
                (p, top, q, light), (p, q, r, c.sun), (q, s, r, WHITE), (r, s, bottom, c.metal),
            ] {
                let mut n = pose.rotate((v-u).cross(w-u)).unit();
                if n.2 < 0. { n = n * -1.; }
                let frost = (n.0*0.72 + n.1*0.31 + n.2*0.36).abs();
                let color = self.metal(n, Z, base*0.62) + light*(frost*frost*0.73);
                let at = |p: V| {
                    let tip = (p.1/radius).abs()*0.43;
                    let shade = if self.era <= Era::Facets { color } else { color.mix(WHITE, tip) };
                    out.vertex(pose.project(p), shade)
                };
                let [u, v, w] = [at(u), at(v), at(w)];
                out.triangle(u, v, w);
            }
        }
        let center = pose.center;
        let pulse = V(center.0, center.1, 1.15);
        out.glow(pulse, 93., 113., light*(0.18 + self.lead*0.3));
        if self.era >= Era::Shaded {
            out.glow(pulse, 210., 2.4, WHITE*0.72);
            out.glow(pulse, 120., 21., light*0.3);
        }
    }

    fn satellites(&self, out: &mut Film) {
        let center = self.camera.center;
        let tilt = self.beat * TAU / 32. + self.orbit*TAU;
        let (s, c) = (0.25*tilt.cos() - 0.13).sin_cos();
        // Analytic orbital tails match the same moment after a cold seek.
        for j in 0..3 {
            let tint = [self.ink.light, self.ink.sun, WHITE][j];
            let angle = tilt*(1. + 0.5*j as f32) + j as f32*2.15;
            let r = 338. + j as f32*42. + 14.*self.lead;
            for i in (0..138).rev() {
                let t = i as f32 / 138.;
                let (u, v) = (angle-t*1.34).sin_cos();
                let x = v*r;
                let y = u*r*(0.20 + 0.08*j as f32);
                let p = V(center.0 + c*x - s*y, center.1 + s*x + c*y, 1. + u*0.37);
                if i == 0 {
                    out.glow(p, 29., 29., tint*0.43);
                    out.glint(p, 24. + 13.*self.lead, tint*1.35);
                } else {
                    out.glow(p, 4., 2.6, tint*(1.-t)*0.43);
                }
            }
        }
    }
}

impl Scene {
    fn tide(&self, out: &mut Film) {
        let c = self.ink;
        let edge = (SEA*out.scale).ceil() as usize;
        let inv = 1. / out.scale;
        let center = self.camera.center.0;
        let t = self.beat;
        // A kick opens an expanding ellipse on the surface. The distortion
        // samples the already depth-tested sky, cliffs, dial and satellites.
        let pulse = t.fract();
        let radius = 30. + 399.*pulse;
        let gain = (1.-pulse) * self.kick;
        for y in edge..out.h {
            let below = (y-edge) as f32 * inv;
            let f = below / (H-SEA);
            let wind = (below*0.53 - t*1.52).sin() + 0.41*(below*1.16 + t).sin();
            let jitter = random(y as u32 + 47)*2.-1.;
            let wave = (wind + jitter) * (1. + f*6.) * self.drive;
            let row = below*1.88 + wave;
            let line = (1. - (below - 31.).powi(2) / (radius*0.125).powi(2)).max(0.).sqrt();
            let reflected_x = center + wave*0.47;
            let base = c.rock.mix(DARK, f*0.91);
            let cell = 3 + (f*17.*out.scale) as usize;
            let hash = (y as u32).wrapping_mul(1723);
            let px = ((t*9. + 29.*jitter)*out.scale) as i32;
            for x in 0..out.w {
                let col = (x as i32 + px).div_euclid(cell as i32);
                let noise = random(hash.wrapping_add(col as u32))*2.-1.;
                let dy = row + noise*(1.9 + 12.*f);
                let iy = (edge-1).saturating_sub((dy*out.scale) as usize);
                let ix = ((x as f32 + (4.*noise + wave)*out.scale) as usize).min(out.w-1);
                let mirror = out.color[iy*out.w + ix];
                let dx = ((x as f32 + 0.5)*inv - reflected_x).abs();
                let ring = if line > 0. { stripe(dx-radius*line, 3. + f*9.) } else { 0. };
                let flare = stripe(dx, 37. + 138.*f) * (0.25 + 0.8*noise).max(0.);
                let caustic = (noise + 0.22*wind - 0.69).max(0.);
                let sky = 0.75 - 0.33*f + noise*0.16;
                let spec = c.light*(ring*gain + flare*(0.39 + 0.24*self.lead)) + c.mist*caustic*0.48;
                out.color[y*out.w+x] = base.mix(mirror, sky) + spec;
            }
        }
        let source = V(center, SEA, 0.7);
        out.glow(source, 189., 13., c.light*(0.5 + 0.25*self.kick));
        out.glow(source, 267., 2.8, WHITE*0.9);
    }

    fn paint(&self, out: &mut Film, bins: &[f64; 30]) {
        self.sky(out);
        self.cliffs(out, bins);
        let c = self.camera.center;
        let halo = V(c.0, c.1, 0.73);
        out.glow(halo, 373., 305., self.ink.light * (0.18 + 0.13*self.lead));
        let beam = V(c.0, 467., 0.7);
        out.glow(beam, 21., 230., self.ink.light*0.32);
        out.glow(beam, 3., 232., WHITE*0.77);
        self.ring(out);
        self.crystal(out);
        self.satellites(out);
        self.tide(out);
    }
}

pub(super) fn draw(d: &mut Canvas<'_>, s: &Studio, shot: &Shot, id: usize) {
    let era = match id {
        35 => Era::Pixel,
        36 => Era::Facets,
        37 => Era::Shaded,
        38 => Era::Chrome,
        _ => return,
    };
    let mut scene = Scene::from_score(s, shot, era);
    scene.controls(d, s.deck.voice);
    // Null render contexts discover the controls without spending a frame
    // on rasterization, spectrum evaluation or image transfer.
    if d.c.image_painter().is_none() { return; }
    let mut film = Film::new(era.width(if s.playing { d.scale.min(0.6) } else { d.scale }), era);
    scene.paint(&mut film, &s.mix.spectrum(s.frame, s.time.hop()));
    film.blit(d);
}
