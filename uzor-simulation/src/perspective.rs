//! Bounded perspective rasterizer for hosts without a GPU context.
//! Input positions are in camera space with a positive forward axis.
//! Pixels are RGBA8 and the depth test uses reciprocal distance.
use glam::{Vec2, Vec3};

const NEAR: f32 = 0.055;
const PIXEL_LIMIT: usize = 832 * 480;

#[derive(Clone, Copy, Default)]
pub struct Vertex {
    pub position: Vec3,
    pub uv: Vec2,
}

impl Vertex {
    fn intersection(self, other: Self) -> Self {
        let t = (NEAR - self.position.z) / (other.position.z - self.position.z);
        Self {
            position: self.position.lerp(other.position, t).with_z(NEAR),
            uv: self.uv.lerp(other.uv, t),
        }
    }
}

#[derive(Default)]
pub struct Surface {
    pub rgba: Vec<u8>,
    depth: Vec<f32>,
    width: usize,
    height: usize,
    bounds: [usize; 4],
}

impl Surface {
    pub fn begin(&mut self, w: usize, h: usize, color: [u8; 4]) -> bool {
        if w == 0 || h == 0 || w > 1024 || h > 1024 || w * h > PIXEL_LIMIT {
            return false;
        }
        let count = w * h;
        self.width = w;
        self.height = h;
        self.bounds = [0, 0, w, h];
        self.rgba.resize(count * 4, 0);
        self.depth.resize(count, 0.);
        self.depth.fill(0.);
        for p in self.rgba.chunks_exact_mut(4) {
            p.copy_from_slice(&color);
        }
        true
    }

    /// Keep the scene behind an independent close-up pass.
    pub fn inset(&mut self, rect: [f32; 4]) {
        let [x, y, w, h] = rect;
        let px = |f: f32| (f.clamp(0., 1.) * self.width as f32).round() as usize;
        let py = |f: f32| (f.clamp(0., 1.) * self.height as f32).round() as usize;
        self.bounds = [px(x), py(y), px(x + w), py(y + h)];
        self.depth.fill(0.);
    }

    pub fn triangle(&mut self, v: [Vertex; 3], lens: Vec2, shade: Vec3,
                    texture: &[u8], stipple: bool) {
        let [a,b,c] = v.map(|p| p.position);
        if a.z.max(b.z).max(c.z) < NEAR { return; }
        let rgb = (shade.clamp(Vec3::ZERO, Vec3::ONE) * 255.).to_array().map(|x| x as u8);
        if a.z.min(b.z).min(c.z) >= NEAR {
            self.fill(v, lens, rgb, texture, stipple);
        } else {
            // Clipping against one plane produces at most four vertices.
            let mut out = [Vertex::default(); 4];
            let mut count = 0;
            let mut prev = v[2];
            for cur in v {
                if (prev.position.z >= NEAR) != (cur.position.z >= NEAR) {
                    out[count] = prev.intersection(cur);
                    count += 1;
                }
                if cur.position.z >= NEAR {
                    out[count] = cur;
                    count += 1;
                }
                prev = cur;
            }
            for i in 2..count {
                self.fill([out[0], out[i-1], out[i]], lens, rgb, texture, stipple);
            }
        }
    }

    fn fill(&mut self, v: [Vertex; 3], lens: Vec2, rgb: [u8; 3],
            texture: &[u8], stipple: bool) {
        let [left, top, right, bottom] = self.bounds;
        if right <= left || bottom <= top { return; }
        let half = Vec2::new((right-left) as f32, (bottom-top) as f32)*0.5;
        let mid = half + Vec2::new(left as f32, top as f32);
        let scale = half * Vec2::new(lens.x, -lens.y);
        let [a,b,c] = v.map(|p| mid + scale * p.position.truncate() / p.position.z);
        let min = a.min(b).min(c).floor();
        let max = a.max(b).max(c).ceil();
        let x0 = left.max(min.x as usize);
        let y0 = top.max(min.y as usize);
        let x1 = right.min(max.x as usize);
        let y1 = bottom.min(max.y as usize);
        if x1 <= x0 || y1 <= y0 { return; }
        let e = b-a;
        let f = c-a;
        let det = e.perp_dot(f);
        if !det.is_finite() || det.abs() < 0.01 { return; }
        let inv = 1. / det;
        let dx = Vec2::new(f.y, -e.y) * inv;
        let dy = Vec2::new(-f.x, e.x) * inv;
        let first = dx * (x0 as f32 + 0.5 - a.x) + dy * (y0 as f32 + 0.5 - a.y);
        let [za,zb,zc] = v.map(|p| p.position.z.recip());
        let iz = Vec2::new(zb-za, zc-za);
        let [ta,tb,tc] = v.map(|p| p.uv / p.position.z);
        for y in y0..y1 {
            let mut bc = first + dy * (y-y0) as f32;
            for x in x0..x1 {
                let w = bc;
                bc += dx;
                if w.x < -0.00001 || w.y < -0.00001 || w.x+w.y > 1.00001 { continue; }
                if stipple && (x+y)&1 != 0 { continue; }
                let index = y*self.width+x;
                let z = za + w.dot(iz);
                if z <= self.depth[index] { continue; }
                self.depth[index] = z;
                let pixel = &mut self.rgba[index*4..index*4+3];
                if texture.len() == 1024*768*4 {
                    let uv = (ta+(tb-ta)*w.x+(tc-ta)*w.y)/z;
                    let k = 4*((uv.y as usize).min(767)*1024+(uv.x as usize).min(1023));
                    for i in 0..3 {
                        pixel[i] = ((texture[k+i] as u16*rgb[i] as u16+127)/255) as u8;
                    }
                } else {
                    pixel.copy_from_slice(&rgb);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clips_near_and_keeps_front_fragments() {
        let mut s = Surface::default();
        assert!(!s.begin(usize::MAX, 2, [0; 4]));
        assert!(s.begin(832, 480, [0; 4]));
        assert!(!s.begin(832, 481, [0; 4]));
        assert!(s.begin(16, 16, [0,0,0,255]));
        let v = |x,y,z| Vertex { position: Vec3::new(x,y,z), uv: Vec2::ZERO };
        s.triangle([v(-1.,-1.,1.), v(1.,-1.,1.), v(0.,1.,-0.1)], Vec2::ONE, Vec3::X, &[], false);
        s.triangle([v(-3.,-3.,3.), v(3.,-3.,3.), v(0.,3.,3.)], Vec2::ONE, Vec3::Y, &[], false);
        let center = 4*(8*16+8);
        assert_eq!(&s.rgba[center..center+4], &[255,0,0,255]);
        assert_eq!(s.depth.len(), 256);
    }
}
