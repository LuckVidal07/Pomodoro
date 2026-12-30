//! Histórico de estudo em CSV, que abre em qualquer planilha.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use chrono::{Days, NaiveDate, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};

use crate::streak::Streak;

const HEADER: &str = "fim,segundos,pomodoro_completo,materia";
const TIME_FORMAT: &str = "%Y-%m-%d %H:%M:%S";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    #[serde(rename = "fim")]
    pub end: NaiveDateTime,
    #[serde(rename = "segundos")]
    pub seconds: u64,
    #[serde(rename = "pomodoro_completo")]
    pub completed: bool,
    #[serde(rename = "materia")]
    pub subject: String,
}

impl Record {
    fn to_line(&self) -> String {
        format!(
            "{},{},{},\"{}\"",
            self.end.format(TIME_FORMAT),
            self.seconds,
            if self.completed { "sim" } else { "nao" },
            self.subject.replace('"', "\"\"")
        )
    }

    fn parse(line: &str) -> Option<Self> {
        let mut fields = line.trim_end().splitn(4, ',');
        let end = NaiveDateTime::parse_from_str(fields.next()?, TIME_FORMAT).ok()?;
        let seconds = fields.next()?.parse().ok()?;
        let completed = fields.next()? == "sim";
        let raw = fields.next()?;
        let subject = match raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            Some(inner) => inner.replace("\"\"", "\""),
            None => raw.to_string(),
        };
        Some(Self {
            end,
            seconds,
            completed,
            subject,
        })
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub seconds: u64,
    pub pomodoros: usize,
    /// Segundos por matéria, da mais estudada para a menos.
    pub by_subject: Vec<(String, u64)>,
}

pub struct History {
    path: PathBuf,
    records: Vec<Record>,
}

impl History {
    pub fn load(path: &Path) -> io::Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        Ok(Self {
            path: path.into(),
            records: text.lines().filter_map(Record::parse).collect(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn records(&self) -> &[Record] {
        &self.records
    }

    /// Guarda o registro na memória e no fim do arquivo.
    pub fn add(&mut self, mut record: Record) -> io::Result<()> {
        // O arquivo não guarda frações de segundo. Sem isto, um registro na
        // memória pareceria diferente dele mesmo lido de um backup.
        record.end = record.end.with_nanosecond(0).unwrap_or(record.end);
        let result = self.append(std::slice::from_ref(&record));
        self.records.push(record);
        result
    }

    /// Junta registros de um backup, pulando os que já existem. Devolve os
    /// que entraram; se a gravação falhar, nada muda.
    pub fn import(&mut self, records: Vec<Record>) -> io::Result<Vec<Record>> {
        let mut unmatched: Vec<&Record> = self.records.iter().collect();
        unmatched.sort_by_key(|r| r.end);
        let mut new = Vec::new();
        for mut record in records {
            record.end = record.end.with_nanosecond(0).unwrap_or(record.end);
            // Cada registro atual casa com um só do backup: dois idênticos no
            // arquivo continuam sendo dois.
            let start = unmatched.partition_point(|r| r.end < record.end);
            let same = unmatched[start..]
                .iter()
                .take_while(|r| r.end == record.end)
                .position(|r| **r == record);
            match same {
                Some(i) => {
                    unmatched.remove(start + i);
                }
                None => new.push(record),
            }
        }
        if !new.is_empty() {
            self.append(&new)?;
            self.records.extend(new.iter().cloned());
        }
        Ok(new)
    }

    fn append(&self, records: &[Record]) -> io::Result<()> {
        self.ensure_file()?;
        let mut text = String::new();
        // Um editor pode ter tirado a quebra de linha do final.
        if !fs::read(&self.path)?.ends_with(b"\n") {
            text.push('\n');
        }
        for record in records {
            text.push_str(&record.to_line());
            text.push('\n');
        }
        let mut file = OpenOptions::new().append(true).open(&self.path)?;
        file.write_all(text.as_bytes())
    }

    /// Cria o arquivo só com o cabeçalho, se ainda não existir.
    pub fn ensure_file(&self) -> io::Result<()> {
        if self.path.exists() {
            return Ok(());
        }
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&self.path, format!("{HEADER}\n"))
    }

    /// Resumo do período, com as duas datas incluídas.
    pub fn summary(&self, from: NaiveDate, to: NaiveDate) -> Summary {
        let mut summary = Summary::default();
        for r in &self.records {
            if !(from..=to).contains(&r.end.date()) {
                continue;
            }
            summary.seconds += r.seconds;
            summary.pomodoros += usize::from(r.completed);
            match summary.by_subject.iter_mut().find(|(s, _)| *s == r.subject) {
                Some((_, total)) => *total += r.seconds,
                None => summary.by_subject.push((r.subject.clone(), r.seconds)),
            }
        }
        summary.by_subject.sort_by_key(|s| std::cmp::Reverse(s.1));
        summary
    }

    /// Tempo de cada matéria em todo o histórico, da mais para a menos estudada.
    pub fn all_subjects(&self) -> Vec<(String, u64)> {
        self.summary(NaiveDate::MIN, NaiveDate::MAX).by_subject
    }

    pub fn last_7_days(&self, today: NaiveDate) -> Summary {
        self.summary(today - Days::new(6), today)
    }

    /// Segundos estudados de uma matéria, desde uma data ou em todo o histórico.
    pub fn studied(&self, subject: &str, since: Option<NaiveDate>) -> u64 {
        self.records
            .iter()
            .filter(|r| r.subject == subject && since.is_none_or(|d| r.end.date() >= d))
            .map(|r| r.seconds)
            .sum()
    }

    pub fn streak(&self, today: NaiveDate) -> Streak {
        let studied = self.records.iter().map(|r| r.end.date()).collect();
        Streak::new(&studied, today)
    }
}

/// "45min", "2h" ou "1h05".
pub fn format_duration(seconds: u64) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}min"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h{m:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, d).unwrap()
    }

    fn record(d: u32, seconds: u64, completed: bool, subject: &str) -> Record {
        Record {
            end: day(d).and_hms_opt(14, 30, 0).unwrap(),
            seconds,
            completed,
            subject: subject.into(),
        }
    }

    fn history(records: Vec<Record>) -> History {
        History {
            path: PathBuf::new(),
            records,
        }
    }

    #[test]
    fn linha_csv_vai_e_volta() {
        let r = record(1, 1500, true, "Circuitos, \"CA\" e CC");
        assert_eq!(Record::parse(&r.to_line()), Some(r));
        assert_eq!(Record::parse(HEADER), None);
    }

    #[test]
    fn grava_no_disco_e_recarrega() {
        let dir = std::env::temp_dir().join(format!("pomodoro-teste-{}", std::process::id()));
        let path = dir.join("sub/historico.csv");
        let mut h = History::load(&path).unwrap();
        h.add(record(1, 1500, true, "Física")).unwrap();
        h.add(record(2, 90, false, "Controle")).unwrap();
        let reloaded = History::load(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(reloaded.records, h.records);
        assert_eq!(text.matches(HEADER).count(), 1);
    }

    #[test]
    fn importar_nao_repete_registros() {
        let dir = std::env::temp_dir().join(format!("pomodoro-importa-{}", std::process::id()));
        let path = dir.join("historico.csv");
        let mut h = History::load(&path).unwrap();
        let mut precise = record(1, 1500, true, "Física");
        precise.end = precise.end.with_nanosecond(123_456_789).unwrap();
        h.add(precise).unwrap();
        // Arquivo editado à mão, sem quebra de linha no final.
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.trim_end()).unwrap();

        let backup = vec![
            record(1, 1500, true, "Física"),
            record(1, 1500, true, "Controle"),
            record(2, 60, false, "Física"),
            record(2, 60, false, "Física"),
        ];
        let first = h.import(backup.clone()).unwrap();
        let second = h.import(backup).unwrap();
        let reloaded = History::load(&path).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!((first.len(), second.len()), (3, 0));
        assert_eq!(h.records.len(), 4);
        assert_eq!(reloaded.records, h.records);
    }

    #[test]
    fn resumo_filtra_datas_e_ordena_materias() {
        let h = history(vec![
            record(1, 9999, true, "Fora"),
            record(2, 600, false, "Física"),
            record(8, 1500, true, "Controle"),
            record(8, 1000, true, "Física"),
        ]);
        let s = h.last_7_days(day(8));
        assert_eq!((s.seconds, s.pomodoros), (3100, 2));
        assert_eq!(
            s.by_subject,
            [("Física".into(), 1600), ("Controle".into(), 1500)]
        );
    }

    #[test]
    fn soma_por_materia_desde_uma_data() {
        let h = history(vec![
            record(1, 100, true, "Física"),
            record(5, 20, true, "Física"),
            record(5, 7, true, "Controle"),
        ]);
        assert_eq!(h.studied("Física", None), 120);
        assert_eq!(h.studied("Física", Some(day(5))), 20);
        assert_eq!(h.studied("Química", None), 0);
        let all = [("Física".to_string(), 120), ("Controle".to_string(), 7)];
        assert_eq!(h.all_subjects(), all);
    }

    #[test]
    fn formata_duracoes() {
        assert_eq!(format_duration(59), "0min");
        assert_eq!(format_duration(45 * 60), "45min");
        assert_eq!(format_duration(65 * 60), "1h05");
        assert_eq!(format_duration(7200), "2h");
    }
}
