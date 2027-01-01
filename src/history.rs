//! Histórico de estudo em CSV, que abre em qualquer planilha.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use chrono::{Days, NaiveDate, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};

use crate::streak::Streak;

const HEADER: &str = "fim,segundos,pomodoro_completo,materia,item";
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
    /// O item do checklist estudado. Vazio se nenhum foi escolhido.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub item: String,
}

impl Record {
    fn to_line(&self) -> String {
        let quoted = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
        let mut line = format!(
            "{},{},{},{}",
            self.end.format(TIME_FORMAT),
            self.seconds,
            if self.completed { "sim" } else { "nao" },
            quoted(&self.subject)
        );
        if !self.item.is_empty() {
            line += &format!(",{}", quoted(&self.item));
        }
        line
    }

    fn parse(line: &str) -> Option<Self> {
        // Planilhas em português salvam com ";" e datas como "31/12/2026 10:48".
        let separator = line.chars().find(|c| matches!(c, ',' | ';'))?;
        let mut fields = line.trim_end().splitn(4, separator);
        let date = fields.next()?;
        let formats = [
            TIME_FORMAT,
            "%Y-%m-%d %H:%M",
            "%d/%m/%Y %H:%M:%S",
            "%d/%m/%Y %H:%M",
        ];
        let end = formats
            .iter()
            .find_map(|f| NaiveDateTime::parse_from_str(date, f).ok())?;
        let seconds = fields.next()?.parse().ok()?;
        let completed = fields.next()? == "sim";
        let (subject, rest) = take_text(fields.next()?, separator);
        let (item, _) = take_text(rest, separator);
        Some(Self {
            end,
            seconds,
            completed,
            subject,
            item,
        })
    }
}

/// O primeiro texto de uma linha, com ou sem aspas, e o que vem depois dele.
fn take_text(raw: &str, separator: char) -> (String, &str) {
    let Some(body) = raw.strip_prefix('"') else {
        let (text, rest) = raw.split_once(separator).unwrap_or((raw, ""));
        return (text.into(), rest);
    };
    let mut text = String::new();
    let mut chars = body.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c != '"' {
            text.push(c);
        } else if chars.next_if(|(_, c)| *c == '"').is_some() {
            text.push('"');
        } else {
            let rest = &body[i + 1..];
            return (text, rest.strip_prefix(separator).unwrap_or(""));
        }
    }
    // Aspas que não fecham: o texto é a linha como está.
    (raw.into(), "")
}

/// Tempo estudado de um item do checklist.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemTime {
    pub subject: String,
    pub item: String,
    pub seconds: u64,
}

#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub seconds: u64,
    pub pomodoros: usize,
    /// Segundos por matéria, da mais estudada para a menos.
    pub by_subject: Vec<(String, u64)>,
}

impl Summary {
    /// Soma os registros do período, com as duas datas incluídas.
    pub fn of<'a>(
        records: impl Iterator<Item = &'a Record>,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Self {
        let mut summary = Self::default();
        for r in records.filter(|r| (from..=to).contains(&r.end.date())) {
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
}

pub struct History {
    path: PathBuf,
    records: Vec<Record>,
    /// O foco em andamento, que ainda pode crescer. Entra nos totais.
    pending: Option<Record>,
    /// Não couberam no disco ainda. A próxima gravação tenta de novo.
    unsaved: Vec<Record>,
}

impl History {
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        // Salvo por uma planilha no Windows, o arquivo pode vir em Latin-1.
        let text = String::from_utf8(bytes)
            .unwrap_or_else(|e| e.as_bytes().iter().map(|b| char::from(*b)).collect());
        Ok(Self {
            path: path.into(),
            records: text.lines().filter_map(Record::parse).collect(),
            pending: None,
            unsaved: Vec::new(),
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
        self.unsaved.push(record.clone());
        self.records.push(record);
        self.pending = None;
        self.retry()?;
        self.forget_checkpoint();
        Ok(())
    }

    /// Grava o que uma falha anterior, como disco cheio, deixou para trás.
    pub fn retry(&mut self) -> io::Result<()> {
        if !self.unsaved.is_empty() {
            self.append(&self.unsaved)?;
            self.unsaved.clear();
        }
        Ok(())
    }

    fn checkpoint(&self) -> PathBuf {
        self.path.with_file_name("foco-em-andamento.csv")
    }

    fn forget_checkpoint(&self) {
        let _ = fs::remove_file(self.checkpoint());
    }

    /// Atualiza o foco em andamento. A cada minuto ele vai para o disco, para
    /// uma queda de energia não apagar o que já foi estudado.
    pub fn set_pending(&mut self, pending: Option<Record>) -> io::Result<()> {
        let minutes = |r: &Option<Record>| {
            r.as_ref()
                .map(|r| (r.subject.clone(), r.item.clone(), r.seconds / 60))
        };
        let changed = minutes(&pending) != minutes(&self.pending);
        self.pending = pending;
        if !changed {
            return Ok(());
        }
        let Some(record) = &self.pending else {
            self.forget_checkpoint();
            return Ok(());
        };
        self.ensure_file()?;
        let path = self.checkpoint();
        let temp = path.with_extension("tmp");
        fs::write(&temp, record.to_line() + "\n")?;
        fs::rename(temp, path)
    }

    /// Recupera o foco que estava em andamento se o app não fechou direito.
    /// Só o app da bandeja pode chamar: para os outros, o foco ainda corre.
    pub fn recover(&mut self) -> io::Result<Option<Record>> {
        let Ok(text) = fs::read_to_string(self.checkpoint()) else {
            return Ok(None);
        };
        let record = text.lines().find_map(Record::parse);
        // Se a queda foi logo depois de gravar o foco, ele já está aqui.
        // Outros podem ser mais novos: vêm de outro computador.
        let saved = |r: &Record| {
            self.records.iter().any(|old| {
                old.end >= r.end
                    && old.seconds >= r.seconds
                    && (&old.subject, &old.item) == (&r.subject, &r.item)
            })
        };
        match record.filter(|r| !saved(r)) {
            Some(record) => {
                self.add(record.clone())?;
                Ok(Some(record))
            }
            None => {
                self.forget_checkpoint();
                Ok(None)
            }
        }
    }

    /// Segundos do foco em andamento.
    pub fn pending_seconds(&self) -> u64 {
        self.pending.as_ref().map_or(0, |r| r.seconds)
    }

    /// Tira o foco em andamento dos totais, mas mantém a cópia em disco até
    /// ele ser gravado.
    pub fn drop_pending(&mut self) {
        self.pending = None;
    }

    #[cfg(test)]
    pub fn push(&mut self, record: Record) {
        self.records.push(record);
    }

    /// Todos os registros, com o foco em andamento no fim.
    pub fn with_pending(&self) -> impl Iterator<Item = &Record> {
        self.records.iter().chain(&self.pending)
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
        Summary::of(self.with_pending(), from, to)
    }

    /// Resumo de um dia sem o foco em andamento.
    pub fn finished(&self, day: NaiveDate) -> Summary {
        Summary::of(self.records.iter(), day, day)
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
        self.with_pending()
            .filter(|r| r.subject == subject && since.is_none_or(|d| r.end.date() >= d))
            .map(|r| r.seconds)
            .sum()
    }

    /// Tempo de cada item estudado, com o foco em andamento.
    pub fn items(&self) -> Vec<ItemTime> {
        let mut times: Vec<ItemTime> = Vec::new();
        let mut places = HashMap::new();
        for r in self.with_pending().filter(|r| !r.item.is_empty()) {
            let place = *places.entry((&r.subject, &r.item)).or_insert_with(|| {
                times.push(ItemTime {
                    subject: r.subject.clone(),
                    item: r.item.clone(),
                    seconds: 0,
                });
                times.len() - 1
            });
            times[place].seconds += r.seconds;
        }
        times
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
            item: String::new(),
        }
    }

    fn history(records: Vec<Record>) -> History {
        History {
            path: PathBuf::new(),
            records,
            pending: None,
            unsaved: Vec::new(),
        }
    }

    #[test]
    fn linha_csv_guarda_o_item() {
        let mut r = record(1, 1500, true, "Circuitos, \"CA\" e CC");
        // Sem item, a linha continua igual à das versões anteriores.
        assert_eq!(r.to_line().matches(',').count(), 4);
        r.item = "Fasores: \"10 + j7,54\", módulo; fase".into();
        assert_eq!(Record::parse(&r.to_line()), Some(r.clone()));
        r.subject = "Física".into();
        r.item = "Ondas".into();
        for line in [
            "01/03/2026 14:30;1500;sim;Física;Ondas",
            "2026-03-01 14:30:00,1500,sim,\"Física\",Ondas",
        ] {
            assert_eq!(Record::parse(line), Some(r.clone()), "{line}");
        }
        r.item.clear();
        assert_eq!(Record::parse("01/03/2026 14:30;1500;sim;Física;"), Some(r));
    }

    #[test]
    fn linha_csv_vai_e_volta() {
        let r = record(1, 1500, true, "Circuitos, \"CA\" e CC");
        assert_eq!(Record::parse(&r.to_line()), Some(r));
        assert_eq!(Record::parse(HEADER), None);
    }

    #[test]
    fn le_o_arquivo_salvo_por_uma_planilha() {
        let expected = Some(record(1, 1500, true, "Física; ótica"));
        for line in [
            "2026-03-01 14:30:00,1500,sim,Física; ótica",
            "01/03/2026 14:30;1500;sim;\"Física; ótica\"",
        ] {
            assert_eq!(Record::parse(line), expected, "{line}");
        }
        let path = std::env::temp_dir().join(format!("pomodoro-latin1-{}", std::process::id()));
        fs::write(&path, b"01/03/2026 14:30;1500;sim;F\xedsica\r\n").unwrap();
        let history = History::load(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(history.records, [record(1, 1500, true, "Física")]);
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
    fn o_que_nao_foi_gravado_entra_depois() {
        let dir = std::env::temp_dir().join(format!("pomodoro-disco-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("historico.csv");
        let mut h = History::load(&path).unwrap();
        // Uma pasta no lugar do arquivo impede a gravação.
        fs::create_dir(&path).unwrap();
        assert!(h.add(record(1, 1500, true, "Física")).is_err());
        assert!(h.retry().is_err());
        fs::remove_dir(&path).unwrap();
        h.add(record(2, 60, false, "Física")).unwrap();
        h.retry().unwrap();
        assert_eq!(History::load(&path).unwrap().records, h.records);
        fs::remove_dir_all(&dir).unwrap();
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
    fn foco_em_andamento_sobrevive_a_uma_queda() {
        let dir = std::env::temp_dir().join(format!("pomodoro-queda-{}", std::process::id()));
        let path = dir.join("historico.csv");
        let open = || History::load(&path).unwrap();
        let mut h = open();
        h.add(record(1, 1500, true, "Física")).unwrap();
        h.set_pending(Some(record(2, 600, false, "Física")))
            .unwrap();
        assert_eq!(h.studied("Física", None), 2100);
        assert_eq!(h.finished(day(2)).seconds, 0);
        // O app caiu: ao abrir de novo, o foco volta uma vez só.
        let mut h = open();
        assert_eq!(h.recover().unwrap(), Some(record(2, 600, false, "Física")));
        assert_eq!(h.recover().unwrap(), None);
        assert_eq!(open().records.len(), 2);
        // Caiu depois de gravar o foco e antes de apagar a cópia.
        h.set_pending(Some(record(3, 600, false, "Física")))
            .unwrap();
        let copy = fs::read(h.checkpoint()).unwrap();
        h.add(record(3, 700, true, "Física")).unwrap();
        assert!(!h.checkpoint().exists());
        fs::write(h.checkpoint(), copy).unwrap();
        assert_eq!(open().recover().unwrap(), None);
        fs::remove_dir_all(&dir).unwrap();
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
