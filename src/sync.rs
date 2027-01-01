//! Troca de arquivos entre computadores por uma pasta que o usuário já
//! sincroniza. Cada computador só escreve no próprio arquivo e soma os dos
//! outros: nunca há dois escrevendo no mesmo lugar.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use std::{env, fs, io};

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use crate::backup::Backup;

const SUFFIX: &str = ".pomodoro.json";
const EVERY: Duration = Duration::from_secs(60);
/// Depois disso, a pasta não está respondendo.
const SLOW: Duration = Duration::from_secs(30);

/// Como cada arquivo estava na última leitura que deu certo.
type Seen = HashMap<String, (Option<SystemTime>, u64)>;

/// O que a janela mostra.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Status {
    /// Vazia se a sincronização está desligada.
    pub folder: String,
    pub last: Option<NaiveDateTime>,
    /// Os outros computadores que usam a pasta.
    pub devices: Vec<String>,
    /// Vazio se está tudo bem.
    pub error: String,
}

pub struct Job {
    folder: PathBuf,
    device: String,
    backup: Backup,
    seen: Seen,
    /// A primeira leitura inclui o próprio arquivo, caso o histórico daqui
    /// tenha se perdido.
    first: bool,
    /// Devolve todos os outros, mesmo sem novidade.
    all: bool,
}

#[derive(Debug)]
pub struct Found {
    /// Computador e conteúdo dos arquivos novos ou alterados.
    pub files: Vec<(String, Backup)>,
    seen: Seen,
    devices: Vec<String>,
    unreadable: Vec<String>,
}

#[derive(Debug)]
pub struct Outcome {
    folder: PathBuf,
    pub all: bool,
    pub found: Result<Found, String>,
}

impl Job {
    /// Lê as novidades. Só grava se não há nenhuma: antes, o app precisa somar
    /// o que chegou.
    pub fn run(self) -> Outcome {
        let found = self.exchange();
        Outcome {
            folder: self.folder,
            all: self.all,
            found,
        }
    }

    fn exchange(&self) -> Result<Found, String> {
        if !self.folder.is_dir() {
            return Err(t!("A pasta não foi encontrada.", "The folder was not found.").into());
        }
        let found = self.read().map_err(|e| {
            tf!(
                "Não consegui ler a pasta: {e}",
                "Could not read the folder: {e}"
            )
        })?;
        if found.files.is_empty() {
            self.write().map_err(|e| {
                tf!(
                    "Não consegui gravar na pasta: {e}",
                    "Could not write to the folder: {e}"
                )
            })?;
        }
        Ok(found)
    }

    fn read(&self) -> io::Result<Found> {
        let mut found = Found {
            files: Vec::new(),
            seen: Seen::new(),
            devices: Vec::new(),
            unreadable: Vec::new(),
        };
        let mut entries: Vec<_> = fs::read_dir(&self.folder)?
            .flatten()
            .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
            .filter(|(name, _)| name.ends_with(SUFFIX) && !name.starts_with('.'))
            .collect();
        entries.sort();
        for (name, path) in entries {
            let device = name.trim_end_matches(SUFFIX).to_string();
            let own = device == self.device;
            if own && (!self.first || self.all) {
                continue;
            }
            if !own {
                found.devices.push(device.clone());
            }
            // Antes da leitura: se mudar no meio dela, a próxima vez relê.
            let look = fs::metadata(&path).map(|m| (m.modified().ok(), m.len()));
            let old = self.seen.get(&name);
            if !self.all && look.as_ref().ok() == old && old.is_some() {
                found.seen.extend(old.map(|o| (name, *o)));
                continue;
            }
            match look.map_err(|e| e.to_string()).and_then(|look| {
                let backup = Backup::load(&path)?;
                Ok((look, backup))
            }) {
                Ok((look, backup)) => {
                    found.seen.insert(name, look);
                    found.files.push((device, backup));
                }
                // Talvez ainda esteja baixando. Tenta de novo na próxima vez.
                Err(_) => found.unreadable.push(device),
            }
        }
        Ok(found)
    }

    fn write(&self) -> io::Result<()> {
        let path = self.folder.join(format!("{}{SUFFIX}", self.device));
        let bytes = self.backup.to_bytes()?;
        // Sem mudança, não faz a nuvem enviar o arquivo de novo.
        if fs::read(&path).is_ok_and(|old| old == bytes) {
            return Ok(());
        }
        let temp = self.folder.join(format!(".{}.tmp", self.device));
        fs::write(&temp, bytes)?;
        fs::rename(&temp, path).inspect_err(|_| {
            let _ = fs::remove_file(&temp);
        })
    }
}

/// O andamento da sincronização no app.
pub struct Sync {
    status: Status,
    device: String,
    seen: Seen,
    first: bool,
    bring: bool,
    next: Instant,
    busy: Option<Instant>,
}

impl Sync {
    pub fn new() -> Self {
        Self {
            status: Status::default(),
            device: String::new(),
            seen: Seen::new(),
            first: true,
            bring: false,
            next: Instant::now(),
            busy: None,
        }
    }

    pub fn status(&self) -> Status {
        let mut status = self.status.clone();
        if !status.folder.is_empty() && self.busy.is_some_and(|b| b.elapsed() > SLOW) {
            status.error = t!("A pasta não responde.", "The folder is not responding.").into();
        }
        status
    }

    /// Há algo a enviar: não espera o próximo minuto.
    pub fn soon(&mut self) {
        self.next = Instant::now();
    }

    /// Na próxima vez, traz também as matérias e a agenda dos outros.
    pub fn bring(&mut self) {
        self.bring = true;
        self.soon();
    }

    /// Acompanha a pasta escolhida. Devolve se é hora de trocar arquivos.
    pub fn is_due(&mut self, folder: &str, now: Instant) -> bool {
        if self.status.folder != folder {
            self.status = Status {
                folder: folder.into(),
                ..Status::default()
            };
            self.seen.clear();
            self.first = true;
            self.next = now;
        }
        !folder.is_empty() && self.busy.is_none() && now >= self.next
    }

    /// `data` é a pasta de dados, onde fica o nome deste computador.
    pub fn job(&mut self, backup: Backup, data: &Path) -> Option<Job> {
        self.next = Instant::now() + EVERY;
        if self.device.is_empty() {
            match device_name(&data.join("dispositivo")) {
                Ok(name) => self.device = name,
                Err(e) => {
                    self.fail(e.to_string());
                    return None;
                }
            }
        }
        self.busy = Some(Instant::now());
        Some(Job {
            folder: PathBuf::from(&self.status.folder),
            device: self.device.clone(),
            backup,
            seen: self.seen.clone(),
            first: self.first,
            all: std::mem::take(&mut self.bring),
        })
    }

    /// Recebe o fim de uma troca. Devolve o que ela trouxe, se ainda vale.
    pub fn finish(&mut self, outcome: Outcome) -> Option<Found> {
        self.busy = None;
        if outcome.folder != Path::new(&self.status.folder) {
            return None;
        }
        match outcome.found {
            Ok(found) => Some(found),
            Err(e) => {
                self.fail(e);
                None
            }
        }
    }

    pub fn is_own(&self, device: &str) -> bool {
        self.device == device
    }

    /// Tudo que chegou já está guardado aqui.
    pub fn done(&mut self, found: Found, now: NaiveDateTime) {
        if !found.files.is_empty() {
            self.soon();
        }
        self.first = false;
        self.seen = found.seen;
        self.status.devices = found.devices.iter().map(|d| host_of(d).into()).collect();
        self.status.last = Some(now);
        if found.unreadable.is_empty() {
            self.status.error.clear();
        } else {
            self.fail(tf!(
                "Não consegui ler o arquivo de {}. Talvez ainda esteja baixando.",
                "Could not read the file from {}. It may still be downloading.",
                found
                    .unreadable
                    .iter()
                    .map(|d| host_of(d))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }

    pub fn fail(&mut self, error: String) {
        if self.status.error != error {
            log::warn!("{}", tf!("Sincronização: {error}", "Sync: {error}"));
            self.status.error = error;
        }
    }
}

/// O nome sem o final sorteado, para mostrar.
fn host_of(device: &str) -> &str {
    device.rsplit_once('-').map_or(device, |(host, _)| host)
}

/// O nome do computador e um final sorteado, que o distingue de outro com o
/// mesmo nome. O final fica guardado em `path`.
fn device_name(path: &Path) -> io::Result<String> {
    let valid = |id: &str| id.len() == 6 && id.chars().all(|c| c.is_ascii_hexdigit());
    let saved = fs::read_to_string(path).map(|s| s.trim().to_string());
    let id = match saved {
        Ok(id) if valid(&id) => id,
        _ => {
            let id = format!("{:06x}", RandomState::new().hash_one(()) & 0xff_ffff);
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(path, &id)?;
            id
        }
    };
    let host: String = host_name()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-')
        .take(30)
        .collect();
    let host = if host.is_empty() { "pc".into() } else { host };
    Ok(format!("{host}-{id}"))
}

fn host_name() -> String {
    if cfg!(windows) {
        return env::var("COMPUTERNAME").unwrap_or_default();
    }
    fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::history::Record;

    fn folder(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("pomodoro-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn backup(seconds: &[u64]) -> Backup {
        let records = seconds.iter().map(|s| Record {
            end: NaiveDateTime::default(),
            seconds: *s,
            completed: true,
            subject: "Física".into(),
            item: String::new(),
        });
        Backup::new(Config::default(), records.collect())
    }

    fn job(folder: &Path, device: &str, seconds: &[u64], seen: &Seen, first: bool) -> Job {
        Job {
            folder: folder.into(),
            device: device.into(),
            backup: backup(seconds),
            seen: seen.clone(),
            first,
            all: false,
        }
    }

    #[test]
    fn cada_um_so_escreve_no_seu_e_le_so_o_que_mudou() {
        let dir = folder("troca");
        let none = Seen::new();
        let found = job(&dir, "a", &[60], &none, true).run().found.unwrap();
        assert!(found.files.is_empty() && found.devices.is_empty());
        // Há novidade: primeiro lê, e só grava na vez seguinte.
        let found = job(&dir, "b", &[90], &none, true).run().found.unwrap();
        assert_eq!(found.files[0], ("a".into(), backup(&[60])));
        assert!(!dir.join("b.pomodoro.json").exists());
        let again = job(&dir, "b", &[60, 90], &found.seen, false).run();
        assert!(again.found.unwrap().files.is_empty());
        let saved = Backup::load(&dir.join("b.pomodoro.json")).unwrap();
        assert_eq!(saved, backup(&[60, 90]));
        // O histórico daqui se perdeu: o próprio arquivo volta, sem ser apagado.
        let found = job(&dir, "b", &[], &none, true).run().found.unwrap();
        assert!(found.files.contains(&("b".into(), backup(&[60, 90]))));
        assert_eq!(found.devices, ["a"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn arquivo_pela_metade_nao_atrapalha_os_outros() {
        let dir = folder("metade");
        fs::write(dir.join("a.pomodoro.json"), "{\"versao\": 1, \"mat").unwrap();
        // Uma exportação na mesma pasta não é de nenhum computador.
        fs::write(dir.join("pomodoro-2026-12-31.json"), "{}").unwrap();
        let found = job(&dir, "b", &[60], &Seen::new(), true).run().found;
        let found = found.unwrap();
        assert_eq!(found.unreadable, ["a"]);
        assert!(found.seen.is_empty() && found.files.is_empty());
        assert!(dir.join("b.pomodoro.json").exists());
        fs::remove_dir_all(&dir).unwrap();
        // Sem a pasta, como com um disco desconectado, nada é criado.
        assert!(
            job(&dir, "b", &[60], &Seen::new(), true)
                .run()
                .found
                .is_err()
        );
        assert!(!dir.exists());
    }

    #[test]
    fn o_nome_do_computador_nao_muda() {
        let dir = folder("nome");
        let path = dir.join("dados/dispositivo");
        let name = device_name(&path).unwrap();
        assert_eq!(device_name(&path).unwrap(), name);
        fs::write(&path, "../../x").unwrap();
        assert!(!device_name(&path).unwrap().contains('/'));
        fs::remove_dir_all(dir).unwrap();
    }
}
