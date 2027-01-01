//! Aba Dicas.

use chrono::{Datelike, Local};
use eframe::egui::{Button, Label, RichText, ScrollArea, Sense, Ui, vec2};

use super::{BUTTON_RADIUS, Window, bold, card, fold, hand, heading, pal};
use crate::i18n::pick;
use crate::mascot::{Mood, paint_mascot};
use crate::tips::{SECTIONS, daily, personal};

impl Window {
    pub(super) fn tips_tab(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("tips_tab").show(ui, |ui| {
            card(ui, |ui| self.daily_tip(ui));
            let tips = personal(&self.state);
            if !tips.is_empty() {
                ui.add_space(8.0);
                card(ui, |ui| {
                    heading(ui, t!("Para você", "For you"));
                    for tip in tips {
                        ui.add(Label::new(tip).wrap());
                    }
                });
            }
            for (i, (title, tips)) in SECTIONS.into_iter().enumerate() {
                ui.add_space(8.0);
                card(ui, |ui| {
                    let open = self.open_tips == Some(i);
                    let about = tf!("{} dicas", "{} tips", tips.len());
                    if fold(ui, open, pick(title), &about) {
                        self.open_tips = (!open).then_some(i);
                    }
                    if !open {
                        return;
                    }
                    ui.separator();
                    for tip in tips {
                        ui.add_space(2.0);
                        ui.label(RichText::new(pick(tip.title)).font(bold(15.0)));
                        ui.add(Label::new(RichText::new(pick(tip.text)).color(pal().muted)).wrap());
                    }
                });
            }
        });
    }

    fn daily_tip(&mut self, ui: &mut Ui) {
        let day = Local::now().date_naive().num_days_from_ce() as usize;
        let tip = daily(day + self.tip_offset);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(80.0, 88.0), Sense::hover());
            paint_mascot(ui.painter(), rect, Mood::Waiting, None);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(t!("Dica do dia", "Tip of the day"))
                        .size(13.0)
                        .color(pal().muted),
                );
                ui.label(RichText::new(pick(tip.title)).font(bold(16.0)));
                ui.add(Label::new(pick(tip.text)).wrap());
                let button =
                    Button::new(t!("Outra dica", "Another tip")).corner_radius(BUTTON_RADIUS);
                if hand(ui.add(button)).clicked() {
                    self.tip_offset += 1;
                }
            });
        });
    }
}
