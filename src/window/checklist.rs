//! Os itens a estudar de cada matéria, para marcar o que já foi feito.

use eframe::egui::containers::menu::{MenuButton, MenuConfig};
use eframe::egui::{
    Align, Button, Checkbox, Layout, PopupCloseBehavior, RichText, ScrollArea, TextWrapMode, Ui,
    vec2,
};

use super::{add_field, hand, pal};
use crate::config::{Config, MAX_ITEMS};
use crate::ipc::Request;

/// "Checklist 2/7", ou só o nome se ainda não há itens.
pub fn title(config: &Config, subject: &str) -> String {
    let items = config.checklist_of(subject);
    if items.is_empty() {
        return "Checklist".into();
    }
    let done = items.iter().filter(|i| i.feito).count();
    format!("Checklist {done}/{}", items.len())
}

/// Botão que abre os itens por cima da janela, sem sair do Timer.
pub fn button(ui: &mut Ui, config: &Config, subject: &str, new: &mut String) -> Option<Request> {
    let text = RichText::new(title(config, subject))
        .size(14.0)
        .color(pal().text);
    let button = Button::new(text).frame(false).min_size(vec2(0.0, 20.0));
    let menu = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    let (response, inner) = MenuButton::from_button(button).config(menu).ui(ui, |ui| {
        ui.set_width(330.0);
        editor(ui, config, subject, new)
    });
    hand(response);
    inner.and_then(|i| i.inner)
}

/// Lista com caixas de marcar e um campo para novos itens.
pub fn editor(ui: &mut Ui, config: &Config, subject: &str, new: &mut String) -> Option<Request> {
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
    if items.len() < MAX_ITEMS {
        let hint = t!("Novo item, como Capítulo 3", "New item, like Chapter 3");
        if let Some(text) = add_field(ui, new, hint) {
            request = Some(Request::AddItem(subject.into(), text));
        }
    }
    request
}
