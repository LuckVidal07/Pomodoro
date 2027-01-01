//! Aba Conquistas.

use eframe::egui::{
    Align, Align2, Button, Color32, Label, Layout, RichText, ScrollArea, Sense, Shape,
};
use eframe::egui::{Stroke, Ui, pos2, vec2};

use super::{Window, bold, card, hand, heading, meter, pal, segments};
use crate::achievements::{HOUR_MEDALS, Mastery, earned, hours, streak_medals};
use crate::app::count;
use crate::history::format_duration;
use crate::ipc::Request;

const BRONZE: Color32 = Color32::from_rgb(214, 142, 88);
const SILVER: Color32 = Color32::from_rgb(190, 200, 212);
const GOLD: Color32 = Color32::from_rgb(250, 198, 60);
const INK: Color32 = Color32::from_rgb(48, 34, 20);
const PER_ROW: usize = 5;

impl Window {
    pub(super) fn achievements_tab(&mut self, ui: &mut Ui) {
        let s = &self.state;
        let total: u64 = s.mastery.iter().map(|(_, seconds)| seconds).sum();
        ScrollArea::vertical()
            .id_salt("achievements_tab")
            .show(ui, |ui| {
                let names = [t!("Maestria", "Mastery"), t!("Medalhas", "Medals")];
                if let Some(i) = segments(ui, &names, usize::from(self.medals)) {
                    self.medals = i == 1;
                }
                ui.add_space(8.0);
                let s = &self.state;
                if !self.medals {
                    card(ui, |ui| self.mastery(ui, total));
                    return;
                }
                card(ui, |ui| {
                    let best = s.streak.best;
                    medals(
                        ui,
                        t!("Medalhas de ofensiva", "Streak medals"),
                        streak_medals(),
                        best,
                        t!("dias", "days"),
                    );
                });
                ui.add_space(8.0);
                card(ui, |ui| {
                    medals(
                        ui,
                        t!("Medalhas de tempo", "Time medals"),
                        &HOUR_MEDALS,
                        hours(total),
                        t!("horas", "hours"),
                    );
                });
            });
    }

    fn mastery(&self, ui: &mut Ui, total: u64) {
        title(
            ui,
            t!("Nível em cada matéria", "Level in each subject"),
            &tf!("{} no total", "{} in total", format_duration(total)),
        );
        // As já estudadas, inclusive as que saíram da lista, e depois as outras.
        let s = &self.state;
        let removed = &s.config.conquistas_removidas;
        let studied = s.mastery.iter().map(|(name, seconds)| (name, *seconds));
        let studied = studied.filter(|(name, _)| !removed.contains(name));
        let new = s.config.materias.iter();
        let new = new.filter(|m| !s.mastery.iter().any(|(name, _)| name == *m));
        for (name, seconds) in studied.chain(new.map(|name| (name, 0))) {
            let mastery = Mastery::new(seconds);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                level_badge(ui, mastery.level);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    title_row(ui, name, mastery.name());
                    meter(ui, mastery.progress(), pal().mark);
                    let time = format_duration(seconds);
                    let detail = tf!(
                        "{time} de estudo, {}",
                        "{time} studied, {}",
                        mastery.next_text()
                    );
                    ui.label(RichText::new(detail).size(13.0).color(pal().muted));
                    if !s.config.materias.contains(name) {
                        self.old_subject(ui, name);
                    }
                });
            });
        }
        let hidden = s.mastery.iter().filter(|(name, _)| removed.contains(name));
        let hidden = hidden.count();
        if hidden > 0 {
            ui.add_space(4.0);
            let text = count(
                hidden as u64,
                t!("conquista removida", "removed achievement"),
                t!("conquistas removidas", "removed achievements"),
            );
            if link(ui, &tf!("Trazer de volta {text}", "Bring back {text}")) {
                (self.send)(Request::RestoreMasteries);
            }
        }
    }

    /// Matéria que saiu da lista: a conquista fica até ser removida aqui.
    fn old_subject(&self, ui: &mut Ui, name: &str) {
        ui.horizontal(|ui| {
            let note = RichText::new(t!("Fora da sua lista", "Not in your list")).size(13.0);
            ui.label(note.color(pal().muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if link(ui, t!("Remover conquista", "Remove achievement")) {
                    (self.send)(Request::RemoveMastery(name.into()));
                }
            });
        });
    }
}

fn link(ui: &mut Ui, text: &str) -> bool {
    let text = RichText::new(text).size(13.0).color(pal().text).underline();
    hand(ui.add(Button::new(text).frame(false))).clicked()
}

fn title(ui: &mut Ui, text: &str, right: &str) {
    ui.horizontal(|ui| {
        heading(ui, text);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(right).color(pal().muted));
        });
    });
}

fn title_row(ui: &mut Ui, name: &str, level: &str) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(level).strong());
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(name).truncate());
            });
        });
    });
}

/// Escudo com o número do nível, de 1 a 6.
fn level_badge(ui: &mut Ui, level: usize) {
    let (rect, _) = ui.allocate_exact_size(vec2(40.0, 46.0), Sense::hover());
    let at = |x: f32, y: f32| rect.min + rect.size() * vec2(x, y);
    let color = [pal().hover, BRONZE, BRONZE, SILVER, GOLD, GOLD][level];
    let shield = vec![
        at(0.5, 0.04),
        at(0.9, 0.16),
        at(0.9, 0.56),
        at(0.74, 0.8),
        at(0.5, 0.96),
        at(0.26, 0.8),
        at(0.1, 0.56),
        at(0.1, 0.16),
    ];
    let edge = Stroke::new(2.0_f32, color.lerp_to_gamma(Color32::BLACK, 0.25));
    ui.painter().add(Shape::convex_polygon(shield, color, edge));
    let ink = if level == 0 { pal().text } else { INK };
    let number = (level + 1).to_string();
    let center = at(0.5, 0.47);
    ui.painter()
        .text(center, Align2::CENTER_CENTER, number, bold(18.0), ink);
}

fn medals(ui: &mut Ui, name: &str, medals: &[u32], value: u32, unit: &str) {
    let won = earned(medals, value);
    title(ui, name, &tf!("{won} de {}", "{won} of {}", medals.len()));
    ui.add_space(2.0);
    let width = ui.available_width() / PER_ROW as f32;
    for (row, chunk) in medals.chunks(PER_ROW).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (column, target) in chunk.iter().enumerate() {
                let index = row * PER_ROW + column;
                medal(ui, width, *target, index, index < won, unit);
            }
        });
    }
    if let Some(next) = medals.get(won) {
        let missing = next - value;
        // "horas" e "dias" perdem o "s" no singular.
        let text = match missing {
            1 => tf!(
                "Falta 1 {} para a próxima.",
                "1 {} to the next one.",
                &unit[..unit.len() - 1]
            ),
            n => tf!(
                "Faltam {n} {unit} para a próxima.",
                "{n} {unit} to the next one."
            ),
        };
        ui.label(RichText::new(text).size(13.0).color(pal().muted));
    }
}

fn medal(ui: &mut Ui, width: f32, target: u32, index: usize, won: bool, unit: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 66.0), Sense::hover());
    let p = pal();
    let painter = ui.painter();
    let center = pos2(rect.center().x, rect.top() + 38.0);
    let metal = [BRONZE, SILVER, GOLD][(index / 3).min(2)];
    let (ribbon, face, ink) = if won {
        (p.accent, metal, INK)
    } else {
        (p.hover, p.raised, p.muted)
    };
    // Fita em "V" por trás da medalha.
    for side in [-1.0, 1.0] {
        let points = vec![
            center + vec2(side * 16.0, -36.0),
            center + vec2(side * 6.0, -36.0),
            center + vec2(-side * 4.0, -12.0),
            center + vec2(side * 8.0, -12.0),
        ];
        painter.add(Shape::convex_polygon(points, ribbon, Stroke::NONE));
    }
    let edge = face.lerp_to_gamma(Color32::BLACK, 0.22);
    painter.circle_filled(center, 24.0, edge);
    painter.circle_filled(center, 20.5, face);
    let size = if target >= 1000 { 14.0 } else { 17.0 };
    let number = center - vec2(0.0, 4.0);
    painter.text(number, Align2::CENTER_CENTER, target, bold(size), ink);
    let unit = if target == 1 {
        &unit[..unit.len() - 1]
    } else {
        unit
    };
    let below = center + vec2(0.0, 9.5);
    let font = eframe::egui::FontId::proportional(10.5);
    painter.text(below, Align2::CENTER_CENTER, unit, font, ink);
    let state = if won {
        t!("conquistada", "earned")
    } else {
        t!("ainda não conquistada", "not earned yet")
    };
    response.on_hover_text(format!("{target} {unit}: {state}"));
}
