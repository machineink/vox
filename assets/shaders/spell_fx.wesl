// Spell looks: one box per spell, and each pixel marches a ray through it, adding up the light the
// spell gives off and how much of the world behind it the spell hides. The box is `radius` metres
// either way of the centre; inside it positions are scaled to -1..1 (`q`), so every spell is drawn at
// the same proportions whatever its size. Kinds: 0 purple fireball, 1 magic missiles, 2 arcane nova,
// 3 frost burst, 4 poison cloud. Looks only (spell_fx.rs).

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{view, globals},
};

struct Spell {
    // xyz the middle in metres, w the radius in metres
    center: vec4<f32>,
    // xyz the way it travels, w the kind
    dir: vec4<f32>,
    // x a seed, y brightness
    look: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> spell: Spell;

fn hash31(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

fn hash33(p: vec3<f32>) -> vec3<f32> {
    return vec3(hash31(p), hash31(p + 17.7), hash31(p + 41.3));
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(mix(hash31(i), hash31(i + vec3(1.0, 0.0, 0.0)), u.x),
            mix(hash31(i + vec3(0.0, 1.0, 0.0)), hash31(i + vec3(1.0, 1.0, 0.0)), u.x), u.y),
        mix(mix(hash31(i + vec3(0.0, 0.0, 1.0)), hash31(i + vec3(1.0, 0.0, 1.0)), u.x),
            mix(hash31(i + vec3(0.0, 1.0, 1.0)), hash31(i + vec3(1.0, 1.0, 1.0)), u.x), u.y),
        u.z);
}

fn fbm(p0: vec3<f32>) -> f32 {
    var p = p0;
    var a = 0.5;
    var s = 0.0;
    for (var i = 0; i < 4; i++) {
        s += a * noise3(p);
        p = p * 2.03 + vec3(7.1, 3.3, 1.9);
        a *= 0.5;
    }
    return s;
}

// round points scattered through space, `lo` to `hi` picks how many show (not squares: each is a
// soft disc a little off its cell's middle)
fn dots(p: vec3<f32>, lo: f32, hi: f32) -> f32 {
    let c = floor(p);
    let f = fract(p) - 0.5 - (hash33(c + 5.0) - 0.5) * 0.45;
    return smoothstep(lo, hi, hash31(c)) * smoothstep(0.3, 0.0, length(f));
}

fn intersect_box(ro: vec3<f32>, rd: vec3<f32>, lo: vec3<f32>, hi: vec3<f32>) -> vec2<f32> {
    let inv = 1.0 / rd;
    let t0 = (lo - ro) * inv;
    let t1 = (hi - ro) * inv;
    let a = min(t0, t1);
    let b = max(t0, t1);
    return vec2(max(max(max(a.x, a.y), a.z), 0.0), min(min(b.x, b.y), b.z));
}

// arcane: black violet, purple, magenta, then a lilac white (above 1 is what the bloom picks up)
fn arcane(h: f32) -> vec3<f32> {
    let t = clamp(h, 0.0, 1.0);
    var c = mix(vec3(0.02, 0.0, 0.05), vec3(0.35, 0.04, 0.9), smoothstep(0.0, 0.35, t));
    c = mix(c, vec3(1.3, 0.22, 1.5), smoothstep(0.3, 0.65, t));
    return mix(c, vec3(3.0, 1.9, 3.6), smoothstep(0.6, 0.95, t));
}

// what a spot of the spell gives: x light-absorbing density, rgb the light it gives off
struct Sample {
    sigma: f32,
    glow: vec3<f32>,
    // extra light that does not hide anything (halos, sparks)
    halo: vec3<f32>,
};

fn fireball(q: vec3<f32>, t: f32, seed: f32) -> Sample {
    var s = Sample(0.0, vec3(0.0), vec3(0.0));
    let d = spell.dir.xyz;
    let h = d * 0.3;
    let r0 = 0.34;
    let v = q - h;
    let a = dot(v, d);
    let perp = length(v - a * d);
    let tail = clamp(-a / 0.75, 0.0, 1.0);
    let rad = r0 * mix(1.0, 0.18, tail);
    var body = perp / rad;
    if a > 0.0 {
        body = length(v) / r0;
    }
    let w = q * 5.0 + vec3(0.0, -t * 2.0, 0.0) - d * t * 3.5 + seed;
    let tb = fbm(w) * (0.6 + 0.9 * tail) + fbm(w * 2.1 + 3.0) * 0.35;
    var den = 1.0 - body + (tb - 0.55) * (0.9 + 0.6 * tail) - tail * 0.25;
    den = clamp(den * 1.6, 0.0, 1.0) * step(-0.95, a) * (1.0 - smoothstep(0.55, 1.0, tail));
    let heat = clamp(den * 0.85 + exp(-length(v) * 5.0) * 0.7 - tail * 0.3, 0.0, 1.0);
    s.sigma = den * 9.0;
    s.glow = arcane(heat) * den * 2.0;
    s.halo = vec3(0.5, 0.1, 0.9) * exp(-length(v) * 4.5) * 0.35;
    // sparks shed from the tail
    let sp = q * 14.0 - d * t * 5.0 + vec3(0.0, -t * 1.5, 0.0);
    let spark = dots(sp, 0.9, 0.97) * smoothstep(0.0, 0.6, tail) * (1.0 - tail * 0.5);
    s.halo += vec3(1.8, 0.6, 2.4) * spark * 0.6;
    return s;
}

fn missiles(q: vec3<f32>, t: f32, seed: f32) -> Sample {
    var s = Sample(0.0, vec3(0.0), vec3(0.0));
    let d = spell.dir.xyz;
    var side = normalize(cross(d, vec3(0.0, 1.0, 0.0)));
    if abs(d.y) > 0.95 {
        side = vec3(1.0, 0.0, 0.0);
    }
    let up = cross(side, d);
    for (var k = 0; k < 3; k++) {
        let fk = f32(k) - 1.0;
        let c = d * (0.45 - 0.17 * abs(fk)) + up * fk * 0.3 + side * fk * 0.12;
        let v = q - c;
        let a = dot(v, d);
        let tl = clamp(-a / 1.6, 0.0, 1.0);
        let perp = v - a * d;
        let ph = a * 14.0 - t * 9.0 + f32(k) * 2.1;
        let helix = (side * sin(ph) + up * cos(ph)) * 0.025 * tl;
        var tail = 0.0;
        if a < 0.0 {
            tail = 1.0 - tl;
        }
        let core = exp(-length(perp) * (14.0 + tl * 60.0)) * tail * 1.6;
        let spiral = exp(-length(perp - helix) * 45.0) * tail * 1.3;
        let head = exp(-length(v) * 24.0);
        let hot = clamp(head * 1.2 + core * 0.5, 0.0, 1.0);
        let col = mix(vec3(0.25, 0.55, 2.4), vec3(2.2, 3.0, 3.8), hot);
        s.halo += col * (head * 3.5 + core * 0.9 + spiral * 0.8);
        s.halo += vec3(0.25, 0.45, 1.2) * exp(-length(v) * 7.0) * 0.3;
    }
    return s;
}

fn nova(q: vec3<f32>, t: f32, seed: f32) -> Sample {
    var s = Sample(0.0, vec3(0.0), vec3(0.0));
    let phase = fract(t * 0.42);
    let r = length(q.xz);
    let hgt = q.y + 0.7;
    let ang = atan2(q.z, q.x);
    let rf = phase * 0.95;
    let n = fbm(vec3(q.x * 7.0, q.z * 7.0 + t * 0.7, t * 1.5 + seed));
    // the shock ring, a wall of light that rises and thins as it spreads
    let band = exp(-pow((r - rf) / (0.03 + 0.03 * phase), 2.0));
    let wall = band * smoothstep(0.0, 0.04, hgt) * exp(-hgt * (3.5 + 3.0 * phase)) * (0.6 + 0.9 * n) * (1.0 - phase * 0.8);
    // the flash of the cast at the middle, and the ring of runes it leaves, which stay a while
    let flash = exp(-r * 3.5) * exp(-hgt * 9.0) * (1.0 - smoothstep(0.0, 0.5, phase));
    let rune_r = 0.62;
    let rune = exp(-pow((r - rune_r) / 0.02, 2.0)) * (0.5 + 0.5 * sin(ang * 18.0 + t * 0.8)) * smoothstep(0.0, 0.02, hgt) * exp(-max(hgt, 0.0) * 35.0) * (0.75 + 0.25 * sin(t * 3.0));
    let rune2 = exp(-pow((r - 0.36) / 0.016, 2.0)) * smoothstep(-0.2, 0.4, sin(ang * 6.0 - t * 0.6)) * smoothstep(0.0, 0.02, hgt) * exp(-max(hgt, 0.0) * 35.0) * (0.75 + 0.25 * sin(t * 3.0 + 1.0));
    // motes lifted off the ground behind the ring
    let mp = vec3(q.x * 13.0, q.y * 11.0 - t * 2.0, q.z * 13.0);
    let mote = dots(mp, 0.93, 0.99) * smoothstep(0.0, 0.3, rf - r) * step(0.0, hgt) * exp(-hgt * 1.5);
    // a pillar of light where it was cast, which is what keeps it readable in daylight
    let pillar = exp(-pow(r / 0.05, 2.0)) * smoothstep(0.0, 0.04, hgt) * (1.0 - smoothstep(0.3, 1.5, hgt)) * (0.8 + 0.2 * sin(t * 6.0));
    s.sigma = wall * 0.35;
    s.glow = arcane(clamp(wall * 0.6 + flash * 0.3, 0.0, 1.0)) * (wall * 4.0 + flash * 2.0);
    s.halo = vec3(1.2, 0.4, 2.0) * (rune * 4.5 + rune2 * 3.4) + vec3(2.0, 1.4, 3.0) * mote * 0.6 + vec3(1.6, 0.8, 2.6) * pillar * 1.6;
    return s;
}

fn frost(q: vec3<f32>, t: f32, seed: f32) -> Sample {
    var s = Sample(0.0, vec3(0.0), vec3(0.0));
    let phase = fract(t * 0.38);
    let grow = smoothstep(0.0, 0.18, phase) * (1.0 - smoothstep(0.7, 1.0, phase));
    var crystal = 0.0;
    var edge = 0.0;
    for (var i = 0; i < 14; i++) {
        let fi = f32(i);
        let hv = hash33(vec3(fi, seed, 3.1));
        let axis = normalize(hv * 2.0 - 1.0 + vec3(0.0, 0.25, 0.0));
        let len = (0.45 + 0.45 * hash31(vec3(fi, 9.0, seed))) * grow;
        let along = dot(q, axis);
        let perp = length(q - along * axis);
        let width = 0.075 * (1.0 - along / max(len, 0.01));
        if along > 0.0 && along < len {
            let inside = 1.0 - smoothstep(width * 0.55, width, perp);
            crystal = max(crystal, inside);
            edge = max(edge, inside * smoothstep(0.35, 1.0, perp / max(width, 0.001)));
        }
    }
    let mist = fbm(q * 3.2 + vec3(0.0, -t * 0.5, 0.0) + seed) * exp(-length(q) * 2.2) * grow;
    s.sigma = crystal * 3.0 + mist * 0.8;
    s.glow = mix(vec3(0.25, 0.7, 1.3), vec3(1.8, 2.6, 3.2), edge) * crystal * 3.4;
    s.halo = vec3(0.2, 0.55, 1.1) * mist * 0.3 + vec3(0.5, 0.9, 1.6) * exp(-length(q) * 5.0) * grow * 0.4;
    let fl = dots(q * 16.0 + vec3(0.0, -t * 0.6, 0.0), 0.95, 0.99) * grow;
    s.halo += vec3(1.4, 1.9, 2.4) * fl * exp(-length(q));
    return s;
}

fn poison(q: vec3<f32>, t: f32, seed: f32) -> Sample {
    var s = Sample(0.0, vec3(0.0), vec3(0.0));
    let rise = vec3(0.0, -t * 0.55, 0.0);
    let warp = fbm(q * 1.7 + rise + seed) - 0.5;
    var p = q * vec3(1.0, 1.55, 1.0);
    p.y += 0.25;
    let n = fbm(q * 3.0 + rise + warp * 1.4 + seed);
    let d = clamp(1.0 - length(p) / 0.85 + (n - 0.5) * 1.3, 0.0, 1.0);
    let lit = clamp(0.35 + 0.65 * smoothstep(-0.4, 0.8, q.y + (n - 0.5) * 0.6), 0.0, 1.0);
    s.sigma = d * 7.0;
    s.glow = mix(vec3(0.02, 0.1, 0.02), vec3(0.35, 1.1, 0.12), lit) * d * 1.3;
    // bubbles that rise through it and pop bright
    let bp = vec3(q.x * 9.0, q.y * 9.0 - t * 1.8, q.z * 9.0);
    let bub = dots(bp, 0.93, 0.99) * smoothstep(0.1, 0.5, d);
    s.halo = vec3(0.8, 2.2, 0.35) * bub * 0.9 + vec3(0.1, 0.45, 0.05) * d * 0.15;
    return s;
}

// The effects below sit round a body about 1.8 m tall standing at the middle of the box, whose
// radius is the spell's (1.4 m for the auras): so the body is about 0.64 tall either way of the
// middle and 0.14 across, in these units.

// distance round a body, 1 at the surface of a tall ellipsoid that hugs it
fn body_e(q: vec3<f32>, wide: f32, tall: f32) -> f32 {
    return length(q * vec3(1.0 / wide, 1.0 / tall, 1.0 / wide));
}

fn aura(q: vec3<f32>, t: f32, seed: f32) -> Sample {
    var s = Sample(0.0, vec3(0.0), vec3(0.0));
    let e = body_e(q, 0.3, 0.72);
    // streams of energy that wind round the body as they rise
    let ang = atan2(q.z, q.x);
    let wind = vec3(cos(ang + q.y * 3.0 - t * 1.4), q.y * 4.0 - t * 1.8, sin(ang + q.y * 3.0 - t * 1.4));
    let n = fbm(wind * 2.2 + seed);
    let shell = exp(-pow((e - 1.0) / 0.2, 2.0));
    let wisp = shell * smoothstep(0.35, 0.8, n) * (1.0 - smoothstep(0.6, 1.0, abs(q.y) / 0.72));
    let heat = clamp(n * 1.2 - 0.1, 0.0, 1.0);
    s.sigma = wisp * 0.4;
    s.glow = mix(vec3(0.4, 0.15, 1.6), vec3(1.2, 2.6, 4.0), heat) * wisp * 3.2;
    s.halo = vec3(0.35, 0.18, 1.1) * exp(-pow((e - 1.0) / 0.5, 2.0)) * 0.22;
    // motes orbiting at different heights, and the ring they leave on the ground
    for (var k = 0; k < 7; k++) {
        let fk = f32(k);
        let a = t * (0.9 + 0.13 * fk) + fk * 2.4;
        let y = -0.6 + fract(t * (0.12 + 0.02 * fk) + fk * 0.31) * 1.3;
        let c = vec3(cos(a), y / 0.3 * 0.0 + 0.0, sin(a)) * 0.27 + vec3(0.0, y, 0.0);
        let d = length(q - c);
        s.halo += vec3(2.4, 1.8, 4.2) * exp(-d * 55.0) * 1.8 + vec3(0.6, 0.4, 1.6) * exp(-d * 14.0) * 0.12;
    }
    let ground = exp(-pow((length(q.xz) - 0.34) / 0.03, 2.0)) * exp(-abs(q.y + 0.65) * 40.0);
    s.halo += vec3(0.8, 0.5, 2.4) * ground * 1.2;
    return s;
}

fn halo_ring(q: vec3<f32>, t: f32, seed: f32) -> Sample {
    var s = Sample(0.0, vec3(0.0), vec3(0.0));
    let hy = 0.8 + 0.015 * sin(t * 2.0);
    let rr = 0.25;
    let d = length(vec2(length(q.xz) - rr, q.y - hy));
    let ang = atan2(q.z, q.x);
    // a bright thin ring, a soft glow round it, and a shimmer that runs round it
    let ring = exp(-pow(d / 0.022, 2.0));
    let glow = exp(-d * 6.0);
    let shimmer = 0.75 + 0.25 * sin(ang * 5.0 - t * 3.0);
    s.sigma = ring * 0.3;
    s.glow = vec3(4.2, 3.0, 1.1) * ring * shimmer * 2.4;
    s.halo = vec3(1.0, 0.65, 0.2) * glow * 0.7 * shimmer;
    // soft rays down from the ring, over the head and shoulders
    let rad = length(q.xz);
    let below = hy - q.y;
    let ray = exp(-pow(rad / (0.07 + max(below, 0.0) * 0.3), 2.0)) * smoothstep(0.0, 0.05, below) * exp(-below * 2.0);
    s.halo += vec3(1.0, 0.7, 0.3) * ray * 0.16;
    // sparks rising off the ring
    let sp = dots(vec3(q.x * 22.0, q.y * 22.0 - t * 2.5, q.z * 22.0), 0.93, 0.99) * exp(-pow(max(length(q.xz) - rr, 0.0) / 0.2, 2.0)) * smoothstep(hy - 0.02, hy + 0.05, q.y) * (1.0 - smoothstep(hy + 0.05, hy + 0.5, q.y));
    s.halo += vec3(3.0, 2.2, 0.8) * sp * 0.9;
    return s;
}

fn flame_aura(q: vec3<f32>, t: f32, seed: f32) -> Sample {
    var s = Sample(0.0, vec3(0.0), vec3(0.0));
    let e = body_e(q, 0.28, 0.7);
    let up01 = clamp((q.y + 0.7) / 1.4, 0.0, 1.0);
    let w = vec3(q.x * 4.5, q.y * 2.4 - t * 2.6, q.z * 4.5) + seed;
    let n = fbm(w) * 0.75 + fbm(w * 2.3 + 4.0) * 0.35;
    // a skin of fire that thickens towards the feet and breaks into tongues that rise
    let skin = exp(-pow((e - 1.05) / (0.25 + 0.2 * (1.0 - up01)), 2.0));
    var d = skin * smoothstep(0.38, 0.8, n + (1.0 - up01) * 0.25 - up01 * 0.1);
    d *= 1.0 - smoothstep(0.85, 1.1, up01);
    let heat = clamp(d * 1.1 + (1.0 - up01) * 0.3 - up01 * 0.3, 0.0, 1.0);
    s.sigma = d * 2.5;
    var col = mix(vec3(0.6, 0.06, 0.01), vec3(3.0, 0.9, 0.08), smoothstep(0.1, 0.55, heat));
    col = mix(col, vec3(5.0, 3.6, 1.6), smoothstep(0.6, 1.0, heat));
    s.glow = col * d * 1.7;
    s.halo = vec3(1.0, 0.3, 0.05) * exp(-pow((e - 1.0) / 0.6, 2.0)) * 0.1;
    // embers
    let ep = vec3(q.x * 16.0, q.y * 14.0 - t * 3.0, q.z * 16.0);
    s.halo += vec3(4.0, 1.6, 0.3) * dots(ep, 0.94, 0.99) * exp(-pow((e - 1.2) / 0.5, 2.0)) * 0.9;
    return s;
}

fn shield(q: vec3<f32>, t: f32, seed: f32) -> Sample {
    var s = Sample(0.0, vec3(0.0), vec3(0.0));
    let r = length(q);
    let rs = 0.78;
    let shell = exp(-pow((r - rs) / 0.018, 2.0));
    let n = q / max(r, 0.001);
    // hexagons on the sphere: a hex grid on the (longitude, latitude) plane, made round enough
    let lon = atan2(n.z, n.x);
    let lat = asin(clamp(n.y, -1.0, 1.0));
    let uv = vec2(lon * 3.2 * max(cos(lat), 0.25), lat * 4.0) * 1.6;
    let k = vec2(1.0, 1.7320508);
    let a = (uv % k) - k * 0.5;
    let b = ((uv - k * 0.5) % k) - k * 0.5;
    var g = b;
    if dot(a, a) < dot(b, b) {
        g = a;
    }
    let hex = max(abs(g.x) * 0.866 + abs(g.y) * 0.5, abs(g.y));
    let edge = smoothstep(0.38, 0.5, hex);
    // a ripple from an impact that travels over the surface, and then another
    let ph = fract(t * 0.35);
    let hit = normalize(vec3(0.6, 0.35, 0.7));
    let dist = acos(clamp(dot(n, hit), -1.0, 1.0));
    let ripple = exp(-pow((dist - ph * 2.6) / 0.16, 2.0)) * (1.0 - ph);
    s.sigma = shell * 0.5;
    let base = vec3(0.08, 0.5, 0.9) * 0.35;
    s.glow = (base + vec3(0.5, 1.8, 3.2) * edge * 0.9 + vec3(2.0, 3.4, 4.5) * ripple * 1.6) * shell * 2.4;
    s.halo = vec3(0.1, 0.45, 0.9) * exp(-pow((r - rs) / 0.25, 2.0)) * 0.1 + vec3(0.4, 1.0, 1.6) * ripple * exp(-pow((r - rs) / 0.1, 2.0)) * 0.3;
    return s;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let eye = view.world_position;
    let rd = normalize(in.world_position.xyz - eye);
    let radius = spell.center.w;
    let ro = (eye - spell.center.xyz) / radius;
    let hit = intersect_box(ro, rd, vec3(-1.0), vec3(1.0));
    if hit.x >= hit.y {
        discard;
    }
    let steps = 56;
    let dt = (hit.y - hit.x) / f32(steps);
    var t = hit.x + dt * hash31(vec3(in.position.xy, globals.time * 5.0));
    let time = globals.time;
    let kind = i32(spell.dir.w + 0.5);
    let seed = spell.look.x;

    var glow = vec3(0.0);
    var transmittance = 1.0;
    for (var i = 0; i < steps; i++) {
        if transmittance < 0.02 {
            break;
        }
        let q = ro + rd * t;
        var s = Sample(0.0, vec3(0.0), vec3(0.0));
        if kind == 0 {
            s = fireball(q, time, seed);
        } else if kind == 1 {
            s = missiles(q, time, seed);
        } else if kind == 2 {
            s = nova(q, time, seed);
        } else if kind == 3 {
            s = frost(q, time, seed);
        } else if kind == 5 {
            s = aura(q, time, seed);
        } else if kind == 6 {
            s = halo_ring(q, time, seed);
        } else if kind == 7 {
            s = flame_aura(q, time, seed);
        } else if kind == 8 {
            s = shield(q, time, seed);
        } else {
            s = poison(q, time, seed);
        }
        // nothing at the box's faces, so its edges never show
        var edge = 1.0 - smoothstep(0.72, 1.0, length(q));
        if kind == 2 {
            edge = 1.0 - smoothstep(0.82, 1.0, max(abs(q.x), max(abs(q.y), abs(q.z))));
        }
        s.sigma *= edge;
        s.glow *= edge;
        s.halo *= edge;
        let step_t = exp(-s.sigma * dt * 2.0);
        glow += transmittance * (s.glow * (0.4 + 0.6 * transmittance) + s.halo) * dt * 2.0;
        transmittance *= step_t;
        t += dt;
    }
    // light added over the frame, and shade taken from it (the poison cloud hides what is behind)
    return vec4(glow * spell.look.y, 1.0 - transmittance);
}
