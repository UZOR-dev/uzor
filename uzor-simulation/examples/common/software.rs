//! Software presentation for the two browser hosts. The caller writes
//! camera parameters into a fixed block. Scene data stays in Rust-owned
//! slices. The GLB host uploads its static vertex stream once.
use glam::{Mat3,Vec2,Vec3};
use std::cell::RefCell;
use uzor_simulation::perspective::{Surface,Vertex};

#[derive(Default)]
struct State {
    image: Surface,
    atlas: Vec<u8>,
    glb: Vec<f32>,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static UNIFORMS: RefCell<[f32;40]> = const { RefCell::new([0.;40]) };
}

#[no_mangle]
pub extern "C" fn sw_params() -> *mut f32 {
    UNIFORMS.with(|p| p.borrow_mut().as_mut_ptr())
}
#[no_mangle]
pub extern "C" fn sw_atlas() -> *mut u8 {
    STATE.with(|slot| {
        let mut s=slot.borrow_mut();
        s.atlas.resize(1024*768*4,0);
        s.atlas.as_mut_ptr()
    })
}
#[no_mangle]
pub extern "C" fn sw_storage(count: usize) -> *mut f32 {
    if count==0 || count>8*1024*1024 || count%36!=0 { return std::ptr::null_mut(); }
    STATE.with(|slot| {
        let mut s=slot.borrow_mut();
        s.glb.resize(count,0.);
        s.glb.as_mut_ptr()
    })
}
#[no_mangle]
pub extern "C" fn sw_frame(w:usize,h:usize,mode:u32) -> *const u8 {
    let bg=match mode { 2=>[72,52,121,255], 4=>[53,23,97,255], _=>[38,40,77,255] };
    STATE.with(|slot| {
        let mut s=slot.borrow_mut();
        if s.image.begin(w,h,bg) {s.image.rgba.as_ptr()} else {std::ptr::null()}
    })
}
#[no_mangle]
pub extern "C" fn sw_part(start:usize,count:usize) -> u32 {
    STATE.with(|slot| {
        let State{image,atlas,glb}=&mut *slot.borrow_mut();
        let Some(stream)=glb.get(start..start.saturating_add(count)) else { return 0; };
        if start%36!=0 || count%36!=0 {return 0;}
        draw(image,atlas,stream);
        1
    })
}
#[allow(dead_code)]
pub fn layer(data:&[f32]) {
    STATE.with(|slot| {
        let State{image,atlas,..}=&mut *slot.borrow_mut();
        draw(image,atlas,data);
    });
}

fn draw(image:&mut Surface,atlas:&[u8],data:&[f32]) {
    let u=UNIFORMS.with(|p| *p.borrow());
    let eye=Vec3::from_slice(&u);
    let view=Mat3::from_cols_slice(&u[3..]).transpose();
    let lens=Vec2::from_slice(&u[12..]);
    let tint=Vec3::from_slice(&u[14..]);
    let brightness=u[17].clamp(0.,2.);
    let mode=u[23] as u32;
    let rotation=Mat3::from_cols_slice(&u[24..]);
    let origin=Vec3::from_slice(&u[33..]);
    if mode==3 {image.inset([u[36],u[37],u[38],u[39]]);}
    let basis=if mode>=3 {view*rotation} else {view};
    let translate=view*(origin-eye);
    let far=match mode {1=>46.,2=>80.,4.. =>810.,_=>40.};
    for triangle in data.chunks_exact(36) {
        let material=triangle[11] as i32;
        let note= -100.-triangle[11];
        let pressed=material<=-100 && u[18..22].contains(&note);
        let point=|i:usize| {
            let mut p=Vec3::from_slice(&triangle[i..]);
            if mode==6 {
                p=rotation*p+origin;
                p=Vec3::new(p.x+p.y*0.52,0.023,p.z+p.y*0.38);
                return view*(p-eye);
            }
            if pressed {p.y-=0.015;}
            basis*p+translate
        };
        let p=[point(0),point(12),point(24)];
        if p.iter().all(|v| v.z<0.055) || p.iter().all(|v| v.z>far) ||
           p.iter().all(|v| v.x*lens.x>v.z) || p.iter().all(|v| v.x*lens.x< -v.z) ||
           p.iter().all(|v| v.y*lens.y>v.z) || p.iter().all(|v| v.y*lens.y< -v.z) {continue;}
        let dist=(p[0].z+p[1].z+p[2].z)*(1./3.);
        let mut n=Vec3::from_slice(&triangle[3..]);
        if mode>=3 {n=rotation*n;}
        if (view*n).dot(p[0])>0. {n= -n;}
        let textured=mode<4 && (0..12).contains(&material);
        let mut ink=if textured {Vec3::ONE} else {Vec3::from_slice(&triangle[6..])};
        let glow=material== -2;
        if pressed {ink=Vec3::new(1.,0.76,0.25);}
        else if material<=-100 && note==u[22] {ink+=Vec3::splat(0.22);}
        let light=match mode {
            1=>{
                let base=if textured||glow {ink} else {ink*(Vec3::new(0.84,0.76,0.73)+0.23*n.y+tint*0.17)};
                base.lerp(Vec3::new(0.14,0.11,0.25)+tint*0.08,((dist-5.)/38.).clamp(0.,1.))
            },
            2=>{
                let sun=n.dot(Vec3::new(-0.19,0.84,0.51)).abs();
                let c=if glow{ink*1.17}else{ink*(Vec3::new(0.49,0.43,0.70)+Vec3::new(0.76,0.67,0.55)*sun)};
                c.lerp(Vec3::new(0.32,0.23,0.49),((dist-9.)/60.).clamp(0.,1.))
            },
            3=>if glow||textured {ink}else{ink*(0.62+0.68*n.dot(Vec3::new(-0.41,0.7,0.66)).max(0.))},
            4=>{
                let sun=n.dot(Vec3::new(-0.44,0.84,-0.32)).max(0.);
                let factor=Vec3::new(0.41,0.34,0.66)+Vec3::new(1.34,0.83,0.61)*sun;
                let linear=(ink*factor+Vec3::from_slice(&triangle[9..])).max(Vec3::ZERO)
                    .lerp(Vec3::new(0.46,0.104,0.29),((dist-12.)/130.).clamp(0.,0.89));
                Vec3::new(linear.x.sqrt(),linear.y.sqrt(),linear.z.sqrt())
            },
            5=>if triangle[9]>1.5{Vec3::new(1.,1.,0.68)}else{Vec3::new(0.74,0.28,0.41)},
            6=>Vec3::new(0.07,0.03,0.13),
            _ if textured||glow||pressed=>ink*1.11,
            _ if material== -5=>ink.lerp(Vec3::new(0.39,0.89,0.92),0.51),
            _=>{
                let center=(Vec3::from_slice(triangle)+Vec3::from_slice(&triangle[12..])+Vec3::from_slice(&triangle[24..]))/3.;
                let lamp=|pos:Vec3| (0.32+0.68*n.dot((pos-center).normalize_or_zero()).max(0.))/(0.66+pos.distance_squared(center));
                let warm=lamp(Vec3::new(2.38,2.38,0.42))*2.7+lamp(Vec3::new(-1.72,1.72,-2.92))*2.;
                let cool=lamp(Vec3::new(2.16,2.11,-3.04))*2.3+lamp(Vec3::new(-0.84,1.43,-2.39));
                let c=Vec3::new(0.47,0.42,0.65)+0.12*n.y+Vec3::new(1.,0.54,0.25)*warm+Vec3::new(0.24,0.63,1.)*cool;
                (ink*c*(0.79+0.39*tint)).lerp(Vec3::new(0.19,0.16,0.34),(dist*0.022).clamp(0.,0.32))
            }
        };
        let vert=|i:usize| {
            let uv=if textured {
                let tile=Vec2::new((material%4) as f32,(material/4) as f32);
                tile*256.+Vec2::from_slice(&triangle[i*12+9..]).clamp(Vec2::ZERO,Vec2::ONE)*254.+0.5
            } else {Vec2::ZERO};
            Vertex{position:p[i],uv}
        };
        image.triangle([vert(0),vert(1),vert(2)],lens,light*brightness,
            if textured {atlas} else {&[]},material== -5);
    }
}
