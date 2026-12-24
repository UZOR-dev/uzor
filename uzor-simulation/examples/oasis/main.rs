//! Offline WebGL / CPU client. Rust owns geometry, timing, contacts, camera
//! and palettes. Static and skinned vertex buffers are separate.
use std::cell::RefCell;
use glam::{Vec3 as V,Vec2,Mat4,Quat};
use uzor_simulation::{caravan::{self,Mat,Landscape,Caravan,Ride,PAINT,TRAIL,ground},mesh::Mesh,
    perspective::{Surface,Vertex}};

const SIZE:usize=64;
struct App {
    world:Landscape,actor:Caravan,mesh:Mesh,ride:Ride,stream:[Vec<[f32;9]>;3],
    indices:Vec<u32>,texture:Vec<u8>,palette:[u8;128],params:[f32;SIZE],
    cpu:Surface,view:Mat4,style:usize,lens:Vec2,
    paper:Vec<u8>,paper_detail:u32,orbit:f32,
}
fn pack(out:&mut Vec<[f32;9]>,mesh:&Mesh,paint:&[Mat]){
    out.clear();
    out.extend(mesh.vertices.iter().zip(paint).map(|(p,&c)|{
        let [x,y,z]=p.position.to_array();let [i,j,k]=p.normal.to_array();
        let uv=if c==Mat::Sand||c==Mat::Lake||c==Mat::Wave{[x*0.215,z*0.215]}else{p.uv};
        [x,y,z,i,j,k,c as u8 as f32,uv[0],uv[1]]
    }));
}
impl App {
    fn new()->Self{
        let world=Landscape::new();
        let actor=Caravan::new();
        let mesh=actor.geo.mesh.clone();
        let mut stream=std::array::from_fn(|_|Vec::new());
        pack(&mut stream[0],&world.mesh,&world.material);
        Self{world,actor,mesh,stream,indices:Vec::new(),texture:Vec::new(),palette:[0;128],params:[0.;SIZE],
            cpu:Surface::default(),view:Mat4::IDENTITY,lens:Vec2::ONE,ride:Ride::default(),style:0,
            paper:Vec::new(),paper_detail:u32::MAX,orbit:0.}
    }
    fn indices(&self,which:usize)->&[u32]{
        match which {0=>&self.world.mesh.indices,1=>&self.mesh.indices,_=>&self.indices}
    }
    fn step(&mut self,mask:u32,dt:f32,mode:u32,yaw:f32,pitch:f32,distance:f32,aspect:f32){
        self.ride.advance(&self.world,mask,dt);
        let r=&self.ride;
        let pose=r.pose();
        self.actor.skin(&pose,&mut self.mesh);
        let turn=Quat::from_rotation_y(r.heading);
        let origin=r.origin();
        for p in &mut self.mesh.vertices{
            p.position=origin+turn*p.position;p.normal=turn*p.normal;
        }
        pack(&mut self.stream[1],&self.mesh,&self.actor.geo.material);
        self.indices.clear();self.stream[2].clear();
        for (i,p) in TRAIL.iter().enumerate(){
            if mask&32!=0||r.found&(1<<i)!=0{continue}
            let t=r.elapsed*1.83+i as f32;
            let center=V::new(p[0],ground(Vec2::from_array(*p))+0.95+0.12*t.sin(),p[1]);
            for k in 0..6{
                let base=self.stream[2].len() as u32;
                let axis=|k:f32|Quat::from_rotation_y(t+k*std::f32::consts::TAU/6.)*V::X;
                let d=axis(k as f32+0.5);
                for q in [V::Y*0.36,axis(k as f32)*0.156,-V::Y*0.36,axis(k as f32+1.)*0.156]{
                    let [x,y,z]=(center+q).to_array();
                    self.stream[2].push([x,y,z,d.x,q.y,d.z,Mat::Rune as u8 as f32,0.,0.])
                }
                self.indices.extend([base,base+1,base+2,base+2,base+3,base]);
            }
        }
        let spin=Quat::from_rotation_y(r.heading+yaw);
        let (mut eye,aim,fov)=match mode{
            2=>{
                let eye=origin+turn*V::new(0.55,pose.joints[pose.hood].pos.y+0.24,0.02);
                (eye,eye+spin*V::new(1.,pitch-0.18,0.),1.16)
            },
            1=>{
                let focus=origin+V::Y*1.52;
                (focus+spin*V::new(-distance,pitch*distance+1.2,0.),focus+turn*V::X*0.8,0.79)
            },
            _=>{
                let focus=origin+turn*if mode==3&&aspect>1.18{V::new(1.46,1.53,-0.10)}
                    else if mode==3{V::new(0.27,0.88,0.)}else{V::new(0.37,1.51,0.)};
                let d=distance*(1.12/aspect).max(1.);
                (focus+spin*V::new(0.,(pitch*d).max(0.21-focus.y),d),focus,0.59)
            }
        };
        if mode<2{
            let d=eye-origin;
            let previous=if self.params[59]==mode as f32{self.orbit}else{0.};
            let best=r.camera_offset(&self.world,Vec2::new(d.x,d.z),previous,if mode==0{1.24}else{0.62});
            self.orbit=if self.params[59]!=mode as f32 || dt<=0.{best}
                else{previous+(best-previous).clamp(-dt*3.1,dt*3.1)};
            eye=origin+Quat::from_rotation_y(self.orbit)*d;
        }else{self.orbit=0.}
        let forward=(aim-eye).normalize();
        let right=forward.cross(V::Y).normalize();
        let up=right.cross(forward);
        self.lens=Vec2::new(1./aspect,1.)/(fov*0.5_f32).tan();
        self.view=Mat4::look_at_rh(eye,aim,V::Y);
        let vp=Mat4::perspective_rh_gl(fov,aspect,0.047,130.)*self.view;
        let light=V::new(0.83,0.92,0.37).normalize();
        let shadow=Mat4::orthographic_rh_gl(-10.,10.,-10.,10.,0.1,64.)*
            Mat4::look_at_rh(origin+light*31.,origin,V::Y);
        self.params[..16].copy_from_slice(&vp.to_cols_array());
        self.params[16..32].copy_from_slice(&shadow.to_cols_array());
        let lamp=origin+turn*(pose.joints[pose.lamp].pos-V::Y*0.21);
        for (i,value) in [eye,forward,right/self.lens.x,up/self.lens.y,light,origin,lamp].iter().enumerate(){
            self.params[32+3*i..35+3*i].copy_from_slice(&value.to_array());
        }
        self.params[53..60].copy_from_slice(&[r.elapsed,r.speed,r.found as f32,r.contacts as f32,r.heading,r.stride,mode as f32]);
        let bowl=origin+turn*pose.joints[pose.pipe].pos;
        self.params[60..63].copy_from_slice(&bowl.to_array());
    }
    // Surface takes a 1024 x 768 atlas. Reserve a column for the actor;
    // the rest repeats the sand tile. Allocate it only on a software host.
    fn paper(&mut self,quality:u32){
        if quality==0||quality==self.paper_detail{return}
        self.paper_detail=quality;
        let (size,texture)=caravan::textile(quality-1);
        self.paper.resize(1024*768*4,255);
        for (i,p) in self.paper.chunks_exact_mut(4).enumerate(){
            let (x,y)=(i%1024,i/1024);
            let channel=if x>=256{0}else{1+y/256};
            let a=texture[((y%size)*size+x%size)*4+channel] as u16;
            p[..3].fill(138+(117*a/255) as u8);
        }
    }
    fn software(&mut self,w:usize,h:usize,detail:u32)->*const u8{
        if !self.cpu.begin(w,h,[0,0,0,255]){return std::ptr::null()}
        self.paper(detail);
        let fog=rgb([0xffcc88,0xff9860,0x966499,0xffbb78][self.style]);
        let sky=rgb([0x4997bc,0xc84849,0x181536,0x27758a][self.style]);
        let ray=V::from_slice(&self.params[35..38]);
        let sun=V::new(0.098,0.166,-1.).normalize();
        let (axis,up)=(V::from_slice(&self.params[38..41]),V::from_slice(&self.params[41..44]));
        let dx=sun.dot(ray);
        let cx=(1.+sun.dot(axis)/(dx*axis.length_squared()))*w as f32*0.5;
        let cy=(1.-sun.dot(up)/(dx*up.length_squared()))*h as f32*0.5;
        let radius=h as f32*self.lens.y*if self.style==2{0.023}else{0.032};
        for (y,row) in self.cpu.rgba.chunks_exact_mut(w*4).enumerate(){
            let col=fog.lerp(sky,((ray.y+(1.-2.*y as f32/h as f32)/self.lens.y)*2.65).clamp(0.,1.));
            let pixel=[col.x as u8,col.y as u8,col.z as u8,255];
            for px in row.chunks_exact_mut(4){px.copy_from_slice(&pixel)}
            if dx>0. && (cy-y as f32).abs()<radius{
                let half=(radius*radius-(cy-y as f32).powi(2)).sqrt();
                let start=((cx-half) as usize).min(w);
                let end=((cx+half) as usize).min(w);
                for px in row[start*4..end*4].chunks_exact_mut(4){
                    px.copy_from_slice(if self.style==2{&[179,252,255,255]}else{&[255,245,173,255]})
                }
            }
        }
        let light=V::from_slice(&self.params[44..47]);
        for i in 0..3{
            let ids=match i{0=>&self.world.mesh.indices,1=>&self.mesh.indices,_=>&self.indices};
            let verts=&self.stream[i];
            for tri in ids.chunks_exact(3){
                let [a,b,c]=[tri[0],tri[1],tri[2]].map(|j|verts[j as usize]);
                let mat=PAINT[a[6] as usize];
                let row=match mat{
                    Mat::Sand=>3,
                    Mat::Fur|Mat::Down|Mat::Mane=>0,
                    Mat::Robe|Mat::Scarf|Mat::Hood|Mat::Pants=>1,
                    Mat::Carpet=>2,_=>4,
                };
                let v=[a,b,c].map(|p|{
                    let uv=if row==3{Vec2::new(256.+(p[0]+40.)*9.58,(p[2]+45.)*9.58)}
                        else {Vec2::new(255.*p[7],255.*p[8]+(row*256) as f32)};
                    Vertex{position:self.view.transform_point3(V::from_slice(&p))*V::new(1.,1.,-1.),uv}
                });
                let z=v[0].position.z;
                let n=V::from_slice(&a[3..]);
                let tint=(0.68+0.39*n.dot(light)+mat.glow()*0.32).max(0.45);
                let mut color=rgb(mat.rgb(self.style))*tint;
                if self.style==3 && mat.glow()==0. {
                    let tone=if tint<0.63 {V::new(0.46,0.29,0.51)}
                        else if tint<0.84 {V::new(0.81,0.60,0.62)}
                        else { V::new(1.09,0.99,0.88) };
                    color=rgb(mat.rgb(self.style))*tone+V::new(9.,6.,20.);
                }
                if mat==Mat::Sand {
                    let p=V::from_slice(&a)-V::from_slice(&self.params[47..]);
                    color*=1.-0.4*(-p.x*p.x*0.5-p.z*p.z*1.8).exp();
                }
                color=color.lerp(fog,((z-8.)*0.017).clamp(0.,0.92));
                let textured=detail>0&&row<4;
                let map=if textured{self.paper.as_slice()}else{&[]};
                self.cpu.triangle(v,self.lens,color/if textured{226.}else{255.},map,false)
            }
        }
        self.cpu.rgba.as_ptr()
    }
}
fn rgb(u:u32)->V{V::from_array([16,8,0].map(|n|((u>>n)&255) as f32))}
thread_local! { static STATE:RefCell<App>=RefCell::new(App::new()); }
#[no_mangle]
pub extern "C" fn step(mask:u32,dt:f32,mode:u32,yaw:f32,pitch:f32,d:f32,aspect:f32)->*const f32{
    STATE.with_borrow_mut(|app|{app.step(mask,dt,mode,yaw,pitch,d,aspect);app.params.as_ptr()})
}
#[no_mangle]
pub extern "C" fn home(){STATE.with_borrow_mut(|a|a.ride=Ride::default())}
#[no_mangle]
pub extern "C" fn vertices(i:usize)->*const [f32;9]{STATE.with_borrow(|a|a.stream[i].as_ptr())}
#[no_mangle]
pub extern "C" fn vertex_count(i:usize)->usize{STATE.with_borrow(|a|a.stream[i].len())}
#[no_mangle]
pub extern "C" fn indices(i:usize)->*const u32{STATE.with_borrow(|a|a.indices(i).as_ptr())}
#[no_mangle]
pub extern "C" fn index_count(i:usize)->usize{STATE.with_borrow(|a|a.indices(i).len())}
#[no_mangle]
pub extern "C" fn palette(style:usize)->*const u8{
    STATE.with_borrow_mut(|a|{
        a.style=style.min(3);
        for (out,&m) in a.palette.chunks_exact_mut(4).zip(PAINT){
            let c=m.rgb(a.style);out.copy_from_slice(&[(c>>16) as u8,(c>>8) as u8,c as u8,255])
        }
        a.palette.as_ptr()
    })
}
#[no_mangle]
pub extern "C" fn texture(level:u32)->*const u8{
    STATE.with_borrow_mut(|a|{a.texture=caravan::textile(level).1;a.texture.as_ptr()})
}
#[no_mangle]
pub extern "C" fn sw_frame(w:usize,h:usize,detail:u32)->*const u8{
    STATE.with_borrow_mut(|a|a.software(w,h,detail.min(2)))
}
