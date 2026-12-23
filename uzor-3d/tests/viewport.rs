#![cfg(feature = "urx")]

mod support;
use std::sync::Arc;
use support::*;
use uzor_3d::motion::Train;
use uzor_3d::urx::{proxy_pairs, Anchor, Playback, Viewport};
use uzor_3d::{Edit, Error};
use uzor_urx_3d::{MeshLit, Node, NodeMesh, PerspectiveCamera, Vec3};

#[test]
fn camera_and_tessellation_cannot_rebind_occurrences() {
    let model = build(5, 32.0);
    let initial = model.report().clone();
    for eye in [Vec3::new(0.0, 0.5, 3.2), Vec3::new(1.0, 1.7, 3.5)] {
        let view = Viewport {
            camera: PerspectiveCamera::new(eye, Vec3::new(0.0, 0.5, 0.0), 1.6),
            size_px: [960., 600.], units_per_mm: 0.02,
        };
        for slices in [12, 72] {
            let scene = view.guides(&model, slices, 0.01, [1.0;4], [0.5;4]).unwrap();
            assert_eq!(scene.nodes.len(), 10);
            let NodeMesh::Lit(a) = &scene.nodes[0].geometry else { panic!() };
            let NodeMesh::Lit(b) = &scene.nodes[4].geometry else { panic!() };
            assert!(Arc::ptr_eq(a,b));
            for axis in &initial.revision.design.occurrences {
                let px = view.project(axis.center_mm).unwrap();
                assert_eq!(view.pick(model.revision(), px, 8.0), Some(axis.id));
                let back = view.unproject(px).unwrap();
                assert!((back[0] - axis.center_mm[0]).abs() < 0.001);
                assert!((back[1] - axis.center_mm[1]).abs() < 0.001);
            }
            assert!(view.pick(model.revision(), [-1.0,0.0], 8.0).is_none());
        }
    }
    model.verify(&initial).unwrap();
}

#[test]
fn proxy_bounds_are_candidates_only() {
    let profiles = [profile(ID.part(12)), profile(ID.part(20))];
    for spacing in [32.0, 32.6, 37.0] {
        let model = build(5, spacing);
        let proxies = proxy_pairs(&model, &profiles).unwrap();
        if spacing == 37.0 { assert!(proxies.is_empty()); } else { assert_eq!(proxies.len(), 4); }
        if spacing == 32.6 {
            let section = uzor_3d::contact::Pair::new(&model, ID.mesh(70), profiles.clone()).unwrap();
            assert_eq!(section.section(0, [0.0,PHASE]).unwrap().area_mm2, 0.0);
        }
    }
}

#[test]
fn random_seeking_places_a_rod_tip_back_on_the_rocker() {
    let model = build(5,32.0);
    let take = Train::new(&model, rig()).unwrap().simulate(loads(500)).unwrap();
    let display = Playback::new(&model, &take, 0.02).unwrap();
    let end = take.samples[0].links.rod_end_mm;
    let rest = Node::new_lit(Arc::new(MeshLit::sphere(0.01, 4, 8, [1.0; 4])))
        .with_translation(Vec3::new(end[0] as f32 * 0.02, end[1] as f32 * 0.02, 0.831));
    for index in [100, 4, 60, 2, 0, 100] {
        let node = display.place(&rest, Anchor::Rod, index).unwrap();
        let other = display.place(&rest, Anchor::Rocker, index).unwrap();
        assert!(node.translation.distance(other.translation) < 1e-6);
        assert_eq!(node.translation.z, rest.translation.z);
    }
    let mut edited = model.clone();
    edited.apply(model.revision(), &[Edit::SetTeeth {part: ID.part(12), teeth: 14}]).unwrap();
    assert!(matches!(Playback::new(&edited, &take, 0.02), Err(Error::StaleRevision)));
}

#[test]
fn bore_sampling_is_independent_of_flank_width() {
    let model = build(2,32.0);
    for gear in &model.revision().design.parts {
        let vertices = |factor| {
            let profile = narrowed(gear.id,factor);
            let mesh = uzor_3d::urx::gear_mesh(gear,&profile,7.0,7.95,0.45,360).unwrap();
            let mut bore = Vec::new();
            for v in mesh.vertices {
                if v.pos[0].hypot(v.pos[1]) < 4.0 {
                    assert!((v.pos[0].hypot(v.pos[1]) - 3.5).abs() < 1e-6);
                    bore.push(v.pos.map(f32::to_bits));
                }
            }
            bore.sort_unstable();
            bore.dedup();
            assert_eq!(bore.len(),720);
            bore
        };
        assert_eq!(vertices(1.0),vertices(TRIAL_WIDTH));
        assert!(uzor_3d::urx::gear_mesh(gear,&profile(gear.id),42.0,7.95,0.0,64).is_err());
    }
}
