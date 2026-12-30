//! Agendas limpas nos Ajustes, guardadas para o caso de ter sido sem querer.

use std::path::{Path, PathBuf};
use std::{fs, io};

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use crate::agenda::Slot;
use crate::config::Config;

/// Quantas ficam guardadas de cada agenda.
const KEPT: usize = 5;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cleared {
    pub quando: NaiveDateTime,
    pub mensal: bool,
    /// Já foi restaurada, e estas são as sessões que não couberam.
    #[serde(default)]
    pub sobras: bool,
    pub sessoes: Vec<Slot>,
}

pub fn path(config: &Path) -> PathBuf {
    config.with_file_name("agendas-limpas.json")
}

pub fn load(path: &Path) -> Vec<Cleared> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            log::error!("{}: {e}", path.display());
            return Vec::new();
        }
    };
    serde_json::from_str(&text).unwrap_or_else(|e| {
        log::error!("{}: {e}", path.display());
        // Fica de lado, para a próxima gravação não apagar o que houver nele.
        let _ = fs::rename(path, path.with_extension("json.invalido"));
        Vec::new()
    })
}

pub fn save(path: &Path, list: &[Cleared]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, serde_json::to_vec_pretty(list)?)?;
    fs::rename(temp, path)
}

/// A lista com uma cópia da agenda de agora, a mais nova na frente.
/// Nada se a agenda está vazia.
pub fn with_copy(
    list: &[Cleared],
    config: &Config,
    monthly: bool,
    now: NaiveDateTime,
) -> Option<Vec<Cleared>> {
    let slots = config.agenda_of(monthly);
    if slots.is_empty() {
        return None;
    }
    let mut new = vec![Cleared {
        quando: now,
        mensal: monthly,
        sobras: false,
        sessoes: slots.to_vec(),
    }];
    new.extend_from_slice(list);
    let mut same = 0;
    new.retain(|c| {
        same += usize::from(c.mensal == monthly);
        c.mensal != monthly || same <= KEPT
    });
    Some(new)
}

/// Devolve à agenda as sessões que ainda cabem, sem mexer nas que ela tem.
/// As outras continuam na lista. Falso se não há essa cópia.
pub fn restore(list: &mut Vec<Cleared>, config: &mut Config, when: NaiveDateTime) -> bool {
    let Some(copy) = list.iter_mut().find(|c| c.quando == when) else {
        return false;
    };
    let monthly = copy.mensal;
    copy.sessoes
        .retain(|s| !config.agenda_of(monthly).contains(s) && !config.add_slot(s.clone()));
    copy.sobras = true;
    list.retain(|c| !c.sessoes.is_empty());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minute: u32) -> NaiveDateTime {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        day.and_hms_opt(11, minute, 0).unwrap()
    }

    fn clear(list: &mut Vec<Cleared>, config: &mut Config, monthly: bool, minute: u32) {
        *list = with_copy(list, config, monthly, at(minute)).unwrap();
        config.agenda_mut(monthly).clear();
    }

    fn config() -> Config {
        let mut config = Config {
            materias: vec!["A".into(), "B".into()],
            ..Config::default()
        };
        assert!(config.add_slot(Slot::new(0, 480, 60, "A")));
        assert!(config.add_slot(Slot::new(1, 480, 60, "B")));
        config
    }

    #[test]
    fn limpar_e_restaurar_devolve_tudo() {
        let (mut list, mut config) = (Vec::new(), config());
        let before = config.clone();
        clear(&mut list, &mut config, false, 0);
        assert!(config.cronograma.is_empty());
        assert!(with_copy(&list, &config, false, at(1)).is_none());
        assert!(!restore(&mut list, &mut config, at(9)));
        assert!(restore(&mut list, &mut config, at(0)));
        assert_eq!(config, before);
        assert!(list.is_empty());
    }

    #[test]
    fn o_que_nao_cabe_continua_guardado() {
        let (mut list, mut config) = (Vec::new(), config());
        clear(&mut list, &mut config, false, 0);
        let new = Slot::new(0, 500, 30, "B");
        assert!(config.add_slot(new.clone()));
        assert!(restore(&mut list, &mut config, at(0)));
        assert_eq!(config.cronograma, [new, Slot::new(1, 480, 60, "B")]);
        assert_eq!(list[0].sessoes, [Slot::new(0, 480, 60, "A")]);
        assert!(list[0].sobras);
        config.cronograma.clear();
        assert!(restore(&mut list, &mut config, at(0)));
        assert!(list.is_empty());
        assert_eq!(config.cronograma.len(), 1);
    }

    #[test]
    fn guarda_as_ultimas_de_cada_agenda() {
        let (mut list, mut config) = (Vec::new(), config());
        let mut monthly = Slot::new(0, 480, 60, "A");
        monthly.dia = "2027-01-04".into();
        assert!(config.add_slot(monthly));
        clear(&mut list, &mut config, true, 0);
        for minute in 1..=KEPT as u32 + 2 {
            config.add_slot(Slot::new(2, 480, 60, "A"));
            clear(&mut list, &mut config, false, minute);
        }
        assert_eq!(list.iter().filter(|c| !c.mensal).count(), KEPT);
        assert_eq!(list.iter().filter(|c| c.mensal).count(), 1);
        assert_eq!(list[0].quando, at(KEPT as u32 + 2));
    }

    #[test]
    fn grava_le_e_poe_de_lado_o_arquivo_estragado() {
        let dir = std::env::temp_dir().join(format!("pomodoro-limpas-{}", std::process::id()));
        let file = path(&dir.join("config.toml"));
        assert!(load(&file).is_empty());
        let list = with_copy(&[], &config(), false, at(0)).unwrap();
        save(&file, &list).unwrap();
        assert_eq!(load(&file), list);
        fs::write(&file, "{").unwrap();
        assert!(load(&file).is_empty());
        assert!(file.with_extension("json.invalido").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
