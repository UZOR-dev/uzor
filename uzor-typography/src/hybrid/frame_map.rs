//! Geometric frame candidates in painter order. These are not authoritative
//! input delivery targets: painted pixels, text, crop, clips, masks, effects,
//! occlusion and reference visibility require separate checks.
use super::model::{Content, Grid, Object, Project, Sheet};
use super::paint::{FrameId, FrameOwner};

mod zone;
pub use zone::Zone;
#[cfg(test)]
mod zone_checks;

const LIMIT: f64 = 1.0e12;
fn valid(v: f64) -> bool { v.is_finite() && v.abs() <= LIMIT }
fn point(p: (f64, f64)) -> bool { valid(p.0) && valid(p.1) }

/// The sheet occurrence and its model owner. Page index disambiguates repeated pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner { Page { id: String, index: usize }, Spread { id: String } }

#[derive(Clone, Copy, Debug)]
struct Matrix { a: f64, b: f64, c: f64, d: f64, x: f64, y: f64 }
impl Matrix {
    fn translate(x: f64, y: f64) -> Self { Self { a: 1.0, b: 0.0, c: 0.0, d: 1.0, x, y } }
    fn apply(self, p: (f64, f64)) -> Option<(f64, f64)> {
        let q = (self.a*p.0 + self.c*p.1 + self.x, self.b*p.0 + self.d*p.1 + self.y);
        if point(p) && point(q) { Some(q) } else { None }
    }
    fn then(self, inner: Self) -> Option<Self> {
        let m = Self { a: self.a*inner.a+self.c*inner.b, b: self.b*inner.a+self.d*inner.b,
            c: self.a*inner.c+self.c*inner.d, d: self.b*inner.c+self.d*inner.d,
            x: self.a*inner.x+self.c*inner.y+self.x, y: self.b*inner.x+self.d*inner.y+self.y };
        if [m.a,m.b,m.c,m.d,m.x,m.y].iter().all(|v| valid(*v)) { Some(m) } else { None }
    }
    fn inverse(self) -> Option<Self> {
        let det = self.a*self.d-self.b*self.c;
        if !valid(det) || det == 0.0 { return None; }
        let a=self.d/det; let b=-self.b/det; let c=-self.c/det; let d=self.a/det;
        let m=Self { a,b,c,d,x: -(a*self.x+c*self.y), y: -(b*self.x+d*self.y) };
        if [m.a,m.b,m.c,m.d,m.x,m.y].iter().all(|v| valid(*v)) { Some(m) } else { None }
    }
}

/// One object occurrence; ancestry runs from outermost group to the object.
#[derive(Clone, Debug)]
pub struct FrameSlot {
    pub owner: Owner,
    pub ancestry: Vec<String>,
    /// A lock on this object or any containing group. Locked slots remain visible.
    pub locked: bool,
    pub width: f64,
    pub height: f64,
    matrix: Matrix,
    inverse: Matrix,
    clip: (f64, f64, f64, f64),
}
impl FrameSlot {
    fn inside(&self, p: (f64, f64), s: (f64, f64)) -> bool {
        point(p) && point(s) && p.0 >= 0.0 && p.1 >= 0.0 && p.0 <= self.width && p.1 <= self.height &&
        s.0 >= self.clip.0 && s.1 >= self.clip.1 && s.0 <= self.clip.2 && s.1 <= self.clip.3
    }
    /// Convert a point within the frame and sheet clip to sheet coordinates.
    pub fn to_sheet(&self, local: (f64, f64)) -> Option<(f64, f64)> {
        let sheet = self.matrix.apply(local)?;
        self.inside(local, sheet).then_some(sheet)
    }
    /// Convert a sheet point within the frame and sheet clip to local coordinates.
    pub fn from_sheet(&self, sheet: (f64, f64)) -> Option<(f64, f64)> {
        let local = self.inverse.apply(sheet)?;
        self.inside(local, sheet).then_some(local)
    }
}

/// Enumerate geometric candidates bottom first, foreground last. Groups precede
/// their descendants. This is the static tree, including fallback children.
/// Use [frames_with] to account for live group replacements.
///
/// The hit map omits a subtree when its transform or inverse is singular,
/// non-finite or exceeds the 1e12 geometry limit. A renderer may still paint it.
pub fn frames(project: &Project, sheet: &Sheet) -> Vec<FrameSlot> {
    collect(project, sheet, &mut |_| false)
}

/// Retain live groups but skip their replaced children. Supply the same pure
/// identity predicate as in the frame resolver. Only group IDs are queried.
/// This never invokes the painter or tries to infer a mask from pixel data.
pub fn frames_with(
    project: &Project,
    sheet: &Sheet,
    mut replaces: impl FnMut(FrameId<'_>) -> bool,
) -> Vec<FrameSlot> {
    collect(project, sheet, &mut |slot| {
        let owner = match &slot.owner {
            Owner::Page { id, .. } => FrameOwner::Page(id),
            Owner::Spread { id } => FrameOwner::Spread(id),
        };
        let path: Vec<_> = slot.ancestry.iter().map(String::as_str).collect();
        replaces(FrameId { sheet: &sheet.id, owner, path: &path })
    })
}

fn collect(project: &Project, sheet: &Sheet, replaces: &mut dyn FnMut(&FrameSlot) -> bool) -> Vec<FrameSlot> {
    let mut out = Vec::new();
    for (index, at) in sheet.pages.iter().enumerate() {
        let Some(page) = project.page(&at.page) else { continue };
        let bleed = page.bleed.max(0.0);
        let clip = (at.x-bleed, at.y-bleed, at.x+page.width+bleed, at.y+page.height+bleed);
        let (grid, size) = project.grid_of(&page.id);
        walk(&project.shown(&page.id), grid, size, Matrix::translate(at.x,at.y), clip,
             &Owner::Page { id: page.id.clone(), index }, &[], false, replaces, &mut out);
    }
    if let Some(spread) = project.spread(&sheet.id) {
        let (grid,size) = project.grid_of(&spread.id);
        walk(&project.shown(&spread.id), grid, size, Matrix::translate(sheet.bleed,sheet.bleed),
             (0.0,0.0,sheet.width,sheet.height), &Owner::Spread { id: spread.id.clone() }, &[], false, replaces, &mut out);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn walk(objects: &[Object], grid: Option<&Grid>, size: (f64,f64), parent: Matrix,
        clip: (f64,f64,f64,f64), owner: &Owner, ancestry: &[String], locked: bool,
        replaces: &mut dyn FnMut(&FrameSlot) -> bool, out: &mut Vec<FrameSlot>) {
    if ![clip.0,clip.1,clip.2,clip.3].iter().all(|v| valid(*v)) || clip.2 < clip.0 || clip.3 < clip.1 { return; }
    let continuations: std::collections::HashSet<_> = objects.iter().filter_map(|o| {
        if let Content::Text(t) = &o.content { t.next.as_deref() } else { None }
    }).collect();
    for object in objects {
        if !object.visible || !valid(object.opacity) || object.opacity <= 0.0 || matches!(object.content, Content::Adjustment(_)) { continue; }
        // The painter starts a text chain at its first frame.
        if continuations.contains(object.id.as_str()) { continue; }
        let f = object.frame_on(grid,size); let t = object.transform;
        if ![f.x,f.y,f.width,f.height,t.rotation,t.scale_x,t.scale_y,t.origin_x,t.origin_y].iter().all(|v| valid(*v)) || f.width <= 0.0 || f.height <= 0.0 { continue; }
        let (ox,oy)=(t.origin_x*f.width,t.origin_y*f.height);
        let (sin,cos)=t.rotation.to_radians().sin_cos();
        let local=Matrix { a: cos*t.scale_x, b: sin*t.scale_x, c: -sin*t.scale_y, d: cos*t.scale_y,
            x: f.x+ox-cos*t.scale_x*ox+sin*t.scale_y*oy, y: f.y+oy-sin*t.scale_x*ox-cos*t.scale_y*oy };
        let Some(matrix)=parent.then(local) else { continue }; let Some(inverse)=matrix.inverse() else { continue };
        let mut path=ancestry.to_vec(); path.push(object.id.clone()); let locked=locked || object.locked;
        let slot = FrameSlot { owner: owner.clone(), ancestry: path.clone(), locked, width:f.width, height:f.height, matrix, inverse, clip };
        let replaced = matches!(object.content, Content::Group(_)) && replaces(&slot);
        out.push(slot);
        if replaced { continue; }
        if let Content::Group(group)=&object.content {
            walk(&group.children, group.grid.as_ref(), (f.width,f.height), matrix, clip, owner, &path, locked, replaces, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::model::SheetPage;
    #[test]
    fn nested_flip_and_clip_round_trip() {
        let p: Project = serde_json::from_str(r#"{"version":1,"pages":[{"id":"p","width":100,"height":100,"bleed":2,"objects":[{"id":"g","kind":"group","x":10,"y":20,"width":40,"height":40,"locked":true,"transform":{"rotation":90},"children":[{"id":"i","kind":"image","asset":"a","x":5,"y":6,"width":10,"height":8,"transform":{"scale_x":-1}}]}]}]}"#).unwrap();
        let sheet=Sheet { id:"p".into(), width:104.0,height:104.0,bleed:2.0,pages:vec![SheetPage { page:"p".into(),x:2.0,y:2.0 }] };
        let slots=frames(&p,&sheet); assert_eq!(slots.len(),2);
        assert_eq!(slots[1].ancestry, vec!["g", "i"]); assert!(slots[1].locked);
        let q=slots[1].to_sheet((3.0,4.0)).unwrap(); let p=slots[1].from_sheet(q).unwrap();
        assert!((p.0-3.0).abs()<1e-8 && (p.1-4.0).abs()<1e-8);
        assert!(slots[1].to_sheet((-1.0,0.0)).is_none());
    }
}
