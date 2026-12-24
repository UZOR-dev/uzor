//! A CPU depth pass for reusable sprites and a world-space ground receiver.
//! Coverage is the union of projected triangles, never the number of layers.
use crate::{contact::P, mesh::Mesh, texture::Image};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Light {
    /// Ground displacement per metre of elevation. Rays travel down.
    pub slope: P,
    pub opacity: f64,
    pub softness: f64,
}

impl Light {
    pub fn validate(self) -> Result<(), &'static str> {
        if self.slope.len() <= 6. && (0.0..=1.).contains(&self.opacity)
            && (0.0..=0.6).contains(&self.softness) { Ok(()) } else { Err("invalid sunlight") }
    }

    pub fn ground(self, root: P, v: Vec3) -> P {
        root + P(v.x as f64, v.z as f64) + self.slope * v.y as f64
    }
}

/// Rasterize an orthographic material pass into a transparent sprite, using
/// per-vertex lighting and depth. Larger Z is nearer the viewer.
pub struct Layer {
    pub image: Image,
    depth: Vec<f32>,
}

impl Layer {
    pub fn new(width: usize, height: usize) -> Self {
        Self { image:Image::from_fn(width,height,|_,_|[0;4]), depth:vec![f32::NEG_INFINITY;width*height] }
    }

    pub fn triangle(&mut self, p:[Vec3;3], colors:[Vec3;3]) {
        cover(p.map(|v|v.truncate()),self.image.width,self.image.height,|i,[a,b,c]| {
            let z=a*p[0].z+b*p[1].z+c*p[2].z;
            if z<=self.depth[i] {return;}
            self.depth[i]=z;
            let col=colors[0]*a+colors[1]*b+colors[2]*c;
            self.image.pixels[4*i..4*i+4].copy_from_slice(&[col.x as u8,col.y as u8,col.z as u8,255]);
        });
    }
}

fn cover([a,b,c]: [Vec2;3], width: usize, height: usize, mut f: impl FnMut(usize, [f32;3])) {
    let low = a.min(b).min(c);
    let high = a.max(b).max(c);
    let (d,e) = (b-a,c-a);
    let area = d.perp_dot(e);
    if area.abs() < 1e-6 { return; }
    let inv = 1. / area;
    for y in low.y as usize..(high.y.ceil() as usize).min(height) {
        for x in low.x as usize..(high.x.ceil() as usize).min(width) {
            let p = Vec2::new(x as f32 + 0.5,y as f32 + 0.5)-a;
            let (s,t) = (p.perp_dot(e)*inv,d.perp_dot(p)*inv);
            if s >= -1e-5 && t >= -1e-5 && s+t <= 1.00001 {
                f(x+y*width, [1.-s-t,s,t]);
            }
        }
    }
}

/// Orthographic RGBA sprite with a depth buffer, directional shading and atlas UVs.
/// The pivot is (0,0,0) at the bottom centre of the frame.
pub fn sprite(mesh: &Mesh, atlas: &Image, yaw: f32, span: f32, size: usize) -> Image {
    let mut image = Image::from_fn(size,size,|_,_| [0;4]);
    let mut depth = vec![f32::NEG_INFINITY; size*size];
    let (s,c) = yaw.sin_cos();
    let turn = |v: Vec3| Vec3::new(v.x*c+v.z*s, v.y, -v.x*s+v.z*c);
    let light = Vec3::new(-0.45,0.82,0.46).normalize();
    for vs in mesh.triangles() {
        let p = vs.map(|v| turn(v.position) / span);
        let screen = p.map(|q| Vec2::new(0.5+q.x,1.-q.y) * size as f32);
        let shade = 0.60 + turn(vs[0].normal).dot(light).max(0.) * 0.68;
        cover(screen,size,size,|k,w| {
            let interp = |z: [f32;3]| w[0]*z[0]+w[1]*z[1]+w[2]*z[2];
            let z = interp(p.map(|v| v.z));
            if z <= depth[k] { return; }
            depth[k] = z;
            let u = interp(vs.map(|v| v.uv[0]));
            let v = interp(vs.map(|v| v.uv[1]));
            let mut pixel = atlas.sample(u,v);
            let brightness = shade * (0.86 + interp(p.map(|v| v.y))*0.26);
            for channel in &mut pixel[..3] { *channel = (*channel as f32*brightness) as u8; }
            image.pixels[k*4..k*4+4].copy_from_slice(&pixel);
        });
    }
    image
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub extent: P,
    pub width: usize,
    pub height: usize,
    pub alpha: Vec<u8>,
}

impl Shadow {
    pub fn bake(mesh: &Mesh, root: P, light: Light, extent: P, density: usize) -> Result<Self, &'static str> {
        light.validate()?;
        let P(x,z) = extent;
        if !(1..=128).contains(&density) || !(0.1..=128.).contains(&x) || !(0.1..=128.).contains(&z)
            || !root.0.is_finite() || !root.1.is_finite() { return Err("invalid receiver"); }
        let scale = density as f64;
        let (w,h) = ((2.*x*scale).ceil() as usize,(2.*z*scale).ceil() as usize);
        if w*h > 4_194_304 { return Err("receiver too large"); }
        let r = (light.softness*scale*0.5).round() as usize;
        let pad = r*2;
        let (pw,ph) = (w+2*pad,h+2*pad);
        let mut map = vec![0u8;pw*ph];
        let value = (light.opacity*255.).round() as u8;
        for face in mesh.triangles() {
            let uv = face.map(|v| {
                let P(s,t) = light.ground(root,v.position);
                Vec2::new(((s/x+1.)*0.5*w as f64) as f32,((t/z+1.)*0.5*h as f64) as f32)
                    + Vec2::splat(pad as f32)
            });
            cover(uv,pw,ph,|i,_| map[i] = value);
        }
        if r > 0 {
            let mut temp = vec![0;pw*ph];
            for _ in 0..2 {
                blur(&map,&mut temp,pw,ph,r);
                blur(&temp,&mut map,ph,pw,r);
            }
        }
        let mut alpha = Vec::with_capacity(w*h);
        for y in pad..pad+h {
            let k = y*pw+pad;
            alpha.extend_from_slice(&map[k..k+w]);
        }
        Ok(Self { extent, width:w, height:h, alpha })
    }

    pub fn sample(&self, p: P) -> u8 {
        if p.0.abs()>self.extent.0 || p.1.abs()>self.extent.1 { return 0; }
        let at = |s: f64, a: f64, n: usize| (((s/a+1.)*0.5*n as f64) as usize).min(n-1);
        self.alpha[at(p.0,self.extent.0,self.width)+at(p.1,self.extent.1,self.height)*self.width]
    }

    pub fn coverage(&self) -> f64 {
        self.alpha.iter().map(|&v| v as u64).sum::<u64>() as f64 / (255. * self.alpha.len() as f64)
    }
}

// Transpose while filtering rows so both passes have the same addressing.
fn blur(src: &[u8], dst: &mut [u8], width: usize, height: usize, r: usize) {
    for y in 0..height {
        let row = &src[y*width..(y+1)*width];
        let mut sum: usize = row[..r.min(width)].iter().map(|&v|v as usize).sum();
        for x in 0..width {
            if x+r < width { sum += row[x+r] as usize; }
            if x > r { sum -= row[x-r-1] as usize; }
            dst[x*height+y] = (sum/(2*r+1)) as u8;
        }
    }
}
