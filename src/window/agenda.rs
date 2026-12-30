//! Aba Agenda: o cronograma da semana e o do mês, cada um com o seu conteúdo.

use chrono::{Datelike, Days, Local, NaiveDate, Timelike};
use eframe::egui::{
    self, Align, Align2, Button, ComboBox, DragValue, FontId, Label, Layout, Margin, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, vec2,
};

use super::{
    BUTTON_RADIUS, Window, bold, capitalize, card, group_filter, hand, heading, list_height, pal,
    picked_subject, subject_choices, subject_list_id,
};
use crate::agenda::{
    Planned, Repeat, Slot, current, date_text, first_of_month, format_time, month_name, parse_time,
    plan, upcoming, weekday_name,
};
use crate::history::format_duration;
use crate::ipc::{Request, Tab};
use crate::streak::monday_of;

/// Horário sendo preenchido no formulário e o que a aba mostra.
pub struct Draft {
    /// Qual cronograma está à vista. O que o app segue fica nos ajustes.
    pub monthly: bool,
    pub day: usize,
    /// Dia escolhido no calendário do mês.
    pub date: NaiveDate,
    pub start: u32,
    /// Início da primeira sessão do último dia preenchido, para o próximo dia.
    first_start: u32,
    pub minutes: u32,
    /// O usuário mexeu no início: não sugerir outro.
    pub edited: bool,
    /// Vazio até o usuário escolher: vale a matéria atual.
    pub subject: Option<String>,
    pub content: String,
    pub repeat: Repeat,
    /// Matéria que espera a confirmação para sair do mês.
    clearing: Option<String>,
}

impl Draft {
    pub fn new(today: usize, monthly: bool) -> Self {
        Self {
            monthly,
            day: today,
            date: Local::now().date_naive(),
            start: 19 * 60,
            first_start: 19 * 60,
            minutes: 60,
            edited: false,
            subject: None,
            content: String::new(),
            repeat: Repeat::Never,
            clearing: None,
        }
    }
}

impl Window {
    pub(super) fn agenda_tab(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("agenda_tab").show(ui, |ui| {
            self.schedule_switch(ui);
            ui.add_space(8.0);
            card(ui, |ui| {
                if self.slot.monthly {
                    self.month_picker(ui);
                } else {
                    heading(ui, t!("Cronograma da semana", "Weekly schedule"));
                    self.day_picker(ui);
                }
                ui.add_space(4.0);
                self.day_slots(ui);
            });
            ui.add_space(8.0);
            card(ui, |ui| self.slot_form(ui));
            let date = self.shown_date();
            let slots = self.state.config.agenda_of(self.slot.monthly);
            if slots.iter().any(|s| s.falls_on(date)) {
                ui.add_space(8.0);
                card(ui, |ui| self.day_total(ui, date));
            }
        });
    }

    /// Escolha do cronograma à vista e, se for o outro, um botão para segui-lo.
    fn schedule_switch(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let width = (ui.available_width() - 4.0) / 2.0;
            for (monthly, name) in [
                (false, t!("Semanal", "Weekly")),
                (true, t!("Mensal", "Monthly")),
            ] {
                let p = pal();
                let selected = self.slot.monthly == monthly;
                let color = if selected { p.on_accent } else { p.text };
                let button = Button::selectable(selected, RichText::new(name).color(color))
                    .fill(if selected { p.accent } else { p.raised })
                    .frame_when_inactive(true)
                    .corner_radius(BUTTON_RADIUS)
                    .min_size(vec2(width, 30.0));
                if hand(ui.add(button)).clicked() {
                    self.slot.monthly = monthly;
                }
            }
        });
        let monthly = self.slot.monthly;
        let in_use = self.state.config.agenda_mensal == monthly;
        let text = match (in_use, monthly) {
            (true, _) => t!(
                "O Timer e os avisos seguem esta agenda.",
                "The Timer and reminders follow this schedule."
            ),
            (false, true) => t!(
                "O Timer e os avisos seguem a semanal.",
                "The Timer and reminders follow the weekly one."
            ),
            (false, false) => t!(
                "O Timer e os avisos seguem a mensal.",
                "The Timer and reminders follow the monthly one."
            ),
        };
        ui.horizontal(|ui| {
            ui.set_min_height(26.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !in_use {
                    let text = RichText::new(t!("Usar esta", "Use this one")).size(13.0);
                    let button = Button::new(text).corner_radius(BUTTON_RADIUS);
                    if hand(ui.add(button)).clicked() {
                        (self.send)(Request::UseMonthly(monthly));
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let text = RichText::new(text).size(13.0).color(pal().muted);
                    ui.add(Label::new(text).truncate());
                });
            });
        });
    }

    /// Calendário do mês, com as horas marcadas em cada dia.
    fn month_picker(&mut self, ui: &mut Ui) {
        let today = Local::now().date_naive();
        let shown = first_of_month(self.slot.date, 0);
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (step, sign, hint) in [
                    (1, "›", t!("Próximo mês", "Next month")),
                    (-1, "‹", t!("Mês anterior", "Previous month")),
                ] {
                    let button = Button::new(RichText::new(sign).size(18.0))
                        .corner_radius(BUTTON_RADIUS)
                        .min_size(vec2(32.0, 28.0));
                    if hand(ui.add(button)).on_hover_text(hint).clicked() {
                        let month = first_of_month(shown, step);
                        let current = month == first_of_month(today, 0);
                        chosen = Some(if current { today } else { month });
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let month = capitalize(month_name(shown));
                    heading(ui, &format!("{month} {}", shown.year()));
                });
            });
        });
        let gap = 4.0;
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        let width = (ui.available_width() - 6.0 * gap) / 7.0;
        ui.horizontal(|ui| {
            for name in (0..7).map(weekday_name) {
                let (rect, _) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
                let font = FontId::proportional(12.0);
                let painter = ui.painter();
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    name,
                    font,
                    pal().muted,
                );
            }
        });
        let monday = monday_of(shown);
        let weeks = ((first_of_month(shown, 1) - monday).num_days() + 6) / 7;
        for week in 0..weeks {
            ui.horizontal(|ui| {
                for day in 0..7 {
                    let date = monday + Days::new((week * 7 + day) as u64);
                    let size = vec2(width, 38.0);
                    if date.month() != shown.month() {
                        ui.allocate_exact_size(size, Sense::hover());
                    } else if self.day_cell(
                        ui,
                        (date.day().to_string(), date_text(date)),
                        date,
                        size,
                    ) {
                        chosen = Some(date);
                    }
                }
            });
        }
        if let Some(date) = chosen {
            self.slot.date = date;
            self.slot.edited = false;
            // Logo depois da última sessão do dia ou, sem nenhuma, no começo.
            let slots = &self.state.config.cronograma_mensal;
            let last = slots.iter().rfind(|s| s.falls_on(date));
            let start = last.and_then(Slot::end).unwrap_or(self.slot.first_start);
            self.slot.start = start.min(23 * 60 + 55);
        }
    }

    /// Um dia da semana ou do mês, com as horas marcadas nele.
    fn day_cell(
        &self,
        ui: &mut Ui,
        (name, label): (String, String),
        date: NaiveDate,
        size: egui::Vec2,
    ) -> bool {
        let slots = self.state.config.agenda_of(self.slot.monthly);
        let slots: Vec<&Slot> = slots.iter().filter(|s| s.falls_on(date)).collect();
        let minutes: u32 = slots.iter().map(|s| s.minutos).sum();
        let selected = date == self.shown_date();
        let today = date == Local::now().date_naive();
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let mut response = hand(response);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, &label)
        });
        let p = pal();
        let (fill, color) = if selected {
            (p.accent, p.on_accent)
        } else if minutes > 0 || response.hovered() {
            (p.raised, p.text)
        } else {
            (egui::Color32::TRANSPARENT, p.text)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, BUTTON_RADIUS, fill);
        if today && !selected {
            let stroke = Stroke::new(1.5_f32, p.accent);
            painter.rect_stroke(rect, BUTTON_RADIUS, stroke, StrokeKind::Inside);
        }
        let line = |y: f32, text: String, size: f32| {
            let at = rect.center() + vec2(0.0, y);
            let font = FontId::proportional(size);
            painter.text(at, Align2::CENTER_CENTER, text, font, color);
        };
        if minutes == 0 {
            line(0.0, name, 14.0);
        } else {
            line(-7.0, name, 14.0);
            line(9.0, format_duration(u64::from(minutes) * 60), 11.0);
            let lines = slots
                .iter()
                .map(|s| format!("{}, {}", s.time_text(), s.title()));
            response = response.on_hover_text(lines.collect::<Vec<_>>().join("\n"));
        }
        response.clicked()
    }

    fn day_picker(&mut self, ui: &mut Ui) {
        let monday = monday_of(Local::now().date_naive());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let width = (ui.available_width() - 24.0) / 7.0;
            for day in 0..7 {
                let name = weekday_name(day);
                let date = monday + Days::new(day as u64);
                let names = (name.into(), name.into());
                if self.day_cell(ui, names, date, vec2(width, 38.0)) {
                    self.slot.day = day;
                    self.slot.start = self.slot.first_start;
                    self.slot.edited = false;
                }
            }
        });
    }

    fn day_slots(&mut self, ui: &mut Ui) {
        let monthly = self.slot.monthly;
        let date = self.shown_date();
        let is_today = date == Local::now().date_naive();
        let slots = self.state.config.agenda_of(monthly);
        let slots = plan(slots, date, &self.state.today_subjects);
        if monthly {
            let weekday = weekday_name(date.weekday().num_days_from_monday() as usize);
            let text = format!("{}, {weekday}", date_text(date));
            ui.label(RichText::new(text).font(bold(14.0)));
        }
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
                        (self.send)(Request::RemoveSlots(vec![slot.clone()]));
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
            if !slot.conteudo.is_empty() {
                let text = RichText::new(&slot.conteudo).size(13.0).color(pal().muted);
                ui.add(Label::new(text).truncate());
            }
        }
        if let Some(subject) = study {
            (self.send)(Request::SelectSubject(subject));
            self.tab = Tab::Timer;
        }
    }

    /// O dia escolhido ou, no semanal, a data dele nesta semana.
    fn shown_date(&self) -> NaiveDate {
        if self.slot.monthly {
            return self.slot.date;
        }
        let today = Local::now().date_naive();
        monday_of(today) + Days::new(self.slot.day as u64)
    }

    /// O conteúdo da sessão que a agenda pede agora, se foi escrito.
    pub(super) fn followed_content(&self) -> Option<&str> {
        let config = &self.state.config;
        let now = Local::now();
        let today = now.date_naive();
        let plan = plan(config.agenda(), today, &self.state.today_subjects);
        let slot = match current(&plan, now.hour() * 60 + now.minute()) {
            Some(planned) => &planned.slot,
            None if plan.is_empty() => upcoming(config.agenda(), today)?.slot,
            None => return None,
        };
        let found = config.agenda().iter().find(|s| *s == slot)?;
        let ours = config.seguir_agenda && found.materia == config.materia_atual;
        (ours && !found.conteudo.is_empty()).then_some(&found.conteudo)
    }

    /// Seguindo a agenda, mas sem nenhuma sessão hoje nem depois.
    pub(super) fn nothing_to_follow(&self) -> bool {
        let agenda = self.state.config.agenda();
        let today = Local::now().date_naive();
        self.state.config.seguir_agenda
            && !agenda.iter().any(|s| s.falls_on(today))
            && upcoming(agenda, today).is_none()
    }

    /// No Timer: o horário que a agenda pede agora e o que vem depois.
    pub(super) fn followed_slot(&mut self, ui: &mut Ui) {
        let config = &self.state.config;
        let now = Local::now();
        let today = now.date_naive();
        let plan = plan(config.agenda(), today, &self.state.today_subjects);
        let minute = now.hour() * 60 + now.minute();
        let muted =
            |text: String| Label::new(RichText::new(text).size(14.0).color(pal().muted)).truncate();
        // Em um dia vazio, segue a próxima sessão.
        let next = upcoming(config.agenda(), today).filter(|_| plan.is_empty());
        if let Some(next) = next {
            let name = RichText::new(&config.materia_atual).font(bold(16.0));
            ui.add(Label::new(name).truncate());
            let empty = t!("Nada na agenda de hoje", "Nothing scheduled today");
            ui.add(muted(empty.into()));
            let materia = &next.slot.materia;
            ui.add(muted(if config.materia_atual == *materia {
                next.text()
            } else {
                tf!(
                    "Depois deste foco: {materia}",
                    "After this focus: {materia}"
                )
            }));
            return;
        }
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
        let monthly = self.slot.monthly;
        let title = if monthly {
            let date = date_text(self.slot.date);
            tf!("Nova sessão ({date})", "New session ({date})")
        } else {
            let day = weekday_name(self.slot.day);
            tf!("Novo horário ({day})", "New time slot ({day})")
        };
        heading(ui, &title);
        let date = self.shown_date();
        let config = &self.state.config;
        let draft = &mut self.slot;
        if !draft.edited {
            let slots = config.agenda_of(monthly);
            let day = slots.iter().filter(|s| s.falls_on(date));
            draft.start = next_free(day, draft.start, draft.minutes);
        }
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
            .height(list_height(ui))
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
        if monthly {
            let hint = t!(
                "Conteúdo (opcional), como Crase e regência",
                "Content (optional), like Chapters 3 and 4"
            );
            let input = TextEdit::singleline(&mut draft.content)
                .hint_text(RichText::new(hint).color(pal().muted))
                .char_limit(200)
                .margin(Margin::symmetric(10, 7))
                .desired_width(f32::INFINITY);
            ui.add(input);
            ComboBox::from_id_salt("repetir")
                .width(ui.available_width())
                .selected_text(draft.repeat.label())
                .show_ui(ui, |ui| {
                    for repeat in Repeat::ALL {
                        ui.selectable_value(&mut draft.repeat, repeat, repeat.label());
                    }
                });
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
            let start = ui.add_sized([64.0, 30.0], start);
            draft.edited |= start.changed();
            if start.dragged() {
                draft.start -= draft.start % 5;
            }
            ui.label(t!("Duração", "Length"));
            let minutes = DragValue::new(&mut draft.minutes)
                .range(5..=720)
                .speed(1.0)
                .suffix(" min");
            if ui.add_sized([78.0, 30.0], minutes).dragged() {
                draft.minutes -= draft.minutes % 5;
            }
            let slot = if monthly {
                let content = draft.content.trim();
                Slot::on(draft.date, draft.start, draft.minutes, &subject, content)
            } else {
                Slot::new(draft.day, draft.start, draft.minutes, &subject)
            };
            let slots = config.agenda_of(monthly);
            let conflict = slots.iter().find(|s| s.overlaps(&slot));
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
            let own = config.agenda_of(monthly);
            let sessions = match slot.date() {
                None => vec![slot.clone()],
                Some(first) => {
                    if !own.iter().any(|s| s.falls_on(first)) {
                        draft.first_start = draft.start;
                    }
                    // Nos outros dias, o que já está marcado tem prioridade.
                    let dates = draft.repeat.dates(first).into_iter();
                    let on = |date: NaiveDate| Slot {
                        dia: date.to_string(),
                        ..slot.clone()
                    };
                    let sessions = dates.map(on);
                    sessions
                        .filter(|s| !own.iter().any(|o| o.overlaps(s)))
                        .collect()
                }
            };
            // Já deixa o próximo horário logo depois deste.
            draft.start = slot.end().unwrap_or(0).min(23 * 60 + 55);
            draft.edited = false;
            draft.content.clear();
            draft.repeat = Repeat::Never;
            (self.send)(Request::AddSlots(sessions));
        }
    }

    /// As horas do dia escolhido, por matéria, e o total da semana ou do mês.
    fn day_total(&mut self, ui: &mut Ui, date: NaiveDate) {
        let config = &self.state.config;
        let draft = &mut self.slot;
        let month = first_of_month(date, 0);
        let in_period = |s: &&Slot| s.date().is_none_or(|d| first_of_month(d, 0) == month);
        let slots = config.agenda_of(draft.monthly);
        let period: Vec<&Slot> = slots.iter().filter(in_period).collect();
        let day: Vec<&Slot> = slots.iter().filter(|s| s.falls_on(date)).collect();
        let total = |slots: &[&Slot]| {
            let minutes: u32 = slots.iter().map(|s| s.minutos).sum();
            format_duration(u64::from(minutes) * 60)
        };
        let (hours, all) = (total(&day), total(&period));
        let (title, all) = if draft.monthly {
            let (date, month) = (date_text(date), month_name(month));
            (
                tf!("{hours} em {date}", "{hours} on {date}"),
                tf!("{all} em {month} inteiro", "{all} in all of {month}"),
            )
        } else {
            let weekday = weekday_name(draft.day);
            (
                format!("{hours}, {weekday}"),
                tf!("{all} na semana inteira", "{all} in the whole week"),
            )
        };
        heading(ui, &title);
        let subjects = config.materias.iter();
        for subject in subjects.filter(|m| day.iter().any(|s| s.materia == **m)) {
            let own = |slots: &[&Slot]| -> Vec<Slot> {
                let own = slots.iter().filter(|s| s.materia == *subject);
                own.map(|s| (*s).clone()).collect()
            };
            let minutes: u32 = own(&day).iter().map(|s| s.minutos).sum();
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if draft.monthly {
                        // Pede um segundo clique: pode apagar muitas sessões.
                        let sessions = own(&period);
                        let sure = draft.clearing.as_ref() == Some(subject);
                        let text = if sure {
                            let count = sessions.len();
                            tf!("Remover {count}?", "Remove {count}?")
                        } else {
                            t!("Limpar do mês", "Clear month").into()
                        };
                        let color = if sure { pal().phases[0] } else { pal().muted };
                        let text = RichText::new(text).size(13.0).color(color);
                        let button = hand(ui.add(Button::new(text).frame(false)));
                        let button = button.on_hover_text(t!(
                            "Remove deste mês todas as sessões da matéria",
                            "Removes all of this subject's sessions this month"
                        ));
                        if button.clicked() && sure {
                            (self.send)(Request::RemoveSlots(sessions));
                            draft.clearing = None;
                        } else if button.clicked() {
                            draft.clearing = Some(subject.clone());
                        } else if sure && button.clicked_elsewhere() {
                            draft.clearing = None;
                        }
                    }
                    let time = format_duration(u64::from(minutes) * 60);
                    ui.label(RichText::new(time).color(pal().muted));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(Label::new(subject).truncate());
                    });
                });
            });
        }
        ui.label(RichText::new(all).size(13.0).color(pal().muted));
    }
}

impl Window {
    /// Limpar cada agenda, com as cópias que dá para restaurar logo abaixo.
    pub fn agenda_settings(&mut self, ui: &mut Ui) {
        heading(ui, t!("Limpar agenda", "Clear schedule"));
        let note = t!(
            "Tira todas as sessões de uma vez. Uma cópia fica guardada aqui, caso queira voltar atrás.",
            "Removes every session at once. A copy is kept here in case you change your mind."
        );
        ui.label(RichText::new(note).size(13.0).color(pal().muted));
        for monthly in [false, true] {
            let (name, clear) = if monthly {
                (
                    t!("Mensal", "Monthly"),
                    t!("Limpar mensal", "Clear monthly"),
                )
            } else {
                (
                    t!("Semanal", "Weekly"),
                    t!("Limpar semanal", "Clear weekly"),
                )
            };
            let count = self.state.config.agenda_of(monthly).len();
            let sure = self.clearing_agenda == Some(monthly) && count > 0;
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Pede um segundo clique, no mesmo lugar.
                    let text = if sure {
                        RichText::new(t!("Limpar mesmo?", "Really clear?")).color(pal().phases[0])
                    } else {
                        RichText::new(clear)
                    };
                    let button = settings_button(text);
                    let button = hand(ui.add_enabled(count > 0, button));
                    if button.clicked() && sure {
                        (self.send)(Request::ClearAgenda(monthly));
                        self.clearing_agenda = None;
                    } else if button.clicked() {
                        self.clearing_agenda = Some(monthly);
                    } else if sure && button.clicked_elsewhere() {
                        self.clearing_agenda = None;
                    }
                    ui.label(RichText::new(sessions(count)).color(pal().muted));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.label(name);
                    });
                });
            });
            for copy in self.state.cleared.iter().filter(|c| c.mensal == monthly) {
                let when = copy.quando.format(t!("%d/%m às %H:%M", "%b %-d at %H:%M"));
                let count = sessions(copy.sessoes.len());
                let text = if copy.sobras {
                    tf!("Não couberam: {count}", "Did not fit: {count}")
                } else {
                    tf!("Limpa em {when}: {count}", "Cleared {when}: {count}")
                };
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let button = settings_button(RichText::new(t!("Restaurar", "Restore")));
                        if hand(ui.add(button)).clicked() {
                            (self.send)(Request::RestoreAgenda(copy.quando));
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            let text = RichText::new(text).size(13.0).color(pal().muted);
                            let label = ui.add(Label::new(text).truncate());
                            if copy.sobras {
                                label.on_hover_text(t!(
                                    "O horário está ocupado ou a matéria saiu da lista. Resolva e restaure de novo.",
                                    "The time is taken or the subject is no longer listed. Fix it and restore again."
                                ));
                            }
                        });
                    });
                });
            }
        }
    }
}

fn settings_button(text: RichText) -> Button<'static> {
    Button::new(text)
        .corner_radius(super::BUTTON_RADIUS)
        .min_size(vec2(126.0, 30.0))
}

fn sessions(count: usize) -> String {
    match count {
        0 => t!("vazia", "empty").into(),
        1 => t!("1 sessão", "1 session").into(),
        n => tf!("{n} sessões", "{n} sessions"),
    }
}

/// O primeiro início livre a partir de `start`. Se não couber mais nada no dia,
/// devolve o próprio `start`. Os horários vêm em ordem.
fn next_free<'a>(day: impl Iterator<Item = &'a Slot>, start: u32, minutes: u32) -> u32 {
    let mut free = start;
    for slot in day {
        if let (Some(from), Some(to)) = (slot.start(), slot.end())
            && from < free + minutes
            && free < to
        {
            free = to;
        }
    }
    if free + minutes <= 24 * 60 {
        free
    } else {
        start
    }
}
