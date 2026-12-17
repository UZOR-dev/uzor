//! Timeline shared by a native editor, its automation port and offline painters.
//! The caller owns storage, devices and media. Sample and frame positions are
//! derived independently from the absolute beat to prevent cumulative drift.

pub mod edit;
pub mod geometry;
pub mod dynamics;
pub mod observation;
pub mod instrument;
pub mod splice;
pub mod transcribe;

/// Clock of the stereo project, in samples per channel per second.
pub const RATE: u32 = 48_000;

/// Four quarter notes per bar. Pins lock a musical beat to a video frame.
#[derive(Clone, Debug)]
pub struct Timeline {
    /// Number of complete frames.
    pub frames: u32,
    /// Frames per second.
    pub fps: u32,
    /// Quarter notes across the whole piece.
    pub beats: u32,
    bpm: u32,
    points: Vec<(u32, u32)>,
}

impl Timeline {
    /// Construct a monotonic transport. Interior pins must be ordered in both
    /// coordinates. The final beat is a boundary and cannot be a cue.
    pub fn new(fps: u32, bpm: u32, bars: u32, pins: &[(u32,u32)]) -> Result<Self, &'static str> {
        if !(1..=60).contains(&fps) || RATE % fps != 0 || !(40..=240).contains(&bpm)
            || bars==0 { return Err("invalid transport"); }
        let beats = bars.checked_mul(4).ok_or("beat clock overflow")?;
        let frames = u32::try_from((beats as u64 * 60 * fps as u64 + bpm as u64 / 2) / bpm as u64)
            .map_err(|_|"frame clock overflow")?;
        frames.checked_mul(RATE/fps).ok_or("sample clock overflow")?;
        let mut points = vec![(0,0)];
        for (b,f) in pins.iter().copied().chain([(beats,frames)]) {
            let (last,prev) = *points.last().unwrap();
            if b <= last || f <= prev || f > frames || b > beats
                || (f-prev)*6 < (b-last)*fps || f-prev > (b-last)*fps*2 {
                return Err("invalid timing pin");
            }
            points.push((b,f));
        }
        Ok(Self { frames, fps, beats, bpm, points })
    }
    /// Samples per video frame.
    pub fn hop(&self) -> u32 { RATE / self.fps }
    /// First sample outside the film.
    pub fn samples(&self) -> u32 { self.frames * self.hop() }

    /// Project the original tempo map onto an edited output. A partial
    /// final video frame covers the remaining samples. Pins never move
    /// when a clip changes duration. The original source clock stays valid.
    pub fn for_samples(&self, length:u32) -> Result<Self,&'static str> {
        if length==0 {return Err("empty project");}
        let mut output=self.clone();
        output.frames=length.div_ceil(self.hop());
        output.frames.checked_mul(self.hop()).ok_or("sample clock overflow")?;
        if output.frames>self.frames {
            output.beats=(self.beat(output.frames).ceil() as u32).max(self.beats);
        }
        Ok(output)
    }

    fn interpolate(&self, x: f64, reverse: bool) -> f64 {
        let coords = |&(b,f): &(u32,u32)| {
            let (b,s) = (b as f64, (f*self.hop()) as f64);
            if reverse { (s,b) } else { (b,s) }
        };
        let i = self.points.partition_point(|p| coords(p).0 <= x).clamp(1, self.points.len()-1);
        let (a,b) = coords(&self.points[i-1]);
        let (c,d) = coords(&self.points[i]);
        b + (x-a)*(d-b)/(c-a)
    }
    /// Fractional sample index. Unpinned audio retains the requested tempo.
    pub fn exact(&self, beat: f64) -> f64 {
        if self.points.len() == 2 { beat * 60.0 * RATE as f64 / self.bpm as f64 }
        else { self.interpolate(beat,false) }
    }
    /// Rounded video cut.
    pub fn frame(&self, beat: f64) -> u32 { (self.exact(beat) / self.hop() as f64).round() as u32 }
    /// Rounded sample onset.
    pub fn sample(&self, beat: f64) -> u32 { self.exact(beat).round() as u32 }
    /// Musical time of the start of a frame.
    pub fn beat(&self, frame: u32) -> f64 {
        let x = frame as f64 * self.hop() as f64;
        if self.points.len() == 2 { x * self.bpm as f64 / (60.0 * RATE as f64) }
        else { self.interpolate(x,true) }
    }
    /// Absolute sixteenth whose onset is visible at this frame.
    pub fn step(&self, frame: u32) -> u32 {
        let i = (self.beat(frame)*4.0).floor() as u32;
        let mut j = i.min(self.beats*4-1);
        while j+1 < self.beats*4 && self.frame((j+1) as f64/4.0) <= frame { j += 1; }
        j
    }
}

/// Parse the closed rhythm grammar into silence, normal and accented cells.
/// No program evaluation is involved.
pub fn pattern(source: &str) -> Result<[u8;16], &'static str> {
    pattern_at(source,0)
}

/// Evaluate a voice at one zero-based bar. A pipe chains closed transforms.
/// `turn(n)` moves the rhythm n steps farther right each bar.
pub fn pattern_at(source:&str,bar:u32)->Result<[u8;16],&'static str>{
    let bad = "invalid rhythm function";
    if source.len() > 96 { return Err(bad); }
    let text: String = source.chars().filter(|c| !c.is_whitespace()).collect();
    let mut parts=text.split('|');
    let text=parts.next().ok_or(bad)?;
    let (name,args) = text.strip_suffix(')').and_then(|s| s.split_once('(')).ok_or(bad)?;
    let mut cells = [0;16];
    if name == "mask" {
        if args.len() != 16 { return Err(bad); }
        for (cell,c) in cells.iter_mut().zip(args.bytes()) {
            *cell = match c { b'.'=>0, b'x'=>1, b'X'=>2, _=>return Err(bad) };
        }
    } else {
        let number = |s: &str| {
            if s.len()>2 || !s.bytes().all(|c|c.is_ascii_digit()) { return Err(bad); }
            s.parse::<usize>().map_err(|_|bad)
        };
        let (n,d) = args.split_once(',').unwrap_or((args,"0"));
        let (n,d) = (number(n)?,number(d)?);
        if n>16 || d>=16 || (name=="every" && n==0) { return Err(bad); }
        for (i,c) in cells.iter_mut().enumerate() {
            let j = (16+i-d)%16;
            *c = match name {
                "every" => (j%n==0) as u8,
                "euclid" => ((j*n)%16<n) as u8,
                _ => return Err(bad),
            };
        }
    }
    for op in parts{
        if op=="rev"{cells.reverse();continue;}
        let (name,arg)=op.strip_suffix(')').and_then(|s|s.split_once('(')).ok_or(bad)?;
        let n=arg.parse::<u32>().ok().filter(|&v|v<=16).ok_or(bad)?;
        match name{
            "rot"=>cells.rotate_right(n as usize%16),
            "turn"=>cells.rotate_right(((bar%16)*n%16) as usize),
            "accent" if n>0=>for i in (0..16).step_by(n as usize){if cells[i]>0 {cells[i]=2;}},
            _=>return Err(bad),
        }
    }
    Ok(cells)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editing_preserves_the_source_clock_past_bars_and_partial_frames(){
        let source=Timeline::new(30,120,128,&[(3,50)]).unwrap();
        assert_eq!(source.samples(),256*RATE);
        let trimmed=source.for_samples(RATE*10+1).unwrap();
        assert_eq!(trimmed.frames,301);
        let extended=source.for_samples(RATE*300).unwrap();
        assert!(extended.beats>source.beats);
        assert_eq!(extended.sample(3.),source.sample(3.));
        assert_eq!(trimmed.frame(3.),50);
        assert!(source.for_samples(u32::MAX).is_err());
        assert!(Timeline::new(30,120,u32::MAX,&[]).is_err());
    }
    #[test]
    fn pinned_subdivisions_reach_the_same_frames_in_both_directions() {
        let t=Timeline::new(30,128,16,&[(4,63),(22,316)]).unwrap();
        assert_eq!((t.samples(),t.frame(13.),t.sample(13.)),(1440000,190,303200));
        for f in 0..t.frames { assert_eq!(t.frame(t.beat(f)),f); }
        assert_eq!(t.step(63),16);
        assert!(Timeline::new(30,128,16,&[(4,63),(5,62)]).is_err());
        assert_eq!(pattern("euclid(5,2)").unwrap().iter().sum::<u8>(),5);
        assert_eq!(pattern("mask(..X.....x.......)").unwrap()[2],2);
        assert!(pattern("every(0)").is_err());
        assert_eq!(pattern_at("every(4) | turn(1) | accent(2)",2).unwrap()[2],2);
        assert_eq!(pattern_at("every(4) | turn(1) | rev",1).unwrap()[14],1);
        assert!(pattern("every(4)|rotate(2)").is_err());
        assert!(pattern("every(4)|accent(0)").is_err());
    }
}
