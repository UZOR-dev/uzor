//! Project the original drawing's articulated head both onto sand and into the pool.
use super::{Motion,Pose,RenderContext,interpolate};
use super::wind::ink;

impl Pose {
    pub(super) fn shadow(self)->(f64,f64,f64) {
        let (side,altitude,energy)=if let Some(o)=self.orbit{
            ((o.phase-0.5)*2.,if o.moon{o.elevation*0.64}else{(o.altitude/60.).clamp(0.,1.)},o.strength)
        }else{(0.58,0.51,1.)};
        (-side*(0.96-0.46*altitude),0.99-0.62*altitude,energy)
    }
}

// Profile in head-local space. Both projections use the same jaw as the actor.
const HEAD:[[f64;2];17]=[
    [782.,341.],[787.,300.],[783.,278.],[795.,268.],[812.,280.],
    [842.,275.],[875.,285.],[931.,269.],[956.,279.],[980.,301.],
    [976.,321.],[966.,337.],[936.,343.],[919.,354.],[904.,369.],
    [879.,363.],[817.,361.],
];

pub(super) fn cast(c:&mut dyn RenderContext,m:&Motion,pose:Pose,alpha:f64) {
    let (shear,compress,energy)=pose.shadow();
    if energy<=0. {return;}
    let x_factor=shear*853./277.;
    let fixed=842.+0.07*277.;
    let depth=862.-fixed+862.*0.26;
    c.transform(1.,0.,-x_factor*0.26,-compress*0.26,x_factor*depth,fixed+depth*compress);
    let d=m.drink;
    let [x,y]=m.jaw.at(HEAD[0]);
    let [tx,ty]=m.jaw.at(HEAD[15]);
    ink(c,pose.night,[75,28,40],[5,7,27]);
    // A soft edge from four slightly offset penumbra contours.
    for (dx,dy) in [(-7.,-4.),(5.,6.),(2.,-7.),(-3.,8.)] {
        c.set_global_alpha(alpha*energy*(0.152-0.037*pose.night));
        c.begin_path();
        c.move_to(687.,466.);
        c.bezier_curve_to(727.+37.*d,459.-44.*d,x-10.-85.*d,y+75.-195.*d,x+dx,y+dy);
        for p in &HEAD[1..16] {
            let [u,v]=m.jaw.at(*p);
            c.line_to(u+dx,v+dy);
        }
        c.bezier_curve_to(tx-56.-33.*d,ty+77.-175.*d,794.+27.*d,603.,679.,599.);
        c.close_path();c.fill();
    }
}

pub(super) fn mirrored(c:&mut dyn RenderContext,m:&Motion,t:f64,n:f64,alpha:f64) {
    let visibility=interpolate((m.drink-0.53)/0.42);
    if visibility<=0. {return;}
    let shape=HEAD.map(|p|{
        let [x,y]=m.jaw.at(p);
        [x,613.+(613.-y)*0.46]
    });
    // Broken horizontal slices compress towards the point of contact.
    // The final slice stays above the near bank in the compact portrait.
    for row in 0..9 {
        let y=614.+row as f64*4.8;
        let mut lo=f64::INFINITY;
        let mut hi=f64::NEG_INFINITY;
        let mut prev=shape[shape.len()-1];
        for p in shape {
            if (p[1]>y)!=(prev[1]>y) {
                let x=prev[0]+(p[0]-prev[0])*(y-prev[1])/(p[1]-prev[1]);
                lo=lo.min(x);
                hi=hi.max(x);
            }
            prev=p;
        }
        if hi<=lo {continue;}
        let f=row as f64/9.;
        let wobble=(3.*t+row as f64*1.82).sin()*(2.+12.*f);
        let x=lo+wobble;
        let w=hi-lo;
        let v=y+1.6*(t*6.+f*14.).sin();
        c.set_global_alpha(alpha*visibility*(1.-f)*0.72);
        ink(c,n,[38,48,53],[9,15,37]);
        c.begin_path();c.move_to(x,v);
        c.quadratic_curve_to(x+0.5*w,v-2.8,x+w,v-0.4);
        c.line_to(x+w+1.,v+2.5);
        c.quadratic_curve_to(x+w*0.55,v+4.,x-2.,v+1.6);
        c.close_path();c.fill();
        ink(c,n,[233,180,118],[112,159,197]);
        c.begin_path();c.move_to(x+w*0.34,v);
        c.line_to(x+w*0.95,v+0.4);
        c.line_to(x+w*0.61,v+2.2);c.close_path();c.fill();
    }
}
