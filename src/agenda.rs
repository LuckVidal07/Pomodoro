//! Cronograma semanal: horários fixos de estudo por matéria.

use chrono::{Datelike, Duration, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};

use crate::history::format_duration;

pub const WEEKDAYS: [&str; 7] = ["seg", "ter", "qua", "qui", "sex", "sáb", "dom"];
/// Nome do dia no idioma da interface; `WEEKDAYS` são os nomes gravados.
pub fn weekday_name(day: usize) -> &'static str {
    let english = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    crate::i18n::pick((WEEKDAYS[day], english[day]))
}

const DAY: u32 = 24 * 60;
/// Depois disso o aviso perde o sentido, por exemplo ao ligar o PC mais tarde.
const MAX_DELAY: Duration = Duration::minutes(10);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    /// "seg" a "dom".
    pub dia: String,
    /// "HH:MM".
    pub inicio: String,
    pub minutos: u32,
    pub materia: String,
}

impl Slot {
    pub fn new(day: usize, start: u32, minutes: u32, subject: &str) -> Self {
        Self {
            dia: WEEKDAYS[day].into(),
            inicio: format_time(start),
            minutos: minutes,
            materia: subject.into(),
        }
    }

    /// 0 é segunda-feira.
    pub fn day(&self) -> Option<usize> {
        WEEKDAYS.iter().position(|d| *d == self.dia)
    }

    /// Início em minutos desde a meia-noite.
    pub fn start(&self) -> Option<u32> {
        parse_time(&self.inicio).filter(|m| *m < DAY)
    }

    pub fn end(&self) -> Option<u32> {
        self.start().map(|start| start + self.minutos)
    }

    pub fn is_valid(&self) -> bool {
        self.day().is_some() && self.minutos >= 5 && self.end().is_some_and(|end| end <= DAY)
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        self.dia == other.dia && self.start() < other.end() && other.start() < self.end()
    }

    /// "19:00 às 20:30".
    pub fn time_text(&self) -> String {
        let end = self.end().unwrap_or_default();
        tf!("{} às {}", "{} to {}", self.inicio, format_time(end))
    }
}

pub fn sort(slots: &mut [Slot]) {
    slots.sort_by_key(|s| (s.day(), s.start()));
}

/// Horário de hoje e quantos segundos ainda faltam estudar nele.
#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub slot: Slot,
    pub missing: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Done,
    Next,
    Now,
    Late,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Done => t!("Feito", "Done"),
            Status::Next => t!("Próximo", "Next"),
            Status::Now => t!("Agora", "Now"),
            Status::Late => t!("Atrasado", "Late"),
        }
    }
}

impl Planned {
    /// Situação do horário em um minuto do dia.
    pub fn status(&self, minute: u32) -> Status {
        if self.missing == 0 {
            Status::Done
        } else if Some(minute) < self.slot.start() {
            Status::Next
        } else if Some(minute) < self.slot.end() {
            Status::Now
        } else {
            Status::Late
        }
    }

    /// "faltam 40min". Para cima, para nunca mostrar "faltam 0min".
    pub fn missing_text(&self) -> String {
        let seconds = self.missing.div_ceil(60) * 60;
        tf!("faltam {}", "{} left", format_duration(seconds))
    }

    /// "Agora: 08:00 às 09:00, faltam 40min".
    pub fn status_text(&self, minute: u32) -> String {
        let (status, time) = (self.status(minute).label(), self.slot.time_text());
        format!("{status}: {time}, {}", self.missing_text())
    }
}

/// Uma linha para cada horário do dia, com a matéria e a situação.
pub fn lines(plan: &[Planned], minute: u32) -> Vec<String> {
    let current = current(plan, minute);
    plan.iter()
        .map(|p| {
            let time = p.slot.time_text();
            let subject = &p.slot.materia;
            match p.status(minute) {
                Status::Done => format!("{}: {time}, {subject}", Status::Done.label()),
                // Só um horário é "o próximo".
                Status::Next if current != Some(p) => {
                    tf!("Depois: {time}, {subject}", "Then: {time}, {subject}")
                }
                status => {
                    let status = status.label();
                    format!("{status}: {time}, {subject} ({})", p.missing_text())
                }
            }
        })
        .collect()
}

/// Os horários de um dia. O tempo estudado nele preenche os horários de cada
/// matéria em ordem, não importa a que horas o estudo aconteceu.
pub fn plan(slots: &[Slot], day: usize, studied: &[(String, u64)]) -> Vec<Planned> {
    let mut left = studied.to_vec();
    let slots = slots.iter().filter(|s| s.day() == Some(day));
    slots
        .map(|slot| {
            let target = u64::from(slot.minutos) * 60;
            let time = left.iter_mut().find(|(name, _)| *name == slot.materia);
            let used = time.map_or(0, |(_, seconds)| {
                let used = target.min(*seconds);
                *seconds -= used;
                used
            });
            Planned {
                slot: slot.clone(),
                missing: target - used,
            }
        })
        .collect()
}

/// O que estudar agora: o horário em curso ou, fora dele, o primeiro do dia
/// que ainda não foi cumprido, mesmo atrasado.
pub fn current(plan: &[Planned], minute: u32) -> Option<&Planned> {
    let mut pending = plan.iter().filter(|p| p.missing > 0);
    let now = pending
        .clone()
        .find(|p| p.slot.start() <= Some(minute) && Some(minute) < p.slot.end());
    now.or_else(|| pending.next())
}

/// Horários que começaram depois de `from` e até `now`.
pub fn starting(slots: &[Slot], from: NaiveDateTime, now: NaiveDateTime) -> Vec<&Slot> {
    let today = now.weekday().num_days_from_monday() as usize;
    let due = |slot: &&Slot| {
        let start = slot
            .start()
            .and_then(|m| NaiveTime::from_hms_opt(m / 60, m % 60, 0))
            .map(|time| now.date().and_time(time));
        slot.day() == Some(today)
            && start.is_some_and(|s| from < s && s <= now && now - s <= MAX_DELAY)
    };
    slots.iter().filter(due).collect()
}

pub fn format_time(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Aceita "19:30", "19h30", "19h" e "19".
pub fn parse_time(text: &str) -> Option<u32> {
    let text = text.trim().replace('h', ":");
    let (hours, minutes) = text.split_once(':').unwrap_or((&text, ""));
    let minutes: u32 = if minutes.is_empty() {
        0
    } else {
        minutes.parse().ok()?
    };
    let hours: u32 = hours.parse().ok()?;
    (hours <= 24 && minutes < 60).then_some(hours * 60 + minutes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn le_e_escreve_horarios() {
        for (text, minutes) in [("19:30", 1170), ("19h30", 1170), ("8h", 480), ("8", 480)] {
            assert_eq!(parse_time(text), Some(minutes), "{text}");
        }
        for text in ["", "25:00", "10:75", "abc"] {
            assert_eq!(parse_time(text), None, "{text}");
        }
        assert_eq!(Slot::new(0, 1140, 90, "A").time_text(), "19:00 às 20:30");
    }

    #[test]
    fn valida_e_detecta_conflitos() {
        let base = Slot::new(0, 600, 60, "A");
        assert!(base.is_valid());
        assert!(
            !Slot::new(0, 1400, 60, "A").is_valid(),
            "passa da meia-noite"
        );
        assert!(
            Slot::new(0, 1380, 60, "A").is_valid(),
            "termina à meia-noite"
        );
        assert!(base.overlaps(&Slot::new(0, 630, 60, "B")));
        assert!(
            !base.overlaps(&Slot::new(0, 660, 60, "B")),
            "logo em seguida"
        );
        assert!(!base.overlaps(&Slot::new(1, 600, 60, "B")), "outro dia");
    }

    #[test]
    fn segue_o_horario_em_curso_e_depois_os_pendentes() {
        let slots = [
            Slot::new(0, 480, 60, "A"),
            Slot::new(0, 600, 60, "B"),
            Slot::new(0, 900, 60, "A"),
            Slot::new(1, 480, 60, "C"),
        ];
        let subject = |studied: &[(&str, u64)], minute| {
            let studied: Vec<_> = studied.iter().map(|(n, s)| (n.to_string(), *s)).collect();
            let plan = plan(&slots, 0, &studied);
            current(&plan, minute).map(|p| (p.slot.inicio.clone(), p.missing))
        };
        let at = |start: &str, missing| Some((start.to_string(), missing));
        assert_eq!(subject(&[], 420), at("08:00", 3600), "o próximo");
        assert_eq!(subject(&[], 630), at("10:00", 3600), "em curso");
        assert_eq!(subject(&[], 800), at("08:00", 3600), "atrasado");
        assert_eq!(subject(&[("A", 600)], 500), at("08:00", 3000));
        assert_eq!(subject(&[("A", 4200)], 500), at("10:00", 3600));
        assert_eq!(subject(&[("A", 4200), ("B", 3600)], 0), at("15:00", 3000));
        assert_eq!(subject(&[("A", 7200), ("B", 3600)], 910), None);
    }

    #[test]
    fn descreve_o_dia() {
        let slots = [
            Slot::new(0, 480, 60, "A"),
            Slot::new(0, 600, 60, "B"),
            Slot::new(0, 720, 60, "C"),
            Slot::new(0, 900, 60, "D"),
        ];
        let plan = plan(&slots, 0, &[("A".into(), 3600), ("C".into(), 1199)]);
        assert_eq!(
            lines(&plan, 740),
            [
                "Feito: 08:00 às 09:00, A",
                "Atrasado: 10:00 às 11:00, B (faltam 1h)",
                "Agora: 12:00 às 13:00, C (faltam 41min)",
                "Depois: 15:00 às 16:00, D",
            ]
        );
        assert!(lines(&plan[3..], 740)[0].starts_with("Próximo: "));
        assert!(lines(&[], 740).is_empty());
    }

    #[test]
    fn avisa_uma_vez_e_so_no_horario() {
        // 2 de março de 2026 é uma segunda-feira.
        let at = |day, hour, minute| {
            NaiveDate::from_ymd_opt(2026, 3, day)
                .unwrap()
                .and_hms_opt(hour, minute, 0)
                .unwrap()
        };
        let slots = [Slot::new(0, 600, 60, "A")];
        let count = |from, now| starting(&slots, from, now).len();
        assert_eq!(count(at(2, 9, 59), at(2, 10, 0)), 1);
        assert_eq!(count(at(2, 10, 0), at(2, 10, 1)), 0, "já avisado");
        assert_eq!(count(at(2, 8, 0), at(2, 10, 30)), 0, "tarde demais");
        assert_eq!(count(at(3, 9, 59), at(3, 10, 0)), 0, "terça");
    }
}
