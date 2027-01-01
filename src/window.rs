//! A janela do app. Não guarda estado próprio do timer: desenha o último
//! `Snapshot` recebido e envia pedidos de volta.

mod about;
mod achievements;
mod agenda;
mod checklist;
mod report;
mod tips;

use std::cell::Cell;
use std::error::Error;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, Timelike};
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Align, Align2, Button, CentralPanel, Color32, ComboBox, Context, CornerRadius,
    CursorIcon, DragValue, FontData, FontDefinitions, FontFamily, FontId, Frame, Key, Layout,
    Margin, Painter, Pos2, Rect, Response, RichText, ScrollArea, Sense, Shape, Stroke, TextEdit,
    Ui, Vec2, ViewportBuilder, ViewportCommand, pos2, vec2,
};

use crate::agenda::weekday_name;
use crate::app::count;
use crate::config::{Config, Goal, MAX_GOAL_HOURS, MAX_NOTE, PRESETS};
use crate::fire::{self, Fire};
use crate::history::format_duration;
use crate::i18n::{self, Language, pick};
use crate::ipc::{Connection, Event, GoalProgress, Request, Snapshot, Tab, item_seconds};
use crate::mascot::{ICE, Mood, paint_flame, paint_mascot, paint_snowflake};
use crate::report::Period;
use crate::streak::{DayStatus, FREEZE_EVERY, MAX_FREEZES, Streak};
use crate::system::{self, APP_ID, APP_NAME};
use crate::theme::{Rgb, Theme, Watcher, mix};
use crate::timer::Phase;

/// Cores derivadas do tema do KDE.
#[derive(Clone, Copy)]
struct Palette {
    bg: Color32,
    card: Color32,
    /// Campos de texto e trilhos.
    well: Color32,
    raised: Color32,
    hover: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    on_accent: Color32,
    /// O destaque, clareado ou escurecido até ser visível sobre um cartão.
    mark: Color32,
    phases: [Color32; 3],
}

impl Palette {
    fn new(t: &Theme) -> Self {
        let color = |[r, g, b]: Rgb| Color32::from_rgb(r, g, b);
        let tone = |amount| color(mix(t.window, t.text, amount));
        let card = tone(0.05);
        let mark = (0..=10)
            .map(|step| color(mix(t.accent, t.text, step as f32 / 10.0)))
            .find(|c| contrast(*c, card) >= 3.0)
            .unwrap_or(color(t.text));
        Self {
            bg: color(t.window),
            card,
            well: color(t.view),
            raised: tone(0.15),
            hover: tone(0.23),
            text: color(t.text),
            muted: color(mix(t.muted, t.text, 0.25)),
            accent: color(t.accent),
            on_accent: color(t.on_accent),
            mark,
            phases: [Phase::Focus, Phase::ShortBreak, Phase::LongBreak].map(|p| color(t.phase(p))),
        }
    }
}

/// Contraste entre duas cores opacas, de 1 a 21 (WCAG).
fn contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |c: Color32| {
        let c = egui::Rgba::from(c); // já em luz linear
        0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

thread_local! {
    static PALETTE: Cell<Palette> = Cell::new(Palette::new(&Theme::default()));
}

fn pal() -> Palette {
    PALETTE.get()
}

const RADIUS: CornerRadius = CornerRadius::same(10);
const BUTTON_RADIUS: CornerRadius = CornerRadius::same(7);
/// Largura máxima do conteúdo, para não esticar em janelas grandes.
const MAX_WIDTH: f32 = 480.0;
const TAB_FONT: f32 = 14.0;
const HEART_WIDTH: f32 = 38.0;
/// Cabe o Timer com tudo preenchido.
const MIN_SIZE: [f32; 2] = [470.0, 640.0];
const PICKER_WIDTH: f32 = 270.0;
const FILTER_WIDTH: f32 = 122.0;

pub fn run(mut connection: Connection, mut tab: Tab) -> Result<(), Box<dyn Error>> {
    let send = connection.sender()?;
    let first = loop {
        match connection.next()? {
            Event::State(snapshot) => break *snapshot,
            Event::Show(new) => tab = new,
            // Já havia uma janela, que veio para a frente.
            Event::Close => return Ok(()),
        }
    };
    let (tx, rx) = channel();
    let (tab_tx, tab_rx) = channel();
    i18n::set(first.config.idioma);
    let viewport = ViewportBuilder::default()
        .with_app_id(APP_ID)
        .with_title(APP_NAME)
        .with_inner_size([480.0, 660.0])
        .with_min_inner_size(MIN_SIZE);
    // No Linux, o ícone vem do atalho do menu de aplicativos.
    #[cfg(windows)]
    let viewport = viewport.with_icon(eframe::icon_data::from_png_bytes(system::ICON_PNG)?);
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            let watcher = Watcher::new(false);
            apply_style(&cc.egui_ctx, watcher.theme());
            let ctx = cc.egui_ctx.clone();
            thread::spawn(move || {
                loop {
                    let sent = match connection.next() {
                        Ok(Event::State(snapshot)) => tx.send(*snapshot).is_ok(),
                        Ok(Event::Show(tab)) => tab_tx.send(tab).is_ok(),
                        Ok(Event::Close) | Err(_) => break,
                    };
                    if !sent {
                        return;
                    }
                    ctx.request_repaint();
                }
                // Soltar `tx` avisa a janela de que é hora de fechar.
                drop(tx);
                ctx.request_repaint();
                // Minimizada ou coberta, a janela não é redesenhada e não veria
                // o aviso: encerra mesmo assim, para não ficar esquecida.
                thread::sleep(Duration::from_secs(1));
                log::info!(
                    "{}",
                    tf!(
                        "Janela encerrada fora da tela",
                        "Window closed while off screen"
                    )
                );
                std::process::exit(0);
            });
            Ok(Box::new(Window {
                watcher: Some(watcher),
                tabs: tab_rx,
                ..Window::new(first, rx, tab, Box::new(send))
            }))
        }),
    )?;
    Ok(())
}

/// As seções da aba Ajustes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Pace,
    Subjects,
    General,
    Data,
}

impl Section {
    const ALL: [Section; 4] = [Self::Pace, Self::Subjects, Self::General, Self::Data];

    fn label(self) -> &'static str {
        match self {
            Self::Pace => t!("Ritmo", "Pace"),
            Self::Subjects => t!("Matérias", "Subjects"),
            Self::General => t!("Geral", "General"),
            Self::Data => t!("Dados", "Data"),
        }
    }
}

struct Window {
    section: Section,
    /// Matéria aberta nos Ajustes.
    open_subject: Option<String>,
    /// Mostra as medalhas, e não a maestria.
    medals: bool,
    /// Mostra os relatórios, e não o resumo.
    reports: bool,
    /// Assunto aberto nas Dicas.
    open_tips: Option<usize>,
    state: Snapshot,
    received: Instant,
    updates: Receiver<Snapshot>,
    /// Abas pedidas pela bandeja.
    tabs: Receiver<Tab>,
    send: Box<dyn Fn(Request)>,
    tab: Tab,
    /// Ajustes em edição, enviados quando o usuário solta o controle.
    draft: Config,
    new_subject: String,
    /// A última matéria criada nesta janela, para confirmar que entrou.
    added: Option<String>,
    new_group: String,
    /// Matéria e texto da descrição em edição.
    note: Option<(String, String)>,
    /// Matéria com o checklist aberto nos Ajustes.
    checklist: Option<String>,
    new_item: String,
    /// Dia da semana, com 0 na segunda-feira.
    today: usize,
    slot: agenda::Draft,
    /// A agenda que espera o segundo clique para ser limpa: a mensal, se verdadeiro.
    clearing_agenda: Option<bool>,
    /// Quantas vezes pediu outra dica.
    tip_offset: usize,
    /// Ausente nos testes, que não dependem do tema do usuário.
    watcher: Option<Watcher>,
}

impl Window {
    /// Muda de aba a pedido de fora: pela bandeja ou ao abrir a janela.
    fn show(&mut self, tab: Tab) {
        if tab == Tab::Subjects {
            self.tab = Tab::Settings;
            self.section = Section::Subjects;
        } else {
            self.tab = tab;
        }
    }

    fn new(
        state: Snapshot,
        updates: Receiver<Snapshot>,
        tab: Tab,
        send: Box<dyn Fn(Request)>,
    ) -> Self {
        let today = weekday();
        Self {
            section: if tab == Tab::Subjects {
                Section::Subjects
            } else {
                Section::Pace
            },
            open_subject: None,
            medals: false,
            reports: false,
            open_tips: None,
            today,
            clearing_agenda: None,
            slot: agenda::Draft::new(today, state.config.agenda_mensal),
            tip_offset: 0,
            draft: state.config.clone(),
            state,
            received: Instant::now(),
            updates,
            tabs: channel().1,
            send,
            tab: if tab == Tab::Subjects {
                Tab::Settings
            } else {
                tab
            },
            new_subject: String::new(),
            added: None,
            new_group: String::new(),
            note: None,
            checklist: None,
            new_item: String::new(),
            watcher: None,
        }
    }

    fn receive(&mut self, ctx: &Context) {
        use std::sync::mpsc::TryRecvError;
        if let Some(tab) = self.tabs.try_iter().last() {
            self.show(tab);
        }
        loop {
            match self.updates.try_recv() {
                Ok(state) => {
                    i18n::set(state.config.idioma);
                    // Só troca o rascunho se os ajustes mudaram de fato no app.
                    if state.config != self.state.config {
                        self.draft = state.config.clone();
                    }
                    // Trocada pela bandeja: a aba Agenda acompanha.
                    if state.config.agenda_mensal != self.state.config.agenda_mensal {
                        self.slot.monthly = state.config.agenda_mensal;
                    }
                    self.state = state;
                    self.received = Instant::now();
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    return;
                }
            }
        }
    }

    fn remaining(&self) -> Duration {
        let left = Duration::from_millis(self.state.remaining_ms);
        if self.state.running {
            left.saturating_sub(self.received.elapsed())
        } else {
            left
        }
    }

    fn mood(&self) -> Mood {
        let s = &self.state;
        let focusing = s.running && s.phase == Phase::Focus;
        let goal = u64::from(s.config.meta_diaria_min) * 60;
        let goal_met = goal > 0 && s.today_seconds >= goal;
        Mood::new(&s.streak, focusing, goal_met, Local::now().hour())
    }

    fn goal_of(&self, subject: &str) -> Option<&GoalProgress> {
        self.state.goals.iter().find(|g| g.goal.materia == subject)
    }

    fn phase_color(&self) -> Color32 {
        match self.state.phase {
            Phase::Focus => pal().phases[0],
            Phase::ShortBreak => pal().phases[1],
            Phase::LongBreak => pal().phases[2],
        }
    }

    fn ui(&mut self, ctx: &Context) {
        self.receive(ctx);
        self.today = weekday();
        if let Some(watcher) = &mut self.watcher
            && watcher.refresh()
        {
            apply_style(ctx, watcher.theme());
        }
        if self.state.running {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        // Espaço só serve de atalho quando nenhum controle está com o foco.
        let nothing_focused = ctx.memory(|m| m.focused().is_none());
        if nothing_focused && ctx.input(|i| i.key_pressed(Key::Space)) {
            (self.send)(Request::Toggle);
        }
        let frame = Frame::new().fill(pal().bg).inner_margin(Margin::same(20));
        CentralPanel::default().frame(frame).show(ctx, |ui| {
            let side = ((ui.available_width() - MAX_WIDTH) / 2.0).max(0.0);
            let rect = ui.available_rect_before_wrap().shrink2(vec2(side, 0.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                self.tab_bar(ui);
                ui.add_space(16.0);
                match self.tab {
                    Tab::Timer => self.timer_tab(ui),
                    Tab::Agenda => self.agenda_tab(ui),
                    Tab::Stats => self.stats_tab(ui),
                    Tab::Achievements => self.achievements_tab(ui),
                    Tab::Tips => self.tips_tab(ui),
                    Tab::Settings | Tab::Subjects => self.settings_tab(ui),
                    Tab::About => self.about_tab(ui),
                }
            });
        });
    }

    fn tab_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let width = ui.available_width() - HEART_WIDTH - 6.0;
            let tabs = ui.allocate_ui(vec2(width, 0.0), |ui| self.tabs(ui));
            self.heart_button(ui, tabs.response.rect.height());
        });
    }

    /// Controle segmentado, como os do macOS.
    fn tabs(&mut self, ui: &mut Ui) {
        let frame = Frame::new()
            .fill(pal().well)
            .corner_radius(9)
            .inner_margin(Margin::same(3));
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.spacing_mut().button_padding.x = 2.0;
                // Os nomes têm tamanhos bem diferentes: cada aba ocupa o seu
                // texto mais uma parte igual do espaço que sobra.
                let text_width = |tab: Tab| {
                    let font = FontId::proportional(TAB_FONT);
                    let text = tab.label().to_string();
                    ui.fonts_mut(|f| f.layout_no_wrap(text, font, Color32::WHITE).size().x)
                        .ceil()
                };
                let widths = Tab::BAR.map(text_width);
                let gaps = 3.0 * (Tab::BAR.len() - 1) as f32;
                let spare = ui.available_width() - gaps - widths.iter().sum::<f32>();
                let count = Tab::BAR.len() as f32;
                let each = (spare / count).floor();
                // Os pixels que não dividem por igual vão para as primeiras.
                let rest = (spare - each * count).floor();
                for (i, (tab, width)) in Tab::BAR.into_iter().zip(widths).enumerate() {
                    let width = width + each + if (i as f32) < rest { 1.0 } else { 0.0 };
                    let selected = self.tab == tab;
                    let color = if selected { pal().text } else { pal().muted };
                    let text = RichText::new(tab.label()).size(TAB_FONT).color(color);
                    let button = Button::selectable(selected, text)
                        .fill(if selected { pal().hover } else { pal().well })
                        .corner_radius(BUTTON_RADIUS)
                        .min_size(vec2(width, 28.0));
                    if ui.add(button).clicked() {
                        self.tab = tab;
                    }
                }
            });
        });
    }

    /// Abre o Sobre, onde fica a doação.
    fn heart_button(&mut self, ui: &mut Ui, height: f32) {
        let (rect, response) = ui.allocate_exact_size(vec2(HEART_WIDTH, height), Sense::click());
        let label = Tab::About.label();
        let selected = self.tab == Tab::About;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label)
        });
        let fill = if selected || response.hovered() {
            pal().hover
        } else {
            pal().well
        };
        ui.painter().rect_filled(rect, 9.0, fill);
        if response.has_focus() {
            let ring = Stroke::new(2.0_f32, pal().mark);
            ui.painter()
                .rect_stroke(rect, 9.0, ring, egui::StrokeKind::Inside);
        }
        paint_heart(ui.painter(), rect.center(), 16.0, pal().phases[0]);
        if hand(response).on_hover_text(label).clicked() {
            self.tab = Tab::About;
        }
    }

    // --- Timer ---

    fn timer_tab(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            self.follow_switch(ui);
            ui.add_space(2.0);
            // A matéria e o que há para estudar nela, à parte do relógio.
            card(ui, |ui| {
                ui.vertical_centered(|ui| self.current_subject(ui));
            });
            // O anel usa o que sobra depois dos controles.
            let size = (ui.available_height() - 192.0).clamp(130.0, 320.0);
            ui.add_space(6.0);
            self.ring(ui, size);
            ui.add_space(16.0);
            self.controls(ui);
        });
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| self.today(ui));
    }

    fn current_subject(&mut self, ui: &mut Ui) {
        if self.state.config.seguir_agenda {
            ui.spacing_mut().item_spacing.y = 4.0;
            self.followed_slot(ui);
        } else {
            // Com grupos, o filtro fica ao lado da matéria.
            let filter = !self.state.config.grupos.is_empty();
            let width = PICKER_WIDTH + if filter { FILTER_WIDTH + 8.0 } else { 0.0 };
            field_row(ui, |ui| {
                ui.add_space((ui.available_width() - width) / 2.0);
                if let Some(group) = group_filter(ui, &self.state.config, FILTER_WIDTH) {
                    // Volta à última matéria daquele grupo.
                    let config = &self.state.config;
                    let last = config.last_of(&group).cloned();
                    let last = last.filter(|s| *s != config.materia_atual);
                    (self.send)(Request::FilterGroup(group));
                    if let Some(subject) = last {
                        (self.send)(Request::SelectSubject(subject));
                    }
                }
                self.subject_picker(ui);
            });
        }
        if !self.nothing_to_follow() {
            self.current_note(ui);
            self.subject_links(ui);
        }
        // À vista mesmo sem o checklist: o tempo está indo para ele.
        self.focus_item(ui);
    }

    /// Abre a matéria nos Ajustes.
    fn open_settings_of(&mut self, subject: String) {
        self.tab = Tab::Settings;
        self.section = Section::Subjects;
        self.open_subject = Some(subject);
    }

    /// Escolha entre uma matéria qualquer e a que a agenda pedir.
    fn follow_switch(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - PICKER_WIDTH) / 2.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            let following = self.state.config.seguir_agenda;
            for (follow, name) in [
                (false, t!("Matéria livre", "Free choice")),
                (true, t!("Seguir agenda", "Follow schedule")),
            ] {
                let p = pal();
                let selected = following == follow;
                let color = if selected { p.on_accent } else { p.text };
                let text = RichText::new(name).size(14.0).color(color);
                let button = Button::selectable(selected, text)
                    .fill(if selected { p.accent } else { p.raised })
                    .frame_when_inactive(true)
                    .corner_radius(BUTTON_RADIUS)
                    .min_size(vec2((PICKER_WIDTH - 4.0) / 2.0, 28.0));
                if hand(ui.add(button)).clicked() && !selected {
                    (self.send)(Request::FollowAgenda(follow));
                }
            }
        });
    }

    fn subject_picker(&mut self, ui: &mut Ui) {
        let config = &self.state.config;
        let current = &config.materia_atual;
        let mut chosen = None;
        ComboBox::from_id_salt(subject_list_id("materia", config))
            .width(PICKER_WIDTH)
            .height(list_height(ui))
            .truncate()
            .selected_text(picked_subject(config, current))
            .show_ui(ui, |ui| {
                chosen = subject_choices(ui, config, current);
            })
            .response
            .on_hover_text(t!("Matéria", "Subject"));
        if let Some(subject) = chosen {
            (self.send)(Request::SelectSubject(subject));
        }
    }

    /// O que falta da matéria escolhida, ou um atalho para definir a meta, e o
    /// checklist dela. Seguindo a agenda, a meta já aparece no horário.
    fn subject_links(&mut self, ui: &mut Ui) {
        let config = &self.state.config;
        let subject = &config.materia_atual;
        if !config.seguir_agenda && !config.in_filter(subject) {
            // Nenhuma escolhida neste grupo: o tempo continua indo para a atual.
            let text = tf!(
                "Por enquanto, o foco conta para {subject}",
                "For now, focus time counts toward {subject}"
            );
            let text = RichText::new(text).size(14.0).color(pal().muted);
            ui.add(egui::Label::new(text).truncate());
            return;
        }
        let goal = match self.goal_of(subject) {
            Some(g) => tf!(
                "{} de {}h {}",
                "{} of {}h {}",
                capitalize(&g.missing_text()),
                g.goal.horas,
                g.period()
            ),
            None => t!("Definir horas", "Set hours").into(),
        };
        let goal = (!config.seguir_agenda).then_some(goal);
        let measure = |text: String| {
            let font = FontId::proportional(14.0);
            let galley = ui.painter().layout_no_wrap(text, font, pal().muted);
            galley.size().x
        };
        let mut open = false;
        let gap = 16.0;
        let width = measure(config.checklist_title(subject))
            + 2.0 * ui.spacing().button_padding.x
            + goal.clone().map_or(0.0, |g| measure(g) + gap);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.add_space((ui.available_width() - width) / 2.0);
            if let Some(goal) = goal {
                let text = RichText::new(goal).size(14.0).color(pal().muted);
                let link = Button::new(text).frame(false).min_size(vec2(0.0, 28.0));
                open = hand(ui.add(link)).clicked();
            }
            let (times, new) = (&self.state.items, &mut self.new_item);
            if let Some(request) = checklist::button(ui, config, times, subject, new) {
                (self.send)(request);
            }
        });
        let subject = &self.state.config.materia_atual;
        if open {
            self.open_settings_of(subject.clone());
        }
    }

    /// O item do checklist que também recebe o tempo do foco, se há um.
    fn focus_item(&self, ui: &mut Ui) {
        let config = &self.state.config;
        let (subject, text) = (&config.materia_atual, config.focus_item());
        if text.is_empty() {
            return;
        }
        let studied = format_duration(item_seconds(&self.state.items, subject, text));
        let hours = config
            .checklist_of(subject)
            .iter()
            .find(|i| i.texto == text);
        let time = match hours.map_or(0, |i| i.horas) {
            0 => studied,
            hours => tf!("{studied} de {hours}h", "{studied} of {hours}h"),
        };
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let close = RichText::new("×").size(16.0).color(pal().muted);
                let close = Button::new(close).frame(false).min_size(vec2(22.0, 22.0));
                let hint = t!("Contar só na matéria", "Count toward the subject only");
                if hand(ui.add(close)).on_hover_text(hint).clicked() {
                    (self.send)(Request::FocusItem(subject.clone(), String::new()));
                }
                ui.label(RichText::new(time).size(14.0).color(pal().muted));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let label = tf!("Foco em: {text}", "Focus on: {text}");
                    let label = egui::Label::new(RichText::new(label).size(14.0)).truncate();
                    ui.add(label.show_tooltip_when_elided(false))
                        .on_hover_text(text);
                });
            });
        });
    }

    /// O que estudar na matéria escolhida, se o usuário escreveu algo.
    fn current_note(&mut self, ui: &mut Ui) {
        let config = &self.state.config;
        let subject = &config.materia_atual;
        let shown = config.seguir_agenda || config.in_filter(subject);
        // Seguindo a agenda, o conteúdo da sessão vem antes da descrição.
        let content = self.followed_content();
        let note = content.or_else(|| config.note_of(subject));
        let Some(note) = note.filter(|_| shown) else {
            return;
        };
        // Até três linhas, se o anel e os botões continuam cabendo.
        let rows = (ui.available_height() - 400.0) / 19.0;
        let mut job = LayoutJob::simple(
            note.split_whitespace().collect::<Vec<_>>().join(" "),
            FontId::proportional(14.0),
            pal().text,
            ui.available_width() - 24.0,
        );
        job.wrap.max_rows = rows.clamp(1.0, 3.0) as usize;
        job.halign = Align::Center;
        // A dica com o texto inteiro é a de baixo, não a que o egui já põe.
        let label = egui::Label::new(job)
            .show_tooltip_when_elided(false)
            .sense(Sense::click());
        if hand(ui.add(label)).on_hover_text(note).clicked() {
            if content.is_some() {
                self.tab = Tab::Agenda;
                return;
            }
            let subject = subject.clone();
            self.note = Some((subject.clone(), note.into()));
            self.open_settings_of(subject);
        }
    }

    fn ring(&self, ui: &mut Ui, size: f32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        let painter = ui.painter();
        let center = rect.center();
        // Pequeno, o anel cede a folga das chamas ao que está escrito nele.
        let margin = egui::remap_clamp(size, 150.0..=240.0, 10.0..=fire::MARGIN * 0.8);
        let radius = size / 2.0 - margin;
        let paused = !self.state.running && !self.state.fresh;
        let color = if paused {
            pal().muted
        } else {
            self.phase_color()
        };
        let remaining = self.remaining();
        let fraction = remaining.as_millis() as f32 / self.state.total_ms.max(1) as f32;

        painter.circle_stroke(center, radius, Stroke::new(10.0_f32, pal().card));
        paint_arc(
            painter,
            center,
            radius,
            fraction,
            Stroke::new(10.0_f32, color),
        );

        let burning =
            self.state.running && self.state.phase == Phase::Focus && self.state.config.efeito_fogo;
        if burning {
            Fire {
                center,
                radius,
                half_width: 5.0,
                remaining: fraction,
                time: ui.input(|i| i.time) as f32,
            }
            .paint(painter);
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }

        // Maior tamanho de letra com que o texto cabe dentro do anel.
        let fit = |offset: f32, text: &str, font: FontId| {
            let galley = painter.layout_no_wrap(text.into(), font.clone(), pal().text);
            let y = offset.abs() * size + galley.size().y / 2.0;
            let inside = radius - 12.0;
            let room = 2.0 * (inside * inside - y * y).max(0.0).sqrt();
            let scale = (room / galley.size().x).min(1.0);
            // Letra de tamanho zero derruba o egui.
            FontId::new((font.size * scale).max(9.0), font.family)
        };
        let phase = self.state.phase.label();
        let small = FontId::proportional(16.0);
        let mut label = if paused {
            tf!("{phase} (pausado)", "{phase} (paused)")
        } else {
            phase.into()
        };
        if paused && fit(-0.2, &label, small.clone()).size < 13.0 {
            label = t!("Pausado", "Paused").into();
        }
        let text = |offset: f32, text: String, font: FontId, color| {
            let pos = center + vec2(0.0, offset * size);
            let font = fit(offset, &text, font);
            painter.text(pos, Align2::CENTER_CENTER, text, font, color);
        };
        text(-0.2, label, small, pal().muted);
        text(0.0, clock(remaining), bold(size * 0.22), pal().text);

        // Uma bolinha por foco do ciclo; as cheias já foram concluídas.
        let cycle = self.state.config.focos_por_ciclo;
        let done = match self.state.phase {
            Phase::LongBreak => cycle,
            _ => self.state.cycle_position - 1,
        };
        let gap = 16.0_f32.min(radius * 0.9 / cycle as f32);
        for i in 0..cycle {
            let x = (i as f32 - (cycle - 1) as f32 / 2.0) * gap;
            let pos = center + vec2(x, 0.2 * size);
            if i < done {
                painter.circle_filled(pos, gap * 0.28, pal().phases[0]);
            } else {
                painter.circle_stroke(pos, gap * 0.25, Stroke::new(1.5_f32, pal().muted));
            }
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        let label = match (self.state.running, self.state.fresh) {
            (true, _) => t!("Pausar", "Pause"),
            (_, true) => t!("Iniciar", "Start"),
            _ => t!("Continuar", "Resume"),
        };
        let main = Button::new(RichText::new(label).font(bold(17.0)).color(pal().on_accent))
            .fill(pal().accent)
            .corner_radius(BUTTON_RADIUS)
            .min_size(vec2(200.0, 40.0));
        if hand(ui.add(main))
            .on_hover_text(t!("Atalho: espaço", "Shortcut: space"))
            .clicked()
        {
            (self.send)(Request::Toggle);
        }
        ui.add_space(8.0);
        let actions = [
            (t!("Reiniciar", "Restart"), Request::Restart),
            (t!("Pular", "Skip"), Request::Skip),
            ("+5 min", Request::Extend),
        ];
        const WIDTH: f32 = 92.0;
        let gap = ui.spacing().item_spacing.x;
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - 3.0 * WIDTH - 2.0 * gap) / 2.0);
            for (label, request) in actions {
                let button = Button::new(label)
                    .corner_radius(BUTTON_RADIUS)
                    .min_size(vec2(WIDTH, 34.0));
                if hand(ui.add(button)).clicked() {
                    (self.send)(request);
                }
            }
        });
    }

    /// Progresso do dia. Desenhado de baixo para cima.
    fn today(&self, ui: &mut Ui) {
        let goal = u64::from(self.state.config.meta_diaria_min) * 60;
        let studied = self.state.today_seconds;
        if goal > 0 {
            let fraction = (studied as f32 / goal as f32).min(1.0);
            meter(ui, fraction, pal().mark);
            ui.add_space(4.0);
        }
        ui.horizontal(|ui| {
            let text = match goal {
                0 => format_duration(studied),
                g if studied >= g => tf!(
                    "{} (meta batida!)",
                    "{} (goal reached!)",
                    format_duration(studied)
                ),
                g => tf!(
                    "{} de {}",
                    "{} of {}",
                    format_duration(studied),
                    format_duration(g)
                ),
            };
            ui.label(RichText::new(t!("Hoje", "Today")).color(pal().muted));
            ui.label(text);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let streak = &self.state.streak;
                ui.label(RichText::new(streak.days.to_string()).font(bold(15.0)));
                let (rect, response) = ui.allocate_exact_size(vec2(15.0, 20.0), Sense::hover());
                small_flame(ui.painter(), rect, streak);
                response.on_hover_text(if streak.frozen {
                    t!("Ofensiva congelada", "Frozen streak")
                } else {
                    t!("Dias de ofensiva", "Streak days")
                });
                ui.add_space(4.0);
                ui.label(RichText::new(pomodoros(self.state.today_pomodoros)).color(pal().muted));
            });
        });
    }

    // --- Estatísticas ---

    fn stats_tab(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("stats_tab").show(ui, |ui| {
            let names = [t!("Resumo", "Overview"), t!("Relatórios", "Reports")];
            if let Some(i) = segments(ui, &names, usize::from(self.reports)) {
                self.reports = i == 1;
            }
            ui.add_space(8.0);
            if self.reports {
                self.reports(ui);
                return;
            }
            let s = &self.state;
            card(ui, |ui| streak_card(ui, &s.streak, self.mood()));
            ui.add_space(8.0);
            ui.columns(3, |columns| {
                let tiles = [
                    (
                        t!("Hoje", "Today"),
                        format_duration(s.today_seconds),
                        pomodoros(s.today_pomodoros),
                    ),
                    (
                        t!("Esta semana", "This week"),
                        format_duration(s.week_seconds),
                        pomodoros(s.week_pomodoros),
                    ),
                    (
                        t!("Recorde", "Record"),
                        count(s.streak.best.into(), t!("dia", "day"), t!("dias", "days")),
                        t!("de ofensiva", "streak").into(),
                    ),
                ];
                for (ui, (title, value, note)) in columns.iter_mut().zip(tiles) {
                    card(ui, |ui| {
                        ui.label(RichText::new(title).size(13.0).color(pal().muted));
                        ui.label(RichText::new(value).font(bold(22.0)));
                        ui.label(RichText::new(note).size(13.0).color(pal().muted));
                    });
                }
            });
            ui.add_space(8.0);
            if !s.goals.is_empty() {
                card(ui, |ui| goals_card(ui, &s.goals));
                ui.add_space(8.0);
            }
        });
    }

    /// O tempo de cada dia ou mês do relatório.
    fn chart(&self, ui: &mut Ui) {
        const HEIGHT: f32 = 150.0;
        const LABELS: f32 = 22.0;
        const TOP: f32 = 18.0;
        let days = &self.state.report.bars;
        let yearly = self.state.report.period == Period::Year;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
        let plot = Rect::from_min_max(
            pos2(rect.left(), rect.top() + TOP),
            pos2(rect.right(), rect.bottom() - LABELS),
        );
        // A meta é de um dia e não serve para meses.
        let goal = if yearly {
            0
        } else {
            u64::from(self.state.config.meta_diaria_min) * 60
        };
        let longest = days.iter().map(|d| d.seconds).max().unwrap_or(0);
        let max = longest.max(goal).max(60) as f32;
        let y = |seconds: u64| plot.bottom() - seconds as f32 / max * plot.height();
        let painter = ui.painter().clone();
        let slot = plot.width() / days.len().max(1) as f32;

        for (i, day) in days.iter().enumerate() {
            let column = Rect::from_min_size(
                pos2(plot.left() + i as f32 * slot, rect.top()),
                vec2(slot, HEIGHT),
            );
            let hover = ui.interact(column, ui.id().with((t!("dia", "day"), i)), Sense::hover());
            if day.seconds > 0 {
                let width = (slot * 0.6).min(24.0);
                let bar = Rect::from_x_y_ranges(
                    column.center().x - width / 2.0..=column.center().x + width / 2.0,
                    y(day.seconds).min(plot.bottom() - 2.0)..=plot.bottom(),
                );
                let color = if hover.hovered() {
                    pal().mark.lerp_to_gamma(pal().text, 0.3)
                } else {
                    pal().mark
                };
                let rounded = CornerRadius {
                    nw: 4,
                    ne: 4,
                    sw: 0,
                    se: 0,
                };
                painter.rect_filled(bar, rounded, color);
            }
            painter.text(
                pos2(column.center().x, rect.bottom()),
                Align2::CENTER_BOTTOM,
                &day.label,
                FontId::proportional(13.0),
                if day.current { pal().text } else { pal().muted },
            );
            hover.on_hover_text(format!("{}: {}", day.name, format_duration(day.seconds)));
        }
        painter.hline(
            plot.x_range(),
            plot.bottom(),
            Stroke::new(1.0_f32, pal().hover),
        );
        if goal > 0 {
            let line = [pos2(plot.left(), y(goal)), pos2(plot.right(), y(goal))];
            painter.extend(Shape::dashed_line(
                &line,
                Stroke::new(1.0_f32, pal().muted),
                4.0,
                4.0,
            ));
            painter.text(
                line[0] - vec2(0.0, 2.0),
                Align2::LEFT_BOTTOM,
                tf!("meta {}", "goal {}", format_duration(goal)),
                FontId::proportional(12.0),
                pal().muted,
            );
        }
    }

    // --- Ajustes ---

    fn settings_tab(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("settings_tab").show(ui, |ui| {
            if !self.state.config_valid {
                card(ui, |ui| {
                    ui.label(RichText::new(t!("O arquivo de configuração tem um erro", "The settings file has an error")).strong());
                    ui.label(
                        RichText::new(t!("As mudanças valem só até fechar o app. Corrija o arquivo para voltar a salvar.", "Changes last only until the app closes. Fix the file to save again."))
                            .color(pal().muted),
                    );
                });
                ui.add_space(8.0);
            }
            let names = Section::ALL.map(Section::label);
            if let Some(i) = segments(ui, &names, self.section as usize) {
                self.section = Section::ALL[i];
            }
            ui.add_space(8.0);
            match self.section {
                Section::Pace => {
                    card(ui, |ui| self.rhythm_settings(ui));
                    ui.add_space(8.0);
                    card(ui, |ui| self.daily_goal(ui));
                }
                Section::Subjects => {
                    card(ui, |ui| self.subject_settings(ui));
                    ui.add_space(8.0);
                    card(ui, |ui| self.group_settings(ui));
                }
                Section::General => {
                    card(ui, |ui| self.language(ui));
                    ui.add_space(8.0);
                    card(ui, |ui| self.notices(ui));
                    ui.add_space(8.0);
                    card(ui, |ui| self.app_settings(ui));
                }
                Section::Data => {
                    card(ui, |ui| self.backup_settings(ui));
                    ui.add_space(8.0);
                    card(ui, |ui| self.sync_settings(ui));
                    ui.add_space(8.0);
                    card(ui, |ui| self.agenda_settings(ui));
                }
            }
        });
        // Espera soltar o mouse ou terminar de digitar antes de enviar.
        let editing = ui.input(|i| i.pointer.any_down()) || ui.ctx().wants_keyboard_input();
        if !editing && self.draft != self.state.config {
            (self.send)(Request::SetConfig(Box::new(self.draft.clone())));
            // Evita reenviar a cada quadro enquanto a resposta não chega.
            self.state.config = self.draft.clone();
        }
    }

    fn rhythm_settings(&mut self, ui: &mut Ui) {
        heading(ui, t!("Duração das etapas", "Stage lengths"));
        let d = &mut self.draft;
        ui.horizontal_wrapped(|ui| {
            let custom = (("Personalizado", "Custom"), d.custom_pace());
            let presets = PRESETS.map(|(name, focus, short, long)| (name, [focus, short, long]));
            let current = d.preset().unwrap_or(PRESETS.len());
            for (i, (name, pace)) in presets.into_iter().chain([custom]).enumerate() {
                let selected = i == current;
                let color = if selected {
                    pal().on_accent
                } else {
                    pal().text
                };
                let text = format!("{} {}/{}", pick(name), pace[0], pace[1]);
                let button = Button::selectable(selected, RichText::new(text).color(color))
                    .fill(if selected { pal().accent } else { pal().raised })
                    .frame_when_inactive(true)
                    .corner_radius(BUTTON_RADIUS)
                    .min_size(vec2(0.0, 30.0));
                if hand(ui.add(button)).clicked() {
                    d.ritmo_personalizado = d.custom_pace();
                    d.set_pace(pace);
                }
            }
        });
        ui.add_space(4.0);
        stepper(ui, t!("Foco", "Focus"), &mut d.foco_min, 5, 1..=600, " min");
        stepper(
            ui,
            t!("Pausa curta", "Short break"),
            &mut d.pausa_curta_min,
            1,
            1..=600,
            " min",
        );
        stepper(
            ui,
            t!("Pausa longa", "Long break"),
            &mut d.pausa_longa_min,
            5,
            1..=600,
            " min",
        );
        stepper(
            ui,
            t!("Focos até a pausa longa", "Focuses until long break"),
            &mut d.focos_por_ciclo,
            1,
            1..=20,
            "",
        );
        switch(
            ui,
            &mut d.iniciar_automaticamente,
            t!(
                "Emendar as etapas sem perguntar",
                "Start the next stage automatically"
            ),
        );
        if !self.state.fresh {
            let note = t!(
                "A etapa em andamento mantém a duração atual.",
                "The current stage keeps its length."
            );
            ui.label(RichText::new(note).size(13.0).color(pal().muted));
        }
    }

    fn daily_goal(&mut self, ui: &mut Ui) {
        heading(ui, t!("Meta do dia", "Goal per day"));
        stepper(
            ui,
            t!("Meta diária (0 desativa)", "Daily goal (0 turns it off)"),
            &mut self.draft.meta_diaria_min,
            15,
            0..=1440,
            " min",
        );
    }

    fn language(&mut self, ui: &mut Ui) {
        // Nos dois idiomas, para quem abriu o app no idioma errado.
        heading(ui, "Idioma / Language");
        ui.horizontal(|ui| {
            for language in Language::ALL {
                let p = pal();
                let selected = self.draft.idioma == language;
                let color = if selected { p.on_accent } else { p.text };
                let text = RichText::new(language.label()).color(color);
                let button = Button::selectable(selected, text)
                    .fill(if selected { p.accent } else { p.raised })
                    .frame_when_inactive(true)
                    .corner_radius(BUTTON_RADIUS)
                    .min_size(vec2(0.0, 32.0));
                if hand(ui.add(button)).clicked() {
                    self.draft.idioma = language;
                }
            }
        });
    }

    fn notices(&mut self, ui: &mut Ui) {
        heading(ui, t!("Som e avisos", "Sound and reminders"));
        switch(
            ui,
            &mut self.draft.som,
            t!("Som ao terminar", "Sound when finished"),
        );
        switch(
            ui,
            &mut self.draft.lembrete_ofensiva,
            t!("Lembrar da ofensiva às 20h", "Streak reminder at 20:00"),
        );
        switch(
            ui,
            &mut self.draft.aviso_agenda,
            t!("Avisar nos horários da agenda", "Notify at scheduled times"),
        );
    }

    fn app_settings(&mut self, ui: &mut Ui) {
        heading(ui, t!("Aplicativo", "App"));
        switch(
            ui,
            &mut self.draft.efeito_fogo,
            t!(
                "Fogo no anel durante o foco",
                "Fire on the ring while focusing"
            ),
        );
        let mut autostart = self.state.autostart;
        if switch(
            ui,
            &mut autostart,
            t!("Abrir ao ligar o PC", "Open when the PC starts"),
        ) {
            self.state.autostart = autostart;
            (self.send)(Request::SetAutostart(autostart));
        }
    }

    fn backup_settings(&self, ui: &mut Ui) {
        heading(ui, "Backup");
        let note = t!(
            "Guarda o tempo estudado, as matérias, as metas e a agenda em um arquivo. Importar soma ao que já está aqui, sem repetir nem apagar nada.",
            "Saves your study time, subjects, goals and schedule to a file. Importing adds to what is already here, without repeating or deleting anything."
        );
        ui.label(RichText::new(note).size(13.0).color(pal().muted));
        ui.horizontal(|ui| {
            for (label, request) in [
                (t!("Exportar…", "Export…"), Request::Export),
                (t!("Importar…", "Import…"), Request::Import),
            ] {
                let button = Button::new(label)
                    .corner_radius(BUTTON_RADIUS)
                    .min_size(vec2(110.0, 32.0));
                if hand(ui.add(button)).clicked() {
                    (self.send)(request);
                }
            }
        });
    }

    fn sync_settings(&self, ui: &mut Ui) {
        heading(ui, t!("Sincronizar computadores", "Sync between computers"));
        let muted = |text: &str| RichText::new(text).size(13.0).color(pal().muted);
        let sync = &self.state.sync;
        let on = !sync.folder.is_empty();
        if on {
            ui.add(egui::Label::new(RichText::new(&sync.folder).size(14.0)).truncate())
                .on_hover_text(&sync.folder);
            if sync.error.is_empty() {
                let when = match sync.last {
                    None => t!("Sincronizando…", "Syncing…").into(),
                    Some(t) if t.date() == Local::now().date_naive() => {
                        tf!("Em dia às {}.", "Up to date at {}.", t.format("%H:%M"))
                    }
                    Some(t) => tf!(
                        "Última vez em {}.",
                        "Last synced on {}.",
                        t.format(t!("%d/%m às %H:%M", "%Y-%m-%d at %H:%M"))
                    ),
                };
                let others = match sync.devices.as_slice() {
                    [] => t!(
                        "Nenhum outro computador nesta pasta ainda.",
                        "No other computer in this folder yet."
                    )
                    .into(),
                    names => tf!("Com: {}.", "With: {}.", names.join(", ")),
                };
                ui.label(muted(&format!("{when} {others}")));
            } else {
                let text = RichText::new(&sync.error).size(13.0);
                ui.label(text.color(pal().phases[0]));
            }
        } else {
            ui.label(muted(t!(
                "Escolha em cada computador a mesma pasta do Google Drive, do Dropbox, do OneDrive ou do Syncthing. O app soma sozinho o tempo estudado e os itens feitos do checklist.",
                "On each computer, choose the same Google Drive, Dropbox, OneDrive or Syncthing folder. The app adds up study time and finished checklist items on its own."
            )));
        }
        let choose = (
            t!("Escolher pasta…", "Choose folder…"),
            Request::ChooseSyncFolder,
        );
        let buttons = if on {
            vec![
                (t!("Sincronizar agora", "Sync now"), Request::SyncNow),
                (t!("Trocar pasta…", "Change folder…"), choose.1),
                (t!("Desligar", "Turn off"), Request::StopSync),
            ]
        } else {
            vec![choose]
        };
        let row = |ui: &mut Ui, buttons: Vec<(&str, Request)>| {
            ui.horizontal_wrapped(|ui| {
                for (label, request) in buttons {
                    let button = Button::new(label)
                        .corner_radius(BUTTON_RADIUS)
                        .min_size(vec2(110.0, 32.0));
                    if hand(ui.add(button)).clicked() {
                        (self.send)(request);
                    }
                }
            });
        };
        row(ui, buttons);
        if on && !sync.devices.is_empty() {
            ui.add_space(4.0);
            ui.label(muted(t!(
                "Matérias, checklists e agenda novos só vêm quando você pedir. Nada daqui é trocado nem apagado.",
                "New subjects, checklists and schedules only come when you ask. Nothing here is replaced or deleted."
            )));
            let label = t!("Trazer matérias e agenda", "Bring subjects and schedule");
            row(ui, vec![(label, Request::BringLists)]);
        }
    }

    fn subject_settings(&mut self, ui: &mut Ui) {
        heading(ui, t!("Suas matérias", "Your subjects"));
        if let Some(name) = add_field(ui, &mut self.new_subject, t!("Nova matéria", "New subject"))
        {
            self.added = Some(crate::config::clean_subject(&name));
            (self.send)(Request::AddSubject(name));
        }
        let config = &self.state.config;
        let added = self.added.as_ref().filter(|s| config.materias.contains(s));
        if let Some(subject) = added {
            let text = match config.group_of(subject) {
                Some(group) => tf!(
                    "{subject} entrou no grupo {group}.",
                    "{subject} was added to the group {group}."
                ),
                None => tf!("{subject} entrou na lista.", "{subject} was added."),
            };
            let text = RichText::new(text).size(13.0).color(pal().phases[1]);
            ui.add(egui::Label::new(text).truncate());
        }
        let note = t!(
            "Clique em uma matéria para definir as horas, a descrição e o checklist.",
            "Click a subject to set its hours, description and checklist."
        );
        ui.label(RichText::new(note).size(13.0).color(pal().muted));
        if let Some(group) = group_filter(ui, &self.state.config, ui.available_width()) {
            (self.send)(Request::FilterGroup(group));
        }
        // Uma cópia: os blocos mudam o que está aberto enquanto a leem.
        let config = self.state.config.clone();
        let subjects = &config.materias;
        let filter = config.filtro_grupo.as_str();
        for subject in subjects {
            let group = config.group_of(subject);
            if !filter.is_empty() && group != Some(filter) {
                continue;
            }
            let note = config.note_of(subject);
            let sum = config.checklist_hours(subject);
            let unfolded = self.open_subject.as_ref() == Some(subject);
            block(ui, |ui| {
                let mut about = Vec::new();
                about.push(match self.goal_of(subject) {
                    Some(g) => format!("{}h {}", g.goal.horas, g.period()),
                    None => t!("Sem meta de horas", "No hours set").into(),
                });
                if !config.checklist_of(subject).is_empty() {
                    about.push(config.checklist_title(subject));
                }
                about.extend(group.filter(|_| filter.is_empty()).map(str::to_owned));
                if fold(ui, unfolded, subject, &about.join(" · ")) {
                    self.open_subject = (!unfolded).then(|| subject.clone());
                    self.note = None;
                    self.checklist = None;
                }
                if !unfolded {
                    return;
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(goal) = goal_editor(ui, subject, self.goal_of(subject), sum) {
                            (self.send)(Request::SetGoal(goal));
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.label(t!("Horas para estudar", "Hours to study"));
                        });
                    });
                });
                if let Some((_, text)) = self.note.as_mut().filter(|(s, _)| s == subject) {
                    match note_editor(ui, text) {
                        None => {}
                        Some(save) => {
                            if save {
                                (self.send)(Request::SetNote(subject.clone(), text.clone()));
                            }
                            self.note = None;
                        }
                    }
                    return;
                }
                let open = self.checklist.as_ref() == Some(subject);
                if let Some(note) = note {
                    ui.add(egui::Label::new(RichText::new(note).size(13.0)).wrap());
                }
                field_row(ui, |ui| {
                    let text = if note.is_some() {
                        t!("Alterar descrição", "Edit description")
                    } else {
                        t!("Adicionar descrição", "Add description")
                    };
                    let button = |text| Button::new(text).corner_radius(BUTTON_RADIUS);
                    if hand(ui.add(button(RichText::new(text).size(13.0)))).clicked() {
                        self.note = Some((subject.clone(), note.unwrap_or_default().into()));
                    }
                    let title = RichText::new(config.checklist_title(subject)).size(13.0);
                    let title = if open {
                        title.color(pal().on_accent)
                    } else {
                        title
                    };
                    let fill = if open { pal().accent } else { pal().raised };
                    if hand(ui.add(button(title).fill(fill))).clicked() {
                        self.checklist = (!open).then(|| subject.clone());
                        self.new_item.clear();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let remove = RichText::new(t!("Remover", "Remove")).size(13.0);
                        let remove = Button::new(remove.color(pal().muted)).frame(false);
                        let remove = hand(ui.add_enabled(subjects.len() > 1, remove));
                        let remove = remove.on_hover_text(t!(
                            "O histórico desta matéria é mantido",
                            "This subject's history is kept"
                        ));
                        if remove.clicked() {
                            (self.send)(Request::RemoveSubject(subject.clone()));
                        }
                    });
                });
                if open {
                    let new = &mut self.new_item;
                    let times = &self.state.items;
                    if let Some(request) =
                        checklist::editor(ui, &config, times, subject, new, false)
                    {
                        (self.send)(request);
                    }
                }
            });
        }
    }
}

impl Window {
    fn group_settings(&mut self, ui: &mut Ui) {
        heading(ui, t!("Grupos", "Groups"));
        let hint = t!("Novo grupo, como Música", "New group, like Music");
        if let Some(name) = add_field(ui, &mut self.new_group, hint) {
            (self.send)(Request::AddGroup(name));
        }
        let config = &self.state.config;
        let note = if config.grupos.is_empty() {
            t!(
                "Reúna matérias parecidas para achá-las mais rápido e ver as horas somadas.",
                "Gather similar subjects to find them faster and see their hours added up."
            )
        } else {
            t!(
                "Clique nas matérias de cada grupo. As que já têm outro grupo não aparecem: desmarque lá para mudar.",
                "Click the subjects of each group. Those already in another group are hidden: deselect them there to move."
            )
        };
        ui.label(RichText::new(note).size(13.0).color(pal().muted));
        for group in &config.grupos {
            block(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let text = RichText::new(t!("Remover grupo", "Remove group"));
                        let button = Button::new(text.size(13.0).color(pal().muted)).frame(false);
                        let button = hand(ui.add(button)).on_hover_text(t!(
                            "As matérias dele continuam na lista",
                            "Its subjects stay in the list"
                        ));
                        if button.clicked() {
                            (self.send)(Request::RemoveGroup(group.nome.clone()));
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(&group.nome).strong()).truncate(),
                            );
                        });
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    // As que já estão em outro grupo não aparecem neste.
                    let mut empty = true;
                    for subject in &config.materias {
                        let member = group.materias.contains(subject);
                        if !member && config.group_of(subject).is_some() {
                            continue;
                        }
                        empty = false;
                        let p = pal();
                        let color = if member { p.on_accent } else { p.text };
                        let button =
                            Button::selectable(member, RichText::new(subject).color(color))
                                .fill(if member { p.accent } else { p.raised })
                                .frame_when_inactive(true)
                                .truncate()
                                .corner_radius(BUTTON_RADIUS);
                        let response = hand(ui.add(button));
                        if response.clicked() {
                            let target = (!member).then(|| group.nome.clone());
                            (self.send)(Request::SetGroup(subject.clone(), target));
                        }
                    }
                    if empty {
                        let text = t!(
                            "Todas as matérias já estão em outros grupos. Adicione uma nova acima.",
                            "Every subject is already in another group. Add a new one above."
                        );
                        ui.label(RichText::new(text).size(13.0).color(pal().muted));
                    }
                });
            });
        }
    }
}

/// Horas somadas das matérias de cada grupo.
fn groups_card(ui: &mut Ui, s: &Snapshot) {
    heading(ui, t!("Tempo por grupo", "Time per group"));
    let sum = |hours: &[(String, u64)], members: &[String]| -> u64 {
        let of_group = hours.iter().filter(|(name, _)| members.contains(name));
        of_group.map(|(_, seconds)| seconds).sum()
    };
    let groups = s.config.grupos.iter().filter(|g| !g.materias.is_empty());
    let mut rows: Vec<_> = groups
        .map(|g| {
            let week = sum(&s.report.subjects, &g.materias);
            (&g.nome, week, sum(&s.mastery, &g.materias))
        })
        .collect();
    rows.sort_by_key(|(_, week, _)| std::cmp::Reverse(*week));
    let max = rows.first().map_or(1, |(_, week, _)| *week).max(1);
    for (name, week, total) in rows {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let hours = tf!(
                    "{} ({} no total)",
                    "{} ({} in total)",
                    format_duration(week),
                    format_duration(total)
                );
                ui.label(RichText::new(hours).color(pal().muted));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(name).truncate());
                });
            });
        });
        bar(ui, week as f32 / max as f32);
    }
}

impl eframe::App for Window {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.ui(ctx);
    }
}

// --- Peças visuais ---

/// Altura para uma lista que abre a partir daqui: o maior espaço livre, acima ou
/// abaixo, para esconder o mínimo de opções.
fn list_height(ui: &Ui) -> f32 {
    let (y, screen) = (ui.cursor().top(), ui.ctx().content_rect());
    let (above, below) = (y - screen.top(), screen.bottom() - y - 34.0);
    (above.max(below) - 24.0).clamp(120.0, 500.0)
}

/// O egui guarda a altura de cada lista. Sem um nome por conteúdo, a de um grupo
/// pequeno deixaria a do próximo com só duas linhas.
fn subject_list_id(name: &'static str, config: &Config) -> egui::Id {
    let shown: usize = config.filtered_subjects().iter().map(|s| s.1.len()).sum();
    egui::Id::new((name, &config.filtro_grupo, shown))
}

/// A matéria, ou um convite para escolher se o filtro a esconde.
fn picked_subject<'a>(config: &Config, subject: &'a str) -> &'a str {
    if config.in_filter(subject) {
        subject
    } else {
        t!("Escolha a matéria", "Choose a subject")
    }
}

/// Escolha do grupo que filtra as matérias. Devolve o novo filtro, com um texto
/// vazio para todas. Não aparece se não há grupos.
fn group_filter(ui: &mut Ui, config: &Config, width: f32) -> Option<String> {
    if config.grupos.is_empty() {
        return None;
    }
    let all = t!("Todos", "All");
    let current = config.filtro_grupo.as_str();
    let mut chosen = None;
    // O egui corta o texto pela largura livre, e não pela do campo.
    ui.scope(|ui| {
        ui.set_max_width(width);
        ComboBox::from_id_salt(("filtro de grupo", config.grupos.len()))
            .width(width)
            .height(list_height(ui))
            .truncate()
            .selected_text(if current.is_empty() { all } else { current })
            .show_ui(ui, |ui| {
                let groups = config.grupos.iter().map(|g| g.nome.as_str());
                for name in std::iter::once("").chain(groups) {
                    let label = if name.is_empty() { all } else { name };
                    if ui.selectable_label(name == current, label).clicked() {
                        chosen = Some(name.to_owned());
                    }
                }
            })
            .response
            .on_hover_text(t!("Mostrar só um grupo", "Show only one group"));
    });
    chosen
}

/// As matérias de uma lista de escolha, separadas por grupo.
fn subject_choices(ui: &mut Ui, config: &Config, current: &str) -> Option<String> {
    let mut chosen = None;
    let sections = config.filtered_subjects();
    if sections.is_empty() {
        let text = t!("Nenhuma matéria neste grupo", "No subjects in this group");
        ui.label(RichText::new(text).size(13.0).color(pal().muted));
    }
    let filtered = !config.filtro_grupo.is_empty();
    for (i, (group, subjects)) in sections.into_iter().enumerate() {
        if !filtered && (group.is_some() || i > 0) {
            if i > 0 {
                ui.add_space(4.0);
            }
            let name = group.unwrap_or(t!("Sem grupo", "No group"));
            ui.add(egui::Label::new(RichText::new(name).size(13.0).color(pal().muted)).truncate());
        }
        for subject in subjects {
            if ui.selectable_label(subject == current, subject).clicked() {
                chosen = Some(subject.clone());
            }
        }
    }
    chosen
}

/// Um item dentro de um cartão, em um fundo próprio.
fn block<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(pal().bg)
        .corner_radius(BUTTON_RADIUS)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        })
        .inner
}

/// Cabeçalho que abre e fecha o que vem embaixo. Devolve se foi clicado.
fn fold(ui: &mut Ui, open: bool, title: &str, about: &str) -> bool {
    let header = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(18.0, 22.0), Sense::hover());
                // Seta para baixo quando fechado, para cima quando aberto.
                let tip = if open { -3.0 } else { 3.0 };
                let points = [(-5.0, -tip), (0.0, tip), (5.0, -tip)];
                let points = points.map(|(x, y)| rect.center() + vec2(x, y)).to_vec();
                let line = Stroke::new(1.8_f32, pal().muted);
                ui.painter().add(Shape::line(points, line));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let title = RichText::new(title).font(bold(15.0));
                    ui.add(egui::Label::new(title).truncate().selectable(false));
                });
            });
        });
        if !about.is_empty() {
            let about = RichText::new(about).size(13.0).color(pal().muted);
            ui.add(egui::Label::new(about).truncate().selectable(false));
        }
    });
    let id = ui.id().with(("dobra", title));
    let response = hand(ui.interact(header.response.rect, id, Sense::click()));
    response.widget_info(|| {
        let name = if open {
            tf!("Fechar {title}", "Close {title}")
        } else {
            tf!("Abrir {title}", "Open {title}")
        };
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name)
    });
    response.clicked()
}

/// Botões lado a lado, um escolhido. Devolve o que foi clicado.
fn segments(ui: &mut Ui, names: &[&str], selected: usize) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let gaps = 4.0 * (names.len() - 1) as f32;
        let width = (ui.available_width() - gaps) / names.len() as f32;
        for (i, name) in names.iter().enumerate() {
            let p = pal();
            let chosen = i == selected;
            let color = if chosen { p.on_accent } else { p.text };
            let button = Button::selectable(chosen, RichText::new(*name).color(color))
                .fill(if chosen { p.accent } else { p.raised })
                .frame_when_inactive(true)
                .corner_radius(BUTTON_RADIUS)
                .min_size(vec2(width, 32.0));
            if hand(ui.add(button)).clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}

fn card<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(pal().card)
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        })
        .inner
}

/// Edição da descrição. Devolve se é para salvar, quando o usuário decide.
fn note_editor(ui: &mut Ui, text: &mut String) -> Option<bool> {
    let hint = t!(
        "O que estudar, como capítulos e listas",
        "What to study, such as chapters and exercises"
    );
    let input = TextEdit::multiline(text)
        .hint_text(RichText::new(hint).color(pal().muted))
        .margin(Margin::symmetric(10, 7))
        .char_limit(MAX_NOTE)
        .desired_rows(3)
        .desired_width(f32::INFINITY);
    ui.add(input);
    ui.horizontal(|ui| {
        let save = RichText::new(t!("Salvar", "Save")).color(pal().on_accent);
        let save = Button::new(save)
            .fill(pal().accent)
            .corner_radius(BUTTON_RADIUS);
        let cancel = Button::new(t!("Cancelar", "Cancel")).corner_radius(BUTTON_RADIUS);
        let save = hand(ui.add(save)).clicked();
        let cancel = hand(ui.add(cancel)).clicked();
        (save || cancel).then_some(save)
    })
    .inner
}

/// Campo de texto com um botão "Adicionar". Devolve o que foi adicionado.
fn add_field(ui: &mut Ui, text: &mut String, hint: &str) -> Option<String> {
    ui.horizontal(|ui| {
        let input = TextEdit::singleline(text)
            .hint_text(RichText::new(hint).color(pal().muted))
            .margin(Margin::symmetric(10, 7))
            .desired_width(ui.available_width() - 120.0);
        let input = ui.add(input);
        let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let ready = !text.trim().is_empty();
        let button = Button::new(t!("Adicionar", "Add"))
            .corner_radius(BUTTON_RADIUS)
            .min_size(vec2(90.0, 32.0));
        let added = (ui.add_enabled(ready, button).clicked() || enter) && ready;
        added.then(|| {
            input.request_focus();
            std::mem::take(text)
        })
    })
    .inner
}

/// Horas e período da meta de uma matéria. Devolve a meta se ela mudou.
fn goal_editor(
    ui: &mut Ui,
    subject: &str,
    current: Option<&GoalProgress>,
    sum: u32,
) -> Option<Goal> {
    let mut goal = current.map_or(
        Goal {
            materia: subject.into(),
            horas: 0,
            por_semana: true,
        },
        |g| g.goal.clone(),
    );
    let mut changed = false;
    if goal.horas > 0 {
        let period = if goal.por_semana {
            t!("semana", "week")
        } else {
            "total"
        };
        let button = Button::new(RichText::new(period).size(13.0))
            .corner_radius(BUTTON_RADIUS)
            .min_size(vec2(76.0, 30.0));
        let response = hand(ui.add(button)).on_hover_text(t!(
            "Trocar entre por semana e no total",
            "Switch between weekly and total"
        ));
        if response.clicked() {
            goal.por_semana = !goal.por_semana;
            if goal.por_semana && sum > 0 {
                // A soma do checklist não cabe em uma semana: começa por pouco.
                goal.horas = goal.horas.min(5);
            }
            changed = true;
        }
    }
    if sum > 0 && !goal.por_semana {
        // A soma do checklist: só muda pelas horas dos itens.
        let text = Button::new(format!("{} h", goal.horas))
            .sense(Sense::hover())
            .frame(false)
            .min_size(vec2(72.0, 30.0));
        ui.add(text).on_hover_text(t!(
            "Soma das horas do checklist. Mude as horas de cada item nele.",
            "Sum of the checklist hours. Change each item's hours there."
        ));
        return changed.then_some(goal);
    }
    let id = ui.id().with(("meta", subject));
    let size = vec2(72.0, 30.0);
    let (_, hours) = hours_field(
        ui,
        id,
        goal.horas,
        MAX_GOAL_HOURS,
        size,
        t!("definir", "set"),
    );
    changed |= hours != goal.horas;
    goal.horas = hours;
    changed.then_some(goal)
}

/// Campo de horas que se arrasta ou digita. Enquanto arrasta, devolve o valor
/// antigo: só o final conta.
fn hours_field(
    ui: &mut Ui,
    id: egui::Id,
    hours: u32,
    max: u32,
    size: Vec2,
    empty: &'static str,
) -> (Response, u32) {
    let mut value = ui.data(|d| d.get_temp(id)).unwrap_or(hours);
    let drag = DragValue::new(&mut value)
        .range(0..=max)
        .speed(0.1)
        .update_while_editing(false)
        .custom_formatter(move |n, _| match n as u32 {
            0 => empty.into(),
            n => format!("{n} h"),
        })
        .custom_parser(|text| match text.trim().trim_end_matches('h').trim() {
            // Apagar o número tira as horas.
            "" => Some(0.0),
            text => text.parse().ok(),
        });
    let response = ui.add_sized(size, drag);
    if response.dragged() {
        ui.data_mut(|d| d.insert_temp(id, value));
        (response, hours)
    } else {
        ui.data_mut(|d| d.remove_temp::<u32>(id));
        (response, value)
    }
}

fn goals_card(ui: &mut Ui, goals: &[GoalProgress]) {
    heading(ui, t!("Horas por matéria", "Hours per subject"));
    let mut goals: Vec<_> = goals.iter().collect();
    goals.sort_by_key(|g| std::cmp::Reverse(g.missing()));
    for g in goals {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(capitalize(&g.missing_text())).strong());
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(&g.goal.materia).truncate());
                });
            });
        });
        let done = g.studied_seconds as f32 / g.target() as f32;
        meter(ui, done.min(1.0), pal().mark);
        let detail = tf!(
            "{} de {}h {}",
            "{} of {}h {}",
            format_duration(g.studied_seconds),
            g.goal.horas,
            g.period()
        );
        ui.label(RichText::new(detail).size(13.0).color(pal().muted));
    }
}

fn weekday() -> usize {
    Local::now().weekday().num_days_from_monday() as usize
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// A mascote animada. Só pede novos quadros enquanto está na tela.
fn moving_mascot(ui: &Ui, rect: Rect, mood: Mood) {
    if ui.is_rect_visible(rect) {
        let time = ui.input(|i| i.time) as f32;
        paint_mascot(ui.painter(), rect, mood, Some(time));
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
}

fn streak_card(ui: &mut Ui, streak: &Streak, mood: Mood) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(88.0, 96.0), Sense::hover());
        moving_mascot(ui, rect, mood);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(10.0);
            let title = if streak.days == 1 {
                t!("dia de ofensiva", "day streak")
            } else {
                t!("dias de ofensiva", "days streak")
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(streak.days.to_string()).font(bold(36.0)));
                ui.label(RichText::new(title).font(bold(16.0)));
            });
            let message = match mood {
                Mood::Sleeping => t!(
                    "Me acorde com um foco hoje!",
                    "Wake me up with a focus today!"
                ),
                Mood::Extinguished => t!(
                    "Apaguei... Um foco hoje me acende de novo!",
                    "I went out... One focus today lights me up again!"
                ),
                Mood::Frozen => t!(
                    "Um bloqueio salvou ontem. Estude para me descongelar!",
                    "A freeze saved yesterday. Study to thaw me!"
                ),
                Mood::Waiting => t!(
                    "Estude hoje para manter a ofensiva.",
                    "Study today to keep your streak."
                ),
                Mood::Worried => t!(
                    "O dia está acabando! Não me deixe apagar.",
                    "The day is almost over! Don't let me go out."
                ),
                Mood::Focused => t!(
                    "Foco total. Estamos queimando!",
                    "Full focus. We're on fire!"
                ),
                Mood::Happy => t!(
                    "Ofensiva garantida hoje. Até amanhã!",
                    "Streak safe for today. See you tomorrow!"
                ),
                Mood::Cool => t!("Mandou muito bem hoje!", "You did great today!"),
            };
            ui.add(egui::Label::new(RichText::new(message).size(14.0).color(pal().muted)).wrap());
        });
    });
    ui.add_space(6.0);
    streak_week(ui, streak);
    ui.add_space(6.0);

    let (previous, next) = streak.milestones();
    let missing = next - streak.days;
    ui.horizontal(|ui| {
        ui.label(tf!(
            "Próxima marca: {next} dias",
            "Next milestone: {next} days"
        ));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let text = match missing {
                1 => t!("falta 1", "1 to go").into(),
                n => tf!("faltam {n}", "{n} to go"),
            };
            ui.label(RichText::new(text).color(pal().muted));
        });
    });
    let done = (streak.days - previous) as f32 / (next - previous) as f32;
    meter(ui, done, pal().phases[0]);
    ui.add_space(4.0);

    let hint = tf!(
        "Um bloqueio salva a ofensiva em um dia sem estudo. Você ganha um a cada {FREEZE_EVERY} dias e guarda até {MAX_FREEZES}.",
        "A freeze saves your streak on a day without study. You earn one every {FREEZE_EVERY} days and can keep up to {MAX_FREEZES}."
    );
    ui.horizontal(|ui| {
        for i in 0..MAX_FREEZES {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
            let color = if i < streak.freezes {
                pal().phases[2]
            } else {
                pal().hover
            };
            paint_snowflake(ui.painter(), rect.center(), 8.0, color);
        }
        ui.label(match streak.freezes {
            0 => t!("Nenhum bloqueio de ofensiva", "No streak freezes").into(),
            n => count(
                n.into(),
                t!("bloqueio de ofensiva", "streak freeze"),
                t!("bloqueios de ofensiva", "streak freezes"),
            ),
        });
    })
    .response
    .on_hover_text(hint);
}

/// Segunda a domingo da semana atual, um círculo por dia.
fn streak_week(ui: &mut Ui, streak: &Streak) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
    let slot = rect.width() / 7.0;
    let p = pal();
    for (i, (name, status)) in (0..7).map(weekday_name).zip(streak.week).enumerate() {
        let column = Rect::from_min_size(
            rect.min + vec2(i as f32 * slot, 0.0),
            vec2(slot, rect.height()),
        );
        let center = pos2(column.center().x, rect.bottom() - 16.0);
        let painter = ui.painter();
        let is_today = streak
            .week
            .get(i + 1)
            .is_none_or(|s| *s == DayStatus::Future)
            && status != DayStatus::Future;
        painter.text(
            column.center_top(),
            Align2::CENTER_TOP,
            name,
            FontId::proportional(13.0),
            if is_today { p.text } else { p.muted },
        );
        let description = match status {
            DayStatus::Done => {
                painter.circle_filled(center, 14.0, p.phases[0]);
                let tick = [(-5.5, 0.5), (-1.5, 4.5), (6.0, -4.0)];
                let points = tick.map(|(x, y)| center + vec2(x, y)).to_vec();
                painter.line(points, Stroke::new(3.0_f32, p.bg));
                t!("estudou", "studied")
            }
            DayStatus::Frozen => {
                painter.circle_filled(center, 14.0, p.phases[2]);
                paint_snowflake(painter, center, 8.0, p.bg);
                t!("salvo por um bloqueio", "saved by a freeze")
            }
            DayStatus::Pending => {
                painter.circle_stroke(center, 13.0, Stroke::new(2.0_f32, p.phases[0]));
                t!("ainda sem estudo hoje", "no study yet today")
            }
            DayStatus::Missed | DayStatus::Future => {
                painter.circle_filled(center, 14.0, p.raised);
                if status == DayStatus::Missed {
                    t!("sem estudo", "no study")
                } else {
                    t!("ainda não chegou", "still to come")
                }
            }
        };
        ui.interact(column, ui.id().with(("ofensiva", i)), Sense::hover())
            .on_hover_text(format!("{name}: {description}"));
    }
}

/// Chama acesa, azul se congelada, ou cinza enquanto falta estudar hoje.
fn small_flame(painter: &Painter, rect: Rect, streak: &Streak) {
    let p = pal();
    if streak.frozen {
        paint_flame(painter, rect, ICE[1], ICE[0]);
    } else if streak.done_today {
        let core = Color32::from_rgb(255, 222, 110);
        paint_flame(painter, rect, p.phases[0], core);
    } else {
        paint_flame(painter, rect, p.bg.lerp_to_gamma(p.muted, 0.5), p.hover);
    }
}

/// Um quadrado apoiado na ponta, com um círculo em cada lado de cima.
fn paint_heart(painter: &Painter, center: Pos2, width: f32, color: Color32) {
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let r = width / (2.0 + 2.0 * half);
    let tip = r * 2.0 * half;
    // O desenho sobe mais do que desce a partir do meio do quadrado.
    let c = center + vec2(0.0, (r * (1.0 + half) - tip) / 2.0);
    let square = [(0.0, -tip), (tip, 0.0), (0.0, tip), (-tip, 0.0)];
    let square = square.map(|(x, y)| c + vec2(x, y)).to_vec();
    painter.add(egui::Shape::convex_polygon(square, color, Stroke::NONE));
    for side in [-1.0, 1.0] {
        painter.circle_filled(c + vec2(side * r * half, -r * half), r, color);
    }
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(16.0)));
}

fn hand(response: Response) -> Response {
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Linha com um interruptor à direita. Devolve se ele mudou.
fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> bool {
    let size = vec2(ui.available_width(), 26.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = hand(response);
    if response.clicked() {
        *on = !*on;
    }
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, label));
    let painter = ui.painter();
    painter.text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(15.0),
        pal().text,
    );
    let track = Rect::from_min_size(rect.right_top() + vec2(-40.0, 2.0), vec2(38.0, 22.0));
    let position = ui.ctx().animate_bool_responsive(response.id, *on);
    painter.rect_filled(
        track,
        11.0,
        pal().hover.lerp_to_gamma(pal().accent, position),
    );
    if response.has_focus() {
        let ring = Stroke::new(2.0_f32, pal().mark);
        painter.rect_stroke(track, 11.0, ring, egui::StrokeKind::Outside);
    }
    let x = egui::lerp(track.left() + 11.0..=track.right() - 11.0, position);
    painter.circle_filled(pos2(x, track.center().y), 9.0, Color32::WHITE);
    response.clicked()
}

/// Barra de progresso com trilho.
fn meter(ui: &mut Ui, fraction: f32, color: Color32) {
    let rect = bar_rect(ui);
    ui.painter().rect_filled(rect, 3.0, pal().well);
    fill_bar(ui, rect, fraction, color);
}

fn bar(ui: &mut Ui, fraction: f32) {
    let rect = bar_rect(ui);
    fill_bar(ui, rect, fraction, pal().mark);
}

fn bar_rect(ui: &mut Ui) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover())
        .0
}

fn fill_bar(ui: &Ui, mut rect: Rect, fraction: f32, color: Color32) {
    if fraction > 0.0 {
        rect.set_width((rect.width() * fraction).max(6.0));
        ui.painter().rect_filled(rect, 3.0, color);
    }
}

/// Linha já com a altura dos campos: a de `horizontal` cresce no meio e
/// desalinha o que veio antes.
fn field_row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), 32.0);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), content);
}

fn stepper(
    ui: &mut Ui,
    label: &str,
    value: &mut u32,
    step: u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
) {
    field_row(ui, |ui| {
        ui.label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = |ui: &mut Ui, sign: &str| {
                let b = Button::new(sign)
                    .corner_radius(BUTTON_RADIUS)
                    .min_size(vec2(30.0, 30.0));
                let b = hand(ui.add(b));
                b.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        format!("{label} {sign}"),
                    )
                });
                b.clicked()
            };
            if button(ui, "+") {
                *value = value.saturating_add(step).min(*range.end());
            }
            let drag = DragValue::new(value).range(range.clone()).suffix(suffix);
            ui.add_sized([84.0, 30.0], drag);
            if button(ui, "−") {
                *value = value.saturating_sub(step).max(*range.start());
            }
        });
    });
}

/// Arco que começa no topo e esvazia em sentido horário, com pontas redondas.
fn paint_arc(painter: &Painter, center: Pos2, radius: f32, fraction: f32, stroke: Stroke) {
    if fraction <= 0.0 {
        return;
    }
    let top = -std::f32::consts::FRAC_PI_2;
    let turn = std::f32::consts::TAU;
    let start = top + turn * (1.0 - fraction.min(1.0));
    let steps = (180.0 * fraction).ceil().max(2.0) as usize;
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let angle = start + turn * fraction * i as f32 / steps as f32;
            center + radius * Vec2::angled(angle)
        })
        .collect();
    for end in [points[0], points[steps]] {
        painter.circle_filled(end, stroke.width / 2.0, stroke.color);
    }
    painter.line(points, stroke);
}

/// Arredonda para cima, igual à bandeja: o último segundo aparece como 00:01.
fn clock(left: Duration) -> String {
    let seconds = left.as_millis().div_ceil(1000);
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn pomodoros(n: usize) -> String {
    count(n as u64, "pomodoro", "pomodoros")
}

// --- Estilo ---

const BOLD: &str = "bold";
static HAS_BOLD: OnceLock<bool> = OnceLock::new();

/// Negrito do sistema ou, sem ele, a fonte normal.
fn bold(size: f32) -> FontId {
    if *HAS_BOLD.get().unwrap_or(&false) {
        FontId::new(size, FontFamily::Name(BOLD.into()))
    } else {
        FontId::proportional(size)
    }
}

fn apply_style(ctx: &Context, theme: &Theme) {
    PALETTE.set(Palette::new(theme));
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    if let Some([regular, heavy]) = system::fonts(theme.font.as_deref()) {
        for (name, (bytes, index), family) in [
            ("regular", regular, FontFamily::Proportional),
            (BOLD, heavy, FontFamily::Name(BOLD.into())),
        ] {
            let mut data = FontData::from_owned(bytes);
            data.index = index;
            fonts.font_data.insert(name.into(), Arc::new(data));
            let mut list = vec![name.to_owned()];
            list.extend(fallback.clone());
            fonts.families.insert(family, list);
        }
        let _ = HAS_BOLD.set(true);
        ctx.set_fonts(fonts);
    }

    let (base, visuals) = if theme.is_dark() {
        (egui::Theme::Dark, egui::Visuals::dark())
    } else {
        (egui::Theme::Light, egui::Visuals::light())
    };
    ctx.set_theme(base);
    ctx.all_styles_mut(|style| {
        for (kind, size) in [
            (egui::TextStyle::Body, 15.0),
            (egui::TextStyle::Button, 15.0),
        ] {
            style.text_styles.insert(kind, FontId::proportional(size));
        }
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 30.0;
        style.spacing.icon_width = 20.0;
        // Cabe na largura mínima da janela; mais largo, o texto sairia cortado.
        style.spacing.tooltip_width = 360.0;
        // A barra fica sempre à vista: sem ela, a lista parece acabar ali.
        style.spacing.scroll.dormant_handle_opacity = 0.5;
        style.spacing.scroll.active_handle_opacity = 0.7;
        style.spacing.icon_width_inner = 12.0;
        style.visuals = visuals.clone();
        let v = &mut style.visuals;
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal().text);
        v.panel_fill = pal().bg;
        v.window_fill = pal().card;
        v.window_stroke = Stroke::new(1.0_f32, pal().hover);
        v.extreme_bg_color = pal().well;
        v.text_edit_bg_color = Some(pal().well);
        v.selection.bg_fill = pal().accent;
        v.selection.stroke = Stroke::new(1.5_f32, pal().on_accent);
        for (widget, fill) in [
            (&mut v.widgets.inactive, pal().raised),
            (&mut v.widgets.hovered, pal().hover),
            (&mut v.widgets.active, pal().hover),
            (&mut v.widgets.open, pal().raised),
        ] {
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
            widget.bg_stroke = Stroke::NONE;
            widget.corner_radius = BUTTON_RADIUS;
            widget.fg_stroke = Stroke::new(2.0_f32, pal().text);
            widget.expansion = 0.0;
        }
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal().muted);
    });
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::mpsc::Sender;

    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::*;
    use crate::agenda::Slot;
    use crate::config::Item;
    use crate::history::{ItemTime, Record};
    use crate::report::{Bar, Report};

    fn snapshot() -> Snapshot {
        let config = Config::default();
        Snapshot {
            cleared: Vec::new(),
            sync: Default::default(),
            phase: Phase::Focus,
            running: false,
            fresh: true,
            remaining_ms: 25 * 60_000,
            total_ms: 25 * 60_000,
            cycle_position: 1,
            week_subjects: vec![("Leitura".into(), 3000)],
            config,
            config_valid: true,
            autostart: false,
            today_seconds: 1500,
            today_pomodoros: 1,
            today_subjects: vec![("Leitura".into(), 1500)],
            focus_seconds: 0,
            week_seconds: 3000,
            week_pomodoros: 2,
            report: Report {
                period: Period::Week,
                back: 0,
                title: "28/12 a 03/01".into(),
                seconds: 5600,
                pomodoros: 3,
                previous: 1400,
                studied_days: 2,
                days: 4,
                bars: (1..=7)
                    .map(|n| Bar {
                        label: "x".into(),
                        name: format!("0{n}/01"),
                        seconds: n * 200,
                        current: n == 7,
                    })
                    .collect(),
                subjects: vec![("Leitura".into(), 3000)],
                planned: Some((1800, 7200)),
                sessions: vec![Record {
                    end: Local::now().naive_local(),
                    seconds: 1500,
                    completed: true,
                    subject: "Leitura".into(),
                    item: String::new(),
                }],
                older: true,
            },
            items: Vec::new(),
            streak: Streak {
                days: 2,
                best: 9,
                freezes: 1,
                done_today: true,
                frozen: false,
                week: [DayStatus::Done; 7],
            },
            mastery: vec![("Estudo".into(), 24_000), ("Antiga".into(), 3_600)],
            goals: vec![GoalProgress {
                goal: Goal {
                    materia: "Estudo".into(),
                    horas: 10,
                    por_semana: true,
                },
                studied_seconds: 24_000,
            }],
        }
    }

    type Sent = Rc<RefCell<Vec<Request>>>;

    fn window(tab: Tab) -> (Harness<'static, Window>, Sent, Sender<Snapshot>) {
        let sent = Sent::default();
        let log = sent.clone();
        let (tx, rx) = channel();
        let send = Box::new(move |r| log.borrow_mut().push(r));
        let state = Window::new(snapshot(), rx, tab, send);
        let harness = Harness::builder()
            .with_size([420.0, 900.0])
            // Quadros curtos: a mascote pede um novo a cada 33 ms.
            .with_step_dt(1.0 / 60.0)
            .build_state(|ctx, w: &mut Window| w.ui(ctx), state);
        (harness, sent, tx)
    }

    #[test]
    fn botoes_do_timer_enviam_pedidos() {
        let (mut h, sent, _tx) = window(Tab::Timer);
        for label in ["Iniciar", "Pular", "Reiniciar", "+5 min"] {
            h.get_by_label(label).click();
            h.run();
        }
        h.key_press(Key::Space);
        h.run();
        use Request::*;
        assert_eq!(*sent.borrow(), [Toggle, Skip, Restart, Extend, Toggle]);
    }

    #[test]
    fn ajustes_enviam_uma_vez_e_so_quando_mudam() {
        let (mut h, sent, _tx) = window(Tab::Settings);
        h.run();
        assert!(sent.borrow().is_empty());
        h.get_by_label("Foco +").click();
        h.run();
        h.run();
        let expected = Config {
            foco_min: 30,
            ..Config::default()
        };
        assert_eq!(*sent.borrow(), [Request::SetConfig(Box::new(expected))]);
    }

    #[test]
    fn ajuste_feito_fora_atualiza_a_janela_sem_ser_desfeito() {
        let (mut h, sent, tx) = window(Tab::Settings);
        let mut changed = snapshot();
        changed.config.foco_min = 40;
        tx.send(changed).unwrap();
        h.run();
        assert_eq!(h.state().draft.foco_min, 40);
        assert!(sent.borrow().is_empty());
    }

    #[test]
    fn adiciona_e_remove_materias() {
        let (mut h, sent, _tx) = window(Tab::Settings);
        h.state_mut().section = Section::Subjects;
        h.run();
        h.state_mut().new_subject = "Química".into();
        h.run();
        h.get_all_by_label("Adicionar").next().unwrap().click();
        h.run();
        h.get_by_label("Abrir Estudo").click();
        h.run();
        h.get_by_label("Remover").click();
        h.run();
        assert_eq!(
            *sent.borrow(),
            [
                Request::AddSubject("Química".into()),
                Request::RemoveSubject("Estudo".into())
            ]
        );
    }

    #[test]
    fn botoes_de_backup_enviam_pedidos() {
        let (mut h, sent, _tx) = window(Tab::Settings);
        h.state_mut().section = Section::Data;
        h.run();
        for label in ["Exportar…", "Importar…"] {
            h.get_by_label(label).scroll_to_me();
            h.run();
            h.get_by_label(label).click();
            h.run();
        }
        assert_eq!(*sent.borrow(), [Request::Export, Request::Import]);
    }

    #[test]
    fn sincronizacao_mostra_o_estado_e_envia_pedidos() {
        let (mut h, sent, tx) = window(Tab::Settings);
        h.state_mut().section = Section::Data;
        h.run();
        let click = |h: &mut Harness<'static, Window>, label: &str| {
            h.get_by_label(label).scroll_to_me();
            h.run();
            h.get_by_label(label).click();
            h.run();
        };
        click(&mut h, "Escolher pasta…");
        let mut state = snapshot();
        state.sync = crate::sync::Status {
            folder: "/nuvem/estudos".into(),
            last: Some(Local::now().naive_local()),
            devices: vec!["notebook".into()],
            error: String::new(),
        };
        tx.send(state.clone()).unwrap();
        h.run();
        h.get_by_label_contains("Com: notebook.");
        for label in [
            "Sincronizar agora",
            "Trocar pasta…",
            "Trazer matérias e agenda",
            "Desligar",
        ] {
            click(&mut h, label);
        }
        state.sync.error = "A pasta não foi encontrada.".into();
        tx.send(state).unwrap();
        h.run();
        h.get_by_label("A pasta não foi encontrada.");
        use Request::*;
        let expected = [
            ChooseSyncFolder,
            SyncNow,
            ChooseSyncFolder,
            BringLists,
            StopSync,
        ];
        assert_eq!(*sent.borrow(), expected);
    }

    #[test]
    fn interruptores_enviam_a_mudanca() {
        let (mut h, sent, _tx) = window(Tab::Settings);
        h.state_mut().section = Section::General;
        h.run();
        h.get_by_label("Som ao terminar").click();
        h.run();
        h.get_by_label("Abrir ao ligar o PC").click();
        h.run();
        let quiet = Config {
            som: false,
            ..Config::default()
        };
        let expected = [
            Request::SetConfig(Box::new(quiet)),
            Request::SetAutostart(true),
        ];
        assert_eq!(*sent.borrow(), expected);
    }

    #[test]
    fn cores_ficam_legiveis_em_temas_claros_e_escuros() {
        let light = Theme {
            window: [245; 3],
            view: [255; 3],
            text: [36; 3],
            muted: [120; 3],
            ..Theme::default()
        };
        for theme in [Theme::default(), light] {
            let p = Palette::new(&theme);
            for (name, color, back, min) in [
                ("texto", p.text, p.card, 7.0),
                ("texto secundário", p.muted, p.card, 4.5),
                ("botão principal", p.on_accent, p.accent, 4.5),
                ("barras", p.mark, p.card, 3.0),
                ("foco", p.phases[0], p.bg, 3.0),
                ("pausa curta", p.phases[1], p.bg, 3.0),
                ("pausa longa", p.phases[2], p.bg, 3.0),
            ] {
                let value = contrast(color, back);
                assert!(value >= min, "{name}: {value:.1}");
            }
        }
    }

    #[test]
    fn mostra_e_altera_a_meta_da_materia() {
        let (mut h, sent, _tx) = window(Tab::Timer);
        h.get_by_label("Faltam 3h20 de 10h nesta semana").click();
        h.run();
        h.get_by_label("semana").click();
        h.run();
        let total = Goal {
            materia: "Estudo".into(),
            horas: 10,
            por_semana: false,
        };
        assert_eq!(*sent.borrow(), [Request::SetGoal(total)]);
    }

    #[test]
    fn digitar_horas_define_a_meta() {
        let (mut h, sent, _tx) = window(Tab::Settings);
        h.state_mut().section = Section::Subjects;
        h.run();
        h.get_by_label("Abrir Leitura").click();
        h.run();
        h.get_all_by_value("definir").next().unwrap().click();
        h.run();
        h.event(egui::Event::Text("8".into()));
        h.run();
        h.key_press(Key::Enter);
        h.run();
        let goal = Goal {
            materia: "Leitura".into(),
            horas: 8,
            por_semana: true,
        };
        assert_eq!(sent.borrow().first(), Some(&Request::SetGoal(goal)));
    }

    #[test]
    fn agenda_adiciona_e_impede_conflito() {
        let (mut h, sent, tx) = window(Tab::Agenda);
        h.state_mut().slot.day = 2;
        h.run();
        assert!(h.query_by_label("Adicionar").is_none());
        h.get_by_label("+ Adicionar sessão").click();
        h.run();
        h.get_by_label("Adicionar").click();
        h.run();
        let slot = Slot::new(2, 19 * 60, 60, "Estudo");
        assert_eq!(*sent.borrow(), [Request::AddSlots(vec![slot.clone()])]);

        let mut state = snapshot();
        state.config.cronograma = vec![slot.clone()];
        tx.send(state).unwrap();
        h.run();
        assert_eq!(h.state().slot.start, 20 * 60, "sugere o próximo livre");
        h.state_mut().slot.edited = true;
        h.state_mut().slot.start = 19 * 60 + 30;
        h.run();
        h.get_by_label("Conflita com Estudo, 19:00 às 20:00.");
        h.get_by_label("Adicionar").click();
        h.run();
        h.get_by_label("Alterar ou remover").click();
        h.run();
        assert!(h.query_by_label("Adicionar").is_none(), "um formulário só");
        h.get_by_label("Remover").click();
        h.run();
        assert_eq!(sent.borrow()[1..], [Request::RemoveSlots(vec![slot])]);
    }

    #[test]
    fn agenda_mensal_tem_o_seu_conteudo() {
        let (mut h, sent, tx) = window(Tab::Agenda);
        let mut state = snapshot();
        state.config.cronograma = vec![Slot::new(0, 480, 60, "Projeto")];
        tx.send(state.clone()).unwrap();
        h.state_mut().slot.day = 0;
        h.run();
        h.get_by_label("1h na semana inteira");
        h.get_by_label("Mensal").click();
        h.run();
        assert!(h.query_by_label("1h na semana inteira").is_none());
        h.get_by_label("Usar esta").click();
        h.run();
        assert_eq!(*sent.borrow(), [Request::UseMonthly(true)]);
        sent.borrow_mut().clear();
        // 2 de março de 2026 é uma segunda-feira.
        let date = |day| chrono::NaiveDate::from_ymd_opt(2026, 3, day).unwrap();
        h.state_mut().slot.date = date(1);
        h.run();
        h.get_by_label("Março 2026");
        h.get_by_label("16 de março").click();
        h.run();
        h.state_mut().slot.content = "Edital".into();
        h.state_mut().slot.repeat = crate::agenda::Repeat::Weekly;
        h.state_mut().slot.adding = true;
        h.run();
        h.get_by_label("Adicionar").click();
        h.run();
        let session = |day| Slot::on(date(day), 19 * 60, 60, "Estudo", "Edital");
        let sessions: Vec<Slot> = [16, 23, 30].map(session).into();
        assert_eq!(*sent.borrow(), [Request::AddSlots(sessions.clone())]);
        sent.borrow_mut().clear();
        state.config.cronograma_mensal = sessions.clone();
        tx.send(state).unwrap();
        h.run();
        h.get_by_label("Edital");
        h.get_by_label("3h em março inteiro");
        h.get_by_label("Limpar do mês").click();
        h.run();
        assert!(sent.borrow().is_empty(), "pede confirmação");
        h.get_by_label("Remover 3?").click();
        h.run();
        assert_eq!(*sent.borrow(), [Request::RemoveSlots(sessions)]);
    }

    #[test]
    fn lapis_altera_uma_sessao() {
        let (mut h, sent, tx) = window(Tab::Agenda);
        let today = Local::now().date_naive();
        let mut state = snapshot();
        state.config.agenda_mensal = true;
        let first = Slot::on(today, 8 * 60, 60, "Estudo", "Edital");
        let second = Slot::on(today, 10 * 60, 60, "Projeto", "");
        state.config.cronograma_mensal = vec![first.clone(), second];
        tx.send(state.clone()).unwrap();
        h.run();
        h.get_all_by_label("Alterar ou remover")
            .next()
            .unwrap()
            .click();
        h.run();
        h.get_by_label("Alterar sessão");
        h.state_mut().slot.edit(9 * 60 + 30, "Projeto", "Crase");
        h.run();
        h.get_by_label("Conflita com Projeto, 10:00 às 11:00.");
        h.get_by_label("Salvar").click();
        h.run();
        assert!(sent.borrow().is_empty(), "não salva em cima de outra");
        h.get_by_label("Cancelar").click();
        h.run();
        assert!(h.query_by_label("Alterar sessão").is_none());
        h.get_by_label("Edital");

        h.get_all_by_label("Alterar ou remover")
            .next()
            .unwrap()
            .click();
        h.run();
        h.state_mut().slot.edit(8 * 60 + 30, "Projeto", "Crase");
        h.run();
        h.get_by_label("Salvar").click();
        h.run();
        let new = Slot::on(today, 8 * 60 + 30, 60, "Projeto", "Crase");
        let change = Request::ChangeSlot(Box::new((first, new)));
        assert_eq!(*sent.borrow(), [change]);
        assert!(h.query_by_label("Alterar sessão").is_none());

        // No semanal também, sem o conteúdo.
        state.config.agenda_mensal = false;
        let weekday = h.state().today;
        state.config.cronograma = vec![Slot::new(weekday, 0, 60, "Estudo")];
        tx.send(state).unwrap();
        h.run();
        h.get_by_label("Semanal").click();
        h.run();
        h.get_by_label("Alterar ou remover").click();
        h.run();
        h.get_by_label("Alterar sessão");
        h.get_by_label("Salvar").click();
        h.run();
        assert_eq!(sent.borrow().len(), 1, "nada mudou, nada a pedir");
    }

    #[test]
    fn timer_mostra_o_conteudo_da_sessao() {
        let (mut h, _sent, tx) = window(Tab::Timer);
        let mut state = snapshot();
        let today = Local::now().date_naive();
        state.config.seguir_agenda = true;
        state.config.cronograma_mensal = vec![Slot::on(today, 0, 1440, "Estudo", "Edital")];
        tx.send(state.clone()).unwrap();
        h.run();
        h.get_by_label("Nada na agenda de hoje");
        state.config.agenda_mensal = true;
        tx.send(state).unwrap();
        h.run();
        assert!(h.state().slot.monthly, "a aba acompanha a bandeja");
        h.get_by_label("Agora: 00:00 às 24:00, faltam 24h");
        h.get_by_label("Edital").click();
        h.run();
        assert_eq!(h.state().tab, Tab::Agenda);
    }

    #[test]
    fn grupo_de_nome_longo_nao_alarga_a_janela() {
        let (mut h, _sent, tx) = window(Tab::Timer);
        let mut state = snapshot();
        let mut left = Vec::new();
        for name in ["Mat", "Preparação para o concurso"] {
            state.config.grupos.clear();
            state.config.add_group(name);
            state.config.set_group("Estudo", Some(name));
            state.config.filtro_grupo = name.into();
            tx.send(state.clone()).unwrap();
            h.run();
            left.push(h.get_by_label("Iniciar").rect());
        }
        assert_eq!(left[0], left[1]);
    }

    #[test]
    fn em_dia_vazio_o_timer_segue_a_proxima_sessao() {
        let (mut h, _sent, tx) = window(Tab::Timer);
        let mut state = snapshot();
        state.config.seguir_agenda = true;
        state.config.add_items("Projeto", vec![Item::new("Antigo")]);
        state.config.materia_atual = "Projeto".into();
        tx.send(state.clone()).unwrap();
        h.run();
        assert!(h.query_by_label("Checklist 0/1").is_none(), "nada a seguir");
        let date = Local::now().date_naive() + chrono::Days::new(3);
        state.config.agenda_mensal = true;
        state.config.cronograma_mensal = vec![Slot::on(date, 1200, 60, "Estudo", "Edital")];
        tx.send(state.clone()).unwrap();
        h.run();
        h.get_by_label("Depois deste foco: Estudo");
        state.config.materia_atual = "Estudo".into();
        tx.send(state).unwrap();
        h.run();
        h.get_by_label("Nada na agenda de hoje");
        h.get_by_label_contains("Próxima: ");
        h.get_by_label("Edital");
        assert!(h.query_by_label("Checklist 0/1").is_none());
    }

    #[test]
    fn agenda_de_hoje_leva_ao_timer() {
        let (mut h, sent, tx) = window(Tab::Agenda);
        let today = h.state().today;
        let mut state = snapshot();
        state.config.cronograma = vec![
            Slot::new(today, 8 * 60, 25, "Leitura"),
            Slot::new(today, 9 * 60, 60, "Projeto"),
        ];
        tx.send(state).unwrap();
        h.run();
        h.get_by_label("Feito"); // 25 min de Leitura já estudados
        h.get_by_label("Estudar").click();
        h.run();
        assert_eq!(*sent.borrow(), [Request::SelectSubject("Projeto".into())]);
        assert_eq!(h.state().tab, Tab::Timer);
    }

    #[test]
    fn timer_segue_a_agenda() {
        let (mut h, sent, tx) = window(Tab::Timer);
        h.get_by_label("Matéria livre").click();
        h.run();
        assert!(sent.borrow().is_empty(), "já estava escolhida");
        h.get_by_label("Seguir agenda").click();
        h.run();
        assert_eq!(*sent.borrow(), [Request::FollowAgenda(true)]);

        let mut state = snapshot();
        state.config.seguir_agenda = true;
        tx.send(state.clone()).unwrap();
        h.run();
        h.get_by_label("Nada na agenda de hoje");

        let today = h.state().today;
        state.config.cronograma = vec![Slot::new(today, 0, 24 * 60, "Estudo")];
        tx.send(state.clone()).unwrap();
        h.run();
        h.get_by_label("Agora: 00:00 às 24:00, faltam 24h");

        state.config.materia_atual = "Projeto".into();
        tx.send(state.clone()).unwrap();
        h.run();
        h.get_by_label("Depois deste foco: Estudo");

        state.today_subjects = vec![("Estudo".into(), 24 * 3600)];
        tx.send(state).unwrap();
        h.run();
        h.get_by_label("Agenda de hoje concluída!");
        h.get_by_label("O foco conta para Projeto");
    }

    #[test]
    fn conquistas_mostram_maestria_e_medalhas() {
        let (mut h, _sent, _tx) = window(Tab::Achievements);
        h.run();
        h.get_by_label("7h40 no total");
        h.get_by_label("Aprendiz");
        h.get_by_label("6h40 de estudo, faltam 13h20 para Praticante");
        h.get_by_label("Antiga"); // fora da lista, mas estudada
        h.get_by_label("Medalhas").click();
        h.run();
        h.get_by_label("2 de 9"); // recorde de 9 dias: medalhas de 3 e 7
        h.get_by_label("Faltam 5 dias para a próxima.");
        h.get_by_label("1 de 9");
        h.get_by_label("Faltam 3 horas para a próxima.");
    }

    #[test]
    fn remove_e_traz_de_volta_conquista_de_materia_antiga() {
        let (mut h, sent, tx) = window(Tab::Achievements);
        h.run();
        // Só "Antiga" saiu da lista, então há um único botão.
        h.get_by_label("Remover conquista").click();
        h.run();
        assert_eq!(*sent.borrow(), [Request::RemoveMastery("Antiga".into())]);

        let mut state = snapshot();
        state.config.conquistas_removidas = vec!["Antiga".into()];
        tx.send(state).unwrap();
        h.run();
        assert!(h.query_by_label("Antiga").is_none());
        h.get_by_label("7h40 no total"); // o tempo não se perde
        h.get_by_label("Trazer de volta 1 conquista removida")
            .click();
        h.run();
        assert_eq!(sent.borrow().last(), Some(&Request::RestoreMasteries));
    }

    #[test]
    fn escolher_o_idioma_muda_a_janela() {
        let (mut h, sent, tx) = window(Tab::Settings);
        h.state_mut().section = Section::General;
        h.run();
        h.get_by_label("English").click();
        h.run();
        let english = Config {
            idioma: Language::En,
            ..Config::default()
        };
        assert_eq!(
            *sent.borrow(),
            [Request::SetConfig(Box::new(english.clone()))]
        );
        let mut changed = snapshot();
        changed.config = english;
        tx.send(changed).unwrap();
        h.run();
        h.get_by_label("Sound when finished");
        assert!(h.query_by_label("Som ao terminar").is_none());
    }

    #[test]
    fn abas_em_ingles_nao_misturam_idiomas() {
        // Palavras frequentes que só existem nos textos em português.
        const WORDS: [&str; 14] = [
            "de", "da", "do", "para", "em", "uma", "hoje", "dia", "dias", "foco", "agenda",
            "faltam", "estudo", "horas",
        ];
        // Cada aba, com as suas seções e com o que abre ao clicar.
        let views = Tab::ALL
            .into_iter()
            .flat_map(|tab| (0..4).map(move |i| (tab, i)));
        for (tab, view) in views {
            let (mut h, _sent, tx) = window(tab);
            h.state_mut().section = Section::ALL[view];
            h.state_mut().medals = view == 1;
            h.state_mut().reports = view == 1;
            h.state_mut().open_tips = Some(view);
            h.state_mut().open_subject = Some("Math".into());
            h.state_mut().slot.adding = view == 1;
            let mut english = snapshot();
            english.config.idioma = Language::En;
            // Nomes das matérias são do usuário e não são traduzidos.
            english.config.materia_atual = "Math".into();
            english.config.materias = vec!["Math".into()];
            english.mastery = vec![("Math".into(), 24_000), ("Old".into(), 3_600)];
            english.goals[0].goal.materia = "Math".into();
            tx.send(english).unwrap();
            h.run();
            let mut seen = 0;
            for node in h.root().children_recursive() {
                let node = node.accesskit_node();
                let texts = [node.label(), node.value()];
                for text in texts.into_iter().flatten() {
                    seen += 1;
                    let mixed = text
                        .to_lowercase()
                        .split(|c: char| !c.is_alphabetic())
                        .any(|w| WORDS.contains(&w));
                    assert!(!mixed, "{tab:?}: {text}");
                }
            }
            assert!(seen > 5, "{tab:?} sem textos");
        }
    }

    #[test]
    fn grupos_reunem_materias() {
        let (mut h, sent, tx) = window(Tab::Settings);
        h.state_mut().section = Section::Subjects;
        h.run();
        h.state_mut().new_group = "Música".into();
        h.run();
        let add = h.get_all_by_label("Adicionar").last().unwrap();
        add.scroll_to_me();
        h.run();
        h.get_all_by_label("Adicionar").last().unwrap().click();
        h.run();
        assert_eq!(*sent.borrow(), [Request::AddGroup("Música".into())]);
        let mut changed = snapshot();
        changed.config.add_group("Música");
        changed.config.set_group("Leitura", Some("Música"));
        tx.send(changed).unwrap();
        h.run();
        sent.borrow_mut().clear();
        for name in ["Projeto", "Leitura", "Remover grupo"] {
            h.get_all_by_label(name).last().unwrap().scroll_to_me();
            h.run();
            h.get_all_by_label(name).last().unwrap().click();
            h.run();
        }
        let expected = [
            Request::SetGroup("Projeto".into(), Some("Música".into())),
            Request::SetGroup("Leitura".into(), None),
            Request::RemoveGroup("Música".into()),
        ];
        assert_eq!(*sent.borrow(), expected);
        // Em outro grupo, a matéria já escolhida some das opções.
        let count = |h: &Harness<Window>, name| h.query_all_by_label(name).count();
        let (leitura, projeto) = (count(&h, "Leitura"), count(&h, "Projeto"));
        let mut changed = snapshot();
        changed.config.add_group("Música");
        changed.config.set_group("Leitura", Some("Música"));
        changed.config.add_group("Exatas");
        tx.send(changed.clone()).unwrap();
        h.run();
        assert_eq!(count(&h, "Leitura"), leitura);
        assert_eq!(count(&h, "Projeto"), projeto + 1);
        for subject in changed.config.materias.clone() {
            changed.config.set_group(&subject, Some("Música"));
        }
        tx.send(changed).unwrap();
        h.run();
        h.get_by_label_contains("já estão em outros grupos");
        h.state_mut().tab = Tab::Stats;
        h.run();
        h.state_mut().reports = true;
        h.run();
        h.get_by_label("Tempo por grupo");
        h.get_by_label("50min (6h40 no total)");
    }

    #[test]
    fn filtro_mostra_so_as_materias_do_grupo() {
        let (mut h, sent, tx) = window(Tab::Settings);
        assert!(h.query_by_value("Todos").is_none());
        let mut changed = snapshot();
        changed.config.add_group("Música");
        changed.config.set_group("Leitura", Some("Música"));
        tx.send(changed.clone()).unwrap();
        h.state_mut().tab = Tab::Timer;
        h.run();
        h.get_by_value("Todos").click();
        h.run();
        h.get_by_label("Música").click();
        h.run();
        assert_eq!(*sent.borrow(), [Request::FilterGroup("Música".into())]);
        sent.borrow_mut().clear();
        changed.config.set_filter("Música");
        tx.send(changed).unwrap();
        h.run();
        h.get_by_value("Escolha a matéria").click();
        h.run();
        assert!(h.query_by_label("Projeto").is_none());
        h.get_by_label("Leitura").click();
        h.run();
        assert_eq!(*sent.borrow(), [Request::SelectSubject("Leitura".into())]);
        sent.borrow_mut().clear();
        h.state_mut().tab = Tab::Settings;
        h.state_mut().section = Section::Subjects;
        h.state_mut().new_subject = " Canto ".into();
        h.run();
        h.get_by_label("Abrir Leitura");
        assert!(h.query_by_label("Abrir Estudo").is_none());
        h.get_all_by_label("Adicionar").next().unwrap().click();
        h.run();
        let expected = [Request::AddSubject(" Canto ".into())];
        assert_eq!(*sent.borrow(), expected);
    }

    #[test]
    fn trocar_de_grupo_volta_a_ultima_materia() {
        let (mut h, sent, tx) = window(Tab::Timer);
        let mut changed = snapshot();
        changed.config.add_group("Letras");
        changed.config.set_group("Leitura", Some("Letras"));
        changed.config.add_group("Exatas");
        for i in 0..12 {
            let name = format!("Tema {i}");
            changed.config.materias.push(name.clone());
            changed.config.set_group(&name, Some("Exatas"));
        }
        changed.config.select("Leitura".into());
        changed.config.select("Estudo".into());
        tx.send(changed.clone()).unwrap();
        h.run();
        h.get_by_value("Todos").click();
        h.run();
        h.get_by_label("Letras").click();
        h.run();
        let filter = Request::FilterGroup("Letras".into());
        let select = Request::SelectSubject("Leitura".into());
        assert_eq!(*sent.borrow(), [filter, select]);
        changed.config.set_filter("Letras");
        changed.config.select("Leitura".into());
        tx.send(changed.clone()).unwrap();
        h.run();
        h.get_by_value("Leitura").click();
        h.run();
        h.key_press(Key::Escape);
        h.run();
        // Sem uma última, o campo fica vazio e diz para onde vai o tempo.
        changed.config.set_filter("Exatas");
        tx.send(changed).unwrap();
        h.run();
        h.get_by_label("Por enquanto, o foco conta para Leitura");
        let picker = h.get_by_value("Escolha a matéria");
        let below = picker.rect().center_bottom() + vec2(0.0, 250.0);
        picker.click();
        h.run();
        // A lista não herda a altura da do grupo anterior.
        let layer = h.ctx.layer_id_at(below).unwrap();
        assert_eq!(layer.order, egui::Order::Foreground);
    }

    #[test]
    fn ritmo_personalizado_volta_com_um_clique() {
        let (mut h, sent, tx) = window(Tab::Settings);
        let mut changed = snapshot();
        changed.config.ritmo_personalizado = [40, 8, 20];
        tx.send(changed.clone()).unwrap();
        h.run();
        h.get_by_label("Personalizado 40/8").click();
        h.run();
        changed.config.set_pace([40, 8, 20]);
        let expected = Request::SetConfig(Box::new(changed.config));
        assert_eq!(*sent.borrow(), [expected]);
        h.get_by_label("Clássico 25/5").click();
        h.run();
        // O ritmo do usuário continua guardado.
        assert_eq!(h.state().draft.custom_pace(), [40, 8, 20]);
        assert_eq!(h.state().draft.pace(), [25, 5, 15]);
    }

    #[test]
    fn checklist_no_timer_e_nos_ajustes() {
        let (mut h, sent, tx) = window(Tab::Timer);
        let subject = snapshot().config.materia_atual;
        h.get_by_label("Checklist").click();
        h.run();
        h.state_mut().new_item = "Capítulo 1".into();
        h.run();
        h.get_by_label("Adicionar").click();
        h.run();
        let expected = Request::AddItem(subject.clone(), "Capítulo 1".into());
        assert_eq!(*sent.borrow(), [expected]);
        sent.borrow_mut().clear();
        let mut changed = snapshot();
        let items = ["Capítulo 1 (3h)", "Capítulo 2 (4h)"].map(Item::new);
        changed.config.add_items(&subject, items.into());
        tx.send(changed.clone()).unwrap();
        h.run();
        // Marcar não fecha a lista.
        h.get_by_label("Capítulo 1").click();
        h.run();
        let check = Request::CheckItem(subject.clone(), "Capítulo 1".into(), true);
        assert_eq!(*sent.borrow(), [check]);
        sent.borrow_mut().clear();
        changed.config.check_item(&subject, "Capítulo 1", true);
        tx.send(changed.clone()).unwrap();
        h.run();
        h.get_by_label("Capítulo 2");
        h.get_by_label("Soma: 7h, a meta total da matéria");
        h.get_by_label("Checklist 1/2");
        // Só um item por fazer pode receber o foco.
        assert!(h.query_by_label("Foco em Capítulo 1").is_none());
        h.get_by_label("Foco em Capítulo 2").click();
        h.run();
        let focus = Request::FocusItem(subject.clone(), "Capítulo 2".into());
        assert_eq!(*sent.borrow(), [focus]);
        sent.borrow_mut().clear();
        changed.config.set_focus_item(&subject, "Capítulo 2");
        changed.items = vec![ItemTime {
            subject: subject.clone(),
            item: "Capítulo 2".into(),
            seconds: 5400,
        }];
        tx.send(changed).unwrap();
        h.run();
        h.get_by_label("Foco em: Capítulo 2");
        h.get_by_label("1h30 de 4h");
        h.state_mut().open_settings_of(subject.clone());
        h.run();
        h.get_by_label("Checklist 1/2").click();
        h.run();
        h.get_all_by_label("×").next().unwrap().click();
        h.run();
        let remove = Request::RemoveItem(subject, "Capítulo 1".into());
        assert_eq!(*sent.borrow(), [remove]);
    }

    #[test]
    fn timer_cabe_na_menor_janela() {
        let (mut h, _sent, tx) = window(Tab::Timer);
        let mut state = snapshot();
        let today = Local::now().date_naive();
        let text = "Frações, decimais e porcentagem: as quatro operações e regra de três";
        state.config.agenda_mensal = true;
        state.config.set_note("Estudo", &text.repeat(3));
        state.config.add_group("Base");
        state.config.set_group("Estudo", Some("Base"));
        state.config.add_items("Estudo", vec![Item::new(text)]);
        state.config.set_focus_item("Estudo", text);
        state.fresh = false;
        let tomorrow = today.succ_opt().unwrap();
        for (follow, day) in [(false, today), (true, today), (true, tomorrow)] {
            state.config.seguir_agenda = follow;
            // Em um dia vazio, a agenda ocupa uma linha a mais.
            state.config.cronograma_mensal = vec![Slot::on(day, 600, 60, "Estudo", text)];
            for phase in [Phase::Focus, Phase::ShortBreak, Phase::LongBreak] {
                for running in [false, true] {
                    (state.phase, state.running) = (phase, running);
                    tx.send(state.clone()).unwrap();
                    // Mais baixa que o permitido, só não pode cair.
                    h.set_size(vec2(MIN_SIZE[0], MIN_SIZE[1] - 120.0));
                    h.run_steps(3);
                    // A letra do sistema é mais alta que a dos testes.
                    h.set_size(vec2(MIN_SIZE[0], MIN_SIZE[1] - 40.0));
                    h.run_steps(3);
                    let skip = h.get_by_label("Pular").rect();
                    let today = h.get_by_label("Hoje").rect();
                    assert!(skip.bottom() < today.top(), "{skip} {today}");
                    let middle = MIN_SIZE[0] / 2.0;
                    assert!((skip.center().x - middle).abs() < 2.0, "{skip}");
                }
            }
        }
    }

    #[test]
    fn descricao_cortada_tem_uma_dica_so() {
        let (mut h, _sent, tx) = window(Tab::Timer);
        let mut state = snapshot();
        let note = "Etapa 3 do plano de estudos. ".repeat(12);
        state.config.set_note("Estudo", &note);
        tx.send(state).unwrap();
        h.run();
        let count = |h: &Harness<Window>| h.query_all_by_label_contains("Etapa 3").count();
        assert_eq!(count(&h), 1);
        h.get_by_label_contains("Etapa 3").hover();
        for _ in 0..60 {
            h.step();
        }
        assert_eq!(count(&h), 2, "o texto e uma dica");
    }

    #[test]
    fn cada_aba_tem_a_sua_rolagem() {
        let (mut h, _sent, _tx) = window(Tab::Settings);
        h.state_mut().section = Section::Subjects;
        h.set_size(vec2(440.0, 300.0));
        h.run();
        h.get_by_label("Grupos").scroll_to_me();
        h.run();
        h.state_mut().tab = Tab::Agenda;
        h.run();
        assert!(h.get_by_label("Semanal").rect().top() > 0.0);
        assert!(h.get_by_label("Cronograma da semana").rect().top() > 0.0);
    }

    #[test]
    fn limpa_a_agenda_em_dois_cliques_e_restaura() {
        let (mut h, sent, tx) = window(Tab::Settings);
        h.state_mut().section = Section::Data;
        h.run();
        let mut state = snapshot();
        state.config.cronograma = vec![Slot::new(0, 480, 60, "Projeto")];
        tx.send(state.clone()).unwrap();
        h.run();
        h.get_by_label("1 sessão");
        h.get_by_label("Limpar semanal").scroll_to_me();
        h.run();
        h.get_by_label("Limpar semanal").click();
        h.run();
        assert!(sent.borrow().is_empty());
        h.get_by_label("Limpar mesmo?").click();
        h.run();
        assert_eq!(*sent.borrow(), [Request::ClearAgenda(false)]);
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let when = day.and_hms_opt(11, 5, 0).unwrap();
        state.cleared = crate::cleared::with_copy(&[], &state.config, false, when).unwrap();
        state.config.cronograma.clear();
        tx.send(state).unwrap();
        h.run();
        h.get_by_label("Limpa em 30/12 às 11:05: 1 sessão");
        h.get_by_label("Restaurar").scroll_to_me();
        h.run();
        h.get_by_label("Restaurar").click();
        h.run();
        assert_eq!(sent.borrow()[1], Request::RestoreAgenda(when));
    }

    #[test]
    fn agenda_mostra_so_as_materias_do_dia() {
        let (mut h, _sent, tx) = window(Tab::Agenda);
        let mut state = snapshot();
        state.config.cronograma = vec![
            Slot::new(0, 480, 60, "Projeto"),
            Slot::new(1, 480, 90, "Leitura"),
        ];
        tx.send(state).unwrap();
        h.state_mut().slot.day = 0;
        h.run();
        h.get_by_label("Segunda-feira");
        h.get_by_label("2h30 na semana inteira");
        // Uma vez na sessão do dia e outra nas horas da semana.
        assert_eq!(h.query_all_by_label("Projeto").count(), 2);
        assert!(h.query_by_label("Leitura").is_none());
        h.get_by_label("qua").click();
        h.run();
        assert!(h.query_by_label("Projeto").is_none());
        assert!(h.query_by_label("2h30 na semana inteira").is_none());
    }

    #[test]
    fn descricao_e_editada_nos_ajustes_e_aparece_no_timer() {
        let (mut h, sent, tx) = window(Tab::Settings);
        h.state_mut().section = Section::Subjects;
        h.run();
        h.get_by_label("Abrir Estudo").click();
        h.run();
        h.get_by_label("Adicionar descrição").click();
        h.run();
        h.state_mut().note.as_mut().unwrap().1 = "Capítulo 2".into();
        h.run();
        h.get_by_label("Salvar").click();
        h.run();
        let subject = snapshot().config.materias[0].clone();
        let expected = Request::SetNote(subject.clone(), "Capítulo 2".into());
        assert_eq!(*sent.borrow(), [expected]);
        assert!(h.state().note.is_none());
        let mut changed = snapshot();
        changed.config.set_note(&subject, "Capítulo 2");
        tx.send(changed).unwrap();
        h.state_mut().tab = Tab::Timer;
        h.run();
        h.get_by_label("Capítulo 2").click();
        h.run();
        assert_eq!(h.state().tab, Tab::Settings);
        h.get_by_label("Cancelar").click();
        h.run();
        assert!(h.state().note.is_none());
        assert_eq!(sent.borrow().len(), 1);
    }

    #[test]
    fn sobre_abre_o_registro_de_erros() {
        let (mut h, sent, _tx) = window(Tab::About);
        h.run();
        h.get_by_label("Registro de erros").click();
        h.run();
        assert_eq!(*sent.borrow(), [Request::OpenLog]);
    }

    #[test]
    fn pix_so_aparece_ao_clicar_em_doar() {
        let (mut h, sent, _tx) = window(Tab::About);
        h.run();
        let hidden = |h: &Harness<Window>| {
            h.query_by_label("QR Code do Pix").is_none()
                && h.query_by_label("Copiar código Pix").is_none()
        };
        assert!(hidden(&h));
        h.get_by_label("Oi! Bora estudar?");
        h.get_by_label("Mascote").click();
        h.run();
        h.get_by_label("Um pomodoro de cada vez!");
        h.get_by_label("Doar").click();
        h.run_steps(30);
        h.get_by_label("QR Code do Pix");
        h.get_by_label("Oba, um cafezinho!");
        h.get_by_label("Copiar código Pix").click();
        h.step();
        let commands = h.output().platform_output.commands.clone();
        let copied = |c: &egui::OutputCommand| matches!(c, egui::OutputCommand::CopyText(t) if t.contains("br.gov.bcb.pix"));
        assert!(commands.iter().any(copied));
        h.run();
        h.get_by_label("Código copiado");
        h.get_by_label("Oba! Agora é só colar no app do seu banco.");
        h.get_by_label("Fechar").click();
        h.run_steps(30);
        assert!(hidden(&h));
        // Ao voltar de outra aba, começa fechado de novo.
        h.get_by_label("Doar").click();
        h.run_steps(30);
        h.get_by_label("Timer").click();
        h.run();
        h.get_by_label("Sobre e apoiar").click();
        h.run_steps(30);
        assert!(hidden(&h));
        h.get_by_label("GitHub").click();
        h.step();
        let commands = h.output().platform_output.commands.clone();
        let opened = |c: &egui::OutputCommand| matches!(c, egui::OutputCommand::OpenUrl(o) if o.url.ends_with("LuckVidal07/Pomodoro"));
        assert!(commands.iter().any(opened));
        assert!(sent.borrow().is_empty());
    }

    #[test]
    fn sobre_cabe_sem_rolar() {
        for (language, donate) in [(Language::Pt, "Doar"), (Language::En, "Donate")] {
            let (mut h, _sent, tx) = window(Tab::About);
            h.set_size(vec2(480.0, 660.0));
            let mut state = snapshot();
            state.config.idioma = language;
            tx.send(state).unwrap();
            h.run();
            assert!(h.get_by_label("GitHub").rect().bottom() <= 640.0);
            h.get_by_label(donate).click();
            h.run_steps(30);
            let link = h.get_by_label("GitHub").rect();
            assert!(link.bottom() <= 640.0, "{link}");
        }
    }

    #[test]
    fn abas_cabem_na_menor_janela() {
        for language in Language::ALL {
            let (mut h, _sent, tx) = window(Tab::Timer);
            h.set_size(vec2(440.0, 600.0));
            let mut state = snapshot();
            state.config.idioma = language;
            tx.send(state).unwrap();
            h.run();
            // O coração fica alinhado com as abas.
            let [timer, heart] = [Tab::Timer, Tab::About].map(|t| h.get_by_label(t.label()).rect());
            assert!((timer.center().y - heart.center().y).abs() <= 1.0);
            assert!((heart.right() - 420.0).abs() <= 1.0, "{heart}");
            let mut end = 20.0;
            for tab in Tab::ALL {
                let rect = h.get_by_label(tab.label()).rect();
                assert!(
                    rect.left() >= end && rect.right() <= 420.0,
                    "{tab:?}: {rect}"
                );
                end = rect.right();
            }
        }
    }

    #[test]
    fn timer_cabe_na_menor_janela_com_conteudo_longo() {
        for follow in [false, true] {
            let (mut h, _sent, tx) = window(Tab::Timer);
            h.set_size(vec2(440.0, 600.0));
            let mut state = snapshot();
            let text = "Álgebra: frações, potências e expoente negativo. ".repeat(4);
            state.config.add_group("Exatas");
            state.config.set_note("Estudo", &text);
            state.config.seguir_agenda = follow;
            let slot = Slot::on(Local::now().date_naive(), 0, 1440, "Estudo", text.trim());
            state.config.agenda_mensal = true;
            state.config.cronograma_mensal = vec![slot];
            tx.send(state).unwrap();
            h.run();
            let end = h.get_by_label("+5 min").rect().bottom();
            let today = h.get_by_label("Hoje").rect().top();
            assert!(end <= today, "{follow}: {end} {today}");
        }
    }

    #[test]
    fn gerenciar_materias_abre_a_secao_certa() {
        let (mut h, _sent, _tx) = window(Tab::Subjects);
        h.run();
        h.get_by_label("Suas matérias");
        let (mut h, _sent, _tx) = window(Tab::Timer);
        h.state_mut().show(Tab::Subjects);
        h.run();
        h.get_by_label("Suas matérias");
    }

    #[test]
    fn relatorios_mudam_de_periodo() {
        let (mut h, sent, _tx) = window(Tab::Stats);
        h.get_by_label("Relatórios").click();
        h.run();
        h.get_by_label("30min de 2h planejadas");
        h.get_by_label("1h10 a mais que na semana anterior, até o mesmo ponto");
        for label in ["‹", "Mês"] {
            h.get_by_label(label).click();
            h.run();
        }
        let expected = [
            Request::ShowReport(Period::Week, 1),
            Request::ShowReport(Period::Month, 0),
        ];
        assert_eq!(*sent.borrow(), expected);
    }

    #[test]
    fn dicas_usam_os_dados_do_usuario() {
        let (mut h, _sent, _tx) = window(Tab::Tips);
        h.run();
        h.get_by_label("Estudo é a meta mais distante: faltam 3h20 nesta semana.");
        h.get_by_label("Sem estudo nos últimos 7 dias: Estudo.");
        h.get_by_label("Outra dica").click();
        h.run();
        assert_eq!(h.state().tip_offset, 1);
    }

    #[test]
    fn abas_trocam_o_conteudo() {
        let (mut h, _sent, _tx) = window(Tab::Timer);
        h.get_by_label("Progresso").click();
        h.run();
        h.get_by_label("Esta semana");
        h.get_by_label("Próxima marca: 3 dias");
        h.get_by_label("Ajustes").click();
        h.run();
        h.get_by_label("Meta diária (0 desativa)");
        h.get_by_label("Sobre e apoiar").click();
        h.run();
        h.get_by_label_contains("Criado por Lucas Renan Cardoso Vidal");
    }

    #[test]
    fn relogio_arredonda_para_cima() {
        assert_eq!(clock(Duration::from_millis(1)), "00:01");
        assert_eq!(clock(Duration::from_secs(5400)), "90:00");
    }
}
