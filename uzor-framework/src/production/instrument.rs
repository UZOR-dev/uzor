//! Offline voice and crossover primitives. All timing is relative to the
//! transport. No dependence on host audio devices, storage or UI state.
use super::RATE;
use std::f32::consts::TAU;

/// Two low-pass states per channel split a signal into three complementary
/// bands. Flat gain passes the original samples without rounding drift.
#[derive(Default)]
pub struct Equalizer {
    split:[[f32;2];2],
}
impl Equalizer {
    /// Linear gains for low (< 220 Hz), middle and high (> 3200 Hz) bands.
    /// The crossovers are first order at the project sample rate.
    pub fn tick(&mut self,mut pair:[f32;2],gain:[f32;3])->[f32;2]{
        for (x,z) in pair.iter_mut().zip(&mut self.split){
            z[0]+=0.028387*(*x-z[0]);
            z[1]+=0.342216*(*x-z[1]);
            *x=*x*gain[1]+z[0]*(gain[0]-gain[1])+(*x-z[1])*(gain[2]-gain[1]);
        }
        pair
    }
}

/// Render a single stereo FM note into a channel. Frequency is derived from
/// MIDI. Index, release and wet level are normalized to 0..1. Oscillator
/// phase starts at the onset, and a short taper protects both boundaries.
pub fn strike(samples:&mut [[f32;2]],midi:u8,index:f32,release:f32,level:f32){
    let omega=TAU*440.*2f32.powf((midi as f32-69.)/12.)/RATE as f32;
    let color=index.clamp(0.,1.)*4.8;
    let seconds=0.045+release.clamp(0.,1.).powi(2)*0.95;
    let len=samples.len().min((RATE as f32*seconds) as usize);
    let volume=0.18*level.clamp(0.,1.);
    for (i,p) in samples.iter_mut().take(len).enumerate(){
        let u=i as f32/len as f32;
        let phase=omega*i as f32;
        let env=(i as f32/100.).min(1.)*((len-i) as f32/320.).min(1.)*(-4.5*u).exp();
        let modulator=(phase*2.002).sin()*color*(-6.*u).exp();
        let x=volume*env*(phase+modulator).sin();
        p[0]+=x;
        p[1]+=0.8*x+0.2*volume*env*(phase*1.005+modulator).sin();
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn neutral_is_exact_and_the_bands_respond_to_different_frequencies(){
        let response=|freq:f32,gain:[f32;3]|{
            let mut eq=Equalizer::default();
            let mut energy=0.;
            for i in 0..4800{
                let x=(TAU*i as f32*freq/RATE as f32).sin();
                let result=eq.tick([x,-x],gain);
                if gain==[1.;3]{assert_eq!(result,[x,-x]);}
                energy+=result[0].powi(2);
            }
            energy
        };
        let flat=response(50.,[1.;3]);
        assert!(response(50.,[2.,1.,1.])>flat*3.);
        assert!(response(8000.,[2.,1.,1.])<flat*1.2);
        assert!(response(8000.,[1.,1.,2.])>flat*2.);
        let mut a=vec![[0.;2];10000];
        let mut b=a.clone();
        strike(&mut a,60,0.,0.,0.8);
        strike(&mut b,60,1.,1.,0.8);
        assert_ne!(a[500],b[500]);
        assert_eq!(a[9000],[0.;2]);
        assert_ne!(b[9000],[0.;2]);
    }
}
