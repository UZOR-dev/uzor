//! A vector passenger train. A host may draw it once or feed it a playhead.
//! The nose and wheel contact point are the anchor, independent of car count.
use crate::render::RenderContext;
use super::tokens::train as palette;

#[derive(Clone, Copy, Debug)]
pub struct Train<'a> {
    /// Includes the power car. Painting is bounded to 1..=32.
    pub cars: usize,
    pub body: &'a str,
    pub roof: &'a str,
    pub light: &'a str,
    pub stripe: &'a str,
}

impl Default for Train<'_> {
    fn default() -> Self {
        Self { cars: 4, body: palette::BODY, roof: palette::ROOF, light: palette::LIGHT, stripe: palette::STRIPE }
    }
}

impl Train<'_> {
    pub fn lit_windows(&self, load: f64) -> (usize, usize) {
        let windows = 6 + (self.cars.clamp(1,32)-1)*10;
        ((load.clamp(0.,1.) * windows as f64).round() as usize, windows)
    }

    /// The caller controls the transform and the share of occupied windows.
    pub fn paint(&self, c: &mut dyn RenderContext, nose: f64, rail: f64, scale: f64, load: f64) {
        if !nose.is_finite() || !rail.is_finite() || !scale.is_finite() || scale <= 0. { return; }
        let cars = self.cars.clamp(1,32);
        let (lit, windows) = self.lit_windows(load);
        // All allowed window counts end in six, so five permutes the indices.
        let stride = 5;
        c.save();
        c.translate(nose,rail);
        c.scale(scale,scale);
        c.translate(0.,-426.);
        let mut d=Brush(c);
        for m in 0..cars {
            let x=-120.-m as f64*123.;
            d.rect(palette::CHASSIS,x+7.,416.,103.,9.,3.);
            for w in [17.,26.,87.,96.] {d.dot(palette::WHEEL,x+w,422.,4.);}
            if m==0 {
                d.path(self.body,&[(x,388.),(x+75.,388.),(x+89.,391.),(x+114.,408.),
                    (x+118.,416.),(x+110.,420.),(x,420.)]);
                d.path(self.roof,&[(x,389.),(x+76.,389.),(x+90.,394.),(x+106.,405.),(x+2.,405.)]);
                d.path(palette::WINDSHIELD,&[(x+77.,393.),(x+87.,393.),(x+103.,403.),(x+83.,403.)]);
                d.rect(palette::HEADLIGHT,x+103.,411.,10.,3.,1.);
            } else {
                d.rect(self.body,x,389.,120.,31.,2.);
                d.rect(self.roof,x,389.,120.,16.,1.);
                d.rect(palette::TRIM,x+4.,386.,112.,3.,1.);
                d.rect(palette::COUPLER,x+120.,396.,3.,22.,0.);
            }
            d.rect(self.stripe,x,415.,if m==0 {89.} else {120.},3.,0.);
            for n in 0..if m==0 {6} else {10} {
                // Interleave the lit windows without changing their total.
                let slot = if m == 0 { n } else { 6 + (m - 1) * 10 + n };
                let on = (slot * stride) % windows < lit;
                let u=x+6.+n as f64*11.;
                d.rect(palette::WINDOW,u,394.,8.,8.,1.);
                if on {d.rect(self.light,u+1.,395.,6.,6.,0.);}
            }
        }
        d.0.restore();
    }
}

struct Brush<'a>(&'a mut dyn RenderContext);
impl Brush<'_> {
    fn rect(&mut self, ink:&str, x:f64, y:f64, w:f64, h:f64, radius:f64) {
        self.0.set_fill_color(ink);
        if radius>0. {self.0.fill_rounded_rect(x,y,w,h,radius);}
        else {self.0.fill_rect(x,y,w,h);}
    }
    fn dot(&mut self, ink:&str, x:f64, y:f64, radius:f64) {
        self.0.set_fill_color(ink);
        self.0.begin_path();
        self.0.arc(x,y,radius,0.,std::f64::consts::TAU);
        self.0.fill();
    }
    fn path(&mut self, ink:&str, points:&[(f64,f64)]) {
        self.0.set_fill_color(ink);
        self.0.begin_path();
        self.0.move_to(points[0].0,points[0].1);
        for &(x,y) in &points[1..] {self.0.line_to(x,y);}
        self.0.close_path();
        self.0.fill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn load_is_bounded_even_for_untrusted_values() {
        let train=Train::default();
        assert_eq!(train.lit_windows(0.5),(18,36));
        assert_eq!(train.lit_windows(1.7),(36,36));
        assert_eq!(train.lit_windows(f64::NAN),(0,36));
        assert_eq!(Train { cars: 0, ..train }.lit_windows(1.),(6,6));
    }
}
