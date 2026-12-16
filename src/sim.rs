//! Game rules: the forest, the lantern-keeper, the shades and the upgrades.
//! Pure logic: no drawing, no sound, no files. Seeded, so a run is reproducible.

use macroquad::math::{vec2, Vec2};
use std::collections::HashMap;

/// Seconds from dusk to dawn: survive this long to win.
pub const DAWN: f32 = 600.0;
/// When the Hollow King rises.
pub const BOSS_AT: f32 = 480.0;
/// Side of one square of generated forest.
pub const CHUNK: f32 = 480.0;
pub const PLAYER_RADIUS: f32 = 12.0;
const BASE_LIGHT: f32 = 175.0;
const MAX_ENEMIES: usize = 420;
const MAX_EMBERS: usize = 500;
const BRAZIER_RADIUS: f32 = 135.0;
const BRAZIER_BURN_TIME: f32 = 45.0;

// ---------------------------------------------------------------- random numbers

/// Small fast xorshift generator.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(splitmix(seed) | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    /// In [0, 1).
    pub fn f(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }
    pub fn angle(&mut self) -> Vec2 {
        let a = self.range(0.0, std::f32::consts::TAU);
        vec2(a.cos(), a.sin())
    }
}

fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A stable hash of a grid cell, for the generated forest and its ground details.
pub fn cell_hash(x: i32, y: i32, salt: u64) -> u64 {
    splitmix((x as u32 as u64) ^ ((y as u32 as u64) << 32) ^ splitmix(salt))
}

// ---------------------------------------------------------------- the forest

#[derive(Clone, Copy, Debug)]
pub struct Tree {
    pub pos: Vec2,
    pub r: f32,
    /// Picks a look; drawing only.
    pub look: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fire {
    Unlit,
    /// Seconds of oil left.
    Burning(f32),
    Spent,
}

#[derive(Clone, Copy, Debug)]
pub struct Brazier {
    pub pos: Vec2,
    pub fire: Fire,
}

#[derive(Clone, Debug, Default)]
pub struct Chunk {
    pub trees: Vec<Tree>,
    pub brazier: Option<Brazier>,
}

/// The endless forest, made a square at a time from the run's seed.
#[derive(Clone, Debug)]
pub struct Forest {
    seed: u64,
    chunks: HashMap<(i32, i32), Chunk>,
}

impl Forest {
    fn new(seed: u64) -> Self {
        Forest { seed, chunks: HashMap::new() }
    }

    pub fn key(p: Vec2) -> (i32, i32) {
        ((p.x / CHUNK).floor() as i32, (p.y / CHUNK).floor() as i32)
    }

    pub fn chunk(&mut self, k: (i32, i32)) -> &Chunk {
        let seed = self.seed;
        self.chunks.entry(k).or_insert_with(|| make_chunk(seed, k))
    }

    pub fn chunk_mut(&mut self, k: (i32, i32)) -> &mut Chunk {
        let seed = self.seed;
        self.chunks.entry(k).or_insert_with(|| make_chunk(seed, k))
    }

    /// Makes sure every square touching the box exists.
    pub fn ensure(&mut self, lo: Vec2, hi: Vec2) {
        let (a, b) = (Self::key(lo), Self::key(hi));
        for cy in a.1..=b.1 {
            for cx in a.0..=b.0 {
                self.chunk((cx, cy));
            }
        }
    }

    /// Squares already made that touch the box (call `ensure` first).
    pub fn around(&self, lo: Vec2, hi: Vec2) -> impl Iterator<Item = &Chunk> {
        let (a, b) = (Self::key(lo), Self::key(hi));
        (a.1..=b.1).flat_map(move |cy| (a.0..=b.0).filter_map(move |cx| self.chunks.get(&(cx, cy))))
    }

    /// Pushes a circle out of any tree it overlaps.
    pub fn push_out(&self, pos: Vec2, r: f32) -> Vec2 {
        let mut p = pos;
        let (cx, cy) = Self::key(pos);
        for dy in -1..=1 {
            for dx in -1..=1 {
                if let Some(c) = self.chunks.get(&(cx + dx, cy + dy)) {
                    for t in &c.trees {
                        let d = p - t.pos;
                        let min = t.r + r;
                        let len2 = d.length_squared();
                        if len2 < min * min {
                            let len = len2.sqrt();
                            let n = if len > 0.001 { d / len } else { vec2(1.0, 0.0) };
                            p = t.pos + n * min;
                        }
                    }
                }
            }
        }
        p
    }

    pub fn blocked(&self, pos: Vec2, r: f32) -> bool {
        self.push_out(pos, r).distance_squared(pos) > 0.01
    }
}

fn make_chunk(seed: u64, k: (i32, i32)) -> Chunk {
    let mut rng = Rng::new(cell_hash(k.0, k.1, seed));
    let origin = vec2(k.0 as f32, k.1 as f32) * CHUNK;
    let mut chunk = Chunk::default();
    let count = 4 + rng.below(6);
    for _ in 0..count * 3 {
        if chunk.trees.len() >= count {
            break;
        }
        let pos = origin + vec2(rng.range(20.0, CHUNK - 20.0), rng.range(20.0, CHUNK - 20.0));
        let r = rng.range(16.0, 34.0);
        // A clearing where the keeper starts.
        if pos.length() < 170.0 {
            continue;
        }
        if chunk.trees.iter().any(|t| t.pos.distance(pos) < t.r + r + 46.0) {
            continue;
        }
        chunk.trees.push(Tree { pos, r, look: rng.next_u64() as u32 });
    }
    if rng.f() < 0.12 && k != (0, 0) {
        let pos = origin + vec2(rng.range(120.0, CHUNK - 120.0), rng.range(120.0, CHUNK - 120.0));
        chunk.trees.retain(|t| t.pos.distance(pos) > t.r + 70.0);
        chunk.brazier = Some(Brazier { pos, fire: Fire::Unlit });
    }
    chunk
}

// ---------------------------------------------------------------- upgrades

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Up {
    WideWick,
    HotFlame,
    ThriftyOil,
    QuickStep,
    EmberPull,
    Flare,
    Sparks,
    Moths,
    Cinders,
    BigLantern,
}

pub const ALL_UPS: [Up; 10] = [
    Up::WideWick,
    Up::HotFlame,
    Up::ThriftyOil,
    Up::QuickStep,
    Up::EmberPull,
    Up::Flare,
    Up::Sparks,
    Up::Moths,
    Up::Cinders,
    Up::BigLantern,
];
pub const MAX_LEVEL: u8 = 5;

impl Up {
    pub fn name(self) -> &'static str {
        match self {
            Up::WideWick => "Wide Wick",
            Up::HotFlame => "Hot Flame",
            Up::ThriftyOil => "Thrifty Oil",
            Up::QuickStep => "Quick Step",
            Up::EmberPull => "Ember Pull",
            Up::Flare => "Bright Flare",
            Up::Sparks => "Spark Thrower",
            Up::Moths => "Moth Guard",
            Up::Cinders => "Cinder Burst",
            Up::BigLantern => "Deep Reservoir",
        }
    }

    /// What the next level gives.
    pub fn desc(self, next: u8) -> String {
        match self {
            Up::WideWick => "Your light reaches 12% farther.".into(),
            Up::HotFlame => "Shades in your light burn 25% faster.".into(),
            Up::ThriftyOil => "The lantern drinks 15% less oil.".into(),
            Up::QuickStep => "Move 8% faster.".into(),
            Up::EmberPull => "Embers drift to you from 40% farther.".into(),
            Up::Flare => "Flares recharge 15% sooner and hit 30% harder.".into(),
            Up::Sparks => {
                if next == 1 {
                    "Hurl a spark at the nearest shade every second.".into()
                } else if next == MAX_LEVEL {
                    "One more spark; sparks pierce a shade.".into()
                } else {
                    "One more spark per volley, and harder sparks.".into()
                }
            }
            Up::Moths => {
                if next == 1 {
                    "A glowing moth circles you, stinging shades.".into()
                } else {
                    "Another moth joins the circle.".into()
                }
            }
            Up::Cinders => {
                if next == 1 {
                    "Slain shades burst, scorching those nearby.".into()
                } else {
                    "Bigger, hotter bursts.".into()
                }
            }
            Up::BigLantern => "Hold 20 more oil, and refill 20 now.".into(),
        }
    }
}

/// The keeper's numbers, worked out from the upgrade levels.
#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub light_mult: f32,
    pub burn_dps: f32,
    pub drain: f32,
    pub speed: f32,
    pub magnet: f32,
    pub flare_cooldown: f32,
    pub flare_damage: f32,
    pub sparks: u8,
    pub moths: u8,
    pub cinders: u8,
    pub max_fuel: f32,
}

// ---------------------------------------------------------------- shades

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The common shade: slow, steady.
    Shade,
    /// Fast and frail.
    Wraith,
    /// Big, slow, tough.
    Brute,
    /// Waits at the edge of the light, then lunges.
    Lurker,
    /// The Hollow King: rises late in the night.
    Hollow,
}

struct KindStats {
    hp: f32,
    radius: f32,
    speed: f32,
    contact_dps: f32,
    embers: u32,
    /// How much the light slows it (1 = not at all).
    fear: f32,
}

impl Kind {
    fn stats(self) -> KindStats {
        match self {
            Kind::Shade => KindStats { hp: 18.0, radius: 13.0, speed: 78.0, contact_dps: 9.0, embers: 1, fear: 0.6 },
            Kind::Wraith => KindStats { hp: 13.0, radius: 10.0, speed: 138.0, contact_dps: 7.0, embers: 1, fear: 0.65 },
            Kind::Brute => KindStats { hp: 120.0, radius: 24.0, speed: 46.0, contact_dps: 18.0, embers: 5, fear: 0.85 },
            Kind::Lurker => KindStats { hp: 45.0, radius: 15.0, speed: 62.0, contact_dps: 14.0, embers: 3, fear: 0.7 },
            Kind::Hollow => KindStats { hp: 3200.0, radius: 46.0, speed: 56.0, contact_dps: 34.0, embers: 60, fear: 0.92 },
        }
    }
    pub fn radius(self) -> f32 {
        self.stats().radius
    }
}

#[derive(Clone, Debug)]
pub struct Enemy {
    pub id: u32,
    pub kind: Kind,
    pub pos: Vec2,
    pub vel: Vec2,
    pub hp: f32,
    pub max_hp: f32,
    pub radius: f32,
    /// Seconds of white flash after a hit.
    pub flash: f32,
    /// Standing in some light this frame (drawing shows it smouldering).
    pub burning: bool,
    /// Lunge/dash/summon timers.
    pub timer: f32,
    pub timer2: f32,
    pub lunging: f32,
    pub lunge_dir: Vec2,
    pub moth_cd: f32,
    /// Per-enemy random phase for animation.
    pub phase: f32,
}

#[derive(Clone, Debug)]
pub struct Ember {
    pub pos: Vec2,
    pub vel: Vec2,
    pub value: u32,
    pub pulled: bool,
}

#[derive(Clone, Debug)]
pub struct Ring {
    pub pos: Vec2,
    pub r: f32,
    pub max_r: f32,
    pub damage: f32,
    hit: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct Bolt {
    pub pos: Vec2,
    pub vel: Vec2,
    pub damage: f32,
    pub life: f32,
    pub pierce: u8,
    hit: Vec<u32>,
}

/// Things that happened this step, for sound and effects.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Hit(Vec2),
    Kill(Vec2, Kind),
    Pickup,
    Flare(Vec2),
    Hurt,
    LevelUp,
    BrazierLit(Vec2),
    Burst(Vec2, f32),
    Spark(Vec2),
    Swarm,
    BossSpawn,
    Dawn,
    Death,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Gentle,
    Normal,
    Harsh,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Gentle, Difficulty::Normal, Difficulty::Harsh];
    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Gentle => "Gentle",
            Difficulty::Normal => "Normal",
            Difficulty::Harsh => "Harsh",
        }
    }
    fn spawns(self) -> f32 {
        match self {
            Difficulty::Gentle => 0.7,
            Difficulty::Normal => 1.0,
            Difficulty::Harsh => 1.3,
        }
    }
    fn harm(self) -> f32 {
        match self {
            Difficulty::Gentle => 0.6,
            Difficulty::Normal => 1.0,
            Difficulty::Harsh => 1.4,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub dir: Vec2,
    pub flare: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Playing,
    Dead,
    Dawn,
}

pub struct Sim {
    pub difficulty: Difficulty,
    pub rng: Rng,
    pub t: f32,
    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: Vec2,
    pub fuel: f32,
    pub xp: u32,
    pub level: u32,
    pub flare_cd: f32,
    pub hurt_cd: f32,
    pub levels: [u8; 10],
    pub pending_levels: u32,
    /// The upgrades offered now; empty when nothing is being offered.
    pub choices: Vec<Up>,
    pub enemies: Vec<Enemy>,
    pub embers: Vec<Ember>,
    pub rings: Vec<Ring>,
    pub bolts: Vec<Bolt>,
    pub forest: Forest,
    pub kills: u32,
    pub outcome: Outcome,
    pub boss_spawned: bool,
    pub boss_slain: bool,
    pub moth_angle: f32,
    pub events: Vec<Ev>,
    next_id: u32,
    spawn_acc: f32,
    spark_timer: f32,
    next_swarm: f32,
    bursts: Vec<(Vec2, f32, f32)>,
    lit_braziers: Vec<(i32, i32)>,
}

impl Sim {
    pub fn new(seed: u64) -> Self {
        Self::with_difficulty(seed, Difficulty::Normal)
    }

    pub fn with_difficulty(seed: u64, difficulty: Difficulty) -> Self {
        Sim {
            difficulty,
            rng: Rng::new(seed),
            t: 0.0,
            pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            facing: vec2(1.0, 0.0),
            fuel: 100.0,
            xp: 0,
            level: 1,
            flare_cd: 0.0,
            hurt_cd: 0.0,
            levels: [0; 10],
            pending_levels: 0,
            choices: Vec::new(),
            enemies: Vec::new(),
            embers: Vec::new(),
            rings: Vec::new(),
            bolts: Vec::new(),
            forest: Forest::new(seed ^ 0xF0E5),
            kills: 0,
            outcome: Outcome::Playing,
            boss_spawned: false,
            boss_slain: false,
            moth_angle: 0.0,
            events: Vec::new(),
            next_id: 1,
            spawn_acc: 0.0,
            spark_timer: 1.0,
            next_swarm: 80.0,
            bursts: Vec::new(),
            lit_braziers: Vec::new(),
        }
    }

    pub fn level_of(&self, u: Up) -> u8 {
        self.levels[u as usize]
    }

    pub fn stats(&self) -> Stats {
        let l = |u: Up| self.levels[u as usize] as f32;
        Stats {
            light_mult: 1.0 + 0.12 * l(Up::WideWick),
            burn_dps: 22.0 * (1.0 + 0.25 * l(Up::HotFlame)),
            drain: 0.75 * 0.85f32.powf(l(Up::ThriftyOil)),
            speed: 165.0 * (1.0 + 0.08 * l(Up::QuickStep)),
            magnet: 85.0 * (1.0 + 0.4 * l(Up::EmberPull)),
            flare_cooldown: 8.0 * 0.85f32.powf(l(Up::Flare)),
            flare_damage: 45.0 * (1.0 + 0.3 * l(Up::Flare)),
            sparks: self.levels[Up::Sparks as usize],
            moths: self.levels[Up::Moths as usize],
            cinders: self.levels[Up::Cinders as usize],
            max_fuel: 100.0 + 20.0 * l(Up::BigLantern),
        }
    }

    /// How far the lantern's light reaches now: dims as the oil runs low.
    pub fn light_radius(&self) -> f32 {
        let s = self.stats();
        let frac = (self.fuel / s.max_fuel).clamp(0.0, 1.0);
        BASE_LIGHT * s.light_mult * (0.5 + 0.5 * frac.sqrt())
    }

    pub fn xp_needed(&self) -> u32 {
        let l = self.level as f32;
        (2.0 + 4.0 * l + 1.0 * l * l) as u32
    }

    pub fn flare_ready(&self) -> f32 {
        1.0 - (self.flare_cd / self.stats().flare_cooldown).clamp(0.0, 1.0)
    }

    /// Lit braziers, as (position, seconds of oil left).
    pub fn burning_braziers(&self) -> Vec<(Vec2, f32)> {
        self.lit_braziers
            .iter()
            .filter_map(|k| self.forest.chunks.get(k)?.brazier)
            .filter_map(|b| match b.fire {
                Fire::Burning(left) => Some((b.pos, left)),
                _ => None,
            })
            .collect()
    }

    pub fn moth_positions(&self) -> Vec<Vec2> {
        let n = self.stats().moths as usize;
        (0..n)
            .map(|i| {
                let a = self.moth_angle + i as f32 * std::f32::consts::TAU / n as f32;
                self.pos + vec2(a.cos(), a.sin()) * (62.0 + 6.0 * (self.t * 2.3 + i as f32).sin())
            })
            .collect()
    }

    /// Picks one of the upgrades on offer.
    pub fn choose(&mut self, i: usize) {
        let Some(&u) = self.choices.get(i) else { return };
        let before = self.stats().max_fuel;
        self.levels[u as usize] = (self.levels[u as usize] + 1).min(MAX_LEVEL);
        if u == Up::BigLantern {
            self.fuel = (self.fuel + 20.0).min(self.stats().max_fuel.max(before));
        }
        self.choices.clear();
        self.pending_levels = self.pending_levels.saturating_sub(1);
        self.offer();
    }

    fn offer(&mut self) {
        if self.pending_levels == 0 || !self.choices.is_empty() {
            return;
        }
        let mut open: Vec<Up> = ALL_UPS.iter().copied().filter(|&u| self.level_of(u) < MAX_LEVEL).collect();
        if open.is_empty() {
            // Everything is maxed: a level just tops the oil up.
            self.fuel = self.stats().max_fuel;
            self.pending_levels = 0;
            return;
        }
        while !open.is_empty() && self.choices.len() < 3 {
            let i = self.rng.below(open.len());
            self.choices.push(open.swap_remove(i));
        }
    }

    pub fn step(&mut self, dt: f32, input: Input) {
        self.events.clear();
        if self.outcome != Outcome::Playing || !self.choices.is_empty() {
            return;
        }
        self.t += dt;
        let s = self.stats();

        // The keeper moves.
        let dir = if input.dir.length_squared() > 1.0 { input.dir.normalize() } else { input.dir };
        let target = dir * s.speed;
        self.vel = self.vel.lerp(target, (dt * 14.0).min(1.0));
        if dir.length_squared() > 0.01 {
            self.facing = dir.normalize();
        }
        self.forest.ensure(self.pos - Vec2::splat(900.0), self.pos + Vec2::splat(900.0));
        self.pos = self.forest.push_out(self.pos + self.vel * dt, PLAYER_RADIUS);

        self.fuel -= s.drain * dt;
        self.flare_cd = (self.flare_cd - dt).max(0.0);
        self.hurt_cd = (self.hurt_cd - dt).max(0.0);
        self.moth_angle += dt * 2.8;

        if input.flare && self.flare_cd <= 0.0 {
            self.flare_cd = s.flare_cooldown;
            let max_r = self.light_radius() * 1.9;
            self.rings.push(Ring { pos: self.pos, r: 10.0, max_r, damage: s.flare_damage, hit: Vec::new() });
            self.events.push(Ev::Flare(self.pos));
        }

        self.spawn(dt);
        self.braziers(dt);
        self.move_enemies(dt, &s);
        self.weapons(dt, &s);
        self.reap(&s);
        self.gather(dt, &s);

        if self.fuel <= 0.0 {
            self.fuel = 0.0;
            self.outcome = Outcome::Dead;
            self.events.push(Ev::Death);
        } else if self.t >= DAWN {
            self.outcome = Outcome::Dawn;
            self.events.push(Ev::Dawn);
        }
    }

    fn new_enemy(&mut self, kind: Kind, pos: Vec2) -> Enemy {
        let k = kind.stats();
        let scale = if kind == Kind::Hollow { 1.0 } else { 1.0 + self.t / 200.0 };
        let id = self.next_id;
        self.next_id += 1;
        Enemy {
            id,
            kind,
            pos,
            vel: Vec2::ZERO,
            hp: k.hp * scale,
            max_hp: k.hp * scale,
            radius: k.radius,
            flash: 0.0,
            burning: false,
            timer: self.rng.range(1.0, 3.0),
            timer2: 5.0,
            lunging: 0.0,
            lunge_dir: Vec2::ZERO,
            moth_cd: 0.0,
            phase: self.rng.range(0.0, 100.0),
        }
    }

    fn spawn_point(&mut self, dist: f32) -> Vec2 {
        for _ in 0..8 {
            // Half of them ahead of a moving keeper: running away is no hiding place.
            let dir = if self.vel.length() > 40.0 && self.rng.f() < 0.5 {
                Vec2::from_angle(self.rng.range(-1.0, 1.0)).rotate(self.vel.normalize())
            } else {
                self.rng.angle()
            };
            let p = self.pos + dir * dist;
            self.forest.ensure(p - Vec2::splat(60.0), p + Vec2::splat(60.0));
            if !self.forest.blocked(p, 24.0) {
                return p;
            }
        }
        self.pos + self.rng.angle() * dist
    }

    fn spawn(&mut self, dt: f32) {
        let t = self.t;
        if t >= BOSS_AT && !self.boss_spawned {
            self.boss_spawned = true;
            let p = self.spawn_point(640.0);
            let boss = self.new_enemy(Kind::Hollow, p);
            self.enemies.push(boss);
            self.events.push(Ev::BossSpawn);
        }
        if t >= self.next_swarm {
            self.next_swarm += 75.0;
            let n = 16 + (t / 18.0) as usize;
            for i in 0..n {
                if self.enemies.len() >= MAX_ENEMIES {
                    break;
                }
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                let p = self.pos + vec2(a.cos(), a.sin()) * 560.0;
                let kind = if t > 200.0 && i % 4 == 0 { Kind::Wraith } else { Kind::Shade };
                let e = self.new_enemy(kind, p);
                self.enemies.push(e);
            }
            self.events.push(Ev::Swarm);
        }
        let rate = 0.9 + t * 0.026 + (t / 130.0).powi(2) * 0.55;
        self.spawn_acc += rate * self.difficulty.spawns() * dt;
        while self.spawn_acc >= 1.0 {
            self.spawn_acc -= 1.0;
            if self.enemies.len() >= MAX_ENEMIES {
                continue;
            }
            let mut weights = vec![(Kind::Shade, 10.0)];
            if t > 45.0 {
                weights.push((Kind::Wraith, 4.0));
            }
            if t > 140.0 {
                weights.push((Kind::Brute, 1.5 + t / 200.0));
            }
            if t > 220.0 {
                weights.push((Kind::Lurker, 2.5));
            }
            let total: f32 = weights.iter().map(|w| w.1).sum();
            let mut roll = self.rng.range(0.0, total);
            let mut kind = Kind::Shade;
            for (k, w) in weights {
                if roll < w {
                    kind = k;
                    break;
                }
                roll -= w;
            }
            let dist = self.rng.range(660.0, 780.0);
            let p = self.spawn_point(dist);
            let e = self.new_enemy(kind, p);
            self.enemies.push(e);
        }
    }

    fn braziers(&mut self, dt: f32) {
        // Touch an unlit brazier to light it.
        let k = Forest::key(self.pos);
        for dy in -1..=1 {
            for dx in -1..=1 {
                let key = (k.0 + dx, k.1 + dy);
                let max_fuel = self.stats().max_fuel;
                let chunk = self.forest.chunk_mut(key);
                if let Some(b) = &mut chunk.brazier {
                    if b.fire == Fire::Unlit && b.pos.distance(self.pos) < 38.0 {
                        b.fire = Fire::Burning(BRAZIER_BURN_TIME);
                        let p = b.pos;
                        self.fuel = (self.fuel + 45.0).min(max_fuel);
                        self.lit_braziers.push(key);
                        self.events.push(Ev::BrazierLit(p));
                        self.bursts.push((p, 240.0, 90.0));
                    }
                }
            }
        }
        let mut keep = Vec::new();
        for key in std::mem::take(&mut self.lit_braziers) {
            let chunk = self.forest.chunk_mut(key);
            if let Some(b) = &mut chunk.brazier {
                if let Fire::Burning(left) = b.fire {
                    let left = left - dt;
                    b.fire = if left <= 0.0 { Fire::Spent } else { Fire::Burning(left) };
                    if left > 0.0 {
                        keep.push(key);
                    }
                }
            }
        }
        self.lit_braziers = keep;
    }

    fn move_enemies(&mut self, dt: f32, s: &Stats) {
        let light = self.light_radius();
        let braziers = self.burning_braziers();
        let player = self.pos;
        let mut summons = Vec::new();
        let mut contact = 0.0f32;
        let t = self.t;
        for e in &mut self.enemies {
            let k = e.kind.stats();
            e.flash = (e.flash - dt).max(0.0);
            e.moth_cd = (e.moth_cd - dt).max(0.0);
            let to = player - e.pos;
            let d = to.length().max(0.001);
            let dir = to / d;

            // Light: burns and slows.
            let mut slow = 1.0;
            e.burning = false;
            if d < light {
                let dps = s.burn_dps * (1.0 - 0.55 * d / light);
                e.hp -= dps * dt * if e.kind == Kind::Hollow { 0.6 } else { 1.0 };
                slow = k.fear;
                e.burning = true;
            }
            for &(bp, left) in &braziers {
                let r = BRAZIER_RADIUS * (0.6 + 0.4 * (left / BRAZIER_BURN_TIME).min(1.0));
                if e.pos.distance(bp) < r {
                    e.hp -= 12.0 * dt;
                    slow = slow.min(k.fear * 0.9);
                    e.burning = true;
                }
            }

            let haste = if e.kind == Kind::Hollow { 1.0 } else { 1.0 + t / 1200.0 };
            let mut want = dir * k.speed * slow * haste;
            match e.kind {
                Kind::Lurker => {
                    e.timer -= dt;
                    if e.lunging > 0.0 {
                        e.lunging -= dt;
                        want = e.lunge_dir * 330.0;
                    } else if d < light + 40.0 && e.timer <= 0.0 {
                        e.lunging = 0.5;
                        e.lunge_dir = dir;
                        e.timer = 2.8;
                    } else if d < light + 70.0 {
                        // Circles the edge of the light, waiting.
                        want = vec2(-dir.y, dir.x) * k.speed * 0.9 + dir * (d - light - 50.0).clamp(-40.0, 40.0);
                    }
                }
                Kind::Hollow => {
                    e.timer -= dt;
                    e.timer2 -= dt;
                    if e.lunging > 0.0 {
                        e.lunging -= dt;
                        want = e.lunge_dir * 270.0;
                    } else if e.timer <= 0.0 && d < 520.0 {
                        e.lunging = 0.7;
                        e.lunge_dir = dir;
                        e.timer = 5.0;
                    }
                    if e.timer2 <= 0.0 {
                        e.timer2 = 7.0;
                        summons.push(e.pos);
                    }
                }
                Kind::Wraith => {
                    // Weaves as it comes.
                    let side = vec2(-dir.y, dir.x) * (t * 3.0 + e.phase).sin() * 0.6;
                    want = (dir + side).normalize() * k.speed * slow;
                }
                _ => {}
            }
            e.vel = e.vel.lerp(want, (dt * 6.0).min(1.0));
            e.pos += e.vel * dt;
            if d < e.radius + PLAYER_RADIUS {
                contact += k.contact_dps * dt * if e.kind == Kind::Hollow { 1.0 } else { 1.0 + t / 300.0 };
            }
            // Very far behind: brought back around.
            if d > 1500.0 && e.kind != Kind::Hollow {
                // To the far side of the keeper: likely where they are heading.
                e.pos = player + dir * 720.0;
            }
        }
        for p in summons {
            for i in 0..6 {
                if self.enemies.len() >= MAX_ENEMIES + 20 {
                    break;
                }
                let a = i as f32 / 6.0 * std::f32::consts::TAU;
                let e = self.new_enemy(Kind::Shade, p + vec2(a.cos(), a.sin()) * 70.0);
                self.enemies.push(e);
            }
        }

        // Keep apart from each other, and out of the trees.
        let n = self.enemies.len();
        for i in 0..n {
            for j in (i + 1)..n {
                let (a, b) = (self.enemies[i].pos, self.enemies[j].pos);
                let min = self.enemies[i].radius + self.enemies[j].radius;
                let d = b - a;
                let l2 = d.length_squared();
                if l2 < min * min && l2 > 0.0001 {
                    let l = l2.sqrt();
                    let push = d / l * (min - l) * 0.5;
                    let (wa, wb) = weights(self.enemies[i].kind, self.enemies[j].kind);
                    self.enemies[i].pos -= push * wa;
                    self.enemies[j].pos += push * wb;
                }
            }
        }
        for e in &mut self.enemies {
            e.pos = self.forest.push_out(e.pos, e.radius * 0.8);
        }

        if contact > 0.0 {
            self.fuel -= contact * self.difficulty.harm();
            if self.hurt_cd <= 0.0 {
                self.hurt_cd = 0.35;
                self.events.push(Ev::Hurt);
            }
        }
    }

    fn weapons(&mut self, dt: f32, s: &Stats) {
        // Flare rings.
        for ring in &mut self.rings {
            ring.r += dt * 760.0;
            for e in &mut self.enemies {
                if ring.hit.contains(&e.id) {
                    continue;
                }
                let d = e.pos.distance(ring.pos);
                if d < ring.r + e.radius {
                    ring.hit.push(e.id);
                    e.hp -= ring.damage;
                    e.flash = 0.15;
                    let push = if e.kind == Kind::Hollow { 60.0 } else { 300.0 };
                    e.vel = (e.pos - ring.pos).normalize_or_zero() * push;
                    self.events.push(Ev::Hit(e.pos));
                }
            }
        }
        self.rings.retain(|r| r.r < r.max_r);

        // Sparks.
        if s.sparks > 0 {
            self.spark_timer -= dt;
            if self.spark_timer <= 0.0 {
                self.spark_timer = 1.0;
                let count = s.sparks as usize;
                let mut near: Vec<(f32, Vec2)> = self
                    .enemies
                    .iter()
                    .map(|e| (e.pos.distance_squared(self.pos), e.pos))
                    .filter(|(d, _)| *d < 460.0 * 460.0)
                    .collect();
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
                for i in 0..count {
                    let dir = match near.get(i).or(near.first()) {
                        Some(&(_, p)) => (p - self.pos).normalize_or_zero(),
                        None => break,
                    };
                    let spread = (i as f32 - (count as f32 - 1.0) / 2.0) * 0.08;
                    let dir = Vec2::from_angle(spread).rotate(dir);
                    self.bolts.push(Bolt {
                        pos: self.pos + dir * 14.0,
                        vel: dir * 560.0,
                        damage: 16.0 + 5.0 * s.sparks as f32,
                        life: 1.0,
                        pierce: if s.sparks >= MAX_LEVEL { 1 } else { 0 },
                        hit: Vec::new(),
                    });
                }
                if !near.is_empty() {
                    self.events.push(Ev::Spark(self.pos));
                }
            }
        }
        for b in &mut self.bolts {
            b.pos += b.vel * dt;
            b.life -= dt;
            for e in &mut self.enemies {
                if b.life <= 0.0 || b.hit.contains(&e.id) {
                    continue;
                }
                if e.pos.distance_squared(b.pos) < (e.radius + 5.0).powi(2) {
                    e.hp -= b.damage;
                    e.flash = 0.12;
                    e.vel += b.vel.normalize_or_zero() * 90.0;
                    b.hit.push(e.id);
                    self.events.push(Ev::Hit(e.pos));
                    if b.pierce == 0 {
                        b.life = 0.0;
                    } else {
                        b.pierce -= 1;
                    }
                }
            }
            if self.forest.blocked(b.pos, 3.0) {
                b.life = 0.0;
            }
        }
        self.bolts.retain(|b| b.life > 0.0);

        // Moths.
        if s.moths > 0 {
            for m in self.moth_positions() {
                for e in &mut self.enemies {
                    if e.moth_cd <= 0.0 && e.pos.distance_squared(m) < (e.radius + 9.0).powi(2) {
                        e.hp -= 22.0 + 4.0 * s.moths as f32;
                        e.flash = 0.1;
                        e.moth_cd = 0.45;
                        self.events.push(Ev::Hit(e.pos));
                    }
                }
            }
        }

        // Bursts (cinders, braziers).
        for (p, r, dmg) in std::mem::take(&mut self.bursts) {
            for e in &mut self.enemies {
                if e.pos.distance(p) < r + e.radius {
                    e.hp -= dmg;
                    e.flash = 0.1;
                }
            }
            self.events.push(Ev::Burst(p, r));
        }
    }

    fn reap(&mut self, s: &Stats) {
        let mut i = 0;
        while i < self.enemies.len() {
            if self.enemies[i].hp > 0.0 {
                i += 1;
                continue;
            }
            let e = self.enemies.swap_remove(i);
            self.kills += 1;
            if e.kind == Kind::Hollow {
                self.boss_slain = true;
            }
            self.events.push(Ev::Kill(e.pos, e.kind));
            let value = e.kind.stats().embers;
            // Big shades scatter several embers.
            let pieces = if value >= 5 { (value / 3).max(2) } else { 1 };
            for _ in 0..pieces {
                if self.embers.len() >= MAX_EMBERS {
                    // Too many lying around: the oldest one is worth more instead.
                    self.embers[0].value += value / pieces;
                    continue;
                }
                self.embers.push(Ember {
                    pos: e.pos,
                    vel: self.rng.angle() * self.rng.range(30.0, 90.0 + pieces as f32 * 10.0),
                    value: (value / pieces).max(1),
                    pulled: false,
                });
            }
            if s.cinders > 0 {
                let c = s.cinders as f32;
                self.bursts.push((e.pos, 38.0 + 9.0 * c, 9.0 + 8.0 * c));
            }
        }
    }

    fn gather(&mut self, dt: f32, s: &Stats) {
        let mut got = 0u32;
        let player = self.pos;
        for em in &mut self.embers {
            let d = em.pos.distance(player);
            if d < s.magnet || em.pulled {
                em.pulled = true;
                let dir = (player - em.pos) / d.max(0.001);
                em.vel = em.vel.lerp(dir * 520.0, (dt * 5.0).min(1.0));
            } else {
                em.vel *= (1.0 - dt * 4.0).max(0.0);
            }
            em.pos += em.vel * dt;
            if em.pos.distance(player) < PLAYER_RADIUS + 8.0 {
                got += em.value;
                em.value = 0;
            }
        }
        self.embers.retain(|e| e.value > 0);
        if got > 0 {
            self.events.push(Ev::Pickup);
            self.xp += got;
            self.fuel = (self.fuel + 0.35 * got as f32).min(s.max_fuel);
            while self.xp >= self.xp_needed() {
                self.xp -= self.xp_needed();
                self.level += 1;
                self.pending_levels += 1;
                self.events.push(Ev::LevelUp);
            }
            self.offer();
        }
    }
}

fn weights(a: Kind, b: Kind) -> (f32, f32) {
    let m = |k: Kind| match k {
        Kind::Hollow => 0.05,
        Kind::Brute => 0.4,
        _ => 1.0,
    };
    let (ma, mb) = (m(a), m(b));
    let total = ma + mb;
    (ma / total * 2.0, mb / total * 2.0)
}

// ---------------------------------------------------------------- a simple bot, for tests and the title screen

/// Steers away from the shades, toward embers and unlit braziers, and flares when crowded.
pub fn autopilot(sim: &Sim) -> Input {
    let mut away = Vec2::ZERO;
    let mut crowd = 0;
    for e in &sim.enemies {
        let d = e.pos - sim.pos;
        let l = d.length().max(1.0);
        if l < 260.0 {
            away -= d / l * (260.0 - l) / 260.0 * (e.radius / 13.0);
        }
        if l < 110.0 {
            crowd += 1;
        }
    }
    let mut pull = Vec2::ZERO;
    for em in &sim.embers {
        let d = em.pos - sim.pos;
        let l = d.length().max(1.0);
        if l < 300.0 {
            pull += d / l * 0.15;
        }
    }
    let k = Forest::key(sim.pos);
    if sim.fuel < 60.0 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                if let Some(c) = sim.forest.chunks.get(&(k.0 + dx, k.1 + dy)) {
                    if let Some(b) = c.brazier {
                        if b.fire == Fire::Unlit {
                            pull += (b.pos - sim.pos).normalize_or_zero() * 1.5;
                        }
                    }
                }
            }
        }
    }
    // A slow wander so it doesn't stand still.
    let wander = vec2((sim.t * 0.21).cos(), (sim.t * 0.17).sin()) * 0.35;
    let dir = away * 2.0 + pull + wander;
    Input { dir: dir.normalize_or_zero(), flare: crowd >= 3 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(seed: u64, secs: f32, bot: bool) -> Sim {
        let mut sim = Sim::new(seed);
        let dt = 1.0 / 60.0;
        let mut t = 0.0;
        while t < secs && sim.outcome == Outcome::Playing {
            if !sim.choices.is_empty() {
                let pick = sim.rng.below(sim.choices.len());
                sim.choose(pick);
            }
            let input = if bot { autopilot(&sim) } else { Input::default() };
            sim.step(dt, input);
            t += dt;
        }
        sim
    }

    #[test]
    fn same_seed_same_run() {
        let a = run(7, 60.0, true);
        let b = run(7, 60.0, true);
        assert_eq!(a.kills, b.kills);
        assert_eq!(a.pos, b.pos);
        assert_eq!(a.enemies.len(), b.enemies.len());
    }

    #[test]
    fn forest_is_stable_and_start_is_clear() {
        let mut f1 = Forest::new(3);
        let mut f2 = Forest::new(3);
        for k in [(0, 0), (-1, 0), (2, -3)] {
            let (a, b) = (f1.chunk(k).trees.clone(), f2.chunk(k).trees.clone());
            assert_eq!(a.len(), b.len());
            for (x, y) in a.iter().zip(&b) {
                assert_eq!(x.pos, y.pos);
            }
        }
        f1.ensure(Vec2::splat(-300.0), Vec2::splat(300.0));
        assert!(!f1.blocked(Vec2::ZERO, PLAYER_RADIUS));
    }

    #[test]
    fn push_out_leaves_no_overlap() {
        let mut f = Forest::new(11);
        f.ensure(Vec2::splat(-1000.0), Vec2::splat(1000.0));
        let tree = f.around(Vec2::splat(-1000.0), Vec2::splat(1000.0)).flat_map(|c| c.trees.iter()).next().copied().unwrap();
        let p = f.push_out(tree.pos + vec2(1.0, 0.0), 10.0);
        assert!(p.distance(tree.pos) >= tree.r + 10.0 - 0.01);
    }

    #[test]
    fn standing_still_in_the_dark_is_fatal() {
        let sim = run(1, DAWN, false);
        assert_eq!(sim.outcome, Outcome::Dead);
        assert!(sim.t < 400.0, "an idle keeper lasted {}s", sim.t);
    }

    #[test]
    fn a_moving_keeper_lasts_a_while_and_levels() {
        let mut best = 0.0f32;
        for seed in 0..4 {
            let sim = run(seed, 240.0, true);
            best = best.max(sim.t);
            assert!(sim.t > 90.0, "seed {seed}: bot died at {:.0}s", sim.t);
            assert!(sim.level >= 4, "seed {seed}: only level {}", sim.level);
        }
        assert!(best >= 200.0);
    }

    #[test]
    fn levelling_offers_three_distinct_upgrades() {
        let mut sim = Sim::new(5);
        sim.xp = 0;
        sim.embers.push(Ember { pos: sim.pos, vel: Vec2::ZERO, value: 200, pulled: false });
        sim.step(1.0 / 60.0, Input::default());
        assert!(sim.pending_levels >= 2);
        assert_eq!(sim.choices.len(), 3);
        let mut c = sim.choices.clone();
        c.dedup();
        assert_eq!(c.len(), 3);
        // Paused while choosing.
        let t = sim.t;
        sim.step(1.0, Input::default());
        assert_eq!(sim.t, t);
        let pending = sim.pending_levels;
        sim.choose(0);
        assert_eq!(sim.pending_levels, pending - 1);
        assert_eq!(sim.levels.iter().map(|&l| l as u32).sum::<u32>(), 1);
    }

    #[test]
    fn maxed_upgrades_are_not_offered() {
        let mut sim = Sim::new(9);
        for u in ALL_UPS {
            sim.levels[u as usize] = MAX_LEVEL;
        }
        sim.levels[Up::Moths as usize] = 4;
        sim.pending_levels = 1;
        sim.offer();
        assert_eq!(sim.choices, vec![Up::Moths]);
        sim.choose(0);
        sim.pending_levels = 1;
        sim.offer();
        assert!(sim.choices.is_empty());
        assert_eq!(sim.pending_levels, 0);
    }

    #[test]
    fn flare_hits_each_shade_once() {
        let mut sim = Sim::new(2);
        let e = sim.new_enemy(Kind::Brute, vec2(120.0, 0.0));
        let hp = e.hp;
        sim.enemies.push(e);
        sim.step(1.0 / 60.0, Input { dir: Vec2::ZERO, flare: true });
        for _ in 0..60 {
            sim.step(1.0 / 60.0, Input::default());
        }
        let left = sim.enemies.iter().find(|e| e.kind == Kind::Brute).map(|e| e.hp).unwrap_or(0.0);
        let flare = sim.stats().flare_damage;
        // One flare hit plus at most a second of burning.
        assert!(hp - left >= flare && hp - left < flare + 20.0, "lost {}", hp - left);
    }

    #[test]
    fn brazier_refills_and_expires() {
        let mut sim = Sim::new(4);
        // Find any brazier.
        let mut found = None;
        'outer: for y in -6..6 {
            for x in -6..6 {
                if let Some(b) = sim.forest.chunk((x, y)).brazier {
                    found = Some(b.pos);
                    break 'outer;
                }
            }
        }
        let p = found.expect("a brazier somewhere near");
        sim.pos = p + vec2(20.0, 0.0);
        sim.fuel = 30.0;
        sim.step(1.0 / 60.0, Input::default());
        assert!((sim.fuel - 75.0).abs() < 1.0);
        assert_eq!(sim.burning_braziers().len(), 1);
        for _ in 0..(60.0 * (BRAZIER_BURN_TIME + 1.0)) as usize {
            sim.fuel = 100.0;
            sim.enemies.clear();
            sim.step(1.0 / 60.0, Input::default());
        }
        assert!(sim.burning_braziers().is_empty());
    }

    #[test]
    fn boss_rises_and_dawn_ends_the_night() {
        let mut sim = Sim::new(8);
        sim.t = BOSS_AT - 0.01;
        sim.step(0.02, Input::default());
        assert!(sim.boss_spawned);
        assert!(sim.enemies.iter().any(|e| e.kind == Kind::Hollow));
        sim.t = DAWN - 0.01;
        sim.fuel = 100.0;
        sim.enemies.clear();
        sim.step(0.02, Input::default());
        assert_eq!(sim.outcome, Outcome::Dawn);
    }
}

#[cfg(test)]
mod probe {
    use super::*;
    #[test]
    #[ignore]
    fn balance_probe() {
        for seed in 0..6 {
            let mut sim = Sim::new(seed);
            let mut fuel_log = Vec::new();
            while sim.outcome == Outcome::Playing {
                if !sim.choices.is_empty() {
                    let pick = sim.rng.below(sim.choices.len());
                    sim.choose(pick);
                }
                let i = autopilot(&sim);
                sim.step(1.0 / 60.0, i);
                if ((sim.t * 60.0) as u32).is_multiple_of(1800) {
                    fuel_log.push(format!("{:.0}:{:.0}/{}e/L{}", sim.t, sim.fuel, sim.enemies.len(), sim.level));
                }
            }
            println!("seed {seed}: {:?} at {:.0}s kills {} level {} | {}", sim.outcome, sim.t, sim.kills, sim.level, fuel_log.join(" "));
        }
    }
}
