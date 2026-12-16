//! Drawing the night forest: ground, trees, the keeper, shades, light and glow.

use crate::sim::*;
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation};
use macroquad::prelude::*;

/// World units shown top to bottom.
pub const VIEW_H: f32 = 840.0;

const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
}
"#;

const FRAGMENT: &str = r#"#version 100
varying lowp vec4 color;
varying lowp vec2 uv;
uniform sampler2D Texture;
void main() {
    gl_FragColor = color * texture2D(Texture, uv);
}
"#;

pub struct Assets {
    pub light: Texture2D,
    pub ground: Texture2D,
    pub additive: Material,
    pub multiply: Material,
    pub light_rt: Option<RenderTarget>,
    rt_size: (u32, u32),
}

fn material(blend: BlendState) -> Material {
    load_material(
        ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT },
        MaterialParams {
            pipeline_params: PipelineParams { color_blend: Some(blend), ..Default::default() },
            ..Default::default()
        },
    )
    .expect("shader")
}

impl Default for Assets {
    fn default() -> Self {
        Self::new()
    }
}

impl Assets {
    pub fn new() -> Assets {
        let light = {
            let n = 256u16;
            let mut img = Image::gen_image_color(n, n, BLANK);
            for y in 0..n {
                for x in 0..n {
                    let d = vec2(x as f32 + 0.5, y as f32 + 0.5) / n as f32 * 2.0 - Vec2::ONE;
                    let r = d.length().min(1.0);
                    let a = (1.0 - r * r).powf(1.3);
                    img.set_pixel(x as u32, y as u32, Color::new(1.0, 1.0, 1.0, a));
                }
            }
            let t = Texture2D::from_image(&img);
            t.set_filter(FilterMode::Linear);
            t
        };
        let ground = Texture2D::from_image(&ground_image(512));
        ground.set_filter(FilterMode::Linear);
        Assets {
            light,
            ground,
            additive: material(BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::One)),
            multiply: material(BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::DestinationColor), BlendFactor::Zero)),
            light_rt: None,
            rt_size: (0, 0),
        }
    }

    fn light_target(&mut self) -> RenderTarget {
        // Half resolution: light is soft anyway.
        let size = ((screen_width() / 2.0).max(1.0) as u32, (screen_height() / 2.0).max(1.0) as u32);
        if self.rt_size != size || self.light_rt.is_none() {
            let rt = render_target(size.0, size.1);
            rt.texture.set_filter(FilterMode::Linear);
            self.light_rt = Some(rt);
            self.rt_size = size;
        }
        self.light_rt.clone().unwrap()
    }
}

/// Tileable mossy forest floor.
fn ground_image(n: u16) -> Image {
    let mut img = Image::gen_image_color(n, n, BLACK);
    let noise = |x: f32, y: f32, period: i32, salt: u64| -> f32 {
        let (xi, yi) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - xi as f32, y - yi as f32);
        let h = |a: i32, b: i32| (cell_hash(a.rem_euclid(period), b.rem_euclid(period), salt) >> 40) as f32 / (1u64 << 24) as f32;
        let s = |t: f32| t * t * (3.0 - 2.0 * t);
        let (sx, sy) = (s(fx), s(fy));
        let a = h(xi, yi) + (h(xi + 1, yi) - h(xi, yi)) * sx;
        let b = h(xi, yi + 1) + (h(xi + 1, yi + 1) - h(xi, yi + 1)) * sx;
        a + (b - a) * sy
    };
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            let mut f = 0.0;
            let mut amp = 0.5;
            for (o, period) in [4, 8, 16, 32, 64].iter().enumerate() {
                f += amp * noise(u * *period as f32, v * *period as f32, *period, o as u64);
                amp *= 0.5;
            }
            let dirt = noise(u * 6.0, v * 6.0, 6, 77);
            let moss = Color::new(0.30 + 0.16 * f, 0.40 + 0.18 * f, 0.20 + 0.08 * f, 1.0);
            let soil = Color::new(0.44 + 0.12 * f, 0.35 + 0.09 * f, 0.24 + 0.06 * f, 1.0);
            let m = ((dirt - 0.55) * 5.0).clamp(0.0, 1.0);
            let c = Color::new(
                moss.r + (soil.r - moss.r) * m,
                moss.g + (soil.g - moss.g) * m,
                moss.b + (soil.b - moss.b) * m,
                1.0,
            );
            img.set_pixel(x as u32, y as u32, c);
        }
    }
    img
}

// ---------------------------------------------------------------- effects

#[derive(Clone, Copy)]
pub struct Particle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub life: f32,
    pub max: f32,
    pub size: f32,
    pub color: Color,
    pub glow: bool,
    pub rise: f32,
}

pub struct Banner {
    pub text: String,
    pub life: f32,
    pub color: Color,
}

#[derive(Default)]
pub struct Fx {
    pub parts: Vec<Particle>,
    pub shake: f32,
    pub hurt: f32,
    pub flash: f32,
    pub banners: Vec<Banner>,
    pub rng_state: u64,
}

impl Fx {
    fn r(&mut self) -> f32 {
        self.rng_state = self.rng_state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.rng_state >> 40) as f32 / (1u64 << 24) as f32
    }
    fn rr(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.r()
    }
    fn dir(&mut self) -> Vec2 {
        let a = self.rr(0.0, std::f32::consts::TAU);
        vec2(a.cos(), a.sin())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn emit(&mut self, pos: Vec2, n: usize, speed: (f32, f32), life: (f32, f32), size: (f32, f32), color: Color, glow: bool, rise: f32) {
        if self.parts.len() > 3000 {
            return;
        }
        for _ in 0..n {
            let v = self.dir() * self.rr(speed.0, speed.1);
            let l = self.rr(life.0, life.1);
            let s = self.rr(size.0, size.1);
            self.parts.push(Particle { pos, vel: v, life: l, max: l, size: s, color, glow, rise });
        }
    }

    pub fn banner(&mut self, text: &str, color: Color) {
        self.banners.push(Banner { text: text.into(), life: 3.0, color });
    }

    pub fn update(&mut self, dt: f32) {
        for p in &mut self.parts {
            p.pos += p.vel * dt;
            p.vel *= (1.0 - dt * 2.5).max(0.0);
            p.vel.y -= p.rise * dt;
            p.life -= dt;
        }
        self.parts.retain(|p| p.life > 0.0);
        self.shake = (self.shake - dt * 2.5).max(0.0);
        self.hurt = (self.hurt - dt * 2.0).max(0.0);
        self.flash = (self.flash - dt * 1.5).max(0.0);
        for b in &mut self.banners {
            b.life -= dt;
        }
        self.banners.retain(|b| b.life > 0.0);
    }

    /// Ambient effects that come from the world state every frame.
    pub fn ambient(&mut self, sim: &Sim, dt: f32, time: f32) {
        let burning: Vec<Vec2> = sim.enemies.iter().filter(|e| e.burning).map(|e| e.pos).collect();
        for p in burning {
            if self.r() < dt * 7.0 {
                let jitter = self.dir() * self.rr(0.0, 10.0);
                self.emit(p + jitter, 1, (5.0, 20.0), (0.4, 0.9), (1.5, 3.0), Color::new(1.0, 0.5, 0.15, 1.0), true, 40.0);
            }
        }
        for (p, _) in sim.burning_braziers() {
            if self.r() < dt * 40.0 {
                let jitter = vec2(self.rr(-9.0, 9.0), self.rr(-4.0, 4.0));
                self.emit(p + jitter, 1, (5.0, 25.0), (0.4, 1.0), (3.0, 6.0), Color::new(1.0, 0.55, 0.15, 1.0), true, 90.0);
            }
        }
        // The lantern's own sparks.
        if self.r() < dt * 4.0 {
            let l = lantern_pos(sim, time);
            self.emit(l, 1, (3.0, 12.0), (0.3, 0.7), (1.0, 2.0), Color::new(1.0, 0.75, 0.3, 1.0), true, 30.0);
        }
    }

    pub fn react(&mut self, ev: &Ev, sim: &Sim) {
        match ev {
            Ev::Hit(p) => self.emit(*p, 4, (40.0, 140.0), (0.15, 0.35), (1.5, 2.5), Color::new(1.0, 0.85, 0.5, 1.0), true, 0.0),
            Ev::Kill(p, k) => {
                let big = matches!(k, Kind::Brute | Kind::Hollow);
                let n = if big { 40 } else { 12 };
                self.emit(*p, n, (20.0, 90.0), (0.5, 1.2), (5.0, if big { 16.0 } else { 9.0 }), Color::new(0.07, 0.04, 0.1, 0.8), false, 35.0);
                self.emit(*p, n / 2, (40.0, 160.0), (0.3, 0.8), (1.5, 3.0), Color::new(1.0, 0.55, 0.2, 1.0), true, 20.0);
                if *k == Kind::Hollow {
                    self.shake = 1.0;
                    self.flash = 0.8;
                    self.banner("The Hollow King is banished", Color::new(1.0, 0.85, 0.5, 1.0));
                }
            }
            Ev::Flare(_) => {
                self.shake = self.shake.max(0.35);
                self.flash = self.flash.max(0.25);
            }
            Ev::Hurt => {
                self.hurt = 1.0;
                self.shake = self.shake.max(0.25);
            }
            Ev::BrazierLit(p) => {
                self.emit(*p, 60, (60.0, 260.0), (0.5, 1.2), (2.0, 5.0), Color::new(1.0, 0.6, 0.2, 1.0), true, 60.0);
                self.flash = self.flash.max(0.3);
                self.banner("Brazier lit: oil refilled", Color::new(1.0, 0.75, 0.4, 1.0));
            }
            Ev::Burst(p, r) => {
                let n = (*r / 6.0) as usize;
                self.emit(*p, n, (r * 1.2, r * 2.2), (0.15, 0.35), (2.0, 3.5), Color::new(1.0, 0.45, 0.1, 1.0), true, 0.0);
            }
            Ev::Swarm => self.banner("A swarm closes in", Color::new(0.75, 0.6, 1.0, 1.0)),
            Ev::BossSpawn => {
                self.shake = 0.8;
                self.banner("The Hollow King rises", Color::new(1.0, 0.35, 0.3, 1.0));
            }
            Ev::LevelUp => {
                self.emit(sim.pos, 30, (60.0, 200.0), (0.4, 0.9), (2.0, 4.0), Color::new(1.0, 0.85, 0.4, 1.0), true, 0.0);
            }
            _ => {}
        }
    }
}

pub fn lantern_pos(sim: &Sim, time: f32) -> Vec2 {
    let side = vec2(-sim.facing.y, sim.facing.x);
    sim.pos + sim.facing * 9.0 + side * 8.0 + vec2(0.0, (time * 3.0).sin() * 1.0)
}

// ---------------------------------------------------------------- the scene

pub struct View {
    pub center: Vec2,
    pub w: f32,
    pub h: f32,
}

impl View {
    pub fn new(center: Vec2) -> View {
        let h = VIEW_H;
        let w = h * screen_width() / screen_height().max(1.0);
        View { center, w, h }
    }
    pub fn lo(&self) -> Vec2 {
        self.center - vec2(self.w, self.h) / 2.0
    }
    pub fn hi(&self) -> Vec2 {
        self.center + vec2(self.w, self.h) / 2.0
    }
    fn camera(&self, rt: Option<RenderTarget>) -> Camera2D {
        let flip = if rt.is_some() { 1.0 } else { -1.0 };
        Camera2D {
            target: self.center,
            zoom: vec2(2.0 / self.w, flip * 2.0 / self.h),
            render_target: rt,
            ..Default::default()
        }
    }
    pub fn to_screen(&self, p: Vec2) -> Vec2 {
        (p - self.lo()) / vec2(self.w, self.h) * vec2(screen_width(), screen_height())
    }
}

/// How much moonlight there is: deep night, brightening toward dawn.
pub fn ambient(sim: &Sim, after_dawn: f32) -> Color {
    let night = Color::new(0.16, 0.18, 0.30, 1.0);
    let early = Color::new(0.30, 0.24, 0.30, 1.0);
    let day = Color::new(1.0, 0.95, 0.88, 1.0);
    let k = ((sim.t - (DAWN - 75.0)) / 75.0).clamp(0.0, 1.0);
    let k = k * k;
    let c = lerp_color(night, early, k);
    lerp_color(c, day, (after_dawn / 3.0).clamp(0.0, 1.0))
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    Color::new(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t)
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

/// Draws the whole world view to the screen.
pub fn world(assets: &mut Assets, sim: &mut Sim, fx: &Fx, view: &View, time: f32, after_dawn: f32) {
    sim.forest.ensure(view.lo() - Vec2::splat(80.0), view.hi() + Vec2::splat(80.0));
    let shake = if fx.shake > 0.0 {
        vec2((time * 91.0).sin(), (time * 77.0).cos()) * fx.shake * fx.shake * 9.0
    } else {
        Vec2::ZERO
    };
    let view = View { center: view.center + shake, w: view.w, h: view.h };

    // 1. The light map.
    let rt = assets.light_target();
    set_camera(&view.camera(Some(rt.clone())));
    clear_background(ambient(sim, after_dawn));
    // Painted over as well: the clear alone doesn't always reach the target.
    let (lo, hi) = (view.lo() - Vec2::splat(50.0), view.hi() + Vec2::splat(50.0));
    draw_rectangle(lo.x, lo.y, hi.x - lo.x, hi.y - lo.y, ambient(sim, after_dawn));
    gl_use_material(&assets.additive);
    let flicker = 1.0 + 0.025 * (time * 13.0).sin() + 0.02 * (time * 7.3).sin();
    // A dead lantern gives no light.
    let lit = if sim.outcome == Outcome::Dead { 0.0 } else { 1.0 };
    let r = sim.light_radius() * flicker * lit;
    let lp = lantern_pos(sim, time);
    light(assets, lp, r * 1.25, Color::new(1.0, 0.78, 0.5, 1.0));
    light(assets, lp, r * 0.6, Color::new(0.8, 0.65, 0.45, 1.0));
    for (p, left) in sim.burning_braziers() {
        let k = (left / 8.0).min(1.0);
        let f = 1.0 + 0.04 * (time * 11.0 + p.x).sin();
        light(assets, p, 170.0 * f * (0.5 + 0.5 * k), Color::new(1.0, 0.6, 0.3, 0.95));
    }
    for e in sim.embers.iter().take(160) {
        light(assets, e.pos, 34.0, Color::new(1.0, 0.5, 0.2, 0.5));
    }
    for ring in &sim.rings {
        let k = 1.0 - ring.r / ring.max_r;
        light(assets, ring.pos, ring.r * 1.2, Color::new(1.0, 0.85, 0.6, 0.8 * k));
    }
    for b in &sim.bolts {
        light(assets, b.pos, 40.0, Color::new(1.0, 0.9, 0.5, 0.6));
    }
    for m in sim.moth_positions() {
        light(assets, m, 55.0, Color::new(0.7, 1.0, 0.6, 0.55));
    }
    for p in fx.parts.iter().filter(|p| p.glow && p.size > 2.5).take(300) {
        light(assets, p.pos, p.size * 6.0, with_alpha(p.color, 0.25 * p.life / p.max));
    }
    each_shroom(sim, &view, |pos, hue| light(assets, pos, 46.0, Color::new(0.3 * hue, 0.75, 0.9, 0.45)));
    if fx.flash > 0.0 {
        light(assets, sim.pos, 900.0, Color::new(1.0, 0.9, 0.7, fx.flash * 0.6));
    }
    gl_use_default_material();

    if let Ok(path) = std::env::var("EMBERWAKE_LIGHTMAP") {
        if time > 0.0 {
            rt.texture.get_texture_data().export_png(&path);
        }
    }
    // 2. The scene, in full colour.
    set_camera(&view.camera(None));
    clear_background(BLACK);
    ground(assets, &view);
    details(&view, time);
    braziers(sim, &view, time);
    for e in &sim.embers {
        draw_circle(e.pos.x, e.pos.y, 3.0, Color::new(1.0, 0.55, 0.2, 1.0));
    }
    for p in fx.parts.iter().filter(|p| !p.glow) {
        let k = p.life / p.max;
        draw_circle(p.pos.x, p.pos.y, p.size * (1.5 - 0.5 * k), with_alpha(p.color, p.color.a * k));
    }
    for e in &sim.enemies {
        shade(e, sim.pos, time);
    }
    keeper(sim, time);
    trees(sim, &view);

    // 3. Darkness over everything.
    set_default_camera();
    gl_use_material(&assets.multiply);
    draw_texture_ex(&rt.texture, 0.0, 0.0, WHITE, DrawTextureParams { dest_size: Some(vec2(screen_width(), screen_height())), ..Default::default() });
    gl_use_default_material();

    // 4. Things that glow in the dark.
    set_camera(&view.camera(None));
    gl_use_material(&assets.additive);
    glow(assets, lp, 26.0, Color::new(1.0, 0.75, 0.35, 0.9 * lit));
    glow(assets, lp, 70.0 * flicker, Color::new(1.0, 0.55, 0.2, 0.25 * lit));
    glow(assets, lp, r * 0.8, Color::new(1.0, 0.6, 0.25, 0.10));
    for e in &sim.embers {
        let pulse = 0.7 + 0.3 * (time * 6.0 + e.pos.x * 0.1).sin();
        glow(assets, e.pos, 14.0, Color::new(1.0, 0.5, 0.15, 0.8 * pulse));
    }
    for e in &sim.enemies {
        eyes(assets, e, sim.pos, time);
    }
    for ring in &sim.rings {
        let k = 1.0 - ring.r / ring.max_r;
        draw_poly_lines(ring.pos.x, ring.pos.y, 64, ring.r, 0.0, 10.0 * k + 2.0, Color::new(1.0, 0.8, 0.45, 0.8 * k));
        draw_poly_lines(ring.pos.x, ring.pos.y, 64, ring.r * 0.93, 0.0, 4.0, Color::new(1.0, 0.95, 0.8, 0.5 * k));
    }
    for b in &sim.bolts {
        let tail = b.pos - b.vel.normalize_or_zero() * 22.0;
        draw_line(tail.x, tail.y, b.pos.x, b.pos.y, 3.0, Color::new(1.0, 0.8, 0.4, 0.7));
        glow(assets, b.pos, 18.0, Color::new(1.0, 0.95, 0.7, 0.9));
    }
    for (i, m) in sim.moth_positions().into_iter().enumerate() {
        let flap = (time * 28.0 + i as f32).sin().abs();
        glow(assets, m, 22.0, Color::new(0.75, 1.0, 0.55, 0.7));
        draw_ellipse(m.x - 4.0, m.y, 5.0 * flap + 1.0, 3.5, 0.0, Color::new(0.9, 1.0, 0.8, 0.8));
        draw_ellipse(m.x + 4.0, m.y, 5.0 * flap + 1.0, 3.5, 0.0, Color::new(0.9, 1.0, 0.8, 0.8));
    }
    for p in fx.parts.iter().filter(|p| p.glow) {
        let k = p.life / p.max;
        draw_circle(p.pos.x, p.pos.y, p.size * (0.5 + 0.5 * k), with_alpha(p.color, k));
    }
    each_shroom(sim, &view, |pos, hue| {
        let pulse = 0.6 + 0.4 * (time * 1.7 + pos.x * 0.01).sin();
        glow(assets, pos, 16.0, Color::new(0.3 * hue, 0.8, 1.0, 0.5 * pulse));
    });
    for (p, _) in sim.burning_braziers() {
        glow(assets, p - vec2(0.0, 6.0), 40.0, Color::new(1.0, 0.55, 0.2, 0.7));
    }
    // Unlit braziers call softly, so they can be found in the dark.
    for c in sim.forest.around(view.lo(), view.hi()) {
        if let Some(b) = c.brazier {
            if b.fire == Fire::Unlit {
                let pulse = 0.5 + 0.5 * (time * 2.5).sin();
                glow(assets, b.pos, 34.0 + 8.0 * pulse, Color::new(0.4, 0.7, 1.0, 0.25 + 0.2 * pulse));
            }
        }
    }
    gl_use_default_material();
    set_default_camera();
}

fn light(assets: &Assets, p: Vec2, r: f32, c: Color) {
    draw_texture_ex(&assets.light, p.x - r, p.y - r, c, DrawTextureParams { dest_size: Some(Vec2::splat(r * 2.0)), ..Default::default() });
}

fn glow(assets: &Assets, p: Vec2, r: f32, c: Color) {
    light(assets, p, r, c);
}

fn ground(assets: &Assets, view: &View) {
    let tile = 512.0;
    let lo = view.lo();
    let hi = view.hi();
    let (x0, y0) = ((lo.x / tile).floor() as i32, (lo.y / tile).floor() as i32);
    let (x1, y1) = ((hi.x / tile).floor() as i32, (hi.y / tile).floor() as i32);
    for ty in y0..=y1 {
        for tx in x0..=x1 {
            draw_texture_ex(
                &assets.ground,
                tx as f32 * tile,
                ty as f32 * tile,
                WHITE,
                DrawTextureParams { dest_size: Some(Vec2::splat(tile + 0.5)), ..Default::default() },
            );
        }
    }
}

const DETAIL: f32 = 56.0;

fn for_cells(view: &View, size: f32, mut f: impl FnMut(i32, i32, u64)) {
    let lo = view.lo() - Vec2::splat(size);
    let hi = view.hi() + Vec2::splat(size);
    for y in (lo.y / size).floor() as i32..=(hi.y / size).floor() as i32 {
        for x in (lo.x / size).floor() as i32..=(hi.x / size).floor() as i32 {
            f(x, y, cell_hash(x, y, 4242));
        }
    }
}

fn cell_point(x: i32, y: i32, h: u64, size: f32) -> Vec2 {
    vec2(x as f32 + (h & 0xff) as f32 / 255.0, y as f32 + ((h >> 8) & 0xff) as f32 / 255.0) * size
}

/// Glowing mushrooms, here and there.
fn each_shroom(_sim: &Sim, view: &View, mut f: impl FnMut(Vec2, f32)) {
    for_cells(view, 150.0, |x, y, h| {
        if (h >> 20) % 100 < 7 {
            let p = cell_point(x, y, h, 150.0);
            f(p, ((h >> 30) % 100) as f32 / 100.0);
        }
    });
}

fn details(view: &View, time: f32) {
    for_cells(view, DETAIL, |x, y, h| {
        let p = cell_point(x, y, h, DETAIL);
        match (h >> 16) % 20 {
            0..=5 => {
                // Grass tuft.
                let sway = (time * 1.3 + p.x * 0.05).sin() * 1.5;
                let c = Color::new(0.36, 0.5, 0.22, 1.0);
                for i in 0..5 {
                    let a = -1.0 + i as f32 * 0.5 + ((h >> (24 + i)) & 1) as f32 * 0.2;
                    let l = 7.0 + ((h >> (28 + i)) & 7) as f32;
                    draw_line(p.x, p.y, p.x + a * 5.0 + sway, p.y - l, 1.5, c);
                }
            }
            6..=7 => {
                // Stone.
                let r = 4.0 + ((h >> 24) & 7) as f32;
                draw_ellipse(p.x + 2.0, p.y + 2.0, r, r * 0.7, 0.0, Color::new(0.0, 0.0, 0.0, 0.3));
                draw_ellipse(p.x, p.y, r, r * 0.7, 0.0, Color::new(0.42, 0.42, 0.4, 1.0));
                draw_ellipse(p.x - r * 0.25, p.y - r * 0.2, r * 0.5, r * 0.3, 0.0, Color::new(0.55, 0.55, 0.52, 1.0));
            }
            8..=10 => {
                // Fallen leaves.
                for i in 0..4u64 {
                    let o = vec2(((h >> (i * 5)) & 15) as f32 - 7.5, ((h >> (i * 5 + 20)) & 15) as f32 - 7.5);
                    let c = if i % 2 == 0 { Color::new(0.55, 0.3, 0.12, 1.0) } else { Color::new(0.45, 0.22, 0.1, 1.0) };
                    draw_ellipse(p.x + o.x, p.y + o.y, 3.0, 1.6, (h >> (i * 3)) as f32 % 180.0, c);
                }
            }
            11 => {
                // Fern.
                let c = Color::new(0.16, 0.3, 0.14, 1.0);
                for i in 0..6 {
                    let a = i as f32 / 6.0 * std::f32::consts::TAU + (h & 7) as f32;
                    let tip = p + vec2(a.cos(), a.sin()) * 13.0;
                    draw_line(p.x, p.y, tip.x, tip.y, 3.0, c);
                }
            }
            _ => {}
        }
    });
    // The mushrooms themselves.
    for_cells(view, 150.0, |x, y, h| {
        if (h >> 20) % 100 < 7 {
            let p = cell_point(x, y, h, 150.0);
            for i in 0..3 {
                let o = vec2((i as f32 - 1.0) * 6.0, (i % 2) as f32 * 4.0);
                draw_circle(p.x + o.x, p.y + o.y, 3.5 - i as f32 * 0.5, Color::new(0.55, 0.85, 0.95, 1.0));
            }
        }
    });
}

fn braziers(sim: &Sim, view: &View, time: f32) {
    for c in sim.forest.around(view.lo() - Vec2::splat(60.0), view.hi() + Vec2::splat(60.0)) {
        let Some(b) = c.brazier else { continue };
        let p = b.pos;
        draw_circle(p.x + 4.0, p.y + 6.0, 22.0, Color::new(0.0, 0.0, 0.0, 0.35));
        // Four stone legs.
        for i in 0..4 {
            let a = i as f32 * std::f32::consts::FRAC_PI_2 + 0.785;
            let q = p + vec2(a.cos(), a.sin()) * 20.0;
            draw_circle(q.x, q.y, 5.0, Color::new(0.35, 0.33, 0.32, 1.0));
        }
        draw_circle(p.x, p.y, 18.0, Color::new(0.45, 0.43, 0.4, 1.0));
        draw_circle_lines(p.x, p.y, 18.0, 2.0, Color::new(0.3, 0.28, 0.27, 1.0));
        let bowl = match b.fire {
            Fire::Unlit => Color::new(0.2, 0.22, 0.28, 1.0),
            Fire::Burning(_) => Color::new(1.0, 0.55, 0.2, 1.0),
            Fire::Spent => Color::new(0.12, 0.11, 0.1, 1.0),
        };
        draw_circle(p.x, p.y, 13.0, bowl);
        match b.fire {
            Fire::Unlit => {
                // Runes on the rim.
                for i in 0..6 {
                    let a = i as f32 / 6.0 * std::f32::consts::TAU + time * 0.3;
                    let q = p + vec2(a.cos(), a.sin()) * 15.5;
                    draw_circle(q.x, q.y, 1.6, Color::new(0.5, 0.8, 1.0, 1.0));
                }
            }
            Fire::Burning(_) => {
                for i in 0..5 {
                    let a = time * 9.0 + i as f32 * 1.3;
                    let h = 10.0 + 6.0 * a.sin().abs();
                    let x = p.x + (i as f32 - 2.0) * 4.0;
                    draw_triangle(vec2(x - 4.0, p.y), vec2(x + 4.0, p.y), vec2(x + a.cos() * 2.0, p.y - h), Color::new(1.0, 0.8, 0.3, 1.0));
                }
            }
            Fire::Spent => {}
        }
    }
}

fn trees(sim: &Sim, view: &View) {
    let lo = view.lo() - Vec2::splat(80.0);
    let hi = view.hi() + Vec2::splat(80.0);
    let mut list: Vec<Tree> = sim.forest.around(lo, hi).flat_map(|c| c.trees.iter().copied()).collect();
    list.sort_by(|a, b| a.pos.y.total_cmp(&b.pos.y));
    for t in &list {
        draw_circle(t.pos.x + 10.0, t.pos.y + 14.0, t.r * 1.55, Color::new(0.0, 0.0, 0.0, 0.35));
    }
    for t in &list {
        if t.look % 3 == 0 {
            pine(t);
        } else {
            oak(t);
        }
    }
}

fn oak(t: &Tree) {
    let p = t.pos;
    let r = t.r * 1.45;
    let h = t.look;
    let dark = Color::new(0.13, 0.25, 0.13, 1.0);
    let mid = Color::new(0.22, 0.4, 0.17, 1.0);
    let light_c = Color::new(0.36, 0.55, 0.24, 1.0);
    let lumps = 7;
    for i in 0..lumps {
        let a = i as f32 / lumps as f32 * std::f32::consts::TAU + (h % 10) as f32 * 0.3;
        let q = p + vec2(a.cos(), a.sin()) * r * 0.55;
        draw_circle(q.x, q.y, r * 0.52, dark);
    }
    draw_circle(p.x, p.y, r * 0.75, dark);
    for i in 0..lumps {
        let a = i as f32 / lumps as f32 * std::f32::consts::TAU + (h % 10) as f32 * 0.3;
        let q = p + vec2(a.cos(), a.sin()) * r * 0.45 + vec2(-2.0, -3.0);
        draw_circle(q.x, q.y, r * 0.4, mid);
    }
    for i in 0..4 {
        let a = -2.3 + i as f32 * 0.5;
        let q = p + vec2(a.cos(), a.sin()) * r * 0.35 + vec2(-3.0, -4.0);
        draw_circle(q.x, q.y, r * 0.22, light_c);
    }
}

fn pine(t: &Tree) {
    let p = t.pos;
    let r = t.r * 1.5;
    let layers = [(1.0, Color::new(0.08, 0.21, 0.18, 1.0)), (0.75, Color::new(0.12, 0.31, 0.24, 1.0)), (0.5, Color::new(0.18, 0.41, 0.3, 1.0)), (0.25, Color::new(0.27, 0.52, 0.36, 1.0))];
    let spikes = 9;
    for (k, (s, c)) in layers.iter().enumerate() {
        let rr = r * s;
        let off = vec2(-1.5, -2.0) * k as f32;
        let rot = (t.look % 997) as f32 * 0.1 + k as f32 * 0.35;
        for i in 0..spikes {
            let a0 = i as f32 / spikes as f32 * std::f32::consts::TAU + rot;
            let a1 = (i as f32 + 1.0) / spikes as f32 * std::f32::consts::TAU + rot;
            let am = (a0 + a1) / 2.0;
            let c0 = p + off;
            let o0 = c0 + vec2(a0.cos(), a0.sin()) * rr * 0.62;
            let o1 = c0 + vec2(a1.cos(), a1.sin()) * rr * 0.62;
            let tip = c0 + vec2(am.cos(), am.sin()) * rr;
            draw_triangle(c0, o0, o1, *c);
            draw_triangle(o0, o1, tip, *c);
        }
    }
}

fn keeper(sim: &Sim, time: f32) {
    let p = sim.pos;
    let moving = sim.vel.length() > 20.0;
    let bob = if moving { (time * 14.0).sin() * 1.5 } else { 0.0 };
    let f = sim.facing;
    let side = vec2(-f.y, f.x);
    draw_ellipse(p.x + 3.0, p.y + 5.0, 13.0, 9.0, 0.0, Color::new(0.0, 0.0, 0.0, 0.4));
    // Cloak, swaying behind.
    let back = p - f * (6.0 + bob);
    draw_triangle(p + side * 11.0, p - side * 11.0, back - f * 8.0, Color::new(0.38, 0.1, 0.09, 1.0));
    draw_circle(p.x, p.y, 11.0, Color::new(0.5, 0.14, 0.11, 1.0));
    draw_circle(p.x - 2.0, p.y - 2.0, 8.0, Color::new(0.6, 0.19, 0.14, 1.0));
    // Hood.
    let head = p + f * 2.0;
    draw_circle(head.x, head.y, 6.5, Color::new(0.3, 0.08, 0.07, 1.0));
    draw_circle(head.x + f.x * 3.0, head.y + f.y * 3.0, 3.0, Color::new(0.85, 0.7, 0.55, 1.0));
    // Arm and lantern.
    let l = lantern_pos(sim, time);
    draw_line(p.x + side.x * 6.0, p.y + side.y * 6.0, l.x, l.y, 3.0, Color::new(0.4, 0.12, 0.1, 1.0));
    draw_rectangle(l.x - 3.5, l.y - 4.5, 7.0, 9.0, Color::new(0.35, 0.25, 0.12, 1.0));
    draw_rectangle(l.x - 2.5, l.y - 3.0, 5.0, 6.0, Color::new(1.0, 0.85, 0.45, 1.0));
}

fn blob(center: Vec2, r: f32, time: f32, phase: f32, spiky: bool, color: Color) {
    let n = 22;
    let pt = |i: usize| {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let mut k = 1.0 + 0.11 * (3.0 * a + time * 4.0 + phase).sin() + 0.07 * (5.0 * a - time * 3.0 + phase).sin();
        if spiky && i.is_multiple_of(2) {
            k += 0.35;
        }
        center + vec2(a.cos(), a.sin()) * r * k
    };
    for i in 0..n {
        draw_triangle(center, pt(i), pt((i + 1) % n), color);
    }
}

fn shade(e: &Enemy, player: Vec2, time: f32) {
    let r = e.radius;
    let toward = (player - e.pos).normalize_or_zero();
    let p = e.pos;
    draw_ellipse(p.x + 3.0, p.y + 6.0, r * 1.05, r * 0.7, 0.0, Color::new(0.0, 0.0, 0.0, 0.3));
    let (body, inner) = match e.kind {
        Kind::Shade => (Color::new(0.06, 0.04, 0.09, 0.95), Color::new(0.17, 0.1, 0.24, 0.95)),
        Kind::Wraith => (Color::new(0.04, 0.07, 0.1, 0.9), Color::new(0.12, 0.2, 0.28, 0.9)),
        Kind::Brute => (Color::new(0.08, 0.03, 0.05, 1.0), Color::new(0.22, 0.08, 0.12, 1.0)),
        Kind::Lurker => (Color::new(0.05, 0.05, 0.05, 0.95), Color::new(0.2, 0.12, 0.26, 0.95)),
        Kind::Hollow => (Color::new(0.03, 0.02, 0.04, 1.0), Color::new(0.16, 0.06, 0.12, 1.0)),
    };
    let tint = |c: Color| {
        if e.flash > 0.0 {
            lerp_color(c, WHITE, 0.8)
        } else if e.burning {
            let k = 0.25 + 0.1 * (time * 10.0 + e.phase).sin();
            lerp_color(c, Color::new(0.9, 0.35, 0.1, c.a), k)
        } else {
            c
        }
    };
    if e.kind == Kind::Wraith {
        // A trailing tail.
        let back = -e.vel.normalize_or_zero();
        for i in 1..6 {
            let q = p + back * i as f32 * 6.0 + vec2(-back.y, back.x) * (time * 8.0 + i as f32).sin() * 2.0;
            draw_circle(q.x, q.y, r * (1.0 - i as f32 * 0.15), with_alpha(tint(body), 0.6 - i as f32 * 0.1));
        }
    }
    if matches!(e.kind, Kind::Brute | Kind::Hollow) {
        // Horns.
        let side = vec2(-toward.y, toward.x);
        let n = if e.kind == Kind::Hollow { 5 } else { 2 };
        for i in 0..n {
            let s = if n == 2 { if i == 0 { -1.0 } else { 1.0 } } else { (i as f32 - 2.0) * 0.55 };
            let base = p + toward * r * 0.4 + side * r * 0.6 * s.signum() * s.abs().min(1.0);
            let tip = base + (toward * 0.6 + side * s * 0.8).normalize_or_zero() * r * 0.9;
            draw_triangle(base - side * r * 0.18, base + side * r * 0.18, tip, tint(Color::new(0.2, 0.15, 0.14, 1.0)));
        }
    }
    blob(p, r, time, e.phase, e.kind == Kind::Lurker, tint(body));
    blob(p - vec2(r * 0.15, r * 0.2), r * 0.6, time * 1.3, e.phase + 2.0, false, tint(inner));
}

fn eyes(assets: &Assets, e: &Enemy, player: Vec2, time: f32) {
    let toward = (player - e.pos).normalize_or_zero();
    let side = vec2(-toward.y, toward.x);
    let r = e.radius;
    let (c, n) = match e.kind {
        Kind::Shade => (Color::new(1.0, 0.3, 0.15, 1.0), 2),
        Kind::Wraith => (Color::new(0.4, 0.9, 1.0, 1.0), 2),
        Kind::Brute => (Color::new(1.0, 0.15, 0.1, 1.0), 2),
        Kind::Lurker => (Color::new(0.8, 0.4, 1.0, 1.0), 3),
        Kind::Hollow => (Color::new(1.0, 0.85, 0.4, 1.0), 5),
    };
    // A slow blink.
    let blink = ((time * 0.7 + e.phase).sin() > 0.985) as i32 as f32;
    let size = (r * 0.13).max(1.8) * (1.0 - 0.8 * blink);
    let center = e.pos + toward * r * 0.45;
    for i in 0..n {
        let s = i as f32 - (n as f32 - 1.0) / 2.0;
        let q = center + side * s * r * 0.32 - toward * (s.abs() * r * 0.08);
        glow(assets, q, size * 5.0, with_alpha(c, 0.45));
        draw_circle(q.x, q.y, size, c);
    }
}
