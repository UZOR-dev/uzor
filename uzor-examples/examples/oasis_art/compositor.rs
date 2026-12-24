//! Small-view CPU compositor. Use full coordinate space for every band so
//! curves, sampling and clip coverage agree exactly at the boundaries.
//! Workers have reusable CPU buffers. Scene image leases are shared.
use uzor_urx_core::{Affine, DrawCommand, Rect, Scene};
use uzor_urx_cpu::{CpuBackend, Pixmap};

const BACKGROUND:[u8;4]=[13,20,27,255];

struct Band {
    y:u32,
    end:u32,
    buffer:Pixmap,
    scene:Scene,
}

pub struct Compositor {
    bands:Vec<Band>,
}
impl Compositor {
    pub fn new(w:u32,h:u32,count:u32)->Self {
        assert!((1..=4).contains(&count));
        if count==1 {return Self{bands:Vec::new()}}
        let bands=(0..count).map(|i|{
            let y=h*i/count;
            let end=h*(i+1)/count;
            Band{y,end,buffer:Pixmap::try_new(w,h).unwrap(),scene:Scene::new()}
        }).collect();
        Self{bands}
    }
    pub fn render(&mut self,source:&Scene,target:&mut Pixmap){
        if self.bands.is_empty() {
            target.fill(BACKGROUND);
            CpuBackend::new().render(source,target).unwrap();
            return;
        }
        let w=target.width();
        let stride=w as usize*4;
        std::thread::scope(|scope|{
            let mut rows=target.pixels_mut();
            for band in &mut self.bands {
                let (slice,rest)=rows.split_at_mut(stride*(band.end-band.y) as usize);
                rows=rest;
                scope.spawn(move||{
                    let start=stride*band.y as usize;
                    let range=start..start+slice.len();
                    for px in band.buffer.pixels_mut()[range.clone()].chunks_exact_mut(4) {
                        px.copy_from_slice(&BACKGROUND);
                    }
                    // Scope boundaries keep the original leases alive throughout
                    // each render. Only command records are copied into the band.
                    let commands=&mut band.scene.commands;
                    commands.clear();
                    // Allow antialias coverage on both sides of the strip.
                    // Copy only the interior rows to avoid double blending.
                    commands.push(DrawCommand::PushClipRect{
                        rect:Rect::new(0.,band.y.saturating_sub(2) as f64,
                            w as f64,(band.end+2).min(band.buffer.height()) as f64),
                        transform:Affine::IDENTITY,
                    });
                    commands.extend_from_slice(&source.commands);
                    commands.push(DrawCommand::PopClip);
                    CpuBackend::new().render(&band.scene,&mut band.buffer).unwrap();
                    slice.copy_from_slice(&band.buffer.pixels()[range]);
                    band.scene.commands.clear();
                });
            }
        });
    }
}
