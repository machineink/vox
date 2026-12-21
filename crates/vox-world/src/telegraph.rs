//! Telegraphs: where a wind-up will land, drawn on the ground as the top-down camera sees it
//! (docs/design/combat.md).
//!
//! A `CombatEvent::Telegraph` (and your own `Started` of an ability with a cast, when the world
//! sent no telegraph for it) becomes a ground-draped mesh: one quad over the top face of each block
//! column the shape covers, 2 cm above it, merged into a single [`Mesh`] with vertex colours (red,
//! with a brighter one-cell edge). There is no decal pass and no shader: nothing in this crate sets
//! up the depth prepass Bevy's forward decals read, so this needs nothing but an unlit, blended
//! `StandardMaterial`.
//!
//! The fill that grows from the caster's feet is a second mesh of the same cells, kept in
//! coordinates relative to the caster and scaled sideways about them by the `Transform`: nothing
//! is rewritten per frame. The low tiers skip it and keep the outline. Known limit: the scaling is
//! sideways only, so each column keeps its absolute height while the fill grows; on a slope a
//! quad can float above or hide under the ground until the scale reaches 1 (flat ground is exact).
//!
//! The footprint, the scan down for each column's top cell, the cap and the timing are plain
//! functions so they are tested without an app. Nothing here decides anything or sends anything.

use std::collections::HashSet;

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use vox_core::combat::{Who, ability, ability::builtin as abilities_builtin};
use vox_core::wire::{AGENT_UNITS, CombatEvent, TelegraphShape};

use crate::{
    client::WorldClient,
    combat::ClientCombat,
    combat_fx::unread,
    detail::{Detail, Profile},
};

/// Most telegraphs alive; a new one over the cap takes the place of the oldest.
pub const MAX_ALIVE: usize = 8;
/// How long a telegraph fades once its wind-up is over, in seconds.
const FADE_S: f64 = 0.15;
/// How far above a block's top face the quads sit, in metres, and how much higher the fill is.
const LIFT_M: f32 = 0.02;
const FILL_LIFT_M: f32 = 0.01;
/// The scan for a column's top starts this many cells above the caster's feet cell and looks at
/// most [`SCAN_DEPTH`] cells, so the surfaces found run from three blocks above the feet to two
/// below (a step up of three and a drop of two are followed).
const SCAN_UP: i32 = 2;
const SCAN_DEPTH: i32 = 6;
/// The largest shape drawn, in blocks. A wire shape is untrusted, so it is cut to this before any
/// loop runs: a disc this wide is about five thousand columns.
const MAX_RADIUS: f32 = 40.0;
const MAX_LINE_LEN: f32 = 200.0;
const MAX_LINE_W: f32 = 16.0;
/// A line is at least this wide, in blocks, so a diagonal one is still one piece.
const MIN_LINE_W: f32 = 1.5;
/// The smallest sideways scale the fill starts at, so it is never a degenerate mesh.
const FILL_MIN: f32 = 0.02;
/// The material's depth bias, so the blend never loses to the ground it lies on.
const DEPTH_BIAS: f32 = 2.0;

/// The area a telegraph covers, in blocks, from the caster's feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// a fan `deg` degrees wide out to `reach`, centred on the heading
    Arc { deg: f32, reach: f32 },
    /// a disc of radius `r`
    Circle { r: f32 },
    /// a strip `len` long ahead and `w` wide, centred on the heading
    Line { len: f32, w: f32 },
}

impl Shape {
    /// The shape a wire telegraph names: its sizes are in quarter blocks (`_x4`).
    pub fn from_wire(s: &TelegraphShape) -> Shape {
        let q = |v: u16| f32::from(v) / 4.0;
        match *s {
            TelegraphShape::Arc { deg, reach_x4 } => Shape::Arc { deg: f32::from(deg), reach: q(reach_x4) },
            TelegraphShape::Circle { r_x4 } => Shape::Circle { r: q(r_x4) },
            TelegraphShape::Line { len_x4, w_x4 } => Shape::Line { len: q(len_x4), w: q(w_x4) },
        }
    }

    /// The shape an ability's own definition draws, for `size` metres a block: its fan, or the
    /// straight path of a projectile (its drop under gravity is ignored). `None` for one that
    /// covers no ground (a single target, the user alone).
    pub fn from_ability(s: &ability::Shape, size: f32) -> Option<Shape> {
        let size = if size > 0.0 { size } else { vox_core::BLOCK_M };
        match *s {
            ability::Shape::Arc { deg, reach_m } => Some(Shape::Arc { deg, reach: reach_m / size }),
            ability::Shape::Projectile { radius_m, range_m, .. } => Some(Shape::Line { len: range_m / size, w: radius_m * 2.0 / size }),
            ability::Shape::Target { .. } | ability::Shape::SelfOnly => None,
        }
    }

    /// The shape cut to what is drawn, or `None` when a size is not a positive finite number.
    fn clamped(self) -> Option<Shape> {
        let ok = |v: f32| v.is_finite() && v > 0.0;
        match self {
            Shape::Arc { deg, reach } if ok(deg) && ok(reach) => Some(Shape::Arc { deg: deg.min(360.0), reach: reach.min(MAX_RADIUS) }),
            Shape::Circle { r } if ok(r) => Some(Shape::Circle { r: r.min(MAX_RADIUS) }),
            Shape::Line { len, w } if ok(len) && ok(w) => Some(Shape::Line { len: len.min(MAX_LINE_LEN), w: w.clamp(MIN_LINE_W, MAX_LINE_W) }),
            _ => None,
        }
    }

    /// The farthest the shape reaches from its origin in any direction, in blocks.
    fn extent(self) -> f32 {
        match self {
            Shape::Arc { reach, .. } => reach,
            Shape::Circle { r } => r,
            Shape::Line { len, .. } => len,
        }
    }

    /// Whether the point `(dx, dz)` blocks from the origin is in the shape when it faces `yaw`
    /// (radians, `geom::forward`'s heading: 0 is +z). The same test style as `geom::in_arc`.
    pub fn contains(self, yaw: f32, dx: f32, dz: f32) -> bool {
        self.probe(yaw).hit(dx, dz)
    }

    /// The shape with its heading's vector and fan angle worked out once, to test many points.
    fn probe(self, yaw: f32) -> Probe {
        let min_cos = match self {
            Shape::Arc { deg, .. } => (deg.to_radians() * 0.5).cos(),
            _ => 0.0,
        };
        Probe { shape: self, f: vox_core::combat::geom::forward(yaw), min_cos }
    }
}

/// A shape facing a heading, ready to test points against: the sine, cosine and half-angle's
/// cosine are not worked out again for each of a footprint's thousands of cells.
struct Probe {
    shape: Shape,
    f: [f32; 2],
    min_cos: f32,
}

impl Probe {
    fn hit(&self, dx: f32, dz: f32) -> bool {
        let f = self.f;
        let l2 = dx * dx + dz * dz;
        match self.shape {
            Shape::Circle { r } => l2 <= r * r,
            Shape::Arc { deg, reach } => {
                if l2 > reach * reach {
                    return false;
                }
                if deg >= 360.0 || l2 <= 1e-12 {
                    return true;
                }
                // strictly inside: a column exactly on a fan edge would be counted whole on both
                // edges of an axis-aligned fan, which a fair count would count half of
                (dx * f[0] + dz * f[1]) / l2.sqrt() > self.min_cos
            }
            Shape::Line { len, w } => {
                let (along, across) = (dx * f[0] + dz * f[1], dx * f[1] - dz * f[0]);
                (0.0..=len).contains(&along) && across.abs() <= w / 2.0
            }
        }
    }
}

/// The block columns (x, z) the shape covers from `origin` (blocks, x and z) facing `yaw`: those
/// whose middle is inside it. Empty for a shape that is not drawable.
pub fn footprint(shape: Shape, yaw: f32, origin: [f32; 2]) -> Vec<[i32; 2]> {
    let Some(shape) = shape.clamped() else { return Vec::new() };
    if !yaw.is_finite() || !origin.iter().all(|v| v.is_finite()) {
        return Vec::new();
    }
    let probe = shape.probe(yaw);
    candidates(shape, &probe, origin).into_iter().filter(|[x, z]| probe.hit(*x as f32 + 0.5 - origin[0], *z as f32 + 0.5 - origin[1])).collect()
}

/// The columns worth testing for a (clamped) shape, in x then z order with none twice. A fan's and
/// a disc's are the square of their reach. A line's are those round points spaced along it, not
/// the square of its length, which for a long slanted line is mostly empty.
fn candidates(shape: Shape, probe: &Probe, origin: [f32; 2]) -> Vec<[i32; 2]> {
    let mut out = Vec::new();
    match shape {
        Shape::Line { len, w } => {
            // a column's middle is within `w / 2` across the line and a quarter block (half a
            // sample step) along it of some sample, so within `d` of it on each axis
            let d = w / 2.0 + 0.25;
            let steps = (len / 0.5).ceil() as u32;
            for i in 0..=steps {
                let t = (i as f32 * 0.5).min(len);
                let p = [origin[0] + probe.f[0] * t, origin[1] + probe.f[1] * t];
                let (x0, x1) = ((p[0] - d - 0.5).ceil() as i32, (p[0] + d - 0.5).floor() as i32);
                let (z0, z1) = ((p[1] - d - 0.5).ceil() as i32, (p[1] + d - 0.5).floor() as i32);
                for x in x0..=x1 {
                    for z in z0..=z1 {
                        out.push([x, z]);
                    }
                }
            }
            out.sort_unstable();
            out.dedup();
        }
        _ => {
            let e = shape.extent();
            let (x0, x1) = ((origin[0] - e).floor() as i32, (origin[0] + e).ceil() as i32);
            let (z0, z1) = ((origin[1] - e).floor() as i32, (origin[1] + e).ceil() as i32);
            for x in x0..=x1 {
                for z in z0..=z1 {
                    out.push([x, z]);
                }
            }
        }
    }
    out
}

/// The height of the top solid cell in the column `(x, z)`, scanning down from `from_y` for at
/// most [`SCAN_DEPTH`] cells. A cell with another solid one above it is no top (a wall or a
/// ceiling, not ground to draw on), so the column has none.
pub fn top_cell(solid: &impl Fn([i32; 3]) -> bool, x: i32, z: i32, from_y: i32) -> Option<i32> {
    let y = (0..SCAN_DEPTH).map(|i| from_y - i).find(|&y| solid([x, y, z]))?;
    (!solid([x, y + 1, z])).then_some(y)
}

/// One column the telegraph lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    pub x: i32,
    pub z: i32,
    /// the cell whose top face it lies over
    pub top: i32,
    /// a column with a neighbour (of four) the telegraph does not cover
    pub edge: bool,
}

/// The columns of `shape` with their tops, for a caster whose feet are at `feet` (blocks): the
/// footprint, each column laid on its top cell, those with none left out, and the edge marked.
pub fn drape(shape: Shape, yaw: f32, feet: [f32; 3], solid: &impl Fn([i32; 3]) -> bool) -> Vec<Column> {
    let from_y = feet[1].floor() as i32 + SCAN_UP;
    let tops: Vec<([i32; 2], i32)> = footprint(shape, yaw, [feet[0], feet[2]])
        .into_iter()
        .filter_map(|[x, z]| top_cell(solid, x, z, from_y).map(|y| ([x, z], y)))
        .collect();
    let set: HashSet<[i32; 2]> = tops.iter().map(|(c, _)| *c).collect();
    tops.into_iter()
        .map(|([x, z], top)| {
            let edge = [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|d| !set.contains(&[x + d[0], z + d[1]]));
            Column { x, z, top, edge }
        })
        .collect()
}

/// Quads as plain vectors: four vertices and six indices a column.
#[derive(Debug, Default, PartialEq)]
pub struct Quads {
    pub pos: Vec<[f32; 3]>,
    pub col: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
}

impl Quads {
    /// A [`Mesh`] of them, facing up.
    fn into_mesh(self) -> Mesh {
        let nrm = vec![[0.0, 1.0, 0.0]; self.pos.len()];
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// One quad for each column, `lift_m` above its top face, in metres of `size` a block, with
/// positions relative to `origin` (blocks, x and z) so the mesh can be moved and scaled about the
/// caster. `colour` is linear RGBA by column.
pub fn quads(cols: &[Column], size: f32, origin: [f32; 2], lift_m: f32, colour: impl Fn(&Column) -> [f32; 4]) -> Quads {
    let mut q = Quads::default();
    for c in cols {
        let y = (c.top + 1) as f32 * size + lift_m;
        let (x0, x1) = ((c.x as f32 - origin[0]) * size, ((c.x + 1) as f32 - origin[0]) * size);
        let (z0, z1) = ((c.z as f32 - origin[1]) * size, ((c.z + 1) as f32 - origin[1]) * size);
        let base = q.pos.len() as u32;
        q.pos.extend([[x0, y, z0], [x0, y, z1], [x1, y, z1], [x1, y, z0]]);
        q.col.extend([colour(c); 4]);
        q.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    q
}

/// Linear RGBA of an sRGB colour, which is what a vertex colour is read as.
fn linear(r: f32, g: f32, b: f32, a: f32) -> [f32; 4] {
    Color::srgba(r, g, b, a).to_linear().to_f32_array()
}

/// How far along a telegraph is: `grow` (0 to 1) is how much of the fill has come out from the
/// caster, `alpha` (0 to 1) how much of the whole shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phase {
    pub grow: f32,
    pub alpha: f32,
}

/// Where a telegraph born at `born` that winds up for `secs` is at `now`, or `None` once it has
/// faded (or when a time is not finite).
pub fn phase(born: f64, secs: f64, now: f64) -> Option<Phase> {
    if !born.is_finite() || !secs.is_finite() || !now.is_finite() {
        return None;
    }
    let age = (now - born).max(0.0);
    let secs = secs.max(0.0);
    if age >= secs + FADE_S {
        return None;
    }
    let grow = if secs > 0.0 { (age / secs).min(1.0) as f32 } else { 1.0 };
    let alpha = if age <= secs { 1.0 } else { (1.0 - (age - secs) / FADE_S) as f32 };
    Some(Phase { grow, alpha })
}

/// A telegraph alive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Live {
    pub entity: Entity,
    pub born: f64,
    pub secs: f64,
}

/// The telegraphs alive, oldest first, and how many events have been read.
#[derive(Resource, Default)]
pub struct Telegraphs {
    /// how many events have been read, in [`ClientCombat::pushed`]'s count
    seen: u64,
    live: Vec<Live>,
}

impl Telegraphs {
    /// Keep `l`. Returns the entities to despawn: the oldest, when there would be more than `cap`.
    pub fn add(&mut self, l: Live, cap: usize) -> Vec<Entity> {
        self.live.push(l);
        let over = self.live.len().saturating_sub(cap.max(1));
        self.live.drain(..over).map(|o| o.entity).collect()
    }

    /// Forget the ones that have faded by `now`; returns their entities to despawn.
    pub fn expire(&mut self, now: f64) -> Vec<Entity> {
        let mut gone = Vec::new();
        self.live.retain(|l| {
            let alive = phase(l.born, l.secs, now).is_some();
            if !alive {
                gone.push(l.entity);
            }
            alive
        });
        gone
    }

    /// How many are alive.
    pub fn len(&self) -> usize {
        self.live.len()
    }

    /// Whether none is alive.
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }
}

/// The root of a telegraph: the outline, at the caster's feet. Its material is shared with the fill.
#[derive(Component)]
struct Outline {
    born: f64,
    secs: f64,
    material: Handle<StandardMaterial>,
}

/// The fill, a child of the outline, scaled sideways from 0 to 1 over the wind-up.
#[derive(Component)]
struct Fill {
    born: f64,
    secs: f64,
}

/// One telegraph to draw.
struct Want {
    shape: Shape,
    yaw: f32,
    /// the caster's feet, in blocks
    feet: [f32; 3],
    secs: f64,
    born: f64,
    /// your own cast, drawn in a cooler colour than a danger
    mine: bool,
}

/// The heading of a wire yaw (256 steps of a turn) in radians.
fn wire_yaw(yaw: u8) -> f32 {
    f32::from(yaw) * std::f32::consts::TAU / 256.0
}

/// The heading from `feet` toward `aim` (blocks), or 0 when the aim is straight above or below.
fn heading_to(feet: [f32; 3], aim: [f32; 3]) -> f32 {
    let (dx, dz) = (aim[0] - feet[0], aim[2] - feet[2]);
    if dx * dx + dz * dz > 1e-4 { dx.atan2(dz) } else { 0.0 }
}

/// Whether this profile draws only the outline.
fn low_tier(profile: Profile) -> bool {
    matches!(profile, Profile::Browser | Profile::Mobile | Profile::Deck)
}

/// Reads the events not yet read and draws a telegraph for each `Telegraph`. Your own `Started`
/// with a cast is drawn from the ability's definition (so a ranger sees the line of a power shot)
/// unless a `Telegraph` follows it in the same batch, which then shows the world's own.
fn take_telegraphs(
    w: Res<WorldClient>,
    combat: Res<ClientCombat>,
    mut state: ResMut<Telegraphs>,
    detail: Option<Res<Detail>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    let n = unread(combat.pushed, state.seen, combat.events.len());
    state.seen = combat.pushed;
    if n == 0 {
        return;
    }
    let size = if w.block_size() > 0.0 { w.block_size() } else { vox_core::BLOCK_M };
    let mut wants: Vec<Want> = Vec::new();
    // your own cast waiting to see whether the world sends its telegraph (hiding it behind a
    // later `Telegraph` is a stand-in: B12 decides whether the world sends yours at all)
    let mut own: Option<Want> = None;
    for (t, ev) in combat.events.iter().skip(combat.events.len() - n) {
        match ev {
            CombatEvent::Started { who: Who::Player(p), id, cast_x10 } if *cast_x10 > 0 && w.you == Some(*p) => {
                let shape = abilities_builtin().get(id).and_then(|d| Shape::from_ability(&d.shape, size));
                let feet = w.body.pos;
                own = shape.map(|shape| Want { shape, yaw: heading_to(feet, combat.last_aim), feet, secs: f64::from(*cast_x10) / 10.0, born: *t, mine: true });
            }
            CombatEvent::Telegraph { shape, at, yaw, secs_x10, .. } => {
                own = None;
                let u = AGENT_UNITS as f32;
                wants.push(Want {
                    shape: Shape::from_wire(shape),
                    yaw: wire_yaw(*yaw),
                    feet: at.map(|v| v as f32 / u),
                    secs: f64::from(*secs_x10) / 10.0,
                    born: *t,
                    mine: false,
                });
            }
            _ => {}
        }
    }
    wants.extend(own);
    // only the newest few can stay alive, so a long list never builds meshes it would throw away
    let skip = wants.len().saturating_sub(MAX_ALIVE);
    wants.drain(..skip);
    if wants.is_empty() {
        return;
    }
    let outline_only = detail.is_some_and(|d| low_tier(d.profile));
    let solid = |c: [i32; 3]| w.pick_solid_at(c);
    for want in wants {
        let cols = drape(want.shape, want.yaw, want.feet, &solid);
        if cols.is_empty() {
            continue;
        }
        let spawned = spawn(&want, &cols, size, outline_only, &mut meshes, &mut materials, &mut commands);
        for gone in state.add(Live { entity: spawned, born: want.born, secs: want.secs }, MAX_ALIVE) {
            commands.entity(gone).try_despawn();
        }
    }
}

/// Makes the entities of one telegraph and returns its root.
fn spawn(want: &Want, cols: &[Column], size: f32, outline_only: bool, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, commands: &mut Commands) -> Entity {
    let origin = [want.feet[0], want.feet[2]];
    // blue-white for your own cast, red for a danger
    let (body, edge, fill) = if want.mine {
        (linear(0.5, 0.8, 1.0, 0.35), linear(0.75, 0.92, 1.0, 0.8), linear(0.4, 0.7, 1.0, 0.35))
    } else {
        (linear(1.0, 0.1, 0.08, 0.35), linear(1.0, 0.45, 0.3, 0.8), linear(1.0, 0.1, 0.08, 0.35))
    };
    let outline = meshes.add(quads(cols, size, origin, LIFT_M, |c| if c.edge { edge } else { body }).into_mesh());
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        depth_bias: DEPTH_BIAS,
        ..default()
    });
    let root = commands
        .spawn((
            Mesh3d(outline),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(origin[0] * size, 0.0, origin[1] * size),
            NotShadowCaster,
            Outline { born: want.born, secs: want.secs, material: material.clone() },
            Name::new("telegraph"),
        ))
        .id();
    if !outline_only {
        let mesh = meshes.add(quads(cols, size, origin, FILL_LIFT_M + LIFT_M, |_| fill).into_mesh());
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_scale(Vec3::new(FILL_MIN, 1.0, FILL_MIN)),
            NotShadowCaster,
            Fill { born: want.born, secs: want.secs },
            ChildOf(root),
            Name::new("telegraph fill"),
        ));
    }
    root
}

/// Grows each fill, fades each telegraph that is over and despawns the ones that have faded.
fn run_telegraphs(
    w: Res<WorldClient>,
    mut state: ResMut<Telegraphs>,
    outlines: Query<&Outline>,
    mut fills: Query<(&Fill, &mut Transform)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    let now = w.now();
    for gone in state.expire(now) {
        commands.entity(gone).try_despawn();
    }
    for o in &outlines {
        let Some(p) = phase(o.born, o.secs, now) else { continue };
        // only the fade changes the material
        if p.alpha < 1.0
            && let Some(mut m) = materials.get_mut(&o.material)
        {
            m.base_color = Color::srgba(1.0, 1.0, 1.0, p.alpha);
        }
    }
    for (f, mut tf) in &mut fills {
        let Some(p) = phase(f.born, f.secs, now) else { continue };
        let k = p.grow.max(FILL_MIN);
        if tf.scale.x != k {
            tf.scale = Vec3::new(k, 1.0, k);
        }
    }
}

/// Draws the telegraphs.
pub struct TelegraphPlugin;

impl Plugin for TelegraphPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Telegraphs>().add_systems(Update, (take_telegraphs, run_telegraphs).chain().after(crate::client::receive));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: f32 = 0.25;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn within(got: usize, want: f32, tol: f32) -> bool {
        (got as f32 - want).abs() <= want * tol
    }

    #[test]
    fn telegraph_arc_cells_match_the_analytic_area() {
        // a 90 degree fan 2.5 m out at 0.25 m blocks: 10 blocks, a quarter of a disc
        let want = std::f32::consts::PI * 100.0 / 4.0;
        for yaw in [0.0f32, 0.4, 1.3, 2.6, -2.0] {
            for origin in [[0.0, 0.0], [0.5, 0.5], [0.3, 0.8], [-7.2, 12.9]] {
                let n = footprint(Shape::Arc { deg: 90.0, reach: 2.5 / SIZE }, yaw, origin).len();
                assert!(within(n, want, 0.10), "yaw {yaw} at {origin:?}: {n} cells, want {want}");
            }
        }
    }

    #[test]
    fn telegraph_circle_and_line_cells_match_their_areas() {
        let slam = Shape::from_ability(&ability::Shape::Arc { deg: 360.0, reach_m: 3.0 }, SIZE).unwrap();
        let n = footprint(slam, 0.0, [0.3, 0.7]).len();
        assert!(within(n, std::f32::consts::PI * 144.0, 0.05), "slam: {n}");
        let n = footprint(Shape::Circle { r: 5.0 }, 0.0, [0.0, 0.0]).len();
        assert!(within(n, std::f32::consts::PI * 25.0, 0.1), "circle: {n}");
        for yaw in [0.0f32, 0.7, 1.9] {
            let n = footprint(Shape::Line { len: 20.0, w: 4.0 }, yaw, [0.4, 0.6]).len();
            assert!(within(n, 80.0, 0.1), "line at {yaw}: {n}");
        }
    }

    #[test]
    fn telegraph_arc_points_along_its_heading() {
        // yaw 0 faces +z: no cell of a narrow fan is behind the caster, and one of 90 degrees at
        // yaw pi/2 lies on the +x side
        let behind = footprint(Shape::Arc { deg: 60.0, reach: 8.0 }, 0.0, [0.5, 0.5]).into_iter().filter(|c| c[1] < 0).count();
        assert_eq!(behind, 0);
        let cells = footprint(Shape::Arc { deg: 90.0, reach: 8.0 }, std::f32::consts::FRAC_PI_2, [0.5, 0.5]);
        assert!(!cells.is_empty() && cells.iter().all(|c| c[0] >= 0), "east only");
    }

    #[test]
    fn telegraph_wire_sizes_are_quarter_blocks() {
        assert_eq!(Shape::from_wire(&TelegraphShape::Arc { deg: 90, reach_x4: 12 }), Shape::Arc { deg: 90.0, reach: 3.0 });
        assert_eq!(Shape::from_wire(&TelegraphShape::Circle { r_x4: 20 }), Shape::Circle { r: 5.0 });
        assert_eq!(Shape::from_wire(&TelegraphShape::Line { len_x4: 40, w_x4: 4 }), Shape::Line { len: 10.0, w: 1.0 });
        assert!((wire_yaw(64) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
    }

    #[test]
    fn telegraph_ability_shapes_come_from_the_definition() {
        let a = abilities_builtin();
        let slam = a.get("slam").unwrap();
        assert_eq!(Shape::from_ability(&slam.shape, SIZE), Some(Shape::Arc { deg: 360.0, reach: 12.0 }));
        let shot = a.get("power_shot").unwrap();
        match Shape::from_ability(&shot.shape, SIZE) {
            Some(Shape::Line { len, w }) => assert!((len - 200.0).abs() < 1e-3 && (w - 1.2).abs() < 1e-3, "{len} {w}"),
            other => panic!("power shot: {other:?}"),
        }
        assert_eq!(Shape::from_ability(&ability::Shape::SelfOnly, SIZE), None);
        assert_eq!(Shape::from_ability(&ability::Shape::Target { reach_m: 2.0 }, SIZE), None);
    }

    #[test]
    fn telegraph_a_long_line_tests_few_cells() {
        // the ranger's power shot: a 200 block line. Its candidates run along the line, not over
        // a 400 block square (160,000 cells), whichever way it points.
        let shot = Shape::from_ability(&abilities_builtin().get("power_shot").unwrap().shape, SIZE).unwrap().clamped().unwrap();
        for yaw in [0.0f32, 0.5, std::f32::consts::FRAC_PI_4, 2.2, -1.0] {
            let tested = candidates(shot, &shot.probe(yaw), [0.3, 0.7]).len();
            assert!(tested <= 3000, "yaw {yaw}: {tested} cells tested");
            // and none of the line's own columns is left out
            let kept = footprint(shot, yaw, [0.3, 0.7]).len();
            assert!(kept > 0 && kept <= tested);
        }
    }

    #[test]
    fn telegraph_line_candidates_miss_no_column_of_the_line() {
        // against the whole box, the same columns
        for (len, w, yaw) in [(20.0f32, 4.0f32, 0.7f32), (50.0, 1.5, 2.4), (9.0, 6.0, -0.3), (30.0, 1.5, std::f32::consts::FRAC_PI_4)] {
            let shape = Shape::Line { len, w };
            let origin = [0.37f32, -0.61];
            let got = footprint(shape, yaw, origin);
            let mut brute = Vec::new();
            for x in -80..=80 {
                for z in -80..=80 {
                    if shape.contains(yaw, x as f32 + 0.5 - origin[0], z as f32 + 0.5 - origin[1]) {
                        brute.push([x, z]);
                    }
                }
            }
            assert_eq!(got, brute, "len {len} w {w} yaw {yaw}");
        }
    }

    #[test]
    fn telegraph_a_wild_shape_is_cut_to_a_bounded_footprint() {
        let huge = Shape::from_wire(&TelegraphShape::Circle { r_x4: u16::MAX });
        assert!(footprint(huge, 0.0, [0.0, 0.0]).len() < 6000);
        let long = Shape::from_wire(&TelegraphShape::Line { len_x4: u16::MAX, w_x4: u16::MAX });
        assert!(footprint(long, 0.3, [0.0, 0.0]).len() < 4000);
        assert!(footprint(Shape::Circle { r: f32::NAN }, 0.0, [0.0, 0.0]).is_empty());
        assert!(footprint(Shape::Circle { r: 3.0 }, f32::INFINITY, [0.0, 0.0]).is_empty());
        assert!(footprint(Shape::Arc { deg: 0.0, reach: 3.0 }, 0.0, [0.0, 0.0]).is_empty());
    }

    /// Terrain that climbs a block every three columns east: the top solid cell of column x is
    /// `x / 3`, and nothing is below -20.
    fn stairs(c: [i32; 3]) -> bool {
        c[1] <= c[0].div_euclid(3) && c[1] >= -20
    }

    #[test]
    fn telegraph_top_cell_follows_stepped_ground() {
        // the scan starts two cells above the feet cell, here y = 0 so from 2
        for x in 0..=6 {
            assert_eq!(top_cell(&stairs, x, 5, 2), Some(x.div_euclid(3)), "column {x}");
        }
        // a column whose ground is more than six cells below the start has no top
        let deep = |c: [i32; 3]| c[1] <= -10;
        assert_eq!(top_cell(&deep, 0, 0, 2), None);
        // exactly at the reach of the scan: cells 2 down to -3 are looked at
        let far = |c: [i32; 3]| c[1] <= -3;
        assert_eq!(top_cell(&far, 0, 0, 2), Some(-3));
        let farther = |c: [i32; 3]| c[1] <= -4;
        assert_eq!(top_cell(&farther, 0, 0, 2), None);
        // a wall: solid at the start and above it, so no ground to lie on
        let wall = |c: [i32; 3]| c[1] <= 8;
        assert_eq!(top_cell(&wall, 0, 0, 2), None);
    }

    #[test]
    fn telegraph_drape_lays_columns_on_their_tops_and_marks_the_edge() {
        let flat = |c: [i32; 3]| c[1] < 0;
        let cols = drape(Shape::Circle { r: 3.0 }, 0.0, [0.5, 0.0, 0.5], &flat);
        assert!(cols.iter().all(|c| c.top == -1));
        assert!(cols.iter().any(|c| c.edge) && cols.iter().any(|c| !c.edge));
        // the middle column is not an edge; a column on the rim is
        assert!(!cols.iter().find(|c| c.x == 0 && c.z == 0).unwrap().edge);
        assert!(cols.iter().find(|c| c.x == 3 && c.z == 0).unwrap().edge);
        // a column over a hole (no ground in reach) is left out
        let holed = |c: [i32; 3]| c[1] < 0 && !(c[0] == 1 && c[2] == 0 && c[1] > -20);
        let with_hole = drape(Shape::Circle { r: 3.0 }, 0.0, [0.5, 0.0, 0.5], &holed);
        assert_eq!(with_hole.len() + 1, cols.len());
    }

    #[test]
    fn telegraph_quads_sit_above_the_top_face_relative_to_the_caster() {
        let cols = [Column { x: 3, z: -2, top: 4, edge: true }];
        let q = quads(&cols, SIZE, [2.0, -2.0], LIFT_M, |c| if c.edge { [1.0; 4] } else { [0.0; 4] });
        assert_eq!(q.pos.len(), 4);
        assert_eq!(q.idx, vec![0, 1, 2, 0, 2, 3]);
        let y = 5.0 * SIZE + LIFT_M;
        assert!(q.pos.iter().all(|p| (p[1] - y).abs() < 1e-6));
        assert_eq!(q.pos[0], [0.25, y, 0.0]);
        assert_eq!(q.pos[2], [0.5, y, 0.25]);
        assert!(q.col.iter().all(|c| *c == [1.0; 4]));
    }

    #[test]
    fn telegraph_phase_grows_then_fades_then_ends() {
        let p = phase(10.0, 0.8, 10.4).unwrap();
        assert!((p.grow - 0.5).abs() < 1e-6 && p.alpha == 1.0);
        let p = phase(10.0, 0.8, 10.8 + 0.075).unwrap();
        assert_eq!(p.grow, 1.0);
        assert!((p.alpha - 0.5).abs() < 1e-4, "{}", p.alpha);
        assert_eq!(phase(10.0, 0.8, 10.8 + FADE_S), None);
        assert_eq!(phase(10.0, 0.0, 10.0).unwrap().grow, 1.0, "no wind-up: whole at once");
        assert_eq!(phase(10.0, 0.8, f64::NAN), None);
        assert_eq!(phase(10.0, 0.8, 9.0).unwrap().grow, 0.0, "not yet born: nothing out");
    }

    #[test]
    fn telegraph_cap_replaces_the_oldest_and_expiry_follows_the_fade() {
        let mut t = Telegraphs::default();
        for i in 0..MAX_ALIVE as u32 {
            assert!(t.add(Live { entity: e(i + 1), born: f64::from(i), secs: 100.0 }, MAX_ALIVE).is_empty());
        }
        assert_eq!(t.len(), MAX_ALIVE);
        let dropped = t.add(Live { entity: e(99), born: 20.0, secs: 100.0 }, MAX_ALIVE);
        assert_eq!(dropped, vec![e(1)], "the oldest goes");
        assert_eq!(t.len(), MAX_ALIVE);
        // nothing has ended yet
        assert!(t.expire(25.0).is_empty());
        // one that ends: born 0, 1 s, gone at 1.15
        let mut t = Telegraphs::default();
        t.add(Live { entity: e(1), born: 0.0, secs: 1.0 }, MAX_ALIVE);
        t.add(Live { entity: e(2), born: 0.5, secs: 1.0 }, MAX_ALIVE);
        assert!(t.expire(1.1).is_empty(), "still fading");
        assert_eq!(t.expire(1.2), vec![e(1)]);
        assert_eq!(t.len(), 1);
        assert_eq!(t.expire(2.0), vec![e(2)]);
        assert!(t.is_empty());
    }

    #[test]
    fn telegraph_low_tiers_skip_the_fill() {
        assert!(low_tier(Profile::Browser) && low_tier(Profile::Mobile) && low_tier(Profile::Deck));
        assert!(!low_tier(Profile::Desktop) && !low_tier(Profile::High));
    }

    #[test]
    fn telegraph_heading_turns_toward_the_aim() {
        assert_eq!(heading_to([0.0; 3], [0.0, 0.0, 5.0]), 0.0);
        assert!((heading_to([0.0; 3], [5.0, 0.0, 0.0]) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(heading_to([1.0, 0.0, 1.0], [1.0, 9.0, 1.0]), 0.0, "straight up");
    }
}
