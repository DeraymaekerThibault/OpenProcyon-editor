//! The Bevy side of the 3D ship view: the model's layers as flat-shaded meshes built from the engine's hit triangles (`Facts`), an
//! orbit camera that draws only in the central rect, hardpoint gizmos, and the mouse logic that selects, drags and adds points.
//! Thin on purpose: every decision that can be tested without a window is in `points`, `place` and `pick`.
//!
//! PROVISIONAL: the textured GLB is not loaded (no asset source for an arbitrary folder yet); the hit triangles are what the engine
//! uses to resolve hits, so they are the geometry placement needs.

use super::coords::{facing, to_bevy};
pub(crate) use super::pick::distance_to_segment;
use super::pick::{Grip, axis_drag, heading_from_dir, pick_handle, pick_point, ray_hit_in_front, ray_on_level, ring_points};
use super::place::{move_point, set_heading};
use super::points::{CrewKind, Hardpoint, Kind, Source, is_damage_layer};
use super::{ShipView, ViewInput};
use bevy::asset::RenderAssetUsages;
use bevy::camera::Viewport;
use bevy::camera::visibility::RenderLayers;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use openprocyon::authoring::{Facts, Layer};

/// Registers the resources and systems of the view. The `Camera3d` draws below egui's camera (lower `order`), so egui stays on top.
pub fn plugin(app: &mut App) {
    app.init_resource::<super::ShipView>()
        .init_resource::<Orbit>()
        .init_resource::<Dragging>()
        .insert_resource(GlobalAmbientLight { brightness: 350.0, ..default() })
        .init_gizmo_group::<HandleGizmos>()
        .add_systems(Startup, setup)
        .add_systems(Update, (rebuild_meshes, gun_meshes, camera, interact, highlight, draw).chain());
}

/// A hull layer's mesh entity.
#[derive(Component)]
struct HullMesh {
    layer: usize,
    /// A damaged variant of a section: faint, never highlighted.
    damage: bool,
    /// A part of the drawn model that is no hit layer ([`ShipView::backdrop`]): grey, never highlighted.
    backdrop: bool,
    material: Handle<StandardMaterial>,
}

/// A gun model's mesh entity ([`gun_meshes`]).
#[derive(Component)]
struct GunMesh;

/// What [`gun_meshes`] last spawned, and the meshes it made, by model name.
#[derive(Default)]
struct GunCache {
    parts: Vec<super::guns::GunPart>,
    rev: u64,
    meshes: std::collections::HashMap<String, (std::sync::Arc<crate::map::glb::Model>, Handle<Mesh>)>,
    material: Option<Handle<StandardMaterial>>,
}

#[derive(Component)]
struct ShipCamera;

/// The render layer of the view's gizmos, which only [`ShipCamera`] sees: gizmos draw on every camera that shares their layer,
/// and egui's 2D camera (layer 0) would draw a flat copy of the points that does not turn with the orbit. The map's 3D view uses
/// layer 1 ([`crate::map::view3d::LAYER`]).
pub const LAYER: usize = 2;

/// The orbit camera's state: spherical coordinates around `target` (Bevy axes).
#[derive(Resource)]
struct Orbit {
    yaw: f32,
    pitch: f32,
    dist: f32,
    target: Vec3,
    seen: u64,
    seen_damage: bool,
}

impl Default for Orbit {
    fn default() -> Self {
        Orbit { yaw: -0.6, pitch: 0.45, dist: 40.0, target: Vec3::ZERO, seen: 0, seen_damage: false }
    }
}

/// A handle drag in progress. `current` is where the point would land (and `rot` how it would face); nothing is edited until the
/// button is released.
struct Drag {
    hp: Hardpoint,
    handle: Grip,
    start_cursor: Vec2,
    start: [f64; 3],
    current: [f64; 3],
    rot: Option<[f64; 3]>,
}

/// The selected point's arrows and turning ring: drawn thicker than the other gizmos, over the hull, so they are easy to see and grab.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct HandleGizmos;

/// How long the selected point's arrows are, as a share of the camera's distance (the same for drawing and picking them).
const HANDLE_SHARE: f32 = 0.16;

/// The radius of a gun mount's turning ring, as a share of the camera's distance.
const RING_SHARE: f32 = 0.09;

/// The colour of the turning ring.
const RING_RGB: [f32; 3] = [0.95, 0.85, 0.45];

#[derive(Resource, Default)]
struct Dragging(Option<Drag>);

/// The game axes in ship terms, in the order of a `pos` triple (x starboard, y forward, z up): the panel's position boxes and the
/// arrows of the selected point use these names and [`axis_color`].
pub const AXIS_NAMES: [&str; 3] = ["starboard", "forward", "up"];

/// The colour of axis `i` (sRGB), the same for the arrow in the view and the position box in the panel.
pub fn axis_color(i: usize) -> [f32; 3] {
    [[0.95, 0.3, 0.3], [0.35, 0.9, 0.35], [0.4, 0.65, 1.0]][i.min(2)]
}

/// The game axes as Bevy vectors (x starboard, y forward, z up) and their colours.
const AXES: [(Vec3, Color); 3] = [(Vec3::X, Color::srgb(0.95, 0.3, 0.3)), (Vec3::NEG_Z, Color::srgb(0.35, 0.9, 0.35)), (Vec3::Y, Color::srgb(0.4, 0.65, 1.0))];

/// Flat-shaded triangle soup of a layer in Bevy axes: positions and one normal per vertex. Winding: the engine's (a, c, b) is
/// handled by the `conv` axis change, which flips handedness, so the triangle is emitted (a, c, b).
pub fn layer_mesh(layer: &Layer) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let (mut pos, mut nor) = (vec![], vec![]);
    for t in layer.tris.as_chunks::<9>().0 {
        let v = |i: usize| to_bevy([t[i], t[i + 1], t[i + 2]]);
        let (a, b, c) = (v(0), v(3), v(6));
        let n = (c - a).cross(b - a).normalize_or_zero();
        for p in [a, c, b] {
            pos.push(p.to_array());
            nor.push(n.to_array());
        }
    }
    (pos, nor)
}

/// The models of the mounted guns ([`super::guns::gun_parts`]), read off-thread and spawned again when the mounts or the models
/// change. Fixed guns are drawn too (they are part of the ship's look).
fn gun_meshes(
    mut commands: Commands,
    mut view: ResMut<ShipView>,
    old: Query<Entity, With<GunMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cache: Local<GunCache>,
) {
    view.gun_models.pump();
    let parts = super::guns::gun_parts(&view.points(), &view.ship, &view.guns);
    for p in &parts {
        view.gun_models.want(&p.model);
    }
    if parts == cache.parts && view.gun_models.rev == cache.rev {
        return;
    }
    cache.rev = view.gun_models.rev;
    for e in &old {
        commands.entity(e).despawn();
    }
    let material = cache
        .material
        .get_or_insert_with(|| materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.8, cull_mode: None, double_sided: true, ..default() }))
        .clone();
    for p in &parts {
        let Some(model) = view.gun_models.model(&p.model).filter(|m| m.triangle_count() > 0) else { continue };
        let handle = match cache.meshes.get(&p.model) {
            Some((m, h)) if std::sync::Arc::ptr_eq(m, model) => h.clone(),
            _ => {
                let h = meshes.add(crate::map::view3d::model_mesh(model));
                cache.meshes.insert(p.model.clone(), (model.clone(), h.clone()));
                h
            }
        };
        commands.spawn((GunMesh, Mesh3d(handle), MeshMaterial3d(material.clone()), p.tf));
    }
    cache.parts = parts;
}

/// The colour of a point by kind (crew places by crew kind), as sRGB.
pub fn kind_color(kind: Kind) -> [f32; 3] {
    match kind {
        Kind::Gun => [1.0, 0.45, 0.1],
        Kind::Engine => [1.0, 0.85, 0.2],
        Kind::Wake => [0.3, 0.8, 1.0],
        Kind::Flag => [0.9, 0.3, 0.9],
        Kind::TowTower | Kind::TowTowee => [0.6, 0.9, 0.3],
        Kind::Homing => [1.0, 0.2, 0.2],
        Kind::Boarding => [0.75, 0.75, 0.75],
        Kind::Crew(CrewKind::Walk) => [0.5, 0.7, 0.5],
        Kind::Crew(CrewKind::Gun) => [0.8, 0.55, 0.35],
        Kind::Crew(CrewKind::Post) => [0.55, 0.6, 0.9],
        Kind::Crew(CrewKind::Work) => [0.85, 0.8, 0.45],
        Kind::Crew(CrewKind::Climb) => [0.7, 0.5, 0.8],
        Kind::Crew(CrewKind::Count) => [0.6, 0.6, 0.6],
        Kind::Crew(CrewKind::Race) => [0.45, 0.75, 0.75],
    }
}

/// The colour of weapon bank `bank` (sRGB): the banks' hues spread around the circle, bright, so mounts of one bank share a colour
/// and neighbouring banks differ. Gun mounts whose bank the engine gives are drawn in it, and the details name the bank in it.
pub fn bank_color(bank: usize) -> [f32; 3] {
    let c = Color::hsl((30.0 + bank as f32 * 137.5) % 360.0, 0.85, 0.6).to_srgba();
    [c.red, c.green, c.blue]
}

/// `n + 1` points of a flat arc in the horizontal plane around `centre`, from `facing - arc/2` to `facing + arc/2` (Bevy axes;
/// `facing` is a horizontal-projected direction; positive angles turn to port, as a heading does).
pub fn arc_points(centre: Vec3, facing: Vec3, arc_deg: f32, radius: f32, n: usize) -> Vec<Vec3> {
    let flat = Vec3::new(facing.x, 0.0, facing.z).normalize_or(Vec3::NEG_Z);
    let half = arc_deg.to_radians() / 2.0;
    (0..=n.max(1)).map(|i| centre + Quat::from_rotation_y(-half + 2.0 * half * i as f32 / n.max(1) as f32) * flat * radius).collect()
}

/// The orbit's centre and a camera distance that frames the model, in Bevy axes. The centre is that of the box of the hit layers,
/// the part one edits (a base's scenery model reaches far below and beside its buildings); the distance takes in all that is drawn,
/// the `backdrop` too. Damage variants are left out; with no hit layer the backdrop alone is framed.
pub fn frame(facts: Option<&Facts>, backdrop: &[Layer]) -> (Vec3, f32) {
    let shown = |l: &&Layer| !is_damage_layer(&l.name);
    let layers: Vec<&Layer> = facts.iter().flat_map(|f| f.layers.iter()).filter(shown).collect();
    let behind: Vec<&Layer> = backdrop.iter().filter(shown).collect();
    let bounds = |ls: &[&Layer]| {
        ls.iter().fold(None, |acc: Option<([f64; 3], [f64; 3])>, l| {
            let (mut lo, mut hi) = acc.unwrap_or((l.aabb[0], l.aabb[1]));
            for k in 0..3 {
                lo[k] = lo[k].min(l.aabb[0][k]);
                hi[k] = hi[k].max(l.aabb[1][k]);
            }
            Some((lo, hi))
        })
    };
    let Some((lo, hi)) = bounds(&layers).or_else(|| bounds(&behind)) else { return (Vec3::ZERO, 40.0) };
    let centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    // the farthest corner of anything drawn from the centre
    let radius = layers
        .iter()
        .chain(&behind)
        .flat_map(|l| (0..8).map(move |c: usize| std::array::from_fn::<f64, 3, _>(|k| l.aabb[(c >> k) & 1][k])))
        .map(|p| (0..3).map(|k| (p[k] - centre[k]).powi(2)).sum::<f64>().sqrt())
        .fold(0.0, f64::max) as f32;
    (to_bevy(centre), (radius * 2.6).max(4.0))
}

fn setup(mut commands: Commands, mut gizmos: ResMut<GizmoConfigStore>) {
    // Points are inside the hull: draw them over it.
    let (points, _) = gizmos.config_mut::<DefaultGizmoConfigGroup>();
    points.depth_bias = -1.0;
    points.render_layers = RenderLayers::layer(LAYER);
    let (handles, _) = gizmos.config_mut::<HandleGizmos>();
    handles.depth_bias = -1.0;
    handles.render_layers = RenderLayers::layer(LAYER);
    handles.line.width = 4.0;
    // Below egui's camera (order 0), so the panels and labels stay on top; inactive until the tab is shown.
    // It sees the meshes (layer 0) and the view's gizmos (`LAYER`).
    commands.spawn((ShipCamera, Camera3d::default(), Camera { order: -1, is_active: false, ..default() }, Transform::default(), RenderLayers::from_layers(&[0, LAYER])));
    commands.spawn((DirectionalLight { illuminance: 9000.0, shadow_maps_enabled: false, ..default() }, Transform::from_xyz(-30.0, 60.0, 40.0).looking_at(Vec3::ZERO, Vec3::Y)));
}

/// New meshes when a model was loaded.
fn rebuild_meshes(
    mut commands: Commands,
    view: Res<ShipView>,
    mut orbit: ResMut<Orbit>,
    old: Query<Entity, With<HullMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if orbit.seen == view.generation && orbit.seen_damage == view.show_damage {
        return;
    }
    if orbit.seen != view.generation {
        let (target, dist) = frame(view.facts.as_ref(), &view.backdrop);
        (orbit.target, orbit.dist) = (target, dist);
    }
    orbit.seen = view.generation;
    orbit.seen_damage = view.show_damage;
    for e in &old {
        commands.entity(e).despawn();
    }
    let layers = view.facts.iter().flat_map(|f| f.layers.iter()).enumerate().map(|(i, l)| (i, l, false));
    for (i, layer, backdrop) in layers.chain(view.backdrop.iter().map(|l| (usize::MAX, l, true))) {
        let damage = is_damage_layer(&layer.name);
        if damage && !view.show_damage {
            continue;
        }
        let (pos, nor) = layer_mesh(layer);
        if pos.is_empty() {
            continue;
        }
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nor);
        // One colour per layer, spread around the hue circle.
        let color = if damage {
            Color::hsla(0.0, 0.5, 0.5, 0.3)
        } else if backdrop {
            Color::hsl(0.0, 0.0, 0.45)
        } else {
            Color::hsl((i as f32 * 47.0) % 360.0, 0.25, 0.62)
        };
        let alpha_mode = if damage { AlphaMode::Blend } else { AlphaMode::Opaque };
        let material = materials.add(StandardMaterial { base_color: color, perceptual_roughness: 0.9, cull_mode: None, double_sided: true, alpha_mode, ..default() });
        commands.spawn((HullMesh { layer: i, damage, backdrop, material: material.clone() }, Mesh3d(meshes.add(mesh)), MeshMaterial3d(material), Transform::default()));
    }
}

/// Orbit with the right or middle button, zoom with the wheel, and draw only in the central rect while the tab is shown.
fn camera(view: Res<ShipView>, mut orbit: ResMut<Orbit>, mut cam: Single<(&mut Camera, &mut Transform), With<ShipCamera>>) {
    let input = view.input;
    let (camera, tf) = &mut *cam;
    let Some((min, max)) = input.rect.filter(|(a, b)| b.x > a.x + 1.0 && b.y > a.y + 1.0) else {
        camera.is_active = false;
        return;
    };
    orbit.yaw -= input.orbit_drag.x * 0.008;
    orbit.pitch = (orbit.pitch + input.orbit_drag.y * 0.008).clamp(-1.5, 1.5);
    orbit.dist = (orbit.dist * (1.0 - input.scroll * 0.002)).clamp(1.0, 5000.0);
    let eye = orbit.target + Quat::from_rotation_y(orbit.yaw) * Quat::from_rotation_x(-orbit.pitch) * Vec3::Z * orbit.dist;
    **tf = Transform::from_translation(eye).looking_at(orbit.target, Vec3::Y);
    let s = input.pixels_per_point.max(0.1);
    camera.viewport = Some(Viewport {
        physical_position: UVec2::new((min.x * s) as u32, (min.y * s) as u32),
        physical_size: UVec2::new(((max.x - min.x) * s) as u32, ((max.y - min.y) * s) as u32),
        ..default()
    });
    camera.is_active = true;
}

/// Points as drawn: the dragged one at its preview place and turn.
fn shown_points(view: &ShipView, drag: &Dragging) -> Vec<Hardpoint> {
    let mut pts = view.shown();
    if let Some(d) = &drag.0
        && let Some(h) = pts.iter_mut().find(|h| h.kind == d.hp.kind && h.label == d.hp.label)
    {
        h.pos = d.current;
        if d.rot.is_some() {
            h.rot = d.rot;
        }
    }
    pts
}

/// Whether the selected point `h` has a turning ring: a gun mount (the view turns it by its heading).
fn has_ring(h: &Hardpoint) -> bool {
    h.kind == Kind::Gun
}

/// Hover, select, drag a handle, add on click. The panel recorded the pointer in `ShipView::input`.
fn interact(mut view: ResMut<ShipView>, mut drag: ResMut<Dragging>, orbit: Res<Orbit>, cam: Single<(&Camera, &GlobalTransform), With<ShipCamera>>) {
    let view = &mut *view;
    view.hover_label = None;
    view.hovered_layer = None;
    view.hovered_point = None;
    view.hovered_handle = None;
    view.handle_labels.clear();
    let input: ViewInput = view.input;
    let Some(_) = input.rect else {
        drag.0 = None;
        return;
    };
    let (camera, gt) = *cam;
    // Window coordinates (logical): Bevy 0.20's `viewport_to_world` / `world_to_viewport` subtract and add the viewport's origin
    // themselves, so the cursor is not made relative to the rect here (it was, and every ray was off by the side panel's width).
    let cursor = input.hover;
    let ray = cursor.and_then(|c| camera.viewport_to_world(gt, c).ok());
    let project = |p: Vec3| camera.world_to_viewport(gt, p).unwrap_or(Vec2::splat(f32::MAX / 4.0));
    let handle_len = orbit.dist * HANDLE_SHARE;
    let ring_r = orbit.dist * RING_SHARE;
    let axes = AXES.map(|(v, _)| v);

    if let Some(d) = drag.0.as_mut() {
        if let Some(c) = cursor {
            match d.handle {
                // along one axis only, never snapped back to the hull: the up arrow lifts the point above it or sinks it below
                Grip::Axis(a) => {
                    let dist = axis_drag(axes[a], d.start_cursor, c, project, to_bevy(d.start));
                    let mut g = d.start;
                    g[a] += dist as f64;
                    d.current = g;
                    view.hover_label = Some((c + Vec2::new(14.0, 14.0), format!("{} {:+.2} (now {:.2})", AXIS_NAMES[a], g[a] - d.start[a], g[a])));
                }
                Grip::Turn => {
                    let anchor = to_bevy(d.start);
                    if let Some(r) = ray
                        && let Some(hit) = ray_on_level(r.origin, *r.direction, anchor.y)
                        && let Some(h) = heading_from_dir(hit - anchor)
                    {
                        let mut rot = d.hp.rot.unwrap_or([0.0; 3]);
                        rot[0] = h;
                        d.rot = Some(rot);
                        view.hover_label = Some((c + Vec2::new(14.0, 14.0), format!("heading {:.0} degrees", h.to_degrees())));
                    }
                }
            }
        }
        if input.primary_released || !input.primary_down {
            let d = drag.0.take().expect("checked");
            let label = d.hp.label.clone();
            let result = match (d.handle, d.rot) {
                (Grip::Turn, Some(rot)) if Some(rot) != d.hp.rot => {
                    Some(set_heading(&view.ship, &d.hp, rot[0].to_degrees(), (view.picked_gun(), view.new_arc)).and_then(|e| view.commit(format!("Turn {label}"), e)))
                }
                (Grip::Axis(_), _) if d.current != d.start => {
                    Some(move_point(&view.ship, view.facts.as_ref(), &d.hp, d.current, (view.picked_gun(), view.new_arc)).and_then(|e| view.commit(format!("Move {label}"), e)))
                }
                _ => None,
            };
            match result {
                Some(Ok(())) => view.status = format!("{} {} {label}", if d.handle == Grip::Turn { "Turned" } else { "Moved" }, d.hp.kind.title()),
                Some(Err(e)) => view.status = e,
                None => {}
            }
        }
        return;
    }

    let points = shown_points(view, &drag);
    // the selected point's handles: where their names go, and whether the pointer is on one
    let selected = view.selected.as_ref().and_then(|(k, l)| points.iter().find(|h| h.kind == *k && h.label == *l)).filter(|h| !view.is_locked(h)).cloned();
    let mut on_handle = None;
    if let Some(h) = &selected {
        let anchor = to_bevy(h.pos);
        for (i, name) in AXIS_NAMES.iter().enumerate().filter(|_| !view.hide_labels) {
            view.handle_labels.push((project(anchor + axes[i] * handle_len * 1.08), name.to_string(), axis_color(i)));
        }
        if has_ring(h) && !view.hide_labels {
            view.handle_labels.push((project(anchor + Vec3::new(ring_r, 0.0, ring_r) * std::f32::consts::FRAC_1_SQRT_2), "turn".into(), RING_RGB));
        }
        on_handle = cursor.and_then(|c| pick_handle(c, project, anchor, axes, handle_len, has_ring(h).then_some(ring_r)));
    }
    view.hovered_handle = on_handle;
    let positions: Vec<[f64; 3]> = points.iter().map(|h| h.pos).collect();
    if let Some(ray) = ray {
        let (origin, dir) = (ray.origin, *ray.direction);
        view.hovered_point = pick_point(origin, dir, &positions, orbit.dist * 0.015);
        view.hovered_layer = view.facts.as_ref().and_then(|f| ray_hit_in_front(origin, dir, &f.layers, &view.backdrop)).map(|(i, _)| i);
        if let Some(c) = cursor.filter(|_| !view.hide_labels) {
            match (on_handle, view.hovered_point) {
                (Some(Grip::Axis(a)), _) => {
                    let what = ["port or starboard", "forward or aft", "up or down (above or below the hull)"][a];
                    view.hover_label = Some((c + Vec2::new(14.0, 14.0), format!("Drag to move it {what}")));
                }
                (Some(Grip::Turn), _) => view.hover_label = Some((c + Vec2::new(14.0, 14.0), "Drag around to turn the mount".into())),
                (None, Some(i)) => view.hover_label = Some((c + Vec2::new(12.0, 12.0), format!("{} {}", points[i].kind.title(), points[i].label))),
                (None, None) => {}
            }
        }
    }
    if !input.primary_pressed {
        return;
    }
    let (Some(ray), Some(c)) = (ray, cursor) else { return };
    if let Some(armed) = view.armed.clone() {
        let Some((_, hit)) = view.facts.as_ref().and_then(|f| ray_hit_in_front(ray.origin, *ray.direction, &f.layers, &view.backdrop)) else {
            view.status = "That click missed the hull: click on the ship itself (Esc stops placing).".into();
            return;
        };
        view.place_at(armed.kind, hit);
        return;
    }
    // A handle of the selected point first (its arrows stand out of the sphere), then the points themselves.
    if let (Some(h), Some(handle)) = (selected, on_handle) {
        drag.0 = Some(Drag { start: h.pos, current: h.pos, rot: None, hp: h, handle, start_cursor: c });
        return;
    }
    view.selected = view.hovered_point.map(|i| (points[i].kind, points[i].label.clone()));
}

/// The hovered layer's mesh is lighter.
fn highlight(view: Res<ShipView>, meshes: Query<&HullMesh>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for m in meshes.iter().filter(|m| !m.damage && !m.backdrop) {
        if let Some(mut mat) = materials.get_mut(&m.material) {
            let hovered = view.hovered_layer == Some(m.layer);
            let color = Color::hsl((m.layer as f32 * 47.0) % 360.0, if hovered { 0.8 } else { 0.25 }, if hovered { 0.7 } else { 0.62 });
            if mat.base_color != color {
                mat.base_color = color;
            }
        }
    }
}

/// Points, facings, arcs, tow line, selection handles.
fn draw(mut gizmos: Gizmos, mut handles: Gizmos<HandleGizmos>, view: Res<ShipView>, drag: Res<Dragging>, orbit: Res<Orbit>) {
    if view.input.rect.is_none() {
        return;
    }
    let pts = shown_points(&view, &drag);
    let unit = orbit.dist * 0.012;
    let len = orbit.dist * 0.1;
    let selected = view.selected.as_ref();
    for (i, h) in pts.iter().enumerate() {
        let p = to_bevy(h.pos);
        let bank = (h.kind == Kind::Gun).then(|| view.bank_of(&h.label)).flatten();
        let [r, g, b] = bank.map_or_else(|| kind_color(h.kind), bank_color);
        let mut color = Color::srgb(r, g, b);
        let is_selected = selected.is_some_and(|(k, l)| *k == h.kind && *l == h.label);
        if view.hovered_point == Some(i) || is_selected {
            color = color.lighter(0.3);
        }
        gizmos.sphere(p, if is_selected { unit * 1.5 } else { unit }, color).resolution(12);
        match h.kind {
            Kind::Gun => {
                if let Some(rot) = h.rot {
                    let f = facing(rot);
                    gizmos.line(p, p + f * len, color);
                    // PROVISIONAL: arcs are a provisional engine area; drawn flat around the facing, `arc_deg` wide in total.
                    if let Some(arc) = h.arc_deg.filter(|a| *a > 0.0) {
                        let arc_pts = arc_points(p, f, arc as f32, len * 1.5, 24);
                        gizmos.linestrip(arc_pts.iter().copied(), color.with_alpha(0.7));
                        gizmos.line(p, arc_pts[0], color.with_alpha(0.5));
                        gizmos.line(p, *arc_pts.last().expect("non-empty"), color.with_alpha(0.5));
                    }
                }
            }
            Kind::Engine | Kind::Wake => {
                // The port's heading is the yaw of its rot (rot[0]); no rot: aft, where an exhaust goes.
                let dir = h.rot.map_or(Vec3::Z, |r| facing([r[0], 0.0, 0.0]) * -1.0);
                gizmos.line(p, p + dir * len * 0.8, color);
            }
            Kind::Homing => {
                for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                    gizmos.line(p - axis * unit * 2.0, p + axis * unit * 2.0, color);
                }
            }
            _ => {}
        }
    }
    let tower = pts.iter().find(|h| h.kind == Kind::TowTower);
    let towee = pts.iter().find(|h| h.kind == Kind::TowTowee);
    if let (Some(a), Some(b)) = (tower, towee) {
        gizmos.line(to_bevy(a.pos), to_bevy(b.pos), Color::srgb(0.6, 0.9, 0.3));
    }
    // the selected point's handles: the arrow being dragged or under the pointer lighter, the others as they are
    if let Some(h) = selected.and_then(|(k, l)| pts.iter().find(|h| h.kind == *k && h.label == *l)).filter(|h| !view.is_locked(h)) {
        let anchor = to_bevy(h.pos);
        let active = drag.0.as_ref().map(|d| d.handle);
        let handle_len = orbit.dist * HANDLE_SHARE;
        let lit = |g: Grip| active == Some(g) || (active.is_none() && view.hovered_handle == Some(g));
        for (i, (axis, color)) in AXES.into_iter().enumerate() {
            handles.arrow(anchor, anchor + axis * handle_len, if lit(Grip::Axis(i)) { color.lighter(0.15) } else { color });
        }
        if has_ring(h) {
            let [r, g, b] = RING_RGB;
            let color = Color::srgb(r, g, b);
            handles.linestrip(ring_points(anchor, orbit.dist * RING_SHARE, 48), if lit(Grip::Turn) { color.lighter(0.15) } else { color });
        }
    }
}

/// Where a point comes from, for the panel: "ship.json" or the model node.
pub fn source_text(h: &Hardpoint) -> String {
    match &h.source {
        Source::Json(p) => format!("ship.json {p}"),
        Source::Model(n) => format!("model node {n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ship_view::points::fixtures::facts;

    #[test]
    fn a_layer_becomes_one_flat_shaded_triangle_in_bevy_axes() {
        let f = facts();
        let (pos, nor) = layer_mesh(&f.layers[0]);
        assert_eq!((pos.len(), nor.len()), (3, 3));
        // game (-1,0,0), (1,0,0), (0,0,1): the plane y = 0 of the game is Bevy z = 0
        assert!(pos.iter().all(|p| p[2] == 0.0));
        assert!(nor.iter().all(|n| n[0] == 0.0 && n[1] == 0.0 && n[2].abs() == 1.0), "{nor:?}");
        assert!(pos.contains(&[-1.0, 0.0, 0.0]) && pos.contains(&[0.0, 1.0, 0.0]));
    }

    #[test]
    fn the_triangle_faces_the_way_the_game_winding_says() {
        // The engine's winding is (a, c, b) of the game triangle: with the hull wall facing game -y (starboard-up triangle seen from
        // aft is counter-clockwise a, b, c in the game), the Bevy normal must be +z (toward the viewer at +z).
        let layer = Layer { name: "L".into(), aabb: [[0.0; 3]; 2], tris: vec![-1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0] };
        let (pos, nor) = layer_mesh(&layer);
        let n = Vec3::from(nor[0]);
        let (a, b, c) = (Vec3::from(pos[0]), Vec3::from(pos[1]), Vec3::from(pos[2]));
        assert!(((b - a).cross(c - a)).dot(n) > 0.0, "the emitted winding agrees with the normal");
    }

    #[test]
    fn colours_differ_by_kind_and_by_crew_kind() {
        let mut seen = std::collections::HashSet::new();
        for k in [Kind::Gun, Kind::Engine, Kind::Wake, Kind::Flag, Kind::TowTower, Kind::Homing, Kind::Boarding] {
            assert!(seen.insert(kind_color(k).map(f32::to_bits)), "{k:?}");
        }
        for c in CrewKind::ALL {
            assert!(seen.insert(kind_color(Kind::Crew(c)).map(f32::to_bits)), "{c:?}");
        }
        assert_eq!(kind_color(Kind::TowTower), kind_color(Kind::TowTowee));
    }

    #[test]
    fn neighbouring_banks_have_different_colours() {
        for b in 0..12 {
            assert_ne!(bank_color(b).map(f32::to_bits), bank_color(b + 1).map(f32::to_bits), "{b}");
            assert!(bank_color(b).iter().all(|c| (0.0..=1.0).contains(c)));
        }
    }

    #[test]
    fn an_arc_is_flat_symmetric_and_the_right_width() {
        let pts = arc_points(Vec3::new(1.0, 5.0, 2.0), Vec3::NEG_Z, 90.0, 2.0, 8);
        assert_eq!(pts.len(), 9);
        assert!(pts.iter().all(|p| p.y == 5.0 && ((*p - Vec3::new(1.0, 5.0, 2.0)).length() - 2.0).abs() < 1e-5));
        let (a, b) = (pts[0] - Vec3::new(1.0, 5.0, 2.0), pts[8] - Vec3::new(1.0, 5.0, 2.0));
        assert!((a.angle_between(b).to_degrees() - 90.0).abs() < 1e-3);
        assert!((pts[4] - Vec3::new(1.0, 5.0, 0.0)).length() < 1e-5, "the middle is along the facing");
    }

    #[test]
    fn framing_ignores_damage_variants_and_defaults_without_a_model() {
        assert_eq!(frame(None, &[]), (Vec3::ZERO, 40.0));
        let f = facts();
        let (c, d) = frame(Some(&f), &[]);
        assert!((c - to_bevy([0.0, 0.0, 0.5])).length() < 1e-5);
        assert!(d >= 4.0);
        let mut with_damage = facts();
        with_damage.layers.push(Layer { name: "HullDamage_Main".into(), aabb: [[100.0; 3], [200.0; 3]], tris: vec![] });
        assert_eq!(frame(Some(&with_damage), &[]), frame(Some(&f), &[]), "a damage variant does not move the frame");
        // the backdrop is drawn too, so it is framed: a crane far from the hit layers widens the frame, its damage variant does not
        let far = |name: &str| Layer { name: name.into(), aabb: [[100.0; 3], [101.0; 3]], tris: vec![] };
        assert_eq!(frame(Some(&f), &[far("HullDamage_Crane")]), frame(Some(&f), &[]));
        assert!(frame(Some(&f), &[far("Crane")]).1 > d);
        assert_ne!(frame(None, &[far("Crane")]), (Vec3::ZERO, 40.0), "a model with no hit layer is still framed");
        assert_eq!(frame(Some(&f), &[far("Crane")]).0, c, "the orbit turns around the hit layers, not the backdrop's box");
    }

    #[test]
    fn the_layer_count_does_not_count_damage_variants() {
        use super::super::layers_summary;
        assert_eq!(layers_summary(None, &[]), "0 layers");
        let mut f = facts();
        assert_eq!(layers_summary(Some(&f), &[]), "1 layer");
        let layer = |name: &str| Layer { name: name.into(), aabb: [[0.0; 3], [1.0; 3]], tris: vec![] };
        f.layers.extend([layer("Hull_Two"), layer("HullDamage_Main"), layer("HullDamage_Two")]);
        assert_eq!(layers_summary(Some(&f), &[]), "2 layers (+2 damage variants)");
        // a geometry.json without the model's damage variants: they are in the backdrop, still counted
        f.layers.truncate(2);
        assert_eq!(layers_summary(Some(&f), &[layer("HullDamage_Main"), layer("Crane")]), "2 layers (+1 damage variant)");
    }

    #[test]
    fn distance_to_a_segment_clamps_at_the_ends() {
        let (a, b) = (Vec2::ZERO, Vec2::new(10.0, 0.0));
        assert_eq!(distance_to_segment(Vec2::new(5.0, 3.0), a, b), 3.0);
        assert_eq!(distance_to_segment(Vec2::new(-4.0, 3.0), a, b), 5.0);
        assert_eq!(distance_to_segment(Vec2::new(1.0, 1.0), a, a), 2f32.sqrt());
    }
}
