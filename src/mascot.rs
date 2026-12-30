//! A chama da ofensiva: um símbolo pequeno e uma mascote com expressões.

use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};

use crate::streak::Streak;

const LIGHT: Color32 = Color32::from_rgb(255, 205, 70);
const ORANGE: Color32 = Color32::from_rgb(255, 150, 25);
const DEEP: Color32 = Color32::from_rgb(240, 84, 20);
const INK: Color32 = Color32::from_rgb(66, 24, 16);
const BLUSH: Color32 = Color32::from_rgb(232, 70, 40);
const TEAR: Color32 = Color32::from_rgb(120, 205, 255);

const FROST: Color32 = Color32::from_rgb(225, 244, 255);
/// Cores da chama congelada, da clara à escura.
pub const ICE: [Color32; 3] = [
    Color32::from_rgb(176, 230, 255),
    Color32::from_rgb(96, 182, 245),
    Color32::from_rgb(48, 116, 214),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    /// Nunca teve uma ofensiva.
    Sleeping,
    /// Perdeu a ofensiva.
    Extinguished,
    /// Um bloqueio salvou o dia de ontem.
    Frozen,
    /// Ainda falta estudar hoje.
    Waiting,
    /// Falta estudar e o dia está acabando.
    Worried,
    /// Foco em andamento.
    Focused,
    /// Já estudou hoje.
    Happy,
    /// Bateu a meta do dia ou chegou a uma marca.
    Cool,
}

impl Mood {
    pub fn new(streak: &Streak, focusing: bool, goal_met: bool, hour: u32) -> Self {
        if focusing {
            Mood::Focused
        } else if streak.done_today && (goal_met || streak.at_milestone()) {
            Mood::Cool
        } else if streak.done_today {
            Mood::Happy
        } else if streak.days == 0 && streak.best > 0 {
            Mood::Extinguished
        } else if streak.days == 0 {
            Mood::Sleeping
        } else if streak.frozen {
            Mood::Frozen
        } else if hour >= 18 {
            Mood::Worried
        } else {
            Mood::Waiting
        }
    }
}

/// Desenha em coordenadas de 0 a 1 dentro de um retângulo.
struct Pen<'a> {
    painter: &'a Painter,
    rect: Rect,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.rect.min + self.rect.size() * vec2(x, y)
    }

    fn part(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.at(x, y), self.rect.size() * vec2(w, h))
    }

    fn unit(&self, size: f32) -> f32 {
        self.rect.width() * size
    }

    fn oval(&self, x: f32, y: f32, rx: f32, ry: f32, color: Color32) {
        let radius = vec2(self.unit(rx), self.unit(ry));
        self.painter
            .add(Shape::ellipse_filled(self.at(x, y), radius, color));
    }

    /// Traço de pontas redondas.
    fn stroke(&self, points: &[(f32, f32)], width: f32, color: Color32) {
        let width = self.unit(width);
        let points: Vec<Pos2> = points.iter().map(|&(x, y)| self.at(x, y)).collect();
        for end in [points[0], points[points.len() - 1]] {
            self.painter.circle_filled(end, width / 2.0, color);
        }
        self.painter.line(points, Stroke::new(width, color));
    }

    /// Curva em forma de "U" (`depth` positivo) ou "∩" (negativo).
    fn curve(&self, x: f32, y: f32, half: f32, depth: f32, width: f32, color: Color32) {
        let points: Vec<_> = (0..=12)
            .map(|i| {
                let t = i as f32 / 6.0 - 1.0;
                (x + t * half, y + depth * (1.0 - t * t))
            })
            .collect();
        self.stroke(&points, width, color);
    }

    /// Boca aberta: reta em cima e redonda embaixo, com a língua.
    fn open_mouth(&self, x: f32, y: f32, half: f32, depth: f32) {
        let half_oval = |half: f32, depth: f32, y: f32| -> Vec<Pos2> {
            (0..=16)
                .map(|i| {
                    let angle = std::f32::consts::PI * i as f32 / 16.0;
                    self.at(x + half * angle.cos(), y + depth * angle.sin())
                })
                .collect()
        };
        let shape = |points, color| Shape::convex_polygon(points, color, Stroke::NONE);
        self.painter.add(shape(half_oval(half, depth, y), INK));
        let tongue = half_oval(half * 0.6, depth * 0.45, y + depth * 0.45);
        self.painter.add(shape(tongue, BLUSH));
    }
}

/// Símbolo simples da chama, para espaços pequenos.
pub fn paint_flame(painter: &Painter, rect: Rect, outer: Color32, inner: Color32) {
    let pen = Pen { painter, rect };
    drop_shape(painter, pen.part(0.0, 0.26, 0.62, 0.66), -0.16, [outer; 2]);
    drop_shape(painter, pen.part(0.04, 0.0, 0.96, 1.0), 0.1, [outer; 2]);
    drop_shape(painter, pen.part(0.27, 0.47, 0.5, 0.45), 0.06, [inner; 2]);
}

pub fn paint_mascot(painter: &Painter, rect: Rect, mood: Mood) {
    let pen = Pen { painter, rect };
    if mood == Mood::Extinguished {
        return paint_extinguished(&pen);
    }
    let frozen = mood == Mood::Frozen;
    let [light, main, deep] = if frozen { ICE } else { [LIGHT, ORANGE, DEEP] };
    // Fagulhas soltas em volta.
    if !matches!(mood, Mood::Sleeping | Mood::Frozen) {
        for (x, y, size) in [
            (0.1, 0.2, 0.06),
            (0.9, 0.24, 0.07),
            (0.02, 0.42, 0.045),
            (0.78, 0.04, 0.05),
        ] {
            let spark = pen.part(x - size / 2.0, y, size, size * 1.7);
            drop_shape(painter, spark, 0.15, [LIGHT, ORANGE]);
        }
    }
    for x in [0.38, 0.62] {
        pen.stroke(&[(x, 0.86), (x, 0.935)], 0.14, deep);
    }

    // Corpo: três línguas de fogo sobre uma base redonda.
    let body = [main, deep];
    drop_shape(painter, pen.part(0.08, 0.2, 0.5, 0.68), -0.22, body);
    drop_shape(painter, pen.part(0.42, 0.16, 0.5, 0.72), 0.24, body);
    drop_shape(painter, pen.part(0.1, 0.0, 0.8, 0.92), 0.08, [light, deep]);
    // Brilho no miolo: camadas fracas, uma dentro da outra, para não ter borda.
    for i in 0..10 {
        let size = 1.0 - i as f32 * 0.09;
        let (w, h) = (0.66 * size, 0.7 * size);
        let glow = pen.part(0.5 - w / 2.0, 0.58 - h * 0.6, w, h);
        drop_shape(painter, glow, 0.05, [light.gamma_multiply(0.075); 2]);
    }

    paint_arms(&pen, mood, main);
    paint_face(&pen, mood);
    if frozen {
        paint_ice(&pen);
    }
}

/// Bloco de gelo em volta da chama.
fn paint_ice(pen: &Pen) {
    let block = pen.part(0.0, 0.1, 1.0, 0.89);
    let round = pen.unit(0.1);
    let tint = Color32::from_rgba_unmultiplied(170, 222, 255, 60);
    pen.painter.rect_filled(block, round, tint);
    let edge = Stroke::new(pen.unit(0.02), FROST);
    pen.painter
        .rect_stroke(block, round, edge, StrokeKind::Inside);
    // Reflexos.
    pen.stroke(&[(0.09, 0.33), (0.2, 0.2)], 0.028, FROST);
    pen.stroke(&[(0.09, 0.45), (0.13, 0.405)], 0.028, FROST);
    pen.stroke(&[(0.9, 0.89), (0.83, 0.95)], 0.028, FROST);
    // Neve acumulada em cima.
    for (x, r) in [(0.6, 0.05), (0.7, 0.07), (0.82, 0.075), (0.92, 0.05)] {
        pen.oval(x, 0.115, r, r * 0.8, FROST);
    }
}

/// Só a brasa: corpo cinza, uma ponta ainda acesa e fumaça.
fn paint_extinguished(pen: &Pen) {
    const ASH: [Color32; 2] = [
        Color32::from_rgb(158, 152, 160),
        Color32::from_rgb(104, 98, 110),
    ];
    const SMOKE: Color32 = Color32::from_rgb(140, 138, 146);
    for (x, top, bottom, width) in [(0.53, 0.0, 0.24, 0.032), (0.68, 0.12, 0.33, 0.024)] {
        let points: Vec<_> = (0..=16)
            .map(|i| {
                let t = i as f32 / 16.0;
                let sway = (t * std::f32::consts::TAU).sin() * 0.04;
                (x + sway, bottom + (top - bottom) * t)
            })
            .collect();
        pen.stroke(&points, width, SMOKE);
    }
    for x in [0.38, 0.62] {
        pen.stroke(&[(x, 0.86), (x, 0.935)], 0.14, ASH[1]);
    }
    drop_shape(pen.painter, pen.part(0.1, 0.27, 0.8, 0.65), 0.08, ASH);
    pen.oval(0.565, 0.335, 0.02, 0.026, ORANGE);
    paint_arms(pen, Mood::Extinguished, ASH[0]);
    paint_face(pen, Mood::Extinguished);
}

fn paint_arms(pen: &Pen, mood: Mood, color: Color32) {
    let arm = |points: &[(f32, f32)]| pen.stroke(points, 0.11, color);
    match mood {
        Mood::Happy => {
            arm(&[(0.15, 0.66), (0.05, 0.54)]);
            arm(&[(0.85, 0.66), (0.95, 0.54)]);
        }
        Mood::Worried => {
            arm(&[(0.17, 0.78), (0.27, 0.74)]);
            arm(&[(0.83, 0.78), (0.73, 0.74)]);
        }
        Mood::Cool => {
            arm(&[(0.13, 0.7), (0.1, 0.8)]);
            // Um braço para cima, comemorando.
            arm(&[(0.87, 0.68), (0.97, 0.57)]);
        }
        // Abraçada, com frio.
        Mood::Frozen => {
            arm(&[(0.17, 0.77), (0.34, 0.82)]);
            arm(&[(0.83, 0.77), (0.66, 0.82)]);
        }
        Mood::Sleeping | Mood::Waiting | Mood::Focused | Mood::Extinguished => {
            arm(&[(0.13, 0.7), (0.09, 0.79)]);
            arm(&[(0.87, 0.7), (0.91, 0.79)]);
        }
    }
}

fn paint_face(pen: &Pen, mood: Mood) {
    const EYES: [f32; 2] = [0.36, 0.64];
    const EYE_Y: f32 = 0.6;
    if matches!(mood, Mood::Happy | Mood::Sleeping | Mood::Waiting) {
        for x in [0.25, 0.75] {
            pen.oval(x, 0.69, 0.055, 0.03, BLUSH.gamma_multiply(0.45));
        }
    }
    let open_eyes = |look_y: f32| {
        for x in EYES {
            pen.oval(x, EYE_Y, 0.062, 0.075, INK);
            pen.oval(
                x + 0.02,
                EYE_Y - 0.026 + look_y,
                0.022,
                0.022,
                Color32::WHITE,
            );
            pen.oval(x - 0.018, EYE_Y + 0.03, 0.011, 0.011, Color32::WHITE);
        }
    };
    match mood {
        Mood::Sleeping => {
            for x in EYES {
                pen.curve(x, EYE_Y, 0.06, 0.035, 0.024, INK);
            }
            pen.oval(0.5, 0.73, 0.028, 0.034, INK);
        }
        Mood::Extinguished => {
            for x in EYES {
                pen.curve(x, EYE_Y, 0.055, 0.03, 0.024, INK);
            }
            pen.stroke(&[(0.28, 0.54), (0.41, 0.5)], 0.024, INK);
            pen.stroke(&[(0.72, 0.54), (0.59, 0.5)], 0.024, INK);
            pen.curve(0.5, 0.75, 0.055, -0.035, 0.024, INK);
        }
        Mood::Frozen => {
            open_eyes(0.0);
            pen.stroke(&[(0.28, 0.5), (0.41, 0.465)], 0.024, INK);
            pen.stroke(&[(0.72, 0.5), (0.59, 0.465)], 0.024, INK);
            // Boca tremendo.
            let points: Vec<_> = (0..5)
                .map(|i| (0.42 + i as f32 * 0.04, 0.725 + (i % 2) as f32 * 0.022))
                .collect();
            pen.stroke(&points, 0.022, INK);
        }
        Mood::Waiting => {
            open_eyes(0.0);
            pen.curve(0.5, 0.71, 0.06, 0.035, 0.024, INK);
        }
        Mood::Happy => {
            for x in EYES {
                pen.curve(x, EYE_Y + 0.02, 0.06, -0.05, 0.028, INK);
            }
            pen.open_mouth(0.5, 0.68, 0.085, 0.1);
        }
        Mood::Focused => {
            open_eyes(0.0);
            pen.stroke(&[(0.26, 0.47), (0.43, 0.53)], 0.034, INK);
            pen.stroke(&[(0.74, 0.47), (0.57, 0.53)], 0.034, INK);
            pen.stroke(&[(0.44, 0.735), (0.56, 0.735)], 0.026, INK);
        }
        Mood::Worried => {
            open_eyes(0.01);
            pen.stroke(&[(0.27, 0.51), (0.41, 0.465)], 0.026, INK);
            pen.stroke(&[(0.73, 0.51), (0.59, 0.465)], 0.026, INK);
            pen.curve(0.5, 0.76, 0.055, -0.035, 0.024, INK);
            for x in [0.31, 0.69] {
                let tear = pen.part(x - 0.03, 0.655, 0.06, 0.09);
                drop_shape(pen.painter, tear, 0.0, [TEAR; 2]);
            }
        }
        Mood::Cool => {
            let lens = Color32::from_rgb(38, 26, 40);
            pen.stroke(&[(0.17, 0.555), (0.83, 0.555)], 0.026, lens);
            for x in EYES {
                let lens_rect = pen.part(x - 0.115, 0.54, 0.23, 0.125);
                let round = pen.unit(0.05);
                pen.painter.rect_filled(lens_rect, round, lens);
                let shine = Color32::from_white_alpha(90);
                pen.stroke(&[(x - 0.06, 0.61), (x - 0.025, 0.57)], 0.02, shine);
            }
            pen.open_mouth(0.52, 0.72, 0.07, 0.075);
        }
    }
}

/// Gota com a ponta para cima e degradê vertical entre as duas cores. `lean`
/// inclina a ponta para um lado.
fn drop_shape(painter: &Painter, rect: Rect, lean: f32, [top, bottom]: [Color32; 2]) {
    const STEPS: usize = 32;
    let edge = |i: usize, side: f32| {
        let y = i as f32 / STEPS as f32;
        // Fina no topo e redonda embaixo; 2,9 leva o máximo da curva a 1.
        let half = 0.5 * 2.9 * y.powf(1.3) * (1.0 - y).sqrt();
        let x = 0.5 + lean * (1.0 - y).powi(2) + side * half;
        rect.min + rect.size() * vec2(x, y)
    };
    let color = |i: usize| top.lerp_to_gamma(bottom, i as f32 / STEPS as f32);
    let mut mesh = Mesh::default();
    for i in 0..=STEPS {
        mesh.colored_vertex(edge(i, -1.0), color(i));
        mesh.colored_vertex(edge(i, 1.0), color(i));
        if i > 0 {
            let b = 2 * i as u32;
            mesh.add_triangle(b - 2, b - 1, b);
            mesh.add_triangle(b - 1, b + 1, b);
        }
    }
    painter.add(Shape::mesh(mesh));
    // O contorno da mesma cor suaviza a borda, que a malha deixa serrilhada.
    if top.is_opaque() {
        for i in 1..=STEPS {
            for side in [-1.0, 1.0] {
                let line = [edge(i - 1, side), edge(i, side)];
                painter.line_segment(line, Stroke::new(1.0_f32, color(i)));
            }
        }
    }
}

pub fn paint_snowflake(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    let stroke = Stroke::new(2.0_f32, color);
    for i in 0..6 {
        let angle = std::f32::consts::TAU * i as f32 / 6.0 + std::f32::consts::FRAC_PI_2;
        let out = Vec2::angled(angle) * radius;
        painter.line_segment([center, center + out], stroke);
        for side in [-0.7, 0.7] {
            let branch = Vec2::angled(angle + side) * radius * 0.4;
            let from = center + out * 0.55;
            painter.line_segment([from, from + branch], Stroke::new(1.3_f32, color));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::streak::DayStatus;

    #[test]
    fn humor_acompanha_a_ofensiva() {
        let streak = |days, done_today| Streak {
            days,
            best: days,
            freezes: 0,
            done_today,
            frozen: false,
            week: [DayStatus::Done; 7],
        };
        let mood = |days, done, goal, hour| Mood::new(&streak(days, done), false, goal, hour);
        assert_eq!(mood(0, false, false, 21), Mood::Sleeping);
        assert_eq!(mood(5, false, false, 9), Mood::Waiting);
        assert_eq!(mood(5, false, false, 21), Mood::Worried);
        assert_eq!(mood(5, true, false, 21), Mood::Happy);
        assert_eq!(mood(5, true, true, 9), Mood::Cool);
        assert_eq!(mood(7, true, false, 9), Mood::Cool, "marca de 7 dias");
        assert_eq!(Mood::new(&streak(0, false), true, false, 9), Mood::Focused);
        let special = |streak: Streak| Mood::new(&streak, false, false, 21);
        let lost = Streak {
            best: 4,
            ..streak(0, false)
        };
        assert_eq!(special(lost), Mood::Extinguished);
        let frozen = Streak {
            frozen: true,
            ..streak(7, false)
        };
        assert_eq!(special(frozen), Mood::Frozen);
    }
}
