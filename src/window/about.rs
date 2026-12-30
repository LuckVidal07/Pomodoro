//! Tela Sobre, aberta pelo coração: a versão, o autor e a doação voluntária por Pix.

use eframe::egui::{
    self, Button, Color32, FontId, Id, Link, Mesh, OpenUrl, Rect, RichText, ScrollArea, Sense,
    Shape, Ui, WidgetInfo, WidgetType, vec2,
};

use super::{BUTTON_RADIUS, Window, bold, card, hand, heading, moving_mascot, pal};
use crate::ipc::Request;
use crate::mascot::Mood;
use crate::system::{APP_NAME, AUTHOR, VERSION};

/// "Pix copia e cola" com valor livre, identificado como doação ao Pomodoro.
/// Os quatro últimos caracteres são a soma de verificação do resto.
const PIX: &str = "00020126770014br.gov.bcb.pix0136e01cf83c-64a0-4174-8ba9-3e887fdcdf1b\
    0215Doacao Pomodoro5204000053039865802BR5925LUCAS RENAN CARDOSO VIDAL6006BRASIL\
    62120508POMODORO63046F44";
/// O QR Code de `PIX`: uma linha por fileira, `#` nos módulos escuros.
const QR: &str = include_str!("pix.txt");
/// Margem clara em volta, em módulos, que os leitores exigem.
const QUIET: usize = 4;
const MODULE: f32 = 3.0;
const PAGE: &str = "https://github.com/LuckVidal07/Pomodoro";

impl Window {
    pub(super) fn about_tab(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().id_salt("about_tab").show(ui, |ui| {
            ui.vertical_centered(identity);
            ui.add_space(20.0);
            card(ui, donation);
            ui.add_space(14.0);
            if links(ui) {
                (self.send)(Request::OpenLog);
            }
        });
    }
}

fn identity(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(118.0, 130.0), Sense::hover());
    moving_mascot(ui, rect, Mood::Waiting);
    ui.add_space(8.0);
    ui.label(RichText::new(APP_NAME).font(bold(26.0)));
    ui.label(t!(
        "Timer de estudos com agenda, metas e ofensiva",
        "Study timer with a schedule, goals and streaks"
    ));
    let author = tf!(
        "Versão {VERSION} · Criado por {AUTHOR}",
        "Version {VERSION} · Created by {AUTHOR}"
    );
    ui.label(RichText::new(author).size(13.0).color(pal().muted));
}

/// O texto e o botão à esquerda, o QR Code à direita.
fn donation(ui: &mut Ui) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let width = ui.available_width() - qr_side() - 14.0;
        ui.vertical(|ui| {
            ui.set_width(width);
            heading(ui, t!("Apoiar o projeto", "Support the project"));
            ui.label(t!(
                "Doe qualquer valor por Pix, pelo app do seu banco.",
                "Donate any amount with Pix, from a Brazilian bank app."
            ));
            let note = t!(
                "A doação é voluntária e não dá direito a produto, serviço, suporte ou função extra.",
                "Donations are voluntary: no product, service, support or extra feature in return."
            );
            ui.label(RichText::new(note).size(13.0).color(pal().muted));
            ui.add_space(4.0);
            let copied_id = Id::new("pix_copiado");
            let label = if ui.data(|d| d.get_temp(copied_id).unwrap_or(false)) {
                t!("Código copiado", "Code copied")
            } else {
                t!("Copiar código Pix", "Copy Pix code")
            };
            if hand(ui.add(Button::new(label).corner_radius(BUTTON_RADIUS))).clicked() {
                ui.ctx().copy_text(PIX.to_owned());
                ui.data_mut(|d| d.insert_temp(copied_id, true));
            }
        });
        qr_code(ui);
    });
}

/// Devolve se o usuário pediu para abrir o registro de erros.
fn links(ui: &mut Ui) -> bool {
    let names = [
        "GitHub",
        t!("Licença", "License"),
        t!("Registro de erros", "Error log"),
    ];
    let font = FontId::proportional(13.0);
    let gap = 24.0;
    let text: f32 = names
        .iter()
        .map(|n| {
            let galley = |f: &mut egui::epaint::text::FontsView<'_>| {
                f.layout_no_wrap((*n).to_owned(), font.clone(), Color32::WHITE)
            };
            ui.fonts_mut(galley).size().x
        })
        .sum();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let start = (ui.available_width() - text - 2.0 * gap) / 2.0;
        ui.add_space(start.max(0.0));
        let clicked = names.map(|name| {
            let text = RichText::new(name).font(font.clone()).color(pal().muted);
            hand(ui.add(Link::new(text))).clicked()
        });
        if clicked[0] {
            ui.ctx().open_url(OpenUrl::new_tab(PAGE));
        }
        if clicked[1] {
            let license = format!("{PAGE}/blob/main/LICENSE");
            ui.ctx().open_url(OpenUrl::new_tab(license));
        }
        clicked[2]
    })
    .inner
}

fn qr_side() -> f32 {
    (QR.lines().count() + 2 * QUIET) as f32 * MODULE
}

/// Sempre escuro sobre branco, também no tema escuro, para o banco conseguir ler.
fn qr_code(ui: &mut Ui) {
    let (rect, response) = ui.allocate_exact_size(vec2(qr_side(), qr_side()), Sense::hover());
    response.widget_info(|| {
        let name = t!("QR Code do Pix", "Pix QR code");
        WidgetInfo::labeled(WidgetType::Image, true, name)
    });
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, Color32::WHITE);
    let mut mesh = Mesh::default();
    for (y, row) in QR.lines().enumerate() {
        for (x, _) in row.match_indices('#') {
            let corner = vec2((x + QUIET) as f32, (y + QUIET) as f32) * MODULE;
            let min = rect.min + corner;
            let module = Rect::from_min_size(min, vec2(MODULE, MODULE));
            mesh.add_colored_rect(module, Color32::BLACK);
        }
    }
    painter.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CRC-16/CCITT-FALSE, a soma que os bancos conferem.
    fn crc(text: &str) -> u16 {
        text.bytes().fold(0xFFFF, |crc, byte| {
            (0..8).fold(crc ^ (u16::from(byte) << 8), |crc: u16, _| {
                let next = crc << 1;
                if crc & 0x8000 == 0 {
                    next
                } else {
                    next ^ 0x1021
                }
            })
        })
    }

    #[test]
    fn codigo_pix_esta_integro() {
        let (body, sum) = PIX.split_at(PIX.len() - 4);
        assert_eq!(crc("123456789"), 0x29B1);
        assert_eq!(format!("{:04X}", crc(body)), sum);
    }

    #[test]
    fn qr_code_e_quadrado() {
        let side = QR.lines().count();
        assert_eq!((side, side % 4), (49, 1));
        assert!(QR.lines().all(|row| row.len() == side));
    }
}
