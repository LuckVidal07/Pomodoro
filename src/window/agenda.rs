//! Aba Agenda: o cronograma da semana.

use chrono::{Local, Timelike};
use eframe::egui::{
    Align, Button, ComboBox, DragValue, Label, Layout, RichText, ScrollArea, Ui, vec2,
};

use super::{
    BUTTON_RADIUS, Window, bold, card, group_filter, hand, heading, pal, picked_subject,
    subject_choices, subject_list_id,
};
use crate::agenda::{Planned, Slot, current, format_time, parse_time, plan, weekday_name};
use crate::history::format_duration;
use crate::ipc::{Request, Tab};

/// Horário sendo preenchido no formulário.
pub struct Draft {
    pub day: usize,
    pub start: u32,
    pub minutes: u32,
    /// Vazio até o usuário escolher: vale a matéria atual.
    pub subject: Option<String>,
}

impl Draft {
    pub fn new(today: usize) -> Self {
        Self {
            day: today,
            start: 19 * 60,
            minutes: 60,
            subject: None,
        }
    }
}

impl Window {
    pub(super) fn agenda_tab(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().show(ui, |ui| {
            card(ui, |ui| {
                heading(ui, t!("Cronograma da semana", "Weekly schedule"));
                self.day_picker(ui);
                ui.add_space(4.0);
                self.day_slots(ui);
            });
            ui.add_space(8.0);
            card(ui, |ui| self.slot_form(ui));
            if !self.state.config.cronograma.is_empty() {
                ui.add_space(8.0);
                card(ui, |ui| self.week_total(ui));
            }
        });
    }

    fn day_picker(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding.x = 2.0;
            let width = (ui.available_width() - 24.0) / 7.0;
            for (i, name) in (0..7).map(weekday_name).enumerate() {
                let p = pal();
                let selected = self.slot.day == i;
                let color = if selected { p.on_accent } else { p.text };
                let mut text = RichText::new(name).size(14.0).color(color);
                if i == self.today {
                    text = text.underline();
                }
                let button = Button::selectable(selected, text)
                    .fill(if selected { p.accent } else { p.raised })
                    .frame_when_inactive(true)
                    .corner_radius(BUTTON_RADIUS)
                    .min_size(vec2(width, 30.0));
                if hand(ui.add(button)).clicked() {
                    self.slot.day = i;
                }
            }
        });
    }

    fn day_slots(&mut self, ui: &mut Ui) {
        let is_today = self.slot.day == self.today;
        let slots = &self.state.config.cronograma;
        let slots = plan(slots, self.slot.day, &self.state.today_subjects);
        if slots.is_empty() {
            let note = t!(
                "Nada marcado neste dia. Adicione um horário abaixo.",
                "Nothing planned for this day. Add a time slot below."
            );
            ui.label(RichText::new(note).color(pal().muted));
            return;
        }
        let mut study = None;
        for Planned { slot, missing } in &slots {
            let done = is_today && *missing == 0;
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let remove = Button::new(
                        RichText::new(t!("Remover", "Remove"))
                            .size(13.0)
                            .color(pal().muted),
                    )
                    .frame(false);
                    if hand(ui.add(remove)).clicked() {
                        (self.send)(Request::RemoveSlot(slot.clone()));
                    }
                    if done {
                        ui.label(RichText::new(t!("Feito", "Done")).color(pal().phases[1]));
                    } else if is_today {
                        let button =
                            Button::new(t!("Estudar", "Study")).corner_radius(BUTTON_RADIUS);
                        if hand(ui.add(button)).clicked() {
                            study = Some(slot.materia.clone());
                        }
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new(slot.time_text()).color(pal().muted));
                        ui.add(Label::new(&slot.materia).truncate());
                    });
                });
            });
        }
        if let Some(subject) = study {
            (self.send)(Request::SelectSubject(subject));
            self.tab = Tab::Timer;
        }
    }

    /// No Timer: o horário que a agenda pede agora e o que vem depois.
    pub(super) fn followed_slot(&mut self, ui: &mut Ui) {
        let config = &self.state.config;
        let plan = plan(&config.cronograma, self.today, &self.state.today_subjects);
        let now = Local::now();
        let minute = now.hour() * 60 + now.minute();
        let muted =
            |text: String| Label::new(RichText::new(text).size(14.0).color(pal().muted)).truncate();
        let Some(planned) = current(&plan, minute) else {
            let text = if plan.is_empty() {
                t!("Nada na agenda de hoje", "Nothing scheduled today")
            } else {
                t!("Agenda de hoje concluída!", "Today's schedule is done!")
            };
            ui.label(RichText::new(text).font(bold(16.0)));
            ui.add(muted(tf!(
                "O foco conta para {}",
                "Focus time counts toward {}",
                config.materia_atual
            )));
            if plan.is_empty() {
                let text = RichText::new(t!("Montar a agenda", "Set up the schedule")).size(14.0);
                if hand(ui.add(Button::new(text).frame(false))).clicked() {
                    self.tab = Tab::Agenda;
                }
            }
            return;
        };
        let slot = &planned.slot;
        // Um foco já começado termina na matéria em que começou.
        let other = config.materia_atual != slot.materia;
        let name = RichText::new(&config.materia_atual).font(bold(16.0));
        ui.add(Label::new(name).truncate());
        if other {
            ui.add(muted(tf!(
                "Depois deste foco: {}",
                "After this focus: {}",
                slot.materia
            )));
            return;
        }
        ui.add(muted(planned.status_text(minute)));
        let next = plan
            .iter()
            .filter(|p| p.missing > 0 && p.slot.start() > slot.start());
        if let Some(next) = next.min_by_key(|p| p.slot.start()) {
            let Slot {
                materia, inicio, ..
            } = &next.slot;
            ui.add(muted(tf!(
                "Depois: {materia}, {inicio}",
                "Then: {materia}, {inicio}"
            )));
        }
    }

    fn slot_form(&mut self, ui: &mut Ui) {
        heading(
            ui,
            &tf!(
                "Novo horário ({})",
                "New time slot ({})",
                weekday_name(self.slot.day)
            ),
        );
        let config = &self.state.config;
        let draft = &mut self.slot;
        // A matéria escolhida pode ter sido removida nesse meio-tempo.
        draft.subject = draft.subject.take().filter(|s| config.materias.contains(s));
        if let Some(group) = group_filter(ui, config, ui.available_width()) {
            if !group.is_empty() {
                draft.subject = config.last_of(&group).cloned();
            }
            (self.send)(Request::FilterGroup(group));
        }
        let mut subject = draft
            .subject
            .clone()
            .unwrap_or_else(|| config.materia_atual.clone());
        ComboBox::from_id_salt(subject_list_id("materia do horario", config))
            .width(ui.available_width())
            .height(320.0)
            .truncate()
            .selected_text(picked_subject(config, &subject))
            .show_ui(ui, |ui| {
                if let Some(name) = subject_choices(ui, config, &subject) {
                    draft.subject = Some(name);
                }
            });
        if let Some(chosen) = &draft.subject {
            subject.clone_from(chosen);
        }
        let mut add = None;
        let mut problem = None;
        ui.horizontal(|ui| {
            ui.label(t!("Início", "Start"));
            let start = DragValue::new(&mut draft.start)
                .range(0..=23 * 60 + 55)
                .speed(1.0)
                .custom_formatter(|n, _| format_time(n as u32))
                .custom_parser(|text| parse_time(text).map(f64::from));
            if ui.add_sized([64.0, 30.0], start).dragged() {
                draft.start -= draft.start % 5;
            }
            ui.label(t!("Duração", "Length"));
            let minutes = DragValue::new(&mut draft.minutes)
                .range(5..=600)
                .speed(1.0)
                .suffix(" min");
            if ui.add_sized([78.0, 30.0], minutes).dragged() {
                draft.minutes -= draft.minutes % 5;
            }
            let slot = Slot::new(draft.day, draft.start, draft.minutes, &subject);
            let conflict = config.cronograma.iter().find(|s| s.overlaps(&slot));
            problem = match conflict {
                Some(s) => Some(tf!(
                    "Conflita com {}, {}.",
                    "Conflicts with {}, {}.",
                    s.materia,
                    s.time_text()
                )),
                None if slot.is_valid() => None,
                None => Some(
                    t!(
                        "O horário não pode passar da meia-noite.",
                        "The slot cannot go past midnight."
                    )
                    .into(),
                ),
            };
            let button = Button::new(t!("Adicionar", "Add"))
                .corner_radius(BUTTON_RADIUS)
                .min_size(vec2(0.0, 30.0));
            let ready = problem.is_none() && config.in_filter(&subject);
            if ui.add_enabled(ready, button).clicked() {
                add = Some(slot);
            }
        });
        if let Some(problem) = problem {
            ui.label(RichText::new(problem).size(13.0).color(pal().phases[0]));
        }
        if let Some(slot) = add {
            // Já deixa o próximo horário logo depois deste.
            self.slot.start = slot.end().unwrap_or(0).min(23 * 60 + 55);
            (self.send)(Request::AddSlot(slot));
        }
    }

    fn week_total(&self, ui: &mut Ui) {
        let slots = &self.state.config.cronograma;
        let total: u32 = slots.iter().map(|s| s.minutos).sum();
        let total = format_duration(u64::from(total) * 60);
        heading(ui, &tf!("{total} por semana", "{total} per week"));
        for subject in &self.state.config.materias {
            let own = slots.iter().filter(|s| s.materia == *subject);
            let minutes: u32 = own.map(|s| s.minutos).sum();
            if minutes == 0 {
                continue;
            }
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let time = format_duration(u64::from(minutes) * 60);
                    ui.label(RichText::new(time).color(pal().muted));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(Label::new(subject).truncate());
                    });
                });
            });
        }
    }
}
