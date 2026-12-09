//! The outlines of placed scenery on the Maps tab's plan: each object drawn at its true footprint under its dot and label, in the
//! colour of its kind (the engine's, [`super::catalogue::SceneryType::kind`]), so that a base does not look like a rock and overlaps show.
//!
//! The footprint is the browser's ([`super::browser::Footprint`], read once per type off the editor's thread and kept); an object's
//! outline is that footprint's convex hull placed by the engine's rule for the object (`view3d::placement`: its `pos`, its `rot` and
//! the type's scene origin). The outlines are made again only when the map or the footprints read change ([`Cache`]); a frame only
//! turns them into screen points. Picking is unchanged: a click selects by the dot, not by the outline.
//! The hull is a simplification: a horseshoe island is drawn filled in.

use super::browser::{Footprint, Previews, new_object_placement};
use super::catalogue::Catalogue;
use super::doc::{self, Array};
use super::owner::Kind;
use super::view2d::Scene;
use crate::map_edit::plan_view::PlanView;
use crate::map_edit::select::Selection;
use bevy::math::Vec3;
use bevy_egui::egui::{self, Color32, Rect, Shape, Stroke};
use serde_json::Value;
use std::sync::Arc;

/// Outlines smaller than this across on screen (pixels) are not drawn: the dot says enough.
pub const MIN_PX: f32 = 4.0;

/// One placed object's outline, world (x, y).
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    /// The object's marker in the plan's scene.
    pub marker: usize,
    pub pts: Vec<[f32; 2]>,
    /// The farthest point from the marker, world units (for culling).
    pub radius: f32,
    pub kind: Kind,
}

/// The colour of an outline of `kind`.
pub fn colour(kind: Kind) -> Color32 {
    match kind {
        Kind::Base => Color32::from_rgb(225, 120, 95),
        Kind::Island => Color32::from_rgb(165, 185, 100),
        Kind::Asteroid => Color32::from_rgb(170, 150, 130),
        Kind::Wreck => Color32::from_rgb(130, 140, 165),
        Kind::Other => Color32::from_rgb(120, 170, 215),
    }
}

/// `fp` (the footprint of the object's type placed new at the origin, unturned) placed as `object` is: its `pos`, its `rot` (a
/// tilt is projected from above) and the type's scene origin, all by the engine's rule.
pub fn world_hull(fp: &Footprint, object: &Value, scenery: &Value) -> Vec<[f32; 2]> {
    let ty = doc::kind(object).unwrap_or_default();
    let from = new_object_placement(ty, scenery).compute_affine().inverse();
    let to = super::view3d::placement(object, scenery).compute_affine();
    let m = to * from;
    let z = (fp.z[0] + fp.z[1]) / 2.0;
    fp.hull
        .iter()
        .map(|p| {
            // game (x, y, z) is Bevy (x, z, -y)
            let w = m.transform_point3(Vec3::new(p[0], z, -p[1]));
            [w.x, -w.z]
        })
        .collect()
}

/// The outlines of the objects of `scene` whose footprint is read; the others are asked for (after anything already waiting).
pub fn outlines(map: &Value, scene: &Scene, cat: &Catalogue, previews: &mut Previews) -> Vec<Outline> {
    let mut out = vec![];
    for (marker, r) in scene.refs.iter().enumerate() {
        if r.array() != Array::Objects {
            continue;
        }
        let Some(object) = doc::objects(map).get(r.index) else { continue };
        let Some(ty) = doc::kind(object) else { continue };
        let Some(t) = cat.find(ty) else { continue };
        // the object's own scene, as the game and the 3D view draw it (the type's first when it has none)
        let own = doc::scene(object).filter(|s| !s.is_empty());
        let Some(fp) = previews.ready_scene(t, own).cloned() else {
            previews.want_scene_later(t, own);
            continue;
        };
        let pts = world_hull(&fp, object, previews.scenery());
        let at = scene.markers[marker].pos;
        let radius = pts.iter().map(|p| (p[0] - at[0]).hypot(p[1] - at[1])).fold(0.0, f32::max);
        if pts.len() >= 3 {
            out.push(Outline { marker, pts, radius, kind: t.kind().kind });
        }
    }
    out
}

/// The outlines of the map shown, kept until the map or the footprints read change.
#[derive(Default)]
pub struct Cache {
    key: Option<(crate::project::CacheKey, String, u64)>,
    pub outlines: Arc<Vec<Outline>>,
}

impl Cache {
    /// The outlines for the map `id` as the project is now; made again when the project, the map or the footprints changed.
    pub fn get(&mut self, key: (crate::project::CacheKey, String), map: &Value, scene: &Scene, cat: &Catalogue, previews: &mut Previews) -> Arc<Vec<Outline>> {
        let key = Some((key.0, key.1, previews.generation()));
        if self.key != key {
            self.outlines = Arc::new(outlines(map, scene, cat, previews));
            // asking for footprints may not change the generation: key on the one after the asks
            self.key = key.map(|(a, b, _)| (a, b, previews.generation()));
        }
        self.outlines.clone()
    }
}

/// Draws `outlines` with the plan's painter: selected ones moved by `delta` (a drag under way), the ones too small or off the plan
/// left out.
pub fn paint(p: &egui::Painter, outlines: &[Outline], view: &PlanView, rect: Rect, sel: &Selection, delta: [f32; 2]) {
    for o in outlines {
        let r = o.radius * view.scale;
        if 2.0 * r < MIN_PX {
            continue;
        }
        let d = if sel.contains(o.marker) { delta } else { [0.0, 0.0] };
        let pts: Vec<egui::Pos2> = o.pts.iter().map(|w| view.to_screen(rect, [w[0] + d[0], w[1] + d[1]])).collect();
        let bounds = Rect::from_points(&pts);
        if !rect.intersects(bounds) {
            continue;
        }
        let c = colour(o.kind);
        p.add(Shape::convex_polygon(pts, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 45), Stroke::new(1.0, c)));
    }
}

/// The legend's sample of an outline of `kind` in `r`.
pub fn paint_sample(p: &egui::Painter, kind: Kind, r: Rect) {
    let r = r.shrink2(egui::vec2(3.0, 2.0));
    let pts = vec![r.left_bottom(), r.center_bottom() + egui::vec2(4.0, 0.0), r.right_center(), r.center_top(), r.left_center()];
    let c = colour(kind);
    p.add(Shape::convex_polygon(pts, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 45), Stroke::new(1.0, c)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::browser::footprint;
    use crate::map::glb::{self, fixtures::cube};
    use serde_json::json;

    fn near(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
    }

    #[test]
    fn an_outline_is_the_footprint_turned_by_the_rot_and_moved_to_the_pos_by_the_scene_origin() {
        // a box 2 wide (x) and 6 deep (y): glTF z is game -y
        let m = glb::read(&cube([0.0; 3], [1.0; 4])).unwrap();
        let stretched = glb::Model { positions: m.positions.iter().map(|p| [p[0], p[1], p[2] * 3.0]).collect(), ..m.clone() };
        let scenery = json!({"Long": {"scene_origin": [0.0, 2.0, 0.0]}});
        let fp = footprint(&stretched, &new_object_placement("Long", &scenery), 8).unwrap();
        let mut hull = fp.hull.clone();
        hull.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        // origin 2 forward: the box spans y -5..1 around the placement point
        assert!(near(hull[0], [-1.0, -5.0]) && near(hull[3], [1.0, 1.0]), "{hull:?}");
        assert!((fp.radius() - 26f32.sqrt()).abs() < 1e-3);
        // placed at (100, 50) turned a quarter clockwise (forward = +x): game rot columns right (0,-1,0), forward (1,0,0), up (0,0,1)
        let object = json!({"type": "Long", "pos": [100.0, 50.0, 0.0], "rot": [0, -1, 0, 1, 0, 0, 0, 0, 1]});
        let w = world_hull(&fp, &object, &scenery);
        let (mut xs, mut ys): (Vec<f32>, Vec<f32>) = w.iter().map(|p| (p[0], p[1])).unzip();
        xs.sort_by(f32::total_cmp);
        ys.sort_by(f32::total_cmp);
        // the 6-long side now lies along x, from 100 - 5 to 100 + 1; the 2-wide side along y around 50
        assert!((xs[0] - 95.0).abs() < 1e-3 && (xs[3] - 101.0).abs() < 1e-3, "{w:?}");
        assert!((ys[0] - 49.0).abs() < 1e-3 && (ys[3] - 51.0).abs() < 1e-3, "{w:?}");
        // unturned, it is the footprint moved by pos
        let w = world_hull(&fp, &json!({"type": "Long", "pos": [10.0, 0.0, 0.0]}), &scenery);
        assert!(w.iter().zip(&fp.hull).all(|(a, b)| near(*a, [b[0] + 10.0, b[1]])), "{w:?}");
    }

    #[test]
    fn the_outlines_wait_for_their_footprints_and_small_ones_are_not_drawn() {
        let root = std::env::temp_dir().join(format!("ope-outline-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("models/scenery")).unwrap();
        std::fs::write(root.join("models/scenery/Box.glb"), cube([0.0; 3], [1.0; 4])).unwrap();
        let map = json!({"objects": [{"type": "Box", "pos": [5.0, 5.0, 0.0]}, {"type": "Unknown", "pos": [0.0, 0.0, 0.0]}], "ships": [{"pos": [0.0, 0.0]}]});
        let scene = crate::map::view2d::build_scene(&map);
        let cat = crate::map::catalogue::scan(&root);
        let mut previews = Previews::default();
        previews.set_root(&root, &Value::Null);
        let mut cache = Cache::default();
        let key = || (("p".to_string(), 1, 1), "red".to_string());
        assert!(cache.get(key(), &map, &scene, &cat, &mut previews).is_empty(), "nothing read yet");
        for _ in 0..500 {
            previews.pump();
            if !previews.busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let got = cache.get(key(), &map, &scene, &cat, &mut previews);
        assert_eq!(got.len(), 1, "the box, made again once its footprint came in; the unknown type keeps its dot");
        assert_eq!((got[0].marker, got[0].kind), (0, Kind::Other));
        assert!((got[0].radius - 2f32.sqrt()).abs() < 1e-3);
        // the same key gives the same outlines without making them again
        assert!(Arc::ptr_eq(&got, &cache.get(key(), &map, &scene, &cat, &mut previews)));
        // drawn when big enough on screen
        let ctx = egui::Context::default();
        let count = |scale: f32| {
            let mut n = 0;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0))), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| {
                let view = PlanView { scale, ..PlanView::default() };
                paint(ui.painter(), &got, &view, ui.max_rect(), &Selection::new(), [0.0, 0.0]);
            });
            out.textures_delta.clear();
            for s in &out.shapes {
                n += usize::from(matches!(s.shape, Shape::Path(_)));
            }
            n
        };
        assert_eq!(count(10.0), 1);
        assert_eq!(count(0.5), 0, "under a few pixels: the dot only");
        let _ = std::fs::remove_dir_all(&root);
    }
}
