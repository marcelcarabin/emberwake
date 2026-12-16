//! Emberwake: keep the lantern lit until dawn.

use emberwake::audio::Audio;
use emberwake::draw::{self, Assets, Fx, View};
use emberwake::sim::*;
use macroquad::prelude::*;

fn window_conf() -> Conf {
    Conf {
        window_title: "Emberwake".to_owned(),
        window_width: 1440,
        window_height: 900,
        high_dpi: true,
        window_resizable: true,
        sample_count: 4,
        icon: None,
        ..Default::default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Title,
    Playing,
    Paused,
    Over,
}

struct Fonts {
    title: Font,
    body: Font,
}

/// Longest night and dawns reached, per difficulty; kept between launches.
#[derive(Default, Clone, Copy)]
struct Record {
    longest: f32,
    dawns: u32,
}

struct App {
    screen: Screen,
    sim: Sim,
    demo: Sim,
    fx: Fx,
    audio: Audio,
    assets: Assets,
    fonts: Fonts,
    difficulty: usize,
    menu: usize,
    records: [Record; 3],
    time: f32,
    after_dawn: f32,
    over_t: f32,
    new_record: bool,
    seed: u64,
    quit: bool,
    autoplay: bool,
}

fn records_path() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    std::path::Path::new(&home).join("Library/Application Support/Emberwake/records.txt")
}

fn load_records() -> [Record; 3] {
    let mut r = [Record::default(); 3];
    if let Ok(text) = std::fs::read_to_string(records_path()) {
        for (i, line) in text.lines().enumerate().take(3) {
            let mut parts = line.split_whitespace();
            r[i].longest = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            r[i].dawns = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        }
    }
    r
}

fn save_records(r: &[Record; 3]) {
    let path = records_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let text: String = r.iter().map(|x| format!("{} {}\n", x.longest, x.dawns)).collect();
    let _ = std::fs::write(path, text);
}

fn ui() -> f32 {
    screen_height() / 900.0
}

fn text(fonts: &Font, s: &str, x: f32, y: f32, size: f32, color: Color) {
    let px = (size * ui()).round().max(6.0) as u16;
    draw_text_ex(s, x, y, TextParams { font: Some(fonts), font_size: px, color, ..Default::default() });
}

fn measure(font: &Font, s: &str, size: f32) -> TextDimensions {
    measure_text(s, Some(font), (size * ui()).round().max(6.0) as u16, 1.0)
}

fn centered(font: &Font, s: &str, cx: f32, y: f32, size: f32, color: Color) {
    let w = measure(font, s, size).width;
    text(font, s, cx - w / 2.0, y, size, color);
}

/// Text with a soft dark halo, readable over the forest.
fn centered_shadow(font: &Font, s: &str, cx: f32, y: f32, size: f32, color: Color) {
    let o = 2.0 * ui();
    centered(font, s, cx + o, y + o, size, Color::new(0.0, 0.0, 0.0, 0.7 * color.a));
    centered(font, s, cx, y, size, color);
}

fn wrap(font: &Font, s: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if measure(font, &next, size).width > width && !line.is_empty() {
            lines.push(std::mem::replace(&mut line, word.to_string()));
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn clock(secs: f32) -> String {
    let s = secs.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

const GOLD: Color = Color::new(1.0, 0.8, 0.45, 1.0);
const PALE: Color = Color::new(0.92, 0.88, 0.8, 1.0);
const DIM: Color = Color::new(0.65, 0.62, 0.58, 1.0);

fn panel(x: f32, y: f32, w: f32, h: f32, border: Color) {
    draw_rectangle(x, y, w, h, Color::new(0.06, 0.05, 0.08, 0.92));
    draw_rectangle_lines(x, y, w, h, 2.0 * ui(), border);
}

fn mouse_in(x: f32, y: f32, w: f32, h: f32) -> bool {
    let (mx, my) = mouse_position();
    mx >= x && mx <= x + w && my >= y && my <= y + h
}

impl App {
    fn difficulty(&self) -> Difficulty {
        Difficulty::ALL[self.difficulty]
    }

    fn start(&mut self) {
        self.seed = self.seed.wrapping_add(0x9E37_79B9) ^ (get_time() * 1000.0) as u64;
        self.sim = Sim::with_difficulty(self.seed, self.difficulty());
        self.fx = Fx { rng_state: self.seed, ..Default::default() };
        self.screen = Screen::Playing;
        self.after_dawn = 0.0;
        self.over_t = 0.0;
        self.new_record = false;
        self.audio.play(&self.audio.click, 0.6);
    }

    fn finish(&mut self) {
        self.screen = Screen::Over;
        self.over_t = 0.0;
        let r = &mut self.records[self.difficulty];
        if self.sim.t > r.longest {
            r.longest = self.sim.t.min(DAWN);
            self.new_record = true;
        }
        if self.sim.outcome == Outcome::Dawn {
            r.dawns += 1;
        }
        if !self.autoplay {
            save_records(&self.records);
        }
    }

    fn sounds(&mut self, events: &[Ev]) {
        for ev in events {
            match ev {
                Ev::Hit(_) => self.audio.play_gapped(0, 0.06, 0.35),
                Ev::Kill(_, k) => {
                    if matches!(k, Kind::Brute | Kind::Hollow) {
                        self.audio.play(&self.audio.kill, 0.9);
                    } else {
                        self.audio.play_gapped(1, 0.05, 0.5);
                    }
                }
                Ev::Pickup => self.audio.play_gapped(2, 0.045, 0.3),
                Ev::Spark(_) => self.audio.play_gapped(3, 0.1, 0.3),
                Ev::Flare(_) => self.audio.play(&self.audio.flare, 0.8),
                Ev::Hurt => self.audio.play(&self.audio.hurt, 0.5),
                Ev::LevelUp => self.audio.play(&self.audio.levelup, 0.6),
                Ev::BrazierLit(_) => self.audio.play(&self.audio.brazier, 0.8),
                Ev::Burst(..) => {}
                Ev::Swarm => self.audio.play(&self.audio.swarm, 0.55),
                Ev::BossSpawn => self.audio.play(&self.audio.boss, 0.9),
                Ev::Dawn => self.audio.play(&self.audio.dawn, 0.8),
                Ev::Death => self.audio.play(&self.audio.death, 0.8),
            }
        }
    }

    fn frame(&mut self) {
        let dt = get_frame_time().min(1.0 / 20.0);
        self.time += dt;
        self.audio.tick(dt);

        if is_key_pressed(KeyCode::M) {
            self.audio.toggle_mute();
        }
        if is_key_pressed(KeyCode::F) {
            let full = !FULLSCREEN.with(|f| f.get());
            FULLSCREEN.with(|f| f.set(full));
            set_fullscreen(full);
        }
        self.audio.set_music(true);

        match self.screen {
            Screen::Title => self.title(dt),
            Screen::Playing => self.playing(dt),
            Screen::Paused => self.paused(),
            Screen::Over => self.over(dt),
        }
    }

    fn input(&self) -> Input {
        if self.autoplay {
            return autopilot(&self.sim);
        }
        let mut d = Vec2::ZERO;
        if is_key_down(KeyCode::W) || is_key_down(KeyCode::Up) {
            d.y -= 1.0;
        }
        if is_key_down(KeyCode::S) || is_key_down(KeyCode::Down) {
            d.y += 1.0;
        }
        if is_key_down(KeyCode::A) || is_key_down(KeyCode::Left) {
            d.x -= 1.0;
        }
        if is_key_down(KeyCode::D) || is_key_down(KeyCode::Right) {
            d.x += 1.0;
        }
        let flare = is_key_pressed(KeyCode::Space) || is_mouse_button_pressed(MouseButton::Right);
        Input { dir: d, flare }
    }

    fn step_world(&mut self, dt: f32) {
        let input = self.input();
        self.sim.step(dt, input);
        let events = std::mem::take(&mut self.sim.events);
        for ev in &events {
            self.fx.react(ev, &self.sim);
        }
        self.sounds(&events);
        self.fx.ambient(&self.sim, dt, self.time);
        self.fx.update(dt);
    }

    fn playing(&mut self, dt: f32) {
        let choosing = !self.sim.choices.is_empty();
        if choosing {
            if self.autoplay {
                let pick = self.sim.rng.below(self.sim.choices.len());
                self.sim.choose(pick);
            }
        } else {
            self.step_world(dt);
        }
        if self.sim.outcome != Outcome::Playing {
            self.finish();
        }
        let view = View::new(self.sim.pos);
        draw::world(&mut self.assets, &mut self.sim, &self.fx, &view, self.time, 0.0);
        self.vignette();
        self.hud(&view);
        if !self.sim.choices.is_empty() {
            self.choose_screen();
        } else if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P) {
            self.screen = Screen::Paused;
            self.menu = 0;
        }
    }

    fn vignette(&self) {
        let (w, h) = (screen_width(), screen_height());
        let hurt = self.fx.hurt;
        let low = (1.0 - self.sim.fuel / 25.0).clamp(0.0, 1.0) * (0.5 + 0.5 * (self.time * 6.0).sin());
        let red = (hurt * 0.35 + low * 0.25).min(0.6);
        if red > 0.01 {
            let band = h * 0.12;
            for i in 0..12 {
                let k = 1.0 - i as f32 / 12.0;
                let c = Color::new(0.7, 0.05, 0.05, red * k * k * 0.5);
                let o = band * i as f32 / 12.0;
                draw_rectangle(0.0, o, w, band / 12.0, c);
                draw_rectangle(0.0, h - o - band / 12.0, w, band / 12.0, c);
                draw_rectangle(o, 0.0, band / 12.0, h, c);
                draw_rectangle(w - o - band / 12.0, 0.0, band / 12.0, h, c);
            }
        }
    }

    fn hud(&mut self, view: &View) {
        let u = ui();
        let (w, h) = (screen_width(), screen_height());
        let sim = &self.sim;
        let s = sim.stats();
        let f = &self.fonts;

        // Experience across the very top.
        let need = sim.xp_needed() as f32;
        draw_rectangle(0.0, 0.0, w, 6.0 * u, Color::new(0.0, 0.0, 0.0, 0.6));
        draw_rectangle(0.0, 0.0, w * (sim.xp as f32 / need).min(1.0), 6.0 * u, GOLD);
        text(&f.title, &format!("Level {}", sim.level), 20.0 * u, 40.0 * u, 28.0, GOLD);
        text(&f.body, &format!("{} shades banished", sim.kills), 20.0 * u, 66.0 * u, 20.0, DIM);

        // The night's progress.
        let cx = w / 2.0;
        let left = DAWN - sim.t;
        let label = if left > 0.0 { format!("Dawn in {}", clock(left)) } else { "Dawn".to_string() };
        centered_shadow(&f.title, &label, cx, 40.0 * u, 28.0, PALE);
        let bw = 320.0 * u;
        let by = 52.0 * u;
        draw_rectangle(cx - bw / 2.0, by, bw, 6.0 * u, Color::new(0.1, 0.1, 0.2, 0.8));
        let k = (sim.t / DAWN).min(1.0);
        let night = Color::new(0.35, 0.4, 0.75, 1.0);
        let dawn = Color::new(1.0, 0.7, 0.4, 1.0);
        let c = Color::new(night.r + (dawn.r - night.r) * k, night.g + (dawn.g - night.g) * k, night.b + (dawn.b - night.b) * k, 1.0);
        draw_rectangle(cx - bw / 2.0, by, bw * k, 6.0 * u, c);
        let mark = cx - bw / 2.0 + bw * (BOSS_AT / DAWN);
        if !sim.boss_spawned {
            draw_rectangle(mark - 1.5 * u, by - 3.0 * u, 3.0 * u, 12.0 * u, Color::new(1.0, 0.3, 0.25, 0.8));
        }

        // The Hollow King's strength.
        if let Some(boss) = sim.enemies.iter().find(|e| e.kind == Kind::Hollow) {
            let bw = 460.0 * u;
            let y = 84.0 * u;
            centered_shadow(&f.title, "The Hollow King", cx, y, 22.0, Color::new(1.0, 0.5, 0.4, 1.0));
            draw_rectangle(cx - bw / 2.0, y + 8.0 * u, bw, 10.0 * u, Color::new(0.1, 0.0, 0.0, 0.8));
            draw_rectangle(cx - bw / 2.0, y + 8.0 * u, bw * (boss.hp / boss.max_hp).max(0.0), 10.0 * u, Color::new(0.85, 0.15, 0.12, 1.0));
        }

        // Oil.
        let ow = 300.0 * u;
        let ox = 24.0 * u;
        let oy = h - 52.0 * u;
        let frac = (sim.fuel / s.max_fuel).clamp(0.0, 1.0);
        let low = frac < 0.25;
        let pulse = if low { 0.6 + 0.4 * (self.time * 8.0).sin() } else { 1.0 };
        text(&f.title, "Lantern oil", ox, oy - 10.0 * u, 22.0, if low { Color::new(1.0, 0.45, 0.35, pulse) } else { PALE });
        draw_rectangle(ox, oy, ow, 18.0 * u, Color::new(0.08, 0.06, 0.04, 0.85));
        draw_rectangle(ox, oy, ow * frac, 18.0 * u, Color::new(1.0, 0.62 * pulse, 0.2, 1.0));
        draw_rectangle(ox, oy, ow * frac, 5.0 * u, Color::new(1.0, 0.85, 0.55, 0.6));
        draw_rectangle_lines(ox, oy, ow, 18.0 * u, 1.5 * u, Color::new(0.6, 0.45, 0.25, 1.0));
        text(&f.body, &format!("{:.0} / {:.0}", sim.fuel, s.max_fuel), ox + ow + 10.0 * u, oy + 16.0 * u, 20.0, DIM);

        // Flare.
        let ready = sim.flare_ready();
        let fx = cx;
        let fy = h - 54.0 * u;
        let r = 26.0 * u;
        draw_circle(fx, fy, r, Color::new(0.06, 0.05, 0.08, 0.85));
        let segs = 48;
        for i in 0..(segs as f32 * ready) as usize {
            let a0 = -std::f32::consts::FRAC_PI_2 + i as f32 / segs as f32 * std::f32::consts::TAU;
            let a1 = a0 + std::f32::consts::TAU / segs as f32;
            draw_line(fx + a0.cos() * r, fy + a0.sin() * r, fx + a1.cos() * r, fy + a1.sin() * r, 4.0 * u, if ready >= 1.0 { GOLD } else { DIM });
        }
        if ready >= 1.0 {
            draw_circle(fx, fy, r * 0.45 * (0.9 + 0.1 * (self.time * 5.0).sin()), Color::new(1.0, 0.85, 0.5, 0.9));
        }
        centered(&f.body, "Flare: Space", fx, fy + r + 22.0 * u, 18.0, DIM);

        // Upgrades held, bottom right.
        let held: Vec<Up> = ALL_UPS.iter().copied().filter(|&up| sim.level_of(up) > 0).collect();
        let mut y = h - 30.0 * u;
        for up in held.iter().rev() {
            let lv = sim.level_of(*up);
            let name = up.name();
            let tw = measure(&f.body, name, 19.0).width;
            let pips_w = 5.0 * 12.0 * u;
            let x = w - 24.0 * u - pips_w;
            text(&f.body, name, x - tw - 10.0 * u, y, 19.0, PALE);
            for i in 0..MAX_LEVEL {
                let c = if i < lv { GOLD } else { Color::new(0.3, 0.27, 0.22, 0.9) };
                draw_circle(x + 6.0 * u + i as f32 * 12.0 * u, y - 6.0 * u, 4.0 * u, c);
            }
            y -= 26.0 * u;
        }

        // Banners.
        for (i, b) in self.fx.banners.iter().enumerate() {
            let a = (b.life / 0.6).min(1.0) * ((3.0 - b.life) / 0.3).min(1.0);
            centered_shadow(&f.title, &b.text, cx, h * 0.3 + i as f32 * 40.0 * u, 34.0, Color::new(b.color.r, b.color.g, b.color.b, a));
        }

        // The nearest unlit brazier, when it's off screen.
        let mut best: Option<Vec2> = None;
        for c in sim.forest.around(sim.pos - Vec2::splat(1500.0), sim.pos + Vec2::splat(1500.0)) {
            if let Some(b) = c.brazier {
                if b.fire == Fire::Unlit && best.is_none_or(|p| p.distance(sim.pos) > b.pos.distance(sim.pos)) {
                    best = Some(b.pos);
                }
            }
        }
        if let Some(p) = best {
            let sp = view.to_screen(p);
            let margin = 40.0 * u;
            let off = sp.x < 0.0 || sp.y < 0.0 || sp.x > w || sp.y > h;
            if off {
                let center = vec2(w, h) / 2.0;
                let d = (sp - center).normalize_or_zero();
                let tx = (w / 2.0 - margin) / d.x.abs().max(0.001);
                let ty = (h / 2.0 - margin) / d.y.abs().max(0.001);
                let q = center + d * tx.min(ty);
                let side = vec2(-d.y, d.x);
                let a = 0.55 + 0.25 * (self.time * 3.0).sin();
                let col = Color::new(0.5, 0.8, 1.0, a);
                draw_triangle(q + d * 14.0 * u, q - d * 6.0 * u + side * 9.0 * u, q - d * 6.0 * u - side * 9.0 * u, col);
                let dist = (p.distance(sim.pos) / 10.0).round() as i32;
                centered(&f.body, &format!("brazier {dist}m"), q.x - d.x * 30.0 * u, q.y - d.y * 30.0 * u + 6.0 * u, 16.0, col);
            }
        }

        if self.audio.muted {
            text(&f.body, "Muted (M)", w - 110.0 * u, 34.0 * u, 18.0, DIM);
        }
    }

    fn choose_screen(&mut self) {
        let u = ui();
        let (w, h) = (screen_width(), screen_height());
        draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.02, 0.62));
        let f = &self.fonts;
        centered_shadow(&f.title, "The flame answers", w / 2.0, h * 0.25, 52.0, GOLD);
        let more = self.sim.pending_levels.saturating_sub(1);
        let sub = if more > 0 { format!("Choose a gift  ({more} more to come)") } else { "Choose a gift".to_string() };
        centered(&f.body, &sub, w / 2.0, h * 0.25 + 40.0 * u, 24.0, DIM);
        let n = self.sim.choices.len();
        let cw = 300.0 * u;
        let ch = 230.0 * u;
        let gap = 30.0 * u;
        let total = n as f32 * cw + (n as f32 - 1.0) * gap;
        let x0 = w / 2.0 - total / 2.0;
        let y = h * 0.38;
        let mut picked = None;
        for (i, up) in self.sim.choices.clone().iter().enumerate() {
            let x = x0 + i as f32 * (cw + gap);
            let hover = mouse_in(x, y, cw, ch);
            let lv = self.sim.level_of(*up);
            let border = if hover { GOLD } else { Color::new(0.5, 0.4, 0.25, 1.0) };
            if hover {
                draw_rectangle(x - 4.0 * u, y - 4.0 * u, cw + 8.0 * u, ch + 8.0 * u, Color::new(1.0, 0.7, 0.3, 0.15));
            }
            panel(x, y, cw, ch, border);
            text(&f.body, &format!("{}", i + 1), x + 14.0 * u, y + 30.0 * u, 22.0, DIM);
            centered(&f.title, up.name(), x + cw / 2.0, y + 56.0 * u, 32.0, PALE);
            let pip_x = x + cw / 2.0 - 2.0 * 16.0 * u;
            for p in 0..MAX_LEVEL {
                let c = if p < lv {
                    GOLD
                } else if p == lv {
                    Color::new(1.0, 0.9, 0.6, 0.5 + 0.5 * (self.time * 5.0).sin().abs())
                } else {
                    Color::new(0.3, 0.27, 0.22, 1.0)
                };
                draw_circle(pip_x + p as f32 * 16.0 * u, y + 80.0 * u, 5.0 * u, c);
            }
            let lines = wrap(&f.body, &up.desc(lv + 1), 22.0, cw - 36.0 * u);
            for (j, line) in lines.iter().enumerate() {
                centered(&f.body, line, x + cw / 2.0, y + 128.0 * u + j as f32 * 28.0 * u, 22.0, PALE);
            }
            if lv == 0 {
                centered(&f.title, "new", x + cw / 2.0, y + ch - 18.0 * u, 20.0, Color::new(0.6, 0.85, 1.0, 1.0));
            }
            if hover && is_mouse_button_pressed(MouseButton::Left) {
                picked = Some(i);
            }
            let key = [KeyCode::Key1, KeyCode::Key2, KeyCode::Key3][i];
            if is_key_pressed(key) {
                picked = Some(i);
            }
        }
        centered(&f.body, "Click a card, or press 1, 2 or 3", w / 2.0, y + ch + 50.0 * u, 20.0, DIM);
        if let Some(i) = picked {
            self.sim.choose(i);
            self.audio.play(&self.audio.click, 0.6);
        }
    }

    fn menu_items(&mut self, items: &[String], x: f32, y0: f32, size: f32, spacing: f32) -> Option<usize> {
        let u = ui();
        if is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S) {
            self.menu = (self.menu + 1) % items.len();
            self.audio.play(&self.audio.click, 0.3);
        }
        if is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W) {
            self.menu = (self.menu + items.len() - 1) % items.len();
            self.audio.play(&self.audio.click, 0.3);
        }
        let mut chosen = None;
        for (i, item) in items.iter().enumerate() {
            let y = y0 + i as f32 * spacing * u;
            let d = measure(&self.fonts.title, item, size);
            let hit = mouse_in(x - d.width / 2.0 - 20.0 * u, y - d.height - 8.0 * u, d.width + 40.0 * u, d.height + 20.0 * u);
            if hit && mouse_delta_position() != Vec2::ZERO {
                self.menu = i;
            }
            let sel = self.menu == i;
            let c = if sel { GOLD } else { PALE };
            if sel {
                let a = 0.6 + 0.4 * (self.time * 4.0).sin();
                let flame = Color::new(1.0, 0.6, 0.2, a);
                draw_circle(x - d.width / 2.0 - 22.0 * u, y - d.height / 2.0 + 2.0 * u, 5.0 * u, flame);
                draw_circle(x + d.width / 2.0 + 22.0 * u, y - d.height / 2.0 + 2.0 * u, 5.0 * u, flame);
            }
            centered_shadow(&self.fonts.title, item, x, y, size, c);
            if hit && is_mouse_button_pressed(MouseButton::Left) {
                chosen = Some(i);
            }
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            chosen = Some(self.menu);
        }
        chosen
    }

    fn title(&mut self, dt: f32) {
        // A quiet demo night behind the title.
        if !self.demo.choices.is_empty() {
            let pick = self.demo.rng.below(self.demo.choices.len());
            self.demo.choose(pick);
        }
        if self.demo.outcome != Outcome::Playing || self.demo.t > 200.0 {
            self.demo = Sim::with_difficulty(self.time as u64 + 3, Difficulty::Gentle);
        }
        let input = autopilot(&self.demo);
        self.demo.step(dt, Input { dir: input.dir * 0.5, flare: input.flare });
        let events = std::mem::take(&mut self.demo.events);
        for ev in &events {
            self.fx.react(ev, &self.demo);
        }
        self.fx.banners.clear();
        self.fx.shake = 0.0;
        self.fx.ambient(&self.demo, dt, self.time);
        self.fx.update(dt);
        let view = View::new(self.demo.pos + vec2(0.0, 60.0));
        draw::world(&mut self.assets, &mut self.demo, &self.fx, &view, self.time, 0.0);

        let u = ui();
        let (w, h) = (screen_width(), screen_height());
        draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.03, 0.35));
        let f = &self.fonts;
        let glow = 0.85 + 0.15 * (self.time * 2.0).sin();
        centered(&f.title, "EMBERWAKE", w / 2.0 + 3.0 * u, h * 0.27 + 3.0 * u, 110.0, Color::new(0.0, 0.0, 0.0, 0.8));
        centered(&f.title, "EMBERWAKE", w / 2.0, h * 0.27, 110.0, Color::new(1.0, 0.62 + 0.14 * glow, 0.3, 1.0));
        centered_shadow(&f.body, "Keep the lantern lit until dawn.", w / 2.0, h * 0.27 + 50.0 * u, 30.0, PALE);

        let rec = self.records[self.difficulty];
        let items = vec!["Begin the night".to_string(), format!("Difficulty:  {}", self.difficulty().name()), "Quit".to_string()];
        if self.menu == 1 {
            if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A) {
                self.difficulty = (self.difficulty + 2) % 3;
                self.audio.play(&self.audio.click, 0.3);
            }
            if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D) {
                self.difficulty = (self.difficulty + 1) % 3;
                self.audio.play(&self.audio.click, 0.3);
            }
        }
        match self.menu_items(&items, w / 2.0, h * 0.5, 40.0, 62.0) {
            Some(0) => self.start(),
            Some(1) => {
                self.difficulty = (self.difficulty + 1) % 3;
                self.audio.play(&self.audio.click, 0.3);
            }
            Some(2) => self.quit = true,
            _ => {}
        }
        let f = &self.fonts;
        let record = if rec.dawns > 0 {
            format!("{}: dawn reached {} time{}", self.difficulty().name(), rec.dawns, if rec.dawns == 1 { "" } else { "s" })
        } else if rec.longest > 0.0 {
            format!("{}: longest night {}", self.difficulty().name(), clock(rec.longest))
        } else {
            String::new()
        };
        centered_shadow(&f.body, &record, w / 2.0, h * 0.5 + 200.0 * u, 22.0, DIM);
        let help = "Move: WASD or arrows    Flare: Space    Pause: Esc    Full screen: F    Mute: M";
        centered_shadow(&f.body, help, w / 2.0, h - 60.0 * u, 20.0, DIM);
        centered_shadow(&f.body, "Your light burns the shades. Embers feed the lantern. Braziers refill it.", w / 2.0, h - 32.0 * u, 20.0, DIM);
        if is_key_pressed(KeyCode::Escape) {
            self.quit = true;
        }
    }

    fn paused(&mut self) {
        let view = View::new(self.sim.pos);
        draw::world(&mut self.assets, &mut self.sim, &self.fx, &view, self.time, 0.0);
        self.hud(&view);
        let (w, h) = (screen_width(), screen_height());
        draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.02, 0.6));
        centered_shadow(&self.fonts.title, "Paused", w / 2.0, h * 0.32, 64.0, GOLD);
        let items = ["Resume".to_string(), "Restart".to_string(), "Leave to title".to_string()];
        match self.menu_items(&items, w / 2.0, h * 0.45, 38.0, 60.0) {
            Some(0) => self.screen = Screen::Playing,
            Some(1) => self.start(),
            Some(2) => {
                self.screen = Screen::Title;
                self.menu = 0;
            }
            _ => {}
        }
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P) {
            self.screen = Screen::Playing;
        }
    }

    fn over(&mut self, dt: f32) {
        self.over_t += dt;
        let won = self.sim.outcome == Outcome::Dawn;
        if won {
            self.after_dawn += dt;
            // The shades melt in the sunrise.
            for e in &mut self.sim.enemies {
                e.hp -= 60.0 * dt;
                e.burning = true;
            }
            let mut i = 0;
            while i < self.sim.enemies.len() {
                if self.sim.enemies[i].hp <= 0.0 {
                    let e = self.sim.enemies.swap_remove(i);
                    self.fx.react(&Ev::Kill(e.pos, Kind::Shade), &self.sim);
                } else {
                    i += 1;
                }
            }
        }
        self.fx.update(dt);
        let view = View::new(self.sim.pos);
        draw::world(&mut self.assets, &mut self.sim, &self.fx, &view, self.time, self.after_dawn);
        let u = ui();
        let (w, h) = (screen_width(), screen_height());
        let a = (self.over_t / 1.5).min(1.0);
        draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.02, if won { 0.25 } else { 0.6 } * a));
        let f = &self.fonts;
        let (title, color) = if won { ("Dawn breaks", Color::new(1.0, 0.85, 0.55, a)) } else { ("The lantern gutters out", Color::new(0.85, 0.75, 0.9, a)) };
        centered_shadow(&f.title, title, w / 2.0, h * 0.28, 72.0, color);
        let sim = &self.sim;
        let mut lines = vec![
            if won { format!("You kept the light through the whole night on {}.", self.difficulty().name()) } else { format!("You lasted {} of the night.", clock(sim.t)) },
            format!("Level {}   ·   {} shades banished", sim.level, sim.kills),
        ];
        if sim.boss_slain {
            lines.push("The Hollow King fell to your flame.".into());
        }
        if self.new_record && !won {
            lines.push("Your longest night yet.".into());
        }
        for (i, l) in lines.iter().enumerate() {
            centered_shadow(&f.body, l, w / 2.0, h * 0.28 + (60.0 + i as f32 * 36.0) * u, 28.0, Color::new(PALE.r, PALE.g, PALE.b, a));
        }
        if self.over_t > 1.0 {
            let items = ["Another night".to_string(), "Leave to title".to_string()];
            match self.menu_items(&items, w / 2.0, h * 0.62, 38.0, 60.0) {
                Some(0) => self.start(),
                Some(1) => {
                    self.screen = Screen::Title;
                    self.menu = 0;
                }
                _ => {}
            }
            if is_key_pressed(KeyCode::Escape) {
                self.screen = Screen::Title;
                self.menu = 0;
            }
        }
    }
}

thread_local! {
    static FULLSCREEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn load_font(bytes: &[u8]) -> Font {
    let mut f = load_ttf_font_from_bytes(bytes).expect("font");
    f.set_filter(FilterMode::Linear);
    f
}

#[macroquad::main(window_conf)]
async fn main() {
    // Self-check hooks for the build; normal launches ignore them.
    //   EMBERWAKE_SHOT=/path.png   save a frame and quit
    //   EMBERWAKE_SHOT_FRAME=n     which frame (default 90)
    //   EMBERWAKE_DEMO=play|choose|over|dawn|boss   start straight into a seeded run, autopiloted
    //   EMBERWAKE_T=secs           fast-forward the run that far first
    //   EMBERWAKE_LIGHTMAP=/path.png  also save the light map each frame
    let shot = std::env::var("EMBERWAKE_SHOT").ok();
    let shot_frame: u32 = std::env::var("EMBERWAKE_SHOT_FRAME").ok().and_then(|v| v.parse().ok()).unwrap_or(90);
    let demo = std::env::var("EMBERWAKE_DEMO").ok();
    let skip: f32 = std::env::var("EMBERWAKE_T").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);

    let mut app = App {
        screen: Screen::Title,
        sim: Sim::new(1),
        demo: Sim::with_difficulty(3, Difficulty::Gentle),
        fx: Fx { rng_state: 5, ..Default::default() },
        audio: Audio::load().await,
        assets: Assets::new(),
        fonts: Fonts {
            title: load_font(include_bytes!("../assets/AlegreyaSansSC-Bold.ttf")),
            body: load_font(include_bytes!("../assets/AlegreyaSans-Medium.ttf")),
        },
        difficulty: 1,
        menu: 0,
        records: load_records(),
        time: 0.0,
        after_dawn: 0.0,
        over_t: 0.0,
        new_record: false,
        seed: 12345,
        quit: false,
        autoplay: false,
    };
    if shot.is_some() {
        app.audio.muted = true;
    }
    if let Some(mode) = demo.as_deref() {
        app.sim = Sim::new(21);
        app.screen = Screen::Playing;
        app.autoplay = true;
        let dt = 1.0 / 60.0;
        while app.sim.t < skip && app.sim.outcome == Outcome::Playing {
            if !app.sim.choices.is_empty() {
                let pick = app.sim.rng.below(app.sim.choices.len());
                app.sim.choose(pick);
            }
            let i = autopilot(&app.sim);
            app.sim.step(dt, i);
            app.sim.fuel = app.sim.fuel.max(40.0);
        }
        match mode {
            "choose" => {
                app.autoplay = false;
                app.sim.pending_levels += 1;
                app.sim.levels[Up::Sparks as usize] = 2;
                app.sim.choices = vec![Up::WideWick, Up::Moths, Up::Sparks];
            }
            "over" => {
                app.sim.outcome = Outcome::Dead;
                app.finish();
            }
            "dawn" => {
                app.sim.t = DAWN;
                app.sim.outcome = Outcome::Dawn;
                app.finish();
            }
            _ => {}
        }
    }

    let mut frames = 0u32;
    while !app.quit {
        app.frame();
        emberwake::opaque::seal();
        frames += 1;
        if let Some(path) = &shot {
            if frames == shot_frame {
                get_screen_data().export_png(path);
                break;
            }
        }
        next_frame().await;
    }
}
