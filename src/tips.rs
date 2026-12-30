//! Dicas de estudo: algumas fixas e outras tiradas dos dados do usuário.

use chrono::Local;

use crate::agenda::Slot;
use crate::history::format_duration;
use crate::i18n::Text;
use crate::ipc::Snapshot;
use crate::streak::monday_of;

pub struct Tip {
    pub title: Text,
    pub text: Text,
}

const fn tip(title: Text, text: Text) -> Tip {
    Tip { title, text }
}

pub const SECTIONS: [(Text, &[Tip]); 3] = [
    (
        ("Como aprender mais", "How to learn more"),
        &[
            tip(
                ("Teste a memória", "Test your memory"),
                (
                    "Feche o material e escreva o que lembra. Tentar recordar fixa mais do que reler.",
                    "Close the material and write what you remember. Recalling sticks better than rereading.",
                ),
            ),
            tip(
                ("Espace as revisões", "Space out your reviews"),
                (
                    "Reveja o conteúdo no dia seguinte, depois em alguns dias e de novo em algumas semanas.",
                    "Review the next day, then after a few days, and again after a few weeks.",
                ),
            ),
            tip(
                ("Misture os assuntos", "Mix topics"),
                (
                    "Alterne temas parecidos em vez de esgotar um por vez. Você aprende a diferenciar cada um.",
                    "Alternate similar topics instead of finishing one at a time. You learn to tell them apart.",
                ),
            ),
            tip(
                ("Explique com suas palavras", "Explain it in your own words"),
                (
                    "Tente ensinar o tema a alguém que não o conhece. Onde você travar é o que falta estudar.",
                    "Try teaching the topic to someone new to it. Where you get stuck is what you still need to study.",
                ),
            ),
            tip(
                ("Durma bem", "Sleep well"),
                (
                    "O sono ajuda a consolidar o que você estudou. Virar a noite costuma sair caro na prova.",
                    "Sleep helps consolidate what you studied. All-nighters usually cost you on the exam.",
                ),
            ),
        ],
    ),
    (
        ("Ler, praticar e revisar", "Read, practice and review"),
        &[
            tip(
                ("Pergunte antes de ler", "Ask before you read"),
                (
                    "Olhe títulos e resumo e anote o que quer descobrir. A leitura fica mais atenta.",
                    "Skim the headings and summary and note what you want to find out. You will read more actively.",
                ),
            ),
            tip(
                ("Anote com suas palavras", "Take notes in your own words"),
                (
                    "Resumir obriga a entender. Copiar trechos ou só grifar dá uma falsa sensação de saber.",
                    "Summarizing forces you to understand. Copying or just highlighting gives a false sense of knowing.",
                ),
            ),
            tip(
                (
                    "Tente antes de ver a resposta",
                    "Try before checking the answer",
                ),
                (
                    "Em exercícios, traduções ou questões, arrisque primeiro. Se travar, veja só o próximo passo.",
                    "With exercises, translations or questions, make an attempt first. If stuck, look only at the next step.",
                ),
            ),
            tip(
                ("Aprenda com os erros", "Learn from mistakes"),
                (
                    "Guarde uma lista do que errou e volte a ela dias depois, sem consultar a resposta.",
                    "Keep a list of what you got wrong and return to it days later without looking at the answers.",
                ),
            ),
        ],
    ),
    (
        ("Usando o Pomodoro", "Using Pomodoro"),
        &[
            tip(
                (
                    "Defina o foco antes de iniciar",
                    "Set your focus before you start",
                ),
                (
                    "Escolha uma tarefa pequena e concreta, como \"resumir o capítulo 2\", em vez de \"estudar história\".",
                    "Pick a small, concrete task, like \"summarize chapter 2\", instead of \"study history\".",
                ),
            ),
            tip(
                ("Pausa longe da tela", "Take breaks away from the screen"),
                (
                    "Levante, beba água e olhe para longe. Rede social na pausa dificulta voltar ao foco.",
                    "Stand up, drink water and look into the distance. Social media makes it harder to refocus.",
                ),
            ),
            tip(
                ("Anote as distrações", "Write distractions down"),
                (
                    "Lembrou de algo? Escreva em um papel e volte ao foco. Você resolve na pausa.",
                    "Remembered something? Write it on paper and get back to focus. Deal with it on the break.",
                ),
            ),
            tip(
                (
                    "Deixe o celular em outro cômodo",
                    "Leave your phone in another room",
                ),
                (
                    "Longe da vista, ele interrompe menos do que virado para baixo na mesa.",
                    "Out of sight, it interrupts you less than face down on the desk.",
                ),
            ),
        ],
    ),
];

/// Dica de um dia. Dias seguidos mostram dicas diferentes.
pub fn daily(day: usize) -> &'static Tip {
    let total: usize = SECTIONS.iter().map(|(_, tips)| tips.len()).sum();
    let mut all = SECTIONS.iter().flat_map(|(_, tips)| tips.iter());
    // O passo não divide o total, então todas aparecem antes de repetir.
    all.nth(day * 5 % total).expect("índice menor que o total")
}

/// Sugestões a partir das metas, da agenda e do que foi estudado.
pub fn personal(s: &Snapshot) -> Vec<String> {
    let mut tips = Vec::new();
    // Do mensal, só conta a semana em curso.
    let monday = monday_of(Local::now().date_naive());
    let this_week = |slot: &&Slot| {
        slot.date()
            .is_none_or(|d| (0..7).contains(&(d - monday).num_days()))
    };
    let slots: Vec<&Slot> = s.config.agenda().iter().filter(this_week).collect();
    let planned = |subject: &str| -> u64 {
        let slots = slots.iter().filter(|slot| slot.materia == subject);
        slots.map(|slot| u64::from(slot.minutos) * 60).sum()
    };

    if let Some(g) = s.goals.iter().max_by_key(|g| g.missing())
        && g.missing() > 0
    {
        let name = &g.goal.materia;
        tips.push(tf!(
            "{name} é a meta mais distante: {} {}.",
            "{name} is your furthest goal: {} {}.",
            g.missing_text(),
            g.period()
        ));
    }
    for g in s.goals.iter().filter(|g| g.goal.por_semana) {
        let planned = planned(&g.goal.materia);
        if !slots.is_empty() && planned < g.target() {
            tips.push(tf!(
                "Sua agenda tem {} de {} por semana, menos que a meta de {}h.",
                "Your schedule has {} of {} per week, less than the {}h goal.",
                format_duration(planned),
                g.goal.materia,
                g.goal.horas
            ));
        }
    }
    // Só vale para matérias em uso: as demais podem ser de outro semestre.
    let forgotten: Vec<&str> = s
        .config
        .materias
        .iter()
        .filter(|m| planned(m) > 0 || s.goals.iter().any(|g| g.goal.materia == **m))
        .filter(|m| !s.week_subjects.iter().any(|(name, _)| name == *m))
        .map(String::as_str)
        .collect();
    if !forgotten.is_empty() {
        tips.push(tf!(
            "Sem estudo nos últimos 7 dias: {}.",
            "Not studied in the last 7 days: {}.",
            forgotten.join(", ")
        ));
    }
    if slots.is_empty() {
        tips.push(
            t!(
                "Monte sua semana na aba Agenda para receber um aviso em cada horário.",
                "Plan your week in the Schedule tab to get a reminder at each time slot."
            )
            .into(),
        );
    }
    if s.goals.is_empty() {
        tips.push(
            t!(
                "Defina as horas de cada matéria nos Ajustes para ver quanto falta.",
                "Set hours for each subject in Settings to see how much is left."
            )
            .into(),
        );
    }
    tips
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dica_do_dia_passa_por_todas() {
        let total: usize = SECTIONS.iter().map(|(_, tips)| tips.len()).sum();
        let titles: std::collections::HashSet<_> = (0..total).map(|d| daily(d).title).collect();
        assert_eq!(titles.len(), total);
        daily(usize::MAX / 5);
    }
}
