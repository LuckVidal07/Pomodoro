//! Fogo no anel do timer. O anel queima como um pavio: as chamas são mais
//! altas na ponta que está sendo consumida e crescem conforme o tempo passa.
//!
//! Tudo é função do instante atual, sem estado guardado entre quadros.

use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{Color32, Mesh, Painter, Pos2, Shape, Vec2, lerp, vec2};

/// Espaço que as chamas podem ocupar para fora do anel.
pub const MARGIN: f32 = 30.0;
const EMBERS: u32 = 26;

pub struct Fire {
    pub center: Pos2,
    pub radius: f32,
    /// Metade da espessura do anel.
    pub half_width: f32,
    /// Fração do tempo que ainda resta, de 0.0 a 1.0.
    pub remaining: f32,
    /// Relógio da animação, em segundos.
    pub time: f32,
}

impl Fire {
    /// Ângulo da ponta acesa. O anel vai dela até o topo, em sentido horário.
    fn tip(&self) -> f32 {
        TAU * (1.0 - self.remaining.clamp(0.0, 1.0)) - FRAC_PI_2
    }

    fn end(&self) -> f32 {
        TAU - FRAC_PI_2
    }

    /// Força do fogo em um ponto do anel, de 0.0 a 1.0.
    fn strength(&self, angle: f32) -> f32 {
        let spent = 1.0 - self.remaining.clamp(0.0, 1.0);
        let whole_ring = 0.25 + 0.6 * spent;
        let near_tip = (-(angle - self.tip()) * 3.0).exp() * (0.45 + 0.35 * spent);
        (whole_ring + near_tip).min(1.0)
    }

    /// Altura da chama, em pontos. `layer` dá a cada camada um desenho próprio.
    fn height(&self, angle: f32, layer: f32) -> f32 {
        let (a, t) = (angle, self.time + layer * 7.3);
        // Multiplicadores inteiros: a volta completa fecha sem emenda.
        let sway = 1.2 * (a * 5.0 - t * 1.7).sin();
        let tongues = 0.5 + 0.5 * (a * 23.0 + t * 3.4 + sway).sin();
        let detail = 0.5 + 0.5 * (a * 41.0 - t * 6.1 + sway).sin();
        let pulse = 0.5 + 0.5 * (a * 7.0 + t * 2.3).sin();
        let shape = 0.18 + 0.82 * (0.5 * tongues + 0.2 * detail + 0.3 * pulse).powf(1.25);
        // As duas pontas nascem do anel em vez de terminar em um corte reto.
        let ends = ((angle - self.tip()) / 0.05).min((self.end() - angle) / 0.12);
        let ends = if self.remaining >= 0.999 { 1.0 } else { ends };
        MARGIN * shape * self.strength(angle) * ends.clamp(0.0, 1.0)
    }

    pub fn paint(&self, painter: &Painter) {
        let layers = [
            (0.0, 1.0, Color32::from_rgb(255, 59, 20)),
            (1.0, 0.7, Color32::from_rgb(255, 140, 10)),
            (2.0, 0.42, Color32::from_rgb(255, 214, 90)),
        ];
        for (layer, scale, color) in layers {
            painter.add(Shape::mesh(self.flames(layer, scale, color)));
        }
        self.paint_embers(painter);
    }

    fn flames(&self, layer: f32, scale: f32, color: Color32) -> Mesh {
        let mut mesh = Mesh::default();
        let (from, to) = (self.tip(), self.end());
        let steps = ((to - from) * 50.0).ceil().max(4.0) as u32;
        for i in 0..=steps {
            let angle = lerp(from..=to, i as f32 / steps as f32);
            let out = Vec2::angled(angle);
            let height = self.height(angle, layer) * scale;
            let edge = self.center + out * (self.radius + self.half_width * 0.8);
            // O calor sobe: as línguas se inclinam para cima, sem invadir o meio.
            let lift = vec2(0.0, -0.45 * height * (1.0 - out.y.max(0.0)));
            let alpha = 0.55 + 0.45 * self.strength(angle);
            mesh.colored_vertex(
                self.center + out * (self.radius - self.half_width * 0.4),
                color.gamma_multiply(0.0),
            );
            mesh.colored_vertex(edge, color.gamma_multiply(alpha));
            mesh.colored_vertex(edge + out * height + lift, color.gamma_multiply(0.0));
            if i > 0 {
                let b = i * 3;
                for (p, q) in [(0, 1), (1, 2)] {
                    mesh.add_triangle(b - 3 + p, b - 3 + q, b + p);
                    mesh.add_triangle(b - 3 + q, b + q, b + p);
                }
            }
        }
        mesh
    }

    fn paint_embers(&self, painter: &Painter) {
        let (tip, end) = (self.tip(), self.end());
        for i in 0..EMBERS {
            let life = lerp(0.9..=1.9, random(i, 0));
            let clock = self.time / life + random(i, 1);
            let (cycle, age) = (clock.floor() as u32, clock.fract());
            // Quase todas saem da ponta acesa; as outras, do resto do anel.
            let spread = if i % 4 == 0 { end - tip } else { 0.12 };
            let angle = (tip + spread * random(i, cycle.wrapping_add(2))).min(end);
            if random(i, cycle.wrapping_add(99)) > self.strength(angle) {
                continue;
            }
            let out = Vec2::angled(angle);
            let drift = (self.time * 3.0 + i as f32).sin() * 3.0 * age;
            let position = self.center
                + out * (self.radius + self.half_width + MARGIN * 0.55 * age)
                + vec2(drift, -MARGIN * 0.6 * age);
            let color = Color32::from_rgb(255, (210.0 - 120.0 * age) as u8, 60);
            painter.circle_filled(
                position,
                lerp(1.9..=0.6, age),
                color.gamma_multiply(1.0 - age),
            );
        }
    }
}

/// Valor fixo de 0.0 a 1.0 para cada par, sem depender de sorteio.
fn random(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ (x >> 12)).wrapping_mul(0x297A_2D39);
    (x ^ (x >> 15)) as f32 / u32::MAX as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fire(remaining: f32, time: f32) -> Fire {
        Fire {
            center: Pos2::ZERO,
            radius: 100.0,
            half_width: 5.0,
            remaining,
            time,
        }
    }

    #[test]
    fn cresce_com_o_tempo_e_e_mais_forte_na_ponta() {
        let (early, late) = (fire(0.9, 0.0), fire(0.2, 0.0));
        assert!(late.strength(late.end()) > early.strength(early.end()));
        assert!(early.strength(early.tip()) > early.strength(early.end()));
    }

    #[test]
    fn chamas_validas_e_dentro_da_margem() {
        for remaining in [1.0, 0.999, 0.5, 0.01, 0.0] {
            for time in [0.0, 1.7, 20_000.3] {
                let mesh = fire(remaining, time).flames(0.0, 1.0, Color32::RED);
                assert!(mesh.is_valid());
                for v in &mesh.vertices {
                    let distance = v.pos.to_vec2().length();
                    assert!(distance.is_finite());
                    assert!(distance <= 105.0 + MARGIN * 1.45, "{distance}");
                }
            }
        }
    }
}
