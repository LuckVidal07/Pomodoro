//! Os relatórios da aba Progresso.

use chrono::Datelike;
use eframe::egui::{Align, Button, Label, Layout, RichText, Ui, vec2};

use super::{
    BUTTON_RADIUS, Window, bar, block, bold, capitalize, card, groups_card, hand, heading, meter,
    pal, segments,
};
use crate::agenda::weekday_name;
use crate::history::format_duration;
use crate::ipc::Request;
use crate::report::{MAX_SESSIONS, Period, Report};

impl Window {
    pub(super) fn reports(&self, ui: &mut Ui) {
        let s = &self.state;
        let r = &s.report;
        card(ui, |ui| {
            let selected = Period::ALL.iter().position(|p| *p == r.period);
            let names = Period::ALL.map(Period::label);
            if let Some(i) = segments(ui, &names, selected.unwrap_or(0)) {
                (self.send)(Request::ShowReport(Period::ALL[i], 0));
            }
            ui.add_space(4.0);
            self.navigation(ui, r);
            ui.add_space(4.0);
            ui.label(RichText::new(format_duration(r.seconds)).font(bold(32.0)));
            if let Some(text) = r.comparison() {
                ui.add(Label::new(RichText::new(text).size(13.0).color(pal().muted)).wrap());
            }
            ui.add_space(6.0);
            ui.columns(3, |columns| {
                let studied = tf!("{} de {}", "{} of {}", r.studied_days, r.days);
                let facts = [
                    (
                        t!("Média por dia", "Average per day"),
                        format_duration(r.average()),
                    ),
                    (t!("Dias com estudo", "Days studied"), studied),
                    ("Pomodoros", r.pomodoros.to_string()),
                ];
                for (ui, (name, value)) in columns.iter_mut().zip(facts) {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(name).size(13.0).color(pal().muted));
                    ui.label(RichText::new(value).font(bold(17.0)));
                }
            });
            ui.add_space(10.0);
            self.chart(ui);
        });
        if let Some((done, target)) = r.planned {
            ui.add_space(8.0);
            card(ui, |ui| planned_card(ui, done, target));
        }
        ui.add_space(8.0);
        card(ui, |ui| subjects_card(ui, r));
        if s.config.grupos.iter().any(|g| !g.materias.is_empty()) && r.seconds > 0 {
            ui.add_space(8.0);
            card(ui, |ui| groups_card(ui, s));
        }
        if !r.sessions.is_empty() {
            ui.add_space(8.0);
            card(ui, |ui| sessions_card(ui, r));
        }
        ui.add_space(12.0);
        let text = t!("Abrir histórico completo (CSV)", "Open full history (CSV)");
        let button = Button::new(text)
            .corner_radius(BUTTON_RADIUS)
            .min_size(vec2(0.0, 34.0));
        if hand(ui.add(button)).clicked() {
            (self.send)(Request::OpenHistory);
        }
    }

    /// "‹  28/12 a 03/01  ›".
    fn navigation(&self, ui: &mut Ui, r: &Report) {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let next = r.back.checked_sub(1);
                let older = r.older.then_some(r.back + 1);
                for (back, sign, hint) in [
                    (next, "›", t!("Período seguinte", "Next period")),
                    (older, "‹", t!("Período anterior", "Previous period")),
                ] {
                    let button = Button::new(RichText::new(sign).size(18.0))
                        .corner_radius(BUTTON_RADIUS)
                        .min_size(vec2(32.0, 28.0));
                    let button = hand(ui.add_enabled(back.is_some(), button)).on_hover_text(hint);
                    if let Some(back) = back.filter(|_| button.clicked()) {
                        (self.send)(Request::ShowReport(r.period, back));
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    heading(ui, &capitalize(&r.title));
                });
            });
        });
    }
}

fn row(ui: &mut Ui, name: &str, value: String) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).color(pal().muted));
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(name).truncate());
            });
        });
    });
}

fn planned_card(ui: &mut Ui, done: u64, target: u64) {
    heading(ui, t!("Agenda cumprida", "Schedule kept"));
    let percent = done * 100 / target;
    let text = tf!(
        "{} de {} planejadas",
        "{} of {} planned",
        format_duration(done),
        format_duration(target)
    );
    row(ui, &text, format!("{percent}%"));
    meter(ui, done as f32 / target as f32, pal().mark);
}

fn subjects_card(ui: &mut Ui, r: &Report) {
    heading(ui, t!("Tempo por matéria", "Time per subject"));
    if r.subjects.is_empty() {
        let text = t!("Nenhum estudo neste período.", "No study in this period.");
        ui.label(RichText::new(text).color(pal().muted));
    }
    let max = r.subjects.first().map_or(1, |(_, secs)| *secs).max(1);
    for (name, seconds) in &r.subjects {
        ui.add_space(4.0);
        let percent = seconds * 100 / r.seconds.max(1);
        row(
            ui,
            name,
            format!("{}  ·  {percent}%", format_duration(*seconds)),
        );
        bar(ui, *seconds as f32 / max as f32);
    }
}

/// As sessões gravadas, para conferir de onde vem cada total.
fn sessions_card(ui: &mut Ui, r: &Report) {
    heading(ui, t!("Sessões gravadas", "Recorded sessions"));
    for day in r.sessions.chunk_by(|a, b| a.end.date() == b.end.date()) {
        let date = day[0].end.date();
        let weekday = weekday_name(date.weekday().num_days_from_monday() as usize);
        ui.add_space(2.0);
        let text = format!("{}, {}", capitalize(weekday), date.format("%d/%m"));
        ui.label(RichText::new(text).size(13.0).color(pal().muted));
        block(ui, |ui| {
            for session in day {
                let end = session.end.format("%H:%M");
                let time = format_duration(session.seconds);
                let text = if session.completed {
                    tf!("até {end}  ·  {time}", "until {end}  ·  {time}")
                } else {
                    tf!(
                        "interrompido, até {end}  ·  {time}",
                        "partial, until {end}  ·  {time}"
                    )
                };
                row(ui, &session.subject, text);
                if !session.item.is_empty() {
                    let item = RichText::new(&session.item).size(13.0).color(pal().muted);
                    ui.add(Label::new(item).truncate());
                }
            }
        });
    }
    if r.sessions.len() == MAX_SESSIONS {
        let note = t!(
            "Só as mais recentes. As outras estão no histórico completo.",
            "Only the most recent. The others are in the full history."
        );
        ui.label(RichText::new(note).size(13.0).color(pal().muted));
    }
}
