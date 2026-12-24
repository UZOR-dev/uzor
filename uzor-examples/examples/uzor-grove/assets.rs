use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::OnceLock;
use uzor_simulation::{
    contact::P, game::Course, mesh::{Mesh, Tree}, raster::{Light, Shadow, sprite},
    texture::{self, Image, mix, noise, tile},
};
use crate::ground::View;

type Palette = [[u8;3];2];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Level {
    pub version: u32,
    pub course: Course,
    pub tree: Tree,
    pub light: Light,
    pub bark: Palette,
    pub leaves: Palette,
    pub grass: Palette,
    pub path: Palette,
}

impl Level {
    pub fn example() -> Self { serde_json::from_str(include_str!("grove.json")).unwrap() }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.version != 1 || self.course.half_extent != P(7.,4.) {
            return Err("unsupported level version or field size");
        }
        self.course.validate()?;
        self.light.validate()?;
        if !(10.9..=14.).contains(&self.tree.root.0) || self.tree.root.1.abs() > 5. {
            return Err("tree must be beyond the right edge");
        }
        Ok(())
    }

    pub fn aim(&mut self, to: P) {
        let n = self.tree.crown.len() as f64;
        let center = self.tree.crown.iter().fold(P(0.,0.), |s, &p| s+p) * (1./n);
        let y = (center.1*self.tree.height/6.).max(0.5);
        let slope = (to-self.tree.root-P(center.0,0.)) * (1./y);
        self.light.slope = slope * (5.999999/slope.len().max(5.999999));
    }
}

pub struct Assets {
    pub mesh: Mesh,
    pub atlas: Image,
    pub front: Image,
    pub angled: Image,
    pub sketch: Image,
    pub terrain: Image,
    pub shadow: Shadow,
    pub views: [Image;2],
}

impl Assets {
    pub fn build(level: &Level) -> Result<Self, &'static str> {
        level.validate()?;
        let tree = &level.tree;
        let mesh = tree.build()?;
        let (lo,hi) = mesh.bounds();
        if lo.x as f64 + tree.root.0 <= 7. { return Err("geometry crosses field edge"); }
        let atlas = texture::atlas(tree.seed, level.bark, level.leaves);
        let span = hi.y.max(6.).max(hi.x.abs().max(lo.x.abs())*2.)*1.04;
        let front = sprite(&mesh, &atlas, 0., span, 320);
        let angled = sprite(&mesh, &atlas, 0.96, span, 320);
        // The editing grid stays in authored XY units even after scaling the asset.
        let mut paper = mesh.clone();
        for v in &mut paper.vertices { v.position.y *= 6. / tree.height as f32; }
        let sketch = sprite(&paper, &atlas, 0., 6., 320);
        let terrain = terrain(level);
        let (shadow,views) = light(level, &mesh, &terrain)?;
        Ok(Self { mesh, atlas, front, angled, sketch, terrain, shadow, views })
    }

    pub fn relight(&mut self, level: &Level) -> Result<(), &'static str> {
        level.validate()?;
        let (shadow,views) = light(level, &self.mesh, &self.terrain)?;
        self.shadow = shadow;
        self.views = views;
        Ok(())
    }

    pub fn stats(&self) -> Value {
        let (lo,hi) = self.mesh.bounds();
        json!({"vertices":self.mesh.vertices.len(), "triangles":self.mesh.indices.len()/3,
            "bounds_local":[lo.to_array(),hi.to_array()], "atlas":[self.atlas.width,self.atlas.height],
            "receiver":[self.shadow.width,self.shadow.height], "coverage":self.shadow.coverage()})
    }
}

const DENSITY: usize = 40;
const W: usize = 14*DENSITY;
const H: usize = 8*DENSITY;

fn terrain(level: &Level) -> Image {
    Image::from_fn(W,H,|x,y| {
        let (i,j) = (x as i32,y as i32);
        let (u,v) = (x as f32/W as f32,y as f32/H as f32);
        let grain = noise(535,i,j);
        let patch = tile(197,u,v,8);
        let soil = tile(39,u,v,24);
        let trail = 0.50 - (u*6.28).sin()*0.187 + (patch-0.5)*0.07;
        let edge = (v-trail).abs() - 0.127 + (soil-0.5)*0.055 + (grain-0.5)*0.018;
        if edge < 0. {
            let pebble = if noise(347,i/3,j/2)>0.965 {0.29} else {0.};
            mix(level.path[0],level.path[1],0.3*soil+0.29*grain+0.33*patch+0.18-pebble)
        } else {
            let tuft = if noise(801,(i+j/2)/3,j/6)>0.89 {0.21} else {0.};
            mix(level.grass[0],level.grass[1],0.33*soil+0.21*grain+0.5*patch+tuft)
        }
    })
}

// Invert each calibrated camera once. Every subsequent light edit samples the
// same ground texel in the two views, including near the perspective horizon.
fn map(v: View) -> &'static [usize] {
    static TOP: OnceLock<Vec<usize>> = OnceLock::new();
    static SIDE: OnceLock<Vec<usize>> = OnceLock::new();
    let cache = if v == View::Top { &TOP } else { &SIDE };
    cache.get_or_init(|| (0..600*400).map(|i| {
        let p = P((i%600) as f64 + 0.5,(i/600) as f64 + 0.5);
        v.ground(p).map_or(usize::MAX, |P(x,z)| {
            let s = ((x+7.)*DENSITY as f64) as usize;
            let t = ((z+4.)*DENSITY as f64) as usize;
            s.min(W-1)+t.min(H-1)*W
        })
    }).collect())
}

pub fn light(level: &Level, mesh: &Mesh, terrain: &Image) -> Result<(Shadow,[Image;2]), &'static str> {
    for v in &mesh.vertices {
        let p = level.tree.root + P(v.position.x as f64, v.position.z as f64);
        if [View::Top, View::Perspective].iter().any(|camera| {
            camera.project(p, v.position.y as f64).0 < 600.
        }) { return Err("tree inside camera"); }
    }
    let mask = Shadow::bake(mesh,level.tree.root,level.light,level.course.half_extent,DENSITY)?;
    let mut surface = terrain.clone();
    for (px,&shade) in surface.pixels.chunks_exact_mut(4).zip(&mask.alpha) {
        let t = shade as f32/255.;
        for c in 0..3 {
            let ambient = [16.,31.,53.][c];
            px[c] = (px[c] as f32*(1.-t)+t*ambient) as u8;
        }
    }
    let views = [View::Top,View::Perspective].map(|v| {
        let addresses = map(v);
        Image::from_fn(600,400,|x,y| {
            let i = addresses[x+y*600];
            if i == usize::MAX { [0;4] } else { surface.pixels[4*i..4*i+4].try_into().unwrap() }
        })
    });
    Ok((mask,views))
}
