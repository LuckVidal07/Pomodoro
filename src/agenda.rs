//! Os dois cronogramas: o semanal, com horários que se repetem, e o mensal, com
//! sessões em datas certas.

use chrono::{Datelike, Days, Duration, Months, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use serde::{Deserialize, Serialize};

use crate::config::{clean_subject, shorten};
use crate::history::format_duration;

pub const WEEKDAYS: [&str; 7] = ["seg", "ter", "qua", "qui", "sex", "sáb", "dom"];
/// Nome do dia no idioma da interface; `WEEKDAYS` são os nomes gravados.
pub fn weekday_name(day: usize) -> &'static str {
    let english = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    crate::i18n::pick((WEEKDAYS[day], english[day]))
}

/// "15 de janeiro".
pub fn date_text(date: NaiveDate) -> String {
    let (day, month) = (date.day(), month_name(date));
    tf!("{day} de {month}", "{month} {day}")
}

pub fn month_name(date: NaiveDate) -> &'static str {
    crate::i18n::pick(MONTHS[date.month0() as usize])
}

const MONTHS: [crate::i18n::Text; 12] = [
    ("janeiro", "January"),
    ("fevereiro", "February"),
    ("março", "March"),
    ("abril", "April"),
    ("maio", "May"),
    ("junho", "June"),
    ("julho", "July"),
    ("agosto", "August"),
    ("setembro", "September"),
    ("outubro", "October"),
    ("novembro", "November"),
    ("dezembro", "December"),
];

const DAY: u32 = 24 * 60;
/// Em caracteres.
const MAX_CONTENT: usize = 200;
/// Depois disso o aviso perde o sentido, por exemplo ao ligar o PC mais tarde.
const MAX_DELAY: Duration = Duration::minutes(10);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    /// "seg" a "dom" no semanal, "2027-01-15" no mensal.
    pub dia: String,
    /// "HH:MM".
    pub inicio: String,
    pub minutos: u32,
    pub materia: String,
    /// O que estudar nesta sessão. Só o mensal usa.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub conteudo: String,
}

impl Slot {
    pub fn new(day: usize, start: u32, minutes: u32, subject: &str) -> Self {
        Self {
            dia: WEEKDAYS[day].into(),
            inicio: format_time(start),
            minutos: minutes,
            materia: subject.into(),
            conteudo: String::new(),
        }
    }

    /// Sessão do cronograma mensal.
    pub fn on(date: NaiveDate, start: u32, minutes: u32, subject: &str, content: &str) -> Self {
        Self {
            dia: date.to_string(),
            conteudo: content.into(),
            ..Self::new(0, start, minutes, subject)
        }
    }

    /// Arruma textos digitados à mão no arquivo de ajustes.
    pub fn clean(&mut self) {
        self.materia = clean_subject(&self.materia);
        let content = clean_subject(&self.conteudo);
        self.conteudo = content.chars().take(MAX_CONTENT).collect();
        if let Some(date) = self.date() {
            self.dia = date.to_string();
        }
    }

    /// A data de uma sessão do mensal.
    pub fn date(&self) -> Option<NaiveDate> {
        self.dia.parse().ok()
    }

    pub fn is_monthly(&self) -> bool {
        self.date().is_some()
    }

    pub fn falls_on(&self, date: NaiveDate) -> bool {
        match self.day() {
            Some(day) => day == date.weekday().num_days_from_monday() as usize,
            None => self.date() == Some(date),
        }
    }

    /// "Direito: controle de constitucionalidade".
    pub fn title(&self) -> String {
        if self.conteudo.is_empty() {
            return self.materia.clone();
        }
        format!("{}: {}", self.materia, self.conteudo)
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
        let known_day = self.day().is_some() || self.is_monthly();
        known_day && self.minutos >= 5 && self.end().is_some_and(|end| end <= DAY)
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
    slots.sort_by_key(|s| (s.day(), s.date(), s.start()));
}

/// Em que outros dias do mês a mesma sessão se repete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Never,
    Weekly,
    Workdays,
    Daily,
}

impl Repeat {
    pub const ALL: [Repeat; 4] = [
        Repeat::Never,
        Repeat::Weekly,
        Repeat::Workdays,
        Repeat::Daily,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Repeat::Never => t!("Só neste dia", "This day only"),
            Repeat::Weekly => t!(
                "Toda semana, até o fim do mês",
                "Every week until the end of the month"
            ),
            Repeat::Workdays => t!(
                "De segunda a sexta, até o fim do mês",
                "Monday to Friday until the end of the month"
            ),
            Repeat::Daily => t!(
                "Todos os dias, até o fim do mês",
                "Every day until the end of the month"
            ),
        }
    }

    /// A data escolhida sempre entra, mesmo se for um fim de semana.
    pub fn dates(self, first: NaiveDate) -> Vec<NaiveDate> {
        let rest = first.iter_days().skip(1);
        let rest = rest.take_while(|d| (d.year(), d.month()) == (first.year(), first.month()));
        let rest = rest.filter(|d| match self {
            Repeat::Never => false,
            Repeat::Weekly => d.weekday() == first.weekday(),
            Repeat::Workdays => !matches!(d.weekday(), Weekday::Sat | Weekday::Sun),
            Repeat::Daily => true,
        });
        std::iter::once(first).chain(rest).collect()
    }
}

/// O primeiro dia do mês que está `months` à frente ou, se negativo, atrás.
pub fn first_of_month(date: NaiveDate, months: i32) -> NaiveDate {
    let first = date - Days::new(u64::from(date.day0()));
    let distance = Months::new(months.unsigned_abs());
    if months < 0 {
        first - distance
    } else {
        first + distance
    }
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
            let subject = shorten(&p.slot.title(), 60);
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
pub fn plan(slots: &[Slot], date: NaiveDate, studied: &[(String, u64)]) -> Vec<Planned> {
    let mut left = studied.to_vec();
    let slots = slots.iter().filter(|s| s.falls_on(date));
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

/// Desconta do horário atual o foco em andamento. Até ele terminar, o horário
/// continua sendo o atual: a agenda não muda de matéria no meio de um foco.
pub fn add_focus(plan: &mut [Planned], minute: u32, subject: &str, seconds: u64) {
    let current = current(plan, minute).map(|p| p.slot.clone());
    let planned = plan.iter_mut().find(|p| Some(&p.slot) == current.as_ref());
    if let Some(p) = planned.filter(|p| p.slot.materia == subject) {
        p.missing = p.missing.saturating_sub(seconds).max(1);
    }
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

/// A primeira sessão depois de hoje. Em um dia vazio, é ela que o app segue.
#[derive(Clone, Debug, PartialEq)]
pub struct Upcoming<'a> {
    pub date: NaiveDate,
    pub slot: &'a Slot,
}

pub fn upcoming(slots: &[Slot], today: NaiveDate) -> Option<Upcoming<'_>> {
    let next = |slot: &Slot| match slot.date() {
        Some(date) => (date > today).then_some(date),
        None => (1..=7)
            .map(|n| today + Days::new(n))
            .find(|d| slot.falls_on(*d)),
    };
    let dated = slots.iter().filter_map(|slot| {
        let date = next(slot)?;
        Some(Upcoming { date, slot })
    });
    dated.min_by_key(|u| (u.date, u.slot.start()))
}

impl Upcoming<'_> {
    /// "Próxima: seg, 4 de janeiro, 20:00".
    pub fn text(&self) -> String {
        let weekday = weekday_name(self.date.weekday().num_days_from_monday() as usize);
        let (date, time) = (date_text(self.date), &self.slot.inicio);
        tf!(
            "Próxima: {weekday}, {date}, {time}",
            "Next: {weekday}, {date}, {time}"
        )
    }
}

/// Horários que começaram depois de `from` e até `now`.
pub fn starting(slots: &[Slot], from: NaiveDateTime, now: NaiveDateTime) -> Vec<&Slot> {
    let due = |slot: &&Slot| {
        let start = slot
            .start()
            .and_then(|m| NaiveTime::from_hms_opt(m / 60, m % 60, 0))
            .map(|time| now.date().and_time(time));
        slot.falls_on(now.date())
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

    #[test]
    fn foco_em_andamento_nao_troca_de_sessao() {
        let date = NaiveDate::from_ymd_opt(2026, 3, 2).unwrap();
        let slots = [
            Slot::on(date, 480, 30, "A", ""),
            Slot::on(date, 510, 30, "B", ""),
        ];
        let after = |subject, seconds| {
            let mut plan = plan(&slots, date, &[]);
            add_focus(&mut plan, 490, subject, seconds);
            let current = current(&plan, 490).unwrap();
            (current.slot.materia.clone(), current.missing)
        };
        assert_eq!(after("A", 600), ("A".into(), 1200));
        // Passou do planejado: continua nela até o foco terminar.
        assert_eq!(after("A", 9000), ("A".into(), 1));
        assert_eq!(after("B", 600), ("A".into(), 1800));
    }

    #[test]
    fn acha_a_proxima_sessao() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap(); // 30 é quarta
        assert_eq!(upcoming(&[], day(30)), None);
        let january = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap();
        let monthly = [
            Slot::on(day(29), 480, 60, "Passada", ""),
            Slot::on(january, 1270, 30, "Depois", ""),
            Slot::on(january, 1200, 60, "Certa", ""),
        ];
        let found = upcoming(&monthly, day(30)).unwrap();
        assert_eq!(found.slot.materia, "Certa");
        assert_eq!(found.text(), "Próxima: seg, 4 de janeiro, 20:00");
        assert_eq!(upcoming(&monthly[..1], day(30)), None);
        let weekly = [
            Slot::new(1, 480, 60, "Terça"),
            Slot::new(4, 480, 60, "Sexta"),
        ];
        assert_eq!(upcoming(&weekly, day(30)).unwrap().slot.materia, "Sexta");
        // Só no mesmo dia da semana: a próxima é daqui a sete dias.
        let found = upcoming(&weekly[..1], day(29)).unwrap().date;
        assert_eq!(found, NaiveDate::from_ymd_opt(2027, 1, 5).unwrap());
    }

    /// 2 de março de 2026 é uma segunda-feira.
    fn march(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, day).unwrap()
    }

    #[test]
    fn sessoes_com_data_valem_so_nela() {
        let slot = Slot::on(march(9), 600, 120, "A", "cap. 1");
        assert!(slot.is_valid() && slot.is_monthly());
        assert!(slot.falls_on(march(9)) && !slot.falls_on(march(2)));
        assert!(Slot::new(0, 600, 60, "A").falls_on(march(9)));
        let slots = [slot];
        assert_eq!(plan(&slots, march(9), &[])[0].missing, 7200);
        assert!(plan(&slots, march(16), &[]).is_empty());
        assert!(lines(&plan(&slots, march(9), &[]), 0)[0].contains("A: cap. 1"));
        let mut slot = Slot::on(march(9), 600, 60, " A ", " x  y ");
        slot.dia = "2026-3-9".into();
        slot.clean();
        assert_eq!(slot, Slot::on(march(9), 600, 60, "A", "x y"));
    }

    #[test]
    fn repete_ate_o_fim_do_mes() {
        let days = |repeat: Repeat, day| -> Vec<u32> {
            let dates = repeat.dates(march(day));
            dates.iter().map(|d| d.day()).collect()
        };
        assert_eq!(days(Repeat::Never, 28), [28]);
        assert_eq!(days(Repeat::Weekly, 10), [10, 17, 24, 31]);
        assert_eq!(days(Repeat::Workdays, 28), [28, 30, 31]);
        assert_eq!(days(Repeat::Daily, 29), [29, 30, 31]);
    }

    #[test]
    fn anda_entre_os_meses() {
        let first = |months| first_of_month(march(31), months).to_string();
        assert_eq!(first(0), "2026-03-01");
        assert_eq!(first(-1), "2026-02-01");
        assert_eq!(first(10), "2027-01-01");
    }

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
            let plan = plan(&slots, march(2), &studied);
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
        let plan = plan(&slots, march(2), &[("A".into(), 3600), ("C".into(), 1199)]);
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
        let at = |day, hour, minute| march(day).and_hms_opt(hour, minute, 0).unwrap();
        let slots = [Slot::new(0, 600, 60, "A")];
        let count = |from, now| starting(&slots, from, now).len();
        assert_eq!(count(at(2, 9, 59), at(2, 10, 0)), 1);
        assert_eq!(count(at(2, 10, 0), at(2, 10, 1)), 0, "já avisado");
        assert_eq!(count(at(2, 8, 0), at(2, 10, 30)), 0, "tarde demais");
        assert_eq!(count(at(3, 9, 59), at(3, 10, 0)), 0, "terça");
    }
}
