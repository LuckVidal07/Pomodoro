//! Conquistas: nível de maestria em cada matéria e medalhas.
//!
//! Tudo sai do histórico, como a ofensiva: não há nada a guardar à parte, e
//! importar um backup traz as conquistas junto.

use crate::history::format_duration;
use crate::i18n::{Text, pick};
use crate::streak::MILESTONES;

const HOUR: u64 = 3600;

/// Níveis de maestria e as horas de estudo que cada um pede.
pub const LEVELS: [(Text, u64); 6] = [
    (("Iniciante", "Beginner"), 0),
    (("Aprendiz", "Apprentice"), 5),
    (("Praticante", "Practitioner"), 20),
    (("Avançado", "Advanced"), 50),
    (("Especialista", "Expert"), 100),
    (("Mestre", "Master"), 200),
];

/// Medalhas pelo total de horas, somando todas as matérias.
pub const HOUR_MEDALS: [u32; 9] = [1, 10, 25, 50, 100, 200, 300, 500, 1000];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mastery {
    /// Posição em `LEVELS`.
    pub level: usize,
    pub seconds: u64,
}

impl Mastery {
    pub fn new(seconds: u64) -> Self {
        let level = LEVELS.iter().rposition(|(_, h)| seconds >= h * HOUR);
        Self {
            level: level.unwrap_or(0),
            seconds,
        }
    }

    pub fn name(&self) -> &'static str {
        pick(LEVELS[self.level].0)
    }

    fn next(&self) -> Option<(&'static str, u64)> {
        LEVELS
            .get(self.level + 1)
            .map(|(n, h)| (pick(*n), h * HOUR))
    }

    /// Quanto do caminho até o próximo nível já foi feito.
    pub fn progress(&self) -> f32 {
        let start = LEVELS[self.level].1 * HOUR;
        self.next().map_or(1.0, |(_, end)| {
            (self.seconds - start) as f32 / (end - start) as f32
        })
    }

    pub fn next_text(&self) -> String {
        match self.next() {
            Some((name, target)) => {
                // Para cima, para nunca mostrar "faltam 0min".
                let missing = (target - self.seconds).div_ceil(60) * 60;
                tf!(
                    "faltam {} para {name}",
                    "{} to {name}",
                    format_duration(missing)
                )
            }
            None => t!("nível máximo", "highest level").into(),
        }
    }
}

/// Quantas medalhas da lista já foram ganhas.
pub fn earned(medals: &[u32], value: u32) -> usize {
    medals.iter().filter(|m| **m <= value).count()
}

pub fn streak_medals() -> &'static [u32] {
    &MILESTONES
}

pub fn hours(seconds: u64) -> u32 {
    (seconds / HOUR) as u32
}

/// O que um foco acabou de conquistar, para a notificação. Recebe os segundos
/// da matéria e os de todas, antes e depois.
pub fn news(subject: &str, own: (u64, u64), total: (u64, u64)) -> Vec<String> {
    let mut news = Vec::new();
    let level = Mastery::new(own.1);
    if level.level > Mastery::new(own.0).level {
        news.push(tf!(
            "Novo nível em {subject}: {}!",
            "New level in {subject}: {}!",
            level.name()
        ));
    }
    let won = earned(&HOUR_MEDALS, hours(total.1));
    if won > earned(&HOUR_MEDALS, hours(total.0)) {
        news.push(tf!(
            "Nova medalha: {}h de estudo!",
            "New medal: {}h of study!",
            HOUR_MEDALS[won - 1]
        ));
    }
    news
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn niveis_pelas_horas() {
        assert_eq!(Mastery::new(0).name(), "Iniciante");
        assert_eq!(Mastery::new(5 * HOUR - 1).name(), "Iniciante");
        assert_eq!(
            Mastery::new(5 * HOUR - 1).next_text(),
            "faltam 1min para Aprendiz"
        );
        let m = Mastery::new(5 * HOUR);
        assert_eq!((m.name(), m.progress()), ("Aprendiz", 0.0));
        assert_eq!(Mastery::new(35 * HOUR).progress(), 0.5);
        let top = Mastery::new(900 * HOUR);
        assert_eq!((top.name(), top.progress()), ("Mestre", 1.0));
        assert_eq!(top.next_text(), "nível máximo");
    }

    #[test]
    fn avisa_so_o_que_e_novo() {
        let both = news("Física", (4 * HOUR, 5 * HOUR), (9 * HOUR, 10 * HOUR));
        assert_eq!(
            both,
            [
                "Novo nível em Física: Aprendiz!",
                "Nova medalha: 10h de estudo!"
            ]
        );
        assert!(news("Física", (5 * HOUR, 6 * HOUR), (10 * HOUR, 11 * HOUR)).is_empty());
    }
}
