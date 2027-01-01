//! Arquivo único com o tempo estudado e as matérias, para guardar ou levar a
//! outro computador.

use std::path::Path;
use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::agenda::Slot;
use crate::config::{
    Checklist, Config, Goal, Group, Item, MAX_GOAL_HOURS, Note, clean_item, clean_subject,
};
use crate::history::Record;

const VERSION: u32 = 1;
const MAX_SECONDS: u64 = 24 * 60 * 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    versao: u32,
    pub materias: Vec<String>,
    pub registros: Vec<Record>,
    /// Ausente em backups anteriores à versão 0.5.
    #[serde(default)]
    pub metas: Vec<Goal>,
    #[serde(default)]
    pub cronograma: Vec<Slot>,
    #[serde(default)]
    pub cronograma_mensal: Vec<Slot>,
    #[serde(default)]
    pub grupos: Vec<Group>,
    #[serde(default)]
    pub descricoes: Vec<Note>,
    #[serde(default)]
    pub checklists: Vec<Checklist>,
}

impl Backup {
    pub fn new(config: Config, registros: Vec<Record>) -> Self {
        Self {
            versao: VERSION,
            materias: config.materias,
            registros,
            metas: config.metas,
            cronograma: config.cronograma,
            cronograma_mensal: config.cronograma_mensal,
            grupos: config.grupos,
            descricoes: config.descricoes,
            checklists: config.checklists,
        }
    }

    pub fn to_bytes(&self) -> io::Result<Vec<u8>> {
        Ok(serde_json::to_vec_pretty(self)?)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        // Grava ao lado e renomeia: um erro no meio não estraga um backup antigo.
        let mut temp = path.as_os_str().to_owned();
        temp.push(".tmp");
        fs::write(&temp, self.to_bytes()?)?;
        fs::rename(temp, path)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        Self::parse(&text)
    }

    /// Recusa o arquivo inteiro se algo estiver errado, para não importar metade.
    fn parse(text: &str) -> Result<Self, String> {
        let mut backup: Self = serde_json::from_str(text).map_err(|e| {
            tf!(
                "este não é um backup válido do Pomodoro ({e})",
                "this is not a valid Pomodoro backup ({e})"
            )
        })?;
        if backup.versao != VERSION {
            return Err(t!(
                "o backup foi feito por outra versão do Pomodoro",
                "the backup was made by another version of Pomodoro"
            )
            .into());
        }
        for subject in &mut backup.materias {
            *subject = clean_subject(subject);
        }
        backup.materias.retain(|s| !s.is_empty());
        for note in &mut backup.descricoes {
            note.materia = clean_subject(&note.materia);
        }
        for list in &mut backup.checklists {
            list.materia = clean_subject(&list.materia);
            let items = std::mem::take(&mut list.itens);
            list.itens = items.into_iter().map(Item::clean).collect();
        }
        for group in &mut backup.grupos {
            group.nome = clean_subject(&group.nome);
            for subject in &mut group.materias {
                *subject = clean_subject(subject);
            }
        }
        backup.grupos.retain(|g| !g.nome.is_empty());
        for goal in &mut backup.metas {
            goal.materia = clean_subject(&goal.materia);
            if !(1..=MAX_GOAL_HOURS).contains(&goal.horas) {
                return Err(tf!(
                    "a meta de {} é inválida",
                    "the goal for {} is invalid",
                    goal.materia
                ));
            }
        }
        let weekly = backup.cronograma.iter_mut().map(|s| (s, false));
        let monthly = backup.cronograma_mensal.iter_mut().map(|s| (s, true));
        for (slot, monthly) in weekly.chain(monthly) {
            slot.clean();
            if !slot.is_valid() || slot.is_monthly() != monthly {
                return Err(tf!(
                    "um horário de {} é inválido",
                    "a time slot for {} is invalid",
                    slot.materia
                ));
            }
        }
        for (i, record) in backup.registros.iter_mut().enumerate() {
            record.subject = clean_subject(&record.subject);
            record.item = clean_item(&record.item);
            if record.subject.is_empty() || record.seconds > MAX_SECONDS {
                return Err(tf!(
                    "o registro {} tem dados inválidos",
                    "record {} has invalid data",
                    i + 1
                ));
            }
        }
        Ok(backup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"{"versao": 1, "materias": ["  Física  I ", ""], "registros": [
        {"fim": "2026-03-01T14:30:00", "segundos": 1500, "pomodoro_completo": true, "materia": "Física I"}]}"#;

    #[test]
    fn grava_e_le_de_volta() {
        let backup = Backup::parse(VALID).unwrap();
        assert_eq!(backup.materias, ["Física I"]);
        let name = format!("pomodoro-backup-{}.json", std::process::id());
        let path = std::env::temp_dir().join(name);
        backup.save(&path).unwrap();
        let loaded = Backup::load(&path);
        fs::remove_file(&path).unwrap();
        assert_eq!(loaded.unwrap(), backup);
    }

    #[test]
    fn recusa_arquivos_invalidos() {
        for (from, to) in [
            ("\"versao\": 1", "\"versao\": 2"),
            ("1500", "-5"),
            ("1500", "9999999"),
            ("2026-03-01", "2026-13-01"),
            ("\"materia\": \"Física I\"", "\"materia\": \" \""),
            ("]}", ""),
        ] {
            assert!(Backup::parse(&VALID.replace(from, to)).is_err(), "{to}");
        }
    }
}
