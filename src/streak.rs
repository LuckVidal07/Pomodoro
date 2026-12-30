//! Ofensiva: dias seguidos com estudo, no estilo do Duolingo.
//!
//! Tudo é calculado a partir das datas do histórico, inclusive os bloqueios.
//! Assim não há contagem guardada que possa divergir, e importar um backup
//! refaz a ofensiva sozinho.

use std::collections::BTreeSet;

use chrono::{Datelike, Days, NaiveDate};
use serde::{Deserialize, Serialize};

/// A cada tantos dias de ofensiva, ganha-se um bloqueio.
pub const FREEZE_EVERY: u32 = 7;
pub const MAX_FREEZES: u32 = 2;
pub const MILESTONES: [u32; 9] = [3, 7, 14, 30, 50, 100, 150, 200, 365];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DayStatus {
    Done,
    /// Dia perdido, mas salvo por um bloqueio.
    Frozen,
    Missed,
    /// Hoje, ainda sem estudo.
    Pending,
    Future,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Streak {
    pub days: u32,
    pub best: u32,
    pub freezes: u32,
    pub done_today: bool,
    /// Um bloqueio salvou o dia de ontem, e hoje ainda não houve estudo.
    pub frozen: bool,
    /// Semana atual, de segunda a domingo.
    pub week: [DayStatus; 7],
}

/// Segunda-feira da semana de um dia.
pub fn monday_of(day: NaiveDate) -> NaiveDate {
    day - Days::new(day.weekday().num_days_from_monday().into())
}

impl Streak {
    pub fn new(studied: &BTreeSet<NaiveDate>, today: NaiveDate) -> Self {
        let monday = monday_of(today);
        let mut week = [DayStatus::Missed; 7];
        let (mut days, mut best, mut freezes) = (0, 0, 0);
        let mut previous = DayStatus::Missed;
        let mut frozen = false;
        let start = studied.first().copied().unwrap_or(today).min(monday);
        let sunday = monday + Days::new(6);
        for day in start.iter_days().take_while(|d| *d <= sunday) {
            let status = if day > today {
                DayStatus::Future
            } else if studied.contains(&day) {
                days += 1;
                best = best.max(days);
                if days % FREEZE_EVERY == 0 {
                    freezes = MAX_FREEZES.min(freezes + 1);
                }
                DayStatus::Done
            } else if day == today {
                DayStatus::Pending
            } else if freezes > 0 {
                freezes -= 1;
                DayStatus::Frozen
            } else {
                days = 0;
                DayStatus::Missed
            };
            if day == today {
                frozen = status == DayStatus::Pending && previous == DayStatus::Frozen;
            }
            previous = status;
            if day >= monday {
                week[(day - monday).num_days() as usize] = status;
            }
        }
        Self {
            days,
            best,
            freezes,
            done_today: studied.contains(&today),
            frozen,
            week,
        }
    }

    /// A marca anterior e a próxima. Depois de um ano, uma por ano.
    pub fn milestones(&self) -> (u32, u32) {
        let next = MILESTONES.into_iter().find(|m| *m > self.days);
        let next = next.unwrap_or((self.days / 365 + 1) * 365);
        let previous = MILESTONES.into_iter().rfind(|m| *m <= self.days);
        let previous = previous.map_or(0, |m| m.max(self.days / 365 * 365));
        (previous, next)
    }

    /// Verdadeiro se a contagem está exatamente em uma marca.
    pub fn at_milestone(&self) -> bool {
        self.days > 0 && self.milestones().0 == self.days
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use DayStatus::*;

    /// 1º de março de 2026 é um domingo; o dia 2 é segunda.
    fn day(n: u64) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, 1).unwrap() + Days::new(n - 1)
    }

    fn streak(studied: impl IntoIterator<Item = u64>, today: u64) -> Streak {
        Streak::new(&studied.into_iter().map(day).collect(), day(today))
    }

    #[test]
    fn hoje_sem_estudo_nao_quebra() {
        let s = streak([3, 4, 5], 6);
        assert_eq!((s.days, s.done_today), (3, false));
        assert_eq!(
            s.week,
            [Missed, Done, Done, Done, Pending, Future, Future],
            "segunda a domingo"
        );
        assert_eq!(streak([3, 4, 5], 7).days, 0, "sem bloqueio, quebra");
        assert_eq!(streak([], 6).days, 0);
    }

    #[test]
    fn sete_dias_dao_um_bloqueio_que_salva_um_dia() {
        assert_eq!(streak(1..=6, 6).freezes, 0);
        assert_eq!(streak(1..=7, 7).freezes, 1);

        let s = streak((1..=7).chain([9]), 9);
        assert_eq!((s.days, s.freezes), (8, 0), "o dia salvo não soma");
        assert_eq!(s.week[..1], [Done]);
        assert_eq!(streak(1..=7, 9).days, 7);
        assert_eq!(streak(1..=7, 10).days, 0, "dois dias perdidos, um bloqueio");
    }

    #[test]
    fn guarda_no_maximo_dois_bloqueios_e_o_recorde() {
        assert_eq!(streak(1..=28, 28).freezes, MAX_FREEZES);
        let s = streak((1..=10).chain(20..=21), 21);
        assert_eq!((s.days, s.best), (2, 10));
    }

    #[test]
    fn semana_mostra_o_dia_congelado() {
        let s = streak((2..=8).chain([10]), 10);
        assert_eq!(s.week[..3], [Frozen, Done, Future]);
    }

    #[test]
    fn fica_congelada_ate_estudar_de_novo() {
        // O dia 8 é domingo: a ofensiva congelada vale também na segunda.
        assert!(!streak(1..=7, 8).frozen, "ontem houve estudo");
        assert!(streak(1..=7, 9).frozen);
        assert!(!streak((1..=7).chain([9]), 9).frozen, "já estudou hoje");
        assert!(!streak(1..=7, 10).frozen, "zerou");
    }

    #[test]
    fn marcas() {
        let at = |days| Streak {
            days,
            ..streak([], 1)
        };
        assert_eq!(at(0).milestones(), (0, 3));
        assert_eq!(at(7).milestones(), (7, 14));
        assert_eq!(at(365).milestones(), (365, 730));
        assert_eq!(at(800).milestones(), (730, 1095));
        assert!(at(7).at_milestone() && at(730).at_milestone());
        assert!(!at(0).at_milestone() && !at(8).at_milestone());
    }
}
