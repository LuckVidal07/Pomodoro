//! Doação voluntária por Pix, na seção Sobre.

use eframe::egui::{
    Button, Color32, CursorIcon, Id, Label, Mesh, Rect, RichText, Sense, Shape, Ui, WidgetInfo,
    WidgetType, pos2, vec2,
};

use super::{BUTTON_RADIUS, hand, pal};

/// "Pix copia e cola" com valor livre, identificado como doação ao Pomodoro.
/// Os quatro últimos caracteres são a soma de verificação do resto.
const PIX: &str = "00020126770014br.gov.bcb.pix0136e01cf83c-64a0-4174-8ba9-3e887fdcdf1b\
    0215Doacao Pomodoro5204000053039865802BR5925LUCAS RENAN CARDOSO VIDAL6006BRASIL\
    62120508POMODORO63046F44";
/// O QR Code de `PIX`: uma linha por fileira, `#` nos módulos escuros.
const QR: &str = include_str!("pix.txt");
/// Margem clara em volta, em módulos, que os leitores exigem.
const QUIET: usize = 4;
const MODULE: f32 = 4.0;

pub fn donation(ui: &mut Ui) {
    let open_id = Id::new("doacao_aberta");
    let copied_id = Id::new("doacao_copiada");
    let mut open = ui.data(|d| d.get_temp(open_id).unwrap_or(false));
    let label = if open {
        t!("Fechar doação", "Close donation")
    } else {
        t!("Apoiar o projeto", "Support the project")
    };
    if hand(ui.add(Button::new(label).corner_radius(BUTTON_RADIUS))).clicked() {
        open = !open;
        ui.data_mut(|d| {
            d.insert_temp(open_id, open);
            d.insert_temp(copied_id, false);
        });
    }
    if !open {
        return;
    }
    let muted = |text| Label::new(RichText::new(text).color(pal().muted)).wrap();
    ui.add_space(4.0);
    ui.label(t!(
        "Doe qualquer valor por Pix, pelo app do seu banco.",
        "Donate any amount with Pix, from a Brazilian bank app."
    ));
    ui.add(muted(t!(
        "A doação é voluntária e não dá direito a produto, serviço, suporte ou função extra.",
        "Donations are voluntary and do not include any product, service, support or extra feature."
    )));
    ui.add_space(6.0);
    ui.vertical_centered(|ui| {
        qr_code(ui);
        ui.add_space(6.0);
        let copied = ui.data(|d| d.get_temp(copied_id).unwrap_or(false));
        let label = if copied {
            t!("Código copiado", "Code copied")
        } else {
            t!("Copiar código Pix", "Copy Pix code")
        };
        if hand(ui.add(Button::new(label).corner_radius(BUTTON_RADIUS))).clicked() {
            ui.ctx().copy_text(PIX.to_owned());
            ui.data_mut(|d| d.insert_temp(copied_id, true));
        }
    });
    ui.add_space(6.0);
}

/// Sempre escuro sobre branco, também no tema escuro, para o banco conseguir ler.
fn qr_code(ui: &mut Ui) {
    let side = (QR.lines().count() + 2 * QUIET) as f32 * MODULE;
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    response
        .on_hover_cursor(CursorIcon::Default)
        .widget_info(|| {
            let name = t!("QR Code do Pix", "Pix QR code");
            WidgetInfo::labeled(WidgetType::Image, true, name)
        });
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, Color32::WHITE);
    let mut mesh = Mesh::default();
    for (y, row) in QR.lines().enumerate() {
        for (x, _) in row.match_indices('#') {
            let corner = vec2((x + QUIET) as f32, (y + QUIET) as f32) * MODULE;
            let min = pos2(rect.left(), rect.top()) + corner;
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
