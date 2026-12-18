//! Deterministic straight RGBA8 images, independent of OS and GPU state.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Image {
    pub fn from_fn(w: usize, h: usize, mut f: impl FnMut(usize, usize) -> [u8;4]) -> Self {
        let mut pixels = Vec::with_capacity(w*h*4);
        for y in 0..h {
            for x in 0..w { pixels.extend_from_slice(&f(x,y)); }
        }
        Self { width: w, height: h, pixels }
    }

    pub fn sample(&self, u: f32, v: f32) -> [u8;4] {
        let x = ((u * self.width as f32) as usize).min(self.width-1);
        let y = ((v * self.height as f32) as usize).min(self.height-1);
        let k = 4*(x+y*self.width);
        self.pixels[k..k+4].try_into().unwrap()
    }
}

pub fn noise(seed: u32, x: i32, y: i32) -> f32 {
    let mut h = seed ^ (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b);
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

/// Smooth tileable value noise. Input coordinates are texture fractions.
pub fn tile(seed: u32, u: f32, v: f32, period: i32) -> f32 {
    let (a,b) = (u*period as f32,v*period as f32);
    let (x,y) = (a.floor() as i32,b.floor() as i32);
    let smooth = |f: f32| f*f*(3.-2.*f);
    let (s,t) = (smooth(a-a.floor()),smooth(b-b.floor()));
    let at = |i: i32, j: i32| noise(seed, i.rem_euclid(period), j.rem_euclid(period));
    let row = |j| at(x,j)*(1.-s)+at(x+1,j)*s;
    row(y)*(1.-t)+row(y+1)*t
}

pub fn mix(a: [u8;3], b: [u8;3], t: f32) -> [u8;4] {
    let mut rgba = [255;4];
    for i in 0..3 {
        rgba[i] = (a[i] as f32 + (b[i] as f32-a[i] as f32)*t.clamp(0.,1.)) as u8;
    }
    rgba
}

/// One atlas for the tube and foliage UV ranges. Colours are supplied by the author.
pub fn atlas(seed: u32, bark: [[u8;3];2], leaves: [[u8;3];2]) -> Image {
    Image::from_fn(256,256,|x,y| {
        let (u,v) = (x as f32/256.,y as f32/256.);
        let grain = noise(seed,x as i32,y as i32);
        if x < 64 {
            let streak = tile(seed,u*4. + 0.06*(v*14.).sin(),v*0.18,19);
            mix(bark[0],bark[1],streak*0.86+grain*0.14)
        } else {
            let patch = tile(seed,u,v,10);
            let fleck = tile(seed^843,u+v*0.38,v*1.6,42);
            mix(leaves[0],leaves[1],0.46*patch+0.28*fleck+0.1*grain+if fleck>0.63 {0.25} else {0.})
        }
    })
}
