//! Desenha o ícone da bandeja no estilo da barra de menus do macOS: traços
//! finos, sem fundo, na cor do texto do painel. É um cronômetro cujo aro esvazia
//! em volta dos minutos restantes; antes de começar, mostra os ponteiros.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use ksni::Icon;

use crate::theme::Rgb;

/// 22/24 px para telas comuns, os demais para telas com escala maior.
const SIZES: [usize; 4] = [22, 24, 48, 64];
/// Amostras por eixo em cada pixel, para suavizar as bordas.
const SAMPLES: usize = 4;

/// Centro do mostrador: um pouco abaixo do meio, para caber a coroa em cima.
const DIAL_Y: f32 = 0.13;
const RING_RADIUS: f32 = 0.79;
const RING_HALF_STROKE: f32 = 0.075;
/// Opacidade da parte já gasta do anel.
const SPENT: f32 = 0.3;
/// Opacidade de tudo quando o timer está pausado.
const PAUSED: f32 = 0.55;

type Point = (f32, f32);
type Segment = (Point, Point);

/// Coroa e botão lateral, em relação ao centro do mostrador.
const BUTTONS: [Segment; 3] = [
    ((-0.17, -1.04), (0.17, -1.04)),
    ((0.0, -1.04), (0.0, -0.8)),
    ((0.65, -0.77), (0.77, -0.65)),
];
/// Ponteiros parados às quatro horas, um desenho de relógio fácil de reconhecer.
const HANDS: [Segment; 2] = [((0.0, 0.0), (0.0, -0.46)), ((0.0, 0.0), (0.3, 0.18))];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glyph {
    Clock,
    Minutes(u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub color: Rgb,
    pub paused: bool,
    pub glyph: Glyph,
    /// Fração restante, de 0.0 a 1.0.
    pub remaining: f32,
}

pub fn render(look: Look) -> Vec<Icon> {
    let strokes = match look.glyph {
        Glyph::Clock => HANDS.to_vec(),
        Glyph::Minutes(m) => number(m.min(99)),
    };
    SIZES
        .iter()
        .map(|&size| render_size(look, &strokes, size))
        .collect()
}

fn render_size(look: Look, strokes: &[Segment], size: usize) -> Icon {
    let mut data = Vec::with_capacity(size * size * 4);
    let step = 2.0 / (size * SAMPLES) as f32;
    // Em tamanhos pequenos o traço precisa de pelo menos 1,5 px para ser lido.
    let half_stroke = (1.5 / size as f32).max(0.055);
    let strength = if look.paused { PAUSED } else { 1.0 };
    for y in 0..size {
        for x in 0..size {
            let mut alpha = 0.0;
            for i in 0..SAMPLES * SAMPLES {
                let p = (
                    ((x * SAMPLES + i % SAMPLES) as f32 + 0.5) * step - 1.0,
                    ((y * SAMPLES + i / SAMPLES) as f32 + 0.5) * step - 1.0 - DIAL_Y,
                );
                alpha += opacity(look, strokes, half_stroke, p);
            }
            alpha *= strength / (SAMPLES * SAMPLES) as f32;
            data.push((alpha * 255.0).round() as u8);
            data.extend(look.color);
        }
    }
    Icon {
        width: size as i32,
        height: size as i32,
        data,
    }
}

/// Opacidade em um ponto, medido a partir do centro do mostrador.
fn opacity(look: Look, strokes: &[Segment], half_stroke: f32, p: Point) -> f32 {
    let radius = p.0.hypot(p.1);
    if (radius - RING_RADIUS).abs() <= RING_HALF_STROKE {
        // Ângulo a partir do topo, em sentido horário, de 0 a 1.
        let turn = (p.0.atan2(-p.1) / TAU).rem_euclid(1.0);
        return if turn >= 1.0 - look.remaining {
            1.0
        } else {
            SPENT
        };
    }
    let (shapes, reach) = if radius > RING_RADIUS {
        (&BUTTONS[..], 0.075)
    } else {
        (strokes, half_stroke)
    };
    if shapes.iter().any(|&s| distance(p, s) <= reach) {
        1.0
    } else {
        0.0
    }
}

fn distance(p: Point, (a, b): Segment) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length2 = dx * dx + dy * dy;
    let t = if length2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// Traços do número, centrado na origem.
fn number(value: u32) -> Vec<Segment> {
    if value < 10 {
        return digit(value, 0.0);
    }
    let mut segments = digit(value / 10, -0.28);
    segments.extend(digit(value % 10, 0.28));
    segments
}

/// Um algarismo arredondado, com cerca de 0,4 de largura e 0,8 de altura.
fn digit(value: u32, offset: f32) -> Vec<Segment> {
    const SCALE: f32 = 0.93;
    let mut points: Vec<Point> = Vec::new();
    match value {
        0 => arc(&mut points, (0.0, 0.0), (0.21, 0.4), 0.0, TAU),
        1 => points.extend([(-0.13, -0.25), (0.05, -0.4), (0.05, 0.4)]),
        2 => {
            arc(&mut points, (0.0, -0.19), (0.2, 0.21), -PI, 0.25 * PI);
            points.extend([(-0.2, 0.4), (0.21, 0.4)]);
        }
        3 => {
            arc(&mut points, (0.0, -0.2), (0.18, 0.2), -0.85 * PI, FRAC_PI_2);
            arc(&mut points, (0.0, 0.2), (0.2, 0.2), -FRAC_PI_2, 0.85 * PI);
        }
        4 => points.extend([(0.1, 0.4), (0.1, -0.4), (-0.22, 0.19), (0.23, 0.19)]),
        5 => {
            points.extend([(0.17, -0.4), (-0.14, -0.4), (-0.18, -0.03)]);
            arc(&mut points, (0.0, 0.14), (0.2, 0.26), -0.7 * PI, 0.8 * PI);
        }
        6 | 9 => {
            points.push((0.1, -0.4));
            arc(&mut points, (0.0, 0.16), (0.2, 0.24), -0.92 * PI, 1.08 * PI);
        }
        7 => points.extend([(-0.2, -0.4), (0.2, -0.4), (-0.07, 0.4)]),
        _ => {
            arc(&mut points, (0.0, -0.2), (0.17, 0.2), FRAC_PI_2, 2.5 * PI);
            arc(&mut points, (0.0, 0.2), (0.2, 0.2), -FRAC_PI_2, 1.5 * PI);
        }
    }
    if value == 9 {
        // O 9 é o 6 girado meia volta.
        for p in &mut points {
            *p = (-p.0, -p.1);
        }
    }
    points
        .windows(2)
        .map(|w| {
            let place = |p: Point| (p.0 * SCALE + offset, p.1 * SCALE);
            (place(w[0]), place(w[1]))
        })
        .collect()
}

/// Arco de elipse aproximado por retas. O ângulo cresce em sentido horário.
fn arc(points: &mut Vec<Point>, center: Point, radius: Point, from: f32, to: f32) {
    const STEPS: usize = 14;
    points.extend((0..=STEPS).map(|i| {
        let angle = from + (to - from) * i as f32 / STEPS as f32;
        (
            center.0 + radius.0 * angle.cos(),
            center.1 + radius.1 * angle.sin(),
        )
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(glyph: Glyph, paused: bool) -> Look {
        Look {
            color: [252; 3],
            paused,
            glyph,
            remaining: 0.5,
        }
    }

    fn strongest(icon: &Icon) -> u8 {
        icon.data.chunks(4).map(|p| p[0]).max().unwrap()
    }

    #[test]
    fn gera_todos_os_tamanhos_com_fundo_transparente() {
        for icon in render(look(Glyph::Minutes(25), false)) {
            assert_eq!(icon.data.len() as i32, icon.width * icon.height * 4);
            assert_eq!(icon.data[0], 0, "canto transparente");
            assert_eq!(strongest(&icon), 255);
        }
    }

    #[test]
    fn pausado_fica_mais_apagado() {
        let icons = render(look(Glyph::Clock, true));
        assert!(icons.iter().all(|i| strongest(i) < 160));
    }

    #[test]
    fn anel_esvazia_em_sentido_horario() {
        let at = |x| opacity(look(Glyph::Clock, false), &[], 0.1, (x, 0.0));
        assert_eq!(at(RING_RADIUS), SPENT, "direita já passou");
        assert_eq!(at(-RING_RADIUS), 1.0, "esquerda ainda resta");
    }

    #[test]
    fn numeros_cabem_dentro_do_anel() {
        for value in 0..100 {
            for (a, b) in number(value) {
                for p in [a, b] {
                    assert!(p.0.hypot(p.1) < RING_RADIUS - 0.13, "{value}: {p:?}");
                }
            }
        }
    }
}
