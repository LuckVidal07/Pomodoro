//! Tela Sobre, aberta pelo coração: a versão, o autor e a doação voluntária por Pix.

use eframe::egui::{
    self, Align, Button, Color32, FontId, Id, Label, Layout, Link, Mesh, OpenUrl, Painter, Pos2,
    Rect, RichText, ScrollArea, Sense, Shape, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, WidgetType,
    pos2, vec2,
};

use super::{BUTTON_RADIUS, Window, bold, card, hand, moving_mascot, paint_heart, pal};
use crate::ipc::Request;
use crate::mascot::{Mood, paint_coffee};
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
/// Texto sobre o laranja, legível nos temas claro e escuro.
const DARK: Color32 = Color32::from_rgb(56, 26, 8);
const PAGE: &str = "https://github.com/LuckVidal07/Pomodoro";

/// O que o usuário já fez nesta tela. Recomeça sempre que ela é aberta.
#[derive(Clone, Copy, Default)]
struct Visit {
    /// O último quadro em que a tela apareceu.
    frame: u64,
    pokes: usize,
    /// O Pix só aparece depois do clique em "Doar".
    donating: bool,
    copied: bool,
}

impl Window {
    pub(super) fn about_tab(&mut self, ui: &mut Ui) {
        let id = Id::new("visita_ao_sobre");
        let frame = ui.ctx().cumulative_frame_nr();
        let mut visit: Visit = ui
            .data(|d| d.get_temp(id))
            .filter(|v: &Visit| v.frame + 1 >= frame)
            .unwrap_or_default();
        visit.frame = frame;
        ScrollArea::vertical().id_salt("about_tab").show(ui, |ui| {
            card(ui, |ui| identity(ui, &mut visit));
            ui.add_space(8.0);
            card(ui, |ui| {
                if visit.donating {
                    pix(ui, &mut visit);
                } else {
                    invitation(ui, &mut visit);
                }
            });
            ui.add_space(10.0);
            if links(ui) {
                (self.send)(Request::OpenLog);
            }
        });
        ui.data_mut(|d| d.insert_temp(id, visit));
    }
}

/// O humor da mascote e a fala dela, que mudam a cada clique.
fn greeting(visit: Visit) -> (Mood, &'static str) {
    if visit.copied && visit.pokes == 0 {
        let text = t!(
            "Oba! Agora é só colar no app do seu banco.",
            "Yay! Now paste it in your bank app."
        );
        return (Mood::Happy, text);
    }
    if visit.donating && visit.pokes == 0 {
        let text = t!("Oba, um cafezinho!", "Yay, a coffee!");
        return (Mood::Happy, text);
    }
    match visit.pokes % 5 {
        0 => (
            Mood::Waiting,
            t!("Oi! Bora estudar?", "Hi! Ready to study?"),
        ),
        1 => (
            Mood::Happy,
            t!("Um pomodoro de cada vez!", "One pomodoro at a time!"),
        ),
        2 => (
            Mood::Focused,
            t!("Foco total, celular longe!", "Full focus, phone away!"),
        ),
        3 => (
            Mood::Cool,
            t!("Estudar combina com você.", "Studying looks good on you."),
        ),
        _ => (
            Mood::Sleeping,
            t!("Descansar também conta...", "Resting counts too..."),
        ),
    }
}

fn identity(ui: &mut Ui, visit: &mut Visit) {
    let (mood, speech) = greeting(*visit);
    // Encolhe um pouco para dar lugar ao Pix.
    let small = ui
        .ctx()
        .animate_bool_with_time(ui.id().with("menor"), visit.donating, 0.25);
    let height = egui::lerp(140.0..=104.0, small);
    let (scene, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let size = vec2(height * 0.9, height);
    let mascot = Rect::from_min_size(scene.min + vec2(156.0 - size.x, 0.0), size);
    glow(
        &ui.painter().with_clip_rect({
            // Todo o cartão, menos a borda arredondada de baixo.
            let mut area = scene.expand(14.0);
            area.max.y += 70.0;
            area
        }),
        mascot.center(),
        150.0,
        pal().phases[0].gamma_multiply(0.14),
    );
    moving_mascot(ui, mascot, mood);
    let response = ui.interact(mascot, ui.id().with("mascote"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, t!("Mascote", "Mascot")));
    if hand(response).clicked() {
        // Depois de copiar o código, volta às falas normais.
        visit.pokes += 1;
    }
    speech_bubble(ui, scene.min + vec2(176.0, height * 0.42), 200.0, speech);
    ui.add_space(4.0);
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(RichText::new(APP_NAME).font(bold(24.0)));
        ui.label(t!(
            "Timer de estudos com agenda, metas e ofensiva",
            "Study timer with a schedule, goals and streaks"
        ));
        let author = tf!(
            "Versão {VERSION} · Criado por {AUTHOR}",
            "Version {VERSION} · Created by {AUTHOR}"
        );
        ui.label(RichText::new(author).size(13.0).color(pal().muted));
    });
}

/// Luz redonda que some até a borda.
fn glow(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    const SIDES: u32 = 48;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for i in 0..=SIDES {
        let angle = std::f32::consts::TAU * i as f32 / SIDES as f32;
        let edge = center + Vec2::angled(angle) * radius;
        mesh.colored_vertex(edge, Color32::TRANSPARENT);
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Balão com o bico em `tip`, à esquerda, e o texto ao lado.
fn speech_bubble(ui: &mut Ui, tip: Pos2, max_width: f32, text: &str) {
    let label = Label::new(RichText::new(text).color(pal().text)).wrap();
    let padding = vec2(12.0, 9.0);
    // O tamanho do texto decide o do balão, que fica centrado no bico.
    let galley = ui.fonts_mut(|f| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        f.layout(text.to_owned(), font, pal().text, max_width)
    });
    let size = galley.size() + padding * 2.0;
    let bubble = Rect::from_min_size(pos2(tip.x + 9.0, tip.y - size.y / 2.0), size);
    let beak = vec![
        tip,
        pos2(bubble.left() + 1.0, tip.y - 8.0),
        pos2(bubble.left() + 1.0, tip.y + 8.0),
    ];
    let painter = ui.painter();
    painter.add(Shape::convex_polygon(beak, pal().hover, Stroke::NONE));
    painter.rect_filled(bubble, 12.0, pal().hover);
    // À parte, para não empurrar o que vem embaixo da mascote.
    let inside = bubble.shrink2(padding).expand2(vec2(1.0, 0.0));
    ui.new_child(UiBuilder::new().max_rect(inside)).add(label);
}

/// O café e o convite, sem mostrar o Pix.
fn invitation(ui: &mut Ui, visit: &mut Visit) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        coffee(ui, 72.0);
        ui.vertical(|ui| {
            ui.label(
                RichText::new(t!("Que tal um cafezinho?", "How about a coffee?")).font(bold(18.0)),
            );
            let text = t!(
                "O app é gratuito. Se ele ajuda nos seus estudos, você pode apoiar o projeto.",
                "The app is free. If it helps you study, you can support the project."
            );
            ui.add(Label::new(RichText::new(text).color(pal().muted)).wrap());
        });
    });
    ui.add_space(4.0);
    if orange_button(ui, t!("Doar", "Donate")) {
        visit.donating = true;
        visit.pokes = 0;
    }
}

fn orange_button(ui: &mut Ui, label: &str) -> bool {
    let button = Button::new(RichText::new(label).font(bold(15.0)).color(DARK))
        .fill(pal().phases[0])
        .corner_radius(BUTTON_RADIUS)
        .min_size(vec2(ui.available_width(), 34.0));
    ui.vertical_centered(|ui| hand(ui.add(button)).clicked())
        .inner
}

/// O café, o texto e o botão à esquerda; o QR Code à direita.
fn pix(ui: &mut Ui, visit: &mut Visit) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let width = ui.available_width() - qr_side() - 14.0;
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                coffee(ui, 56.0);
                let title = t!("Que tal um cafezinho?", "How about a coffee?");
                ui.add(Label::new(RichText::new(title).font(bold(18.0))).wrap());
            });
            ui.label(t!(
                "Doe qualquer valor por Pix, pelo app do seu banco.",
                "Donate any amount with Pix, from a Brazilian bank app."
            ));
            let note = t!(
                "A doação é voluntária e não dá direito a produto, serviço, suporte ou função extra.",
                "Donations are voluntary: no product, service, support or extra feature in return."
            );
            ui.label(RichText::new(note).size(12.0).color(pal().muted));
            ui.add_space(2.0);
            let label = if visit.copied {
                t!("Código copiado", "Code copied")
            } else {
                t!("Copiar código Pix", "Copy Pix code")
            };
            if orange_button(ui, label) {
                ui.ctx().copy_text(PIX.to_owned());
                visit.copied = true;
                visit.pokes = 0;
            }
        });
        ui.vertical(|ui| {
            ui.set_width(qr_side());
            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                let close = Button::new(RichText::new("×").size(18.0).color(pal().muted));
                let response = hand(ui.add(close.frame(false)));
                response.widget_info(|| {
                    WidgetInfo::labeled(WidgetType::Button, true, t!("Fechar", "Close"))
                });
                if response.clicked() {
                    visit.donating = false;
                }
            });
            qr_code(ui);
        });
    });
}

fn coffee(ui: &mut Ui, side: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let time = ui.input(|i| i.time) as f32;
    let heart = paint_coffee(ui.painter(), rect, pal().muted, time);
    paint_heart(ui.painter(), heart, side * 0.27, Color32::WHITE);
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
