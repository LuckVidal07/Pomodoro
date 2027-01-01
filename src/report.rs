//! Relatório do estudo em uma semana, um mês ou um ano.

use std::collections::BTreeMap;

use chrono::{Datelike, Days, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::agenda::{self, first_of_month, month_name, weekday_name};
use crate::config::Config;
use crate::history::{History, Record, Summary, format_duration};
use crate::streak::monday_of;

/// Quantas sessões aparecem na lista. As outras estão no histórico completo.
pub const MAX_SESSIONS: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Period {
    Week,
    Month,
    Year,
}

impl Period {
    pub const ALL: [Period; 3] = [Self::Week, Self::Month, Self::Year];

    pub fn label(self) -> &'static str {
        match self {
            Self::Week => t!("Semana", "Week"),
            Self::Month => t!("Mês", "Month"),
            Self::Year => t!("Ano", "Year"),
        }
    }

    /// Primeiro e último dia do período que está `back` atrás do atual.
    fn range(self, today: NaiveDate, back: u32) -> (NaiveDate, NaiveDate) {
        let months = |first: NaiveDate, n: i32| {
            let start = first_of_month(first, -(back as i32) * n);
            (start, first_of_month(start, n) - Days::new(1))
        };
        match self {
            Self::Week => {
                let start = monday_of(today) - Days::new(7 * u64::from(back));
                (start, start + Days::new(6))
            }
            Self::Month => months(today, 1),
            Self::Year => months(first_of_month(today, -(today.month0() as i32)), 12),
        }
    }
}

/// Um dia ou, no ano, um mês.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    pub label: String,
    /// "qui, 31/12".
    pub name: String,
    pub seconds: u64,
    /// O dia de hoje ou o mês atual.
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub period: Period,
    /// Quantos períodos atrás: 0 é o atual.
    pub back: u32,
    pub title: String,
    pub seconds: u64,
    pub pomodoros: usize,
    /// O período anterior, até o mesmo ponto se este ainda não acabou.
    pub previous: u64,
    pub studied_days: u64,
    /// Dias que já passaram, desde o primeiro estudo.
    pub days: u64,
    pub bars: Vec<Bar>,
    /// Da matéria mais estudada para a menos.
    pub subjects: Vec<(String, u64)>,
    /// Segundos da agenda já cumpridos e planejados, até hoje.
    pub planned: Option<(u64, u64)>,
    /// As mais novas primeiro.
    pub sessions: Vec<Record>,
    /// Há estudo antes deste período.
    pub older: bool,
}

impl Report {
    pub fn new(
        history: &History,
        config: &Config,
        period: Period,
        back: u32,
        today: NaiveDate,
    ) -> Self {
        let (start, end) = period.range(today, back);
        let until = end.min(today);
        let total = history.summary(start, until);
        let (before, last) = period.range(today, back + 1);
        let last = if back == 0 {
            last.min(before + (until - start))
        } else {
            last
        };
        let first = history.with_pending().map(|r| r.end.date()).min();
        let counted = first.map_or(start, |f| f.max(start));

        // Uma passada só, para não percorrer o histórico a cada dia.
        let mut days: BTreeMap<NaiveDate, Vec<(String, u64)>> = BTreeMap::new();
        for r in history.with_pending() {
            let date = r.end.date();
            if (start..=until).contains(&date) {
                let subjects = days.entry(date).or_default();
                subjects.push((r.subject.clone(), r.seconds));
            }
        }
        let mut sessions: Vec<_> = history
            .records()
            .iter()
            .filter(|r| (start..=until).contains(&r.end.date()))
            .collect();
        sessions.sort_by_key(|r| std::cmp::Reverse(r.end));
        Self {
            period,
            back,
            title: title(period, start, end),
            seconds: total.seconds,
            pomodoros: total.pomodoros,
            previous: history.summary(before, last).seconds,
            studied_days: days.len() as u64,
            days: ((until - counted).num_days() + 1).max(0) as u64,
            bars: bars(period, start, end, today, &days),
            subjects: total.by_subject,
            planned: planned(config, period, back, start, until, &days),
            sessions: sessions.into_iter().take(MAX_SESSIONS).cloned().collect(),
            older: first.is_some_and(|f| f < start),
        }
    }

    /// Média de cada dia que já passou, com ou sem estudo.
    pub fn average(&self) -> u64 {
        self.seconds / self.days.max(1)
    }

    /// "1h30 a mais que na semana anterior, até o mesmo dia".
    pub fn comparison(&self) -> Option<String> {
        if self.previous == 0 {
            return None;
        }
        let before = match self.period {
            Period::Week => t!("na semana anterior", "the previous week"),
            Period::Month => t!("no mês anterior", "the previous month"),
            Period::Year => t!("no ano anterior", "the previous year"),
        };
        let difference = format_duration(self.seconds.abs_diff(self.previous));
        let text = if self.seconds.abs_diff(self.previous) < 60 {
            tf!("Igual ao tempo {before}", "Same time as {before}")
        } else if self.seconds > self.previous {
            tf!(
                "{difference} a mais que {before}",
                "{difference} more than {before}"
            )
        } else {
            tf!(
                "{difference} a menos que {before}",
                "{difference} less than {before}"
            )
        };
        Some(if self.back == 0 {
            tf!("{text}, até o mesmo ponto", "{text}, up to the same point")
        } else {
            text
        })
    }
}

fn title(period: Period, start: NaiveDate, end: NaiveDate) -> String {
    match period {
        Period::Week => tf!(
            "{} a {}",
            "{} to {}",
            start.format("%d/%m"),
            end.format("%d/%m")
        ),
        Period::Month => format!("{} {}", month_name(start), start.year()),
        Period::Year => start.year().to_string(),
    }
}

fn bars(
    period: Period,
    start: NaiveDate,
    end: NaiveDate,
    today: NaiveDate,
    days: &BTreeMap<NaiveDate, Vec<(String, u64)>>,
) -> Vec<Bar> {
    let sum = |from: NaiveDate, to: NaiveDate| {
        let subjects = days.range(from..=to).flat_map(|(_, subjects)| subjects);
        subjects.map(|(_, seconds)| seconds).sum()
    };
    if period == Period::Year {
        return (0..12)
            .map(|n| {
                let first = first_of_month(start, n);
                let last = first_of_month(first, 1) - Days::new(1);
                let name = month_name(first);
                Bar {
                    label: name.chars().take(3).collect(),
                    name: name.into(),
                    seconds: sum(first, last),
                    current: (first..=last).contains(&today),
                }
            })
            .collect();
    }
    let dates = start.iter_days().take_while(|d| *d <= end);
    dates
        .map(|date| {
            let weekday = weekday_name(date.weekday().num_days_from_monday() as usize);
            Bar {
                label: match period {
                    Period::Week => weekday.into(),
                    // Todos os dias do mês não cabem: um a cada cinco.
                    _ if date.day() == 1 || date.day().is_multiple_of(5) => date.day().to_string(),
                    _ => String::new(),
                },
                name: format!("{weekday}, {}", date.format("%d/%m")),
                seconds: sum(date, date),
                current: date == today,
            }
        })
        .collect()
}

/// A agenda semanal não guarda como era antes: só vale para a semana atual. A
/// mensal tem datas, então vale para qualquer período.
fn planned(
    config: &Config,
    period: Period,
    back: u32,
    start: NaiveDate,
    until: NaiveDate,
    days: &BTreeMap<NaiveDate, Vec<(String, u64)>>,
) -> Option<(u64, u64)> {
    if !config.agenda_mensal && (period != Period::Week || back > 0) {
        return None;
    }
    let slots = config.agenda();
    let (mut done, mut target) = (0, 0);
    for date in start.iter_days().take_while(|d| *d <= until) {
        let summed = days.get(&date).map(|subjects| {
            let mut total = Summary::default();
            for (name, seconds) in subjects {
                match total.by_subject.iter_mut().find(|(s, _)| s == name) {
                    Some((_, sum)) => *sum += seconds,
                    None => total.by_subject.push((name.clone(), *seconds)),
                }
            }
            total.by_subject
        });
        for p in agenda::plan(slots, date, &summed.unwrap_or_default()) {
            let seconds = u64::from(p.slot.minutos) * 60;
            target += seconds;
            done += seconds - p.missing;
        }
    }
    (target > 0).then_some((done, target))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agenda::Slot;

    fn day(month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, month, day).unwrap()
    }

    fn history(studied: &[(NaiveDate, u64, &str)]) -> History {
        let dir = std::env::temp_dir().join("pomodoro-relatorio-sem-arquivo");
        let mut history = History::load(&dir.join("historico.csv")).unwrap();
        for (date, seconds, subject) in studied {
            history.push(Record {
                end: date.and_hms_opt(10, 0, 0).unwrap(),
                seconds: *seconds,
                completed: true,
                subject: (*subject).into(),
                item: String::new(),
            });
        }
        history
    }

    #[test]
    fn periodos_comecam_e_terminam_nos_dias_certos() {
        // 31/12/2026 é uma quinta-feira.
        let today = day(12, 31);
        let week = Period::Week.range(today, 0);
        assert_eq!(
            week,
            (day(12, 28), NaiveDate::from_ymd_opt(2027, 1, 3).unwrap())
        );
        assert_eq!(Period::Week.range(today, 1), (day(12, 21), day(12, 27)));
        assert_eq!(Period::Month.range(today, 0), (day(12, 1), day(12, 31)));
        assert_eq!(Period::Month.range(today, 10), (day(2, 1), day(2, 28)));
        assert_eq!(Period::Year.range(today, 0), (day(1, 1), day(12, 31)));
        let (start, end) = Period::Year.range(day(3, 15), 1);
        assert_eq!(
            (start.to_string(), end.to_string()),
            ("2025-01-01".into(), "2025-12-31".into())
        );
    }

    #[test]
    fn soma_a_semana_e_compara_ate_o_mesmo_dia() {
        let h = history(&[
            (day(3, 2), 600, "Física"),
            (day(3, 3), 1200, "Física"),
            // Depois do mesmo ponto da semana: não entra na comparação.
            (day(3, 7), 9000, "Física"),
            (day(3, 9), 3600, "Física"),
            (day(3, 10), 1800, "Inglês"),
        ]);
        let config = Config::default();
        let r = Report::new(&h, &config, Period::Week, 0, day(3, 10));
        assert_eq!((r.seconds, r.previous), (5400, 1800));
        assert_eq!((r.studied_days, r.days, r.average()), (2, 2, 2700));
        assert_eq!(r.bars.iter().map(|b| b.seconds).sum::<u64>(), 5400);
        assert_eq!(r.subjects[0], ("Física".into(), 3600));
        assert_eq!(r.sessions[0].subject, "Inglês");
        assert!(r.older);
        let r = Report::new(&h, &config, Period::Week, 1, day(3, 10));
        assert_eq!((r.seconds, r.days, r.older), (10_800, 6 + 1, false));
        for period in [Period::Month, Period::Year] {
            let r = Report::new(&h, &config, period, 0, day(3, 10));
            assert_eq!(r.bars.iter().map(|b| b.seconds).sum::<u64>(), 16_200);
        }
    }

    #[test]
    fn compara_o_estudo_com_a_agenda() {
        let h = history(&[(day(3, 9), 1800, "Física"), (day(3, 9), 9000, "Inglês")]);
        let config = Config {
            agenda_mensal: true,
            cronograma_mensal: vec![
                Slot::on(day(3, 9), 480, 60, "Física", ""),
                Slot::on(day(3, 10), 480, 60, "Física", ""),
                // Amanhã ainda não conta.
                Slot::on(day(3, 11), 480, 60, "Física", ""),
            ],
            ..Config::default()
        };
        let r = Report::new(&h, &config, Period::Week, 0, day(3, 10));
        assert_eq!(r.planned, Some((1800, 7200)));
    }
}
