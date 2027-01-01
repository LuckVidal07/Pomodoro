//! Os itens a estudar de cada matéria, para marcar o que já foi feito.

use eframe::egui::containers::menu::{MenuButton, MenuConfig};
use eframe::egui::{
    Align, Button, Checkbox, Layout, PopupCloseBehavior, Response, RichText, ScrollArea, Sense,
    Shape, Stroke, TextWrapMode, Ui, WidgetInfo, WidgetType, vec2,
};

use super::{BUTTON_RADIUS, add_field, hand, hours_field, pal};
use crate::config::{Config, Item, MAX_ITEM_HOURS, MAX_ITEMS};
use crate::history::{ItemTime, format_duration};
use crate::ipc::{Request, item_seconds};

/// Botão que abre os itens por cima da janela, sem sair do Timer.
pub fn button(
    ui: &mut Ui,
    config: &Config,
    times: &[ItemTime],
    subject: &str,
    new: &mut String,
) -> Option<Request> {
    let text = RichText::new(config.checklist_title(subject)).size(14.0);
    let button = Button::new(text)
        .corner_radius(BUTTON_RADIUS)
        .min_size(vec2(0.0, 28.0));
    let menu = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    let (response, inner) = MenuButton::from_button(button).config(menu).ui(ui, |ui| {
        ui.set_width(390.0);
        if config.checklist_of(subject).iter().any(|i| !i.feito) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (rect, _) = ui.allocate_exact_size(vec2(14.0, 20.0), Sense::hover());
                ui.painter().add(play(rect.center(), pal().muted));
                let text = t!(
                    "Conta o foco também em um item (opcional)",
                    "Also counts focus toward an item (optional)"
                );
                ui.label(RichText::new(text).size(13.0).color(pal().muted));
            });
        }
        editor(ui, config, times, subject, new, true)
    });
    hand(response);
    inner.and_then(|i| i.inner)
}

/// Lista com caixas de marcar e um campo para novos itens.
///
/// Com `pick`, dá para escolher o item que recebe o tempo do foco.
pub fn editor(
    ui: &mut Ui,
    config: &Config,
    times: &[ItemTime],
    subject: &str,
    new: &mut String,
    pick: bool,
) -> Option<Request> {
    let items = config.checklist_of(subject);
    let mut request = None;
    ScrollArea::vertical()
        .id_salt(("checklist", subject))
        .max_height(230.0)
        // Sem isto, a lista não cresce quando chegam itens.
        .min_scrolled_height(230.0)
        .show(ui, |ui| {
            for item in items {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Espaço da barra de rolagem.
                        ui.add_space(8.0);
                        let text = RichText::new("×").size(16.0).color(pal().muted);
                        let remove = Button::new(text).frame(false).min_size(vec2(22.0, 24.0));
                        let remove = hand(ui.add(remove));
                        if remove
                            .on_hover_text(t!("Remover item", "Remove item"))
                            .clicked()
                        {
                            request = Some(Request::RemoveItem(subject.into(), item.texto.clone()));
                        }
                        if let Some(hours) = item_hours(ui, subject, item) {
                            let text = item.texto.clone();
                            request = Some(Request::SetItemHours(subject.into(), text, hours));
                        }
                        let studied = item_seconds(times, subject, &item.texto);
                        if studied > 0 {
                            let time = format_duration(studied);
                            let text = match item.horas {
                                0 => time,
                                _ => tf!("{time} de", "{time} of"),
                            };
                            ui.label(RichText::new(text).size(13.0).color(pal().muted));
                        }
                        if pick && !item.feito {
                            let chosen = config.focus_item_of(subject) == item.texto;
                            if focus_button(ui, &item.texto, chosen).clicked() {
                                let text = if chosen { "" } else { &item.texto };
                                request = Some(Request::FocusItem(subject.into(), text.into()));
                            }
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                            let mut text = RichText::new(&item.texto).size(14.0);
                            if item.feito {
                                text = text.strikethrough().color(pal().muted);
                            }
                            let mut done = item.feito;
                            let check = hand(ui.add(Checkbox::new(&mut done, text)));
                            if check.on_hover_text(&item.texto).changed() {
                                let text = item.texto.clone();
                                request = Some(Request::CheckItem(subject.into(), text, done));
                            }
                        });
                    });
                });
            }
        });
    let hours = config.checklist_hours(subject);
    if hours > 0 {
        let text = tf!(
            "Soma: {hours}h, a meta total da matéria",
            "Sum: {hours}h, the subject's total goal"
        );
        ui.label(RichText::new(text).size(13.0).color(pal().muted));
    }
    if items.len() < MAX_ITEMS {
        let hint = t!("Novo item, como Capítulo 3", "New item, like Chapter 3");
        if let Some(text) = add_field(ui, new, hint) {
            request = Some(Request::AddItem(subject.into(), text));
        }
    }
    request
}

/// Triângulo de "começar", desenhado para não depender da fonte.
fn play(center: eframe::egui::Pos2, color: eframe::egui::Color32) -> Shape {
    let points = [(-3.5, -5.0), (5.0, 0.0), (-3.5, 5.0)];
    let points = points.map(|(x, y)| center + vec2(x, y));
    Shape::convex_polygon(points.into(), color, Stroke::NONE)
}

fn focus_button(ui: &mut Ui, item: &str, chosen: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
    let hint = if chosen {
        t!(
            "O foco conta neste item. Clique para contar só na matéria.",
            "Focus counts toward this item. Click to count toward the subject only."
        )
    } else {
        t!("Contar o foco neste item", "Count focus toward this item")
    };
    let label = tf!("Foco em {item}", "Focus on {item}");
    response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, chosen, &label));
    let p = pal();
    let (fill, color) = match (chosen, response.hovered()) {
        (true, _) => (p.accent, p.on_accent),
        (_, true) => (p.hover, p.text),
        _ => (p.raised, p.muted),
    };
    ui.painter().circle_filled(rect.center(), 11.0, fill);
    ui.painter().add(play(rect.center(), color));
    hand(response).on_hover_text(hint)
}

/// Horas previstas de um item. Devolve o novo valor, se mudou.
fn item_hours(ui: &mut Ui, subject: &str, item: &Item) -> Option<u32> {
    let id = ui.id().with(("horas", subject, &item.texto));
    let size = vec2(56.0, 26.0);
    let empty = t!("horas", "hours");
    let (response, hours) = hours_field(ui, id, item.horas, MAX_ITEM_HOURS, size, empty);
    response.on_hover_text(t!(
        "Horas previstas (opcional). Entram na soma da matéria.",
        "Planned hours (optional). They count toward the subject's total."
    ));
    (hours != item.horas).then_some(hours)
}
