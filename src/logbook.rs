//! Registro de erros em arquivo, para descobrir depois o que deu errado.
//!
//! A bandeja e a janela escrevem no mesmo arquivo. Só há escrita quando algo
//! acontece, e o arquivo nunca passa de um tamanho pequeno. Nomes de matérias
//! ficam de fora, para o registro poder ser mostrado a outra pessoa.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use log::{Level, LevelFilter, Log, Metadata, Record};

use crate::system::{APP_ID, VERSION, xdg_dir};

/// Ao passar disso, o arquivo vira ".antigo" e começa outro.
const MAX_BYTES: u64 = 256 * 1024;

struct Logbook {
    path: PathBuf,
    /// "bandeja" ou "janela".
    role: &'static str,
    /// Última mensagem e quantas vezes ela se repetiu em seguida.
    last: Mutex<(String, u32)>,
}

pub fn path() -> PathBuf {
    xdg_dir("XDG_STATE_HOME", ".local/state")
        .join(APP_ID)
        .join("registro.log")
}

/// Passa a registrar mensagens e falhas internas (`panic`) deste processo.
pub fn start(role: &'static str) {
    let logbook = Logbook {
        path: path(),
        role,
        last: Mutex::default(),
    };
    if log::set_boxed_logger(Box::new(logbook)).is_err() {
        return;
    }
    log::set_max_level(LevelFilter::Info);
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!(
            "{}",
            tf!("Falha interna: {info}", "Internal failure: {info}")
        );
        default(info);
    }));
    log::info!(
        "{}",
        tf!("Início da versão {VERSION}", "Started version {VERSION}")
    );
}

impl Log for Logbook {
    fn enabled(&self, metadata: &Metadata) -> bool {
        // Das bibliotecas, só os problemas.
        let own = metadata.target().split("::").next() == Some(APP_ID);
        metadata.level() <= if own { Level::Info } else { Level::Warn }
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let level = match record.level() {
            Level::Error => t!("ERRO", "ERROR"),
            Level::Warn => t!("AVISO", "WARN"),
            _ => "info",
        };
        // Continuação recuada, para cada anotação começar com a data.
        let text = record.args().to_string().trim().replace('\n', "\n    ");
        let message = format!("{level} {text} ({})", record.target());
        if record.level() <= Level::Warn {
            eprintln!("{message}");
        }
        // Um erro repetido a cada quadro da janela não pode encher o arquivo.
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if last.0 == message {
            last.1 += 1;
            return;
        }
        let mut lines = String::new();
        if last.1 > 0 {
            lines += &self.line(&tf!(
                "(a mensagem anterior se repetiu {}x)",
                "(previous message repeated {}x)",
                last.1
            ));
        }
        lines += &self.line(&message);
        *last = (message, 0);
        // Sem ter onde registrar, resta a saída de erros do sistema.
        if let Err(e) = append(&self.path, &lines, MAX_BYTES) {
            eprintln!("Não consegui gravar o registro: {e}");
        }
    }

    fn flush(&self) {}
}

impl Logbook {
    fn line(&self, message: &str) -> String {
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let pid = std::process::id();
        format!("{now} [{} {pid}] {message}\n", self.role)
    }
}

/// Abre o arquivo a cada escrita: são raras, e assim os dois processos sempre
/// escrevem no arquivo atual, mesmo depois de uma troca.
fn append(path: &Path, lines: &str, max: u64) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    if fs::metadata(path).is_ok_and(|m| m.len() >= max) {
        fs::rename(path, path.with_extension("antigo.log"))?;
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    // No Windows, a pasta do usuário já é fechada aos outros.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(lines.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logbook(name: &str) -> Logbook {
        let dir = std::env::temp_dir().join(format!("pomodoro-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Logbook {
            path: dir.join("registro.log"),
            role: "teste",
            last: Mutex::default(),
        }
    }

    fn write(book: &Logbook, level: Level, target: &str, text: &str) {
        let args = format_args!("{text}");
        let record = Record::builder()
            .level(level)
            .target(target)
            .args(args)
            .build();
        book.log(&record);
    }

    #[test]
    fn junta_repeticoes_e_ignora_detalhes_das_bibliotecas() {
        let book = logbook("repete");
        for _ in 0..5 {
            write(&book, Level::Error, "winit", "quebrou");
        }
        write(&book, Level::Info, "winit::platform", "detalhe");
        write(&book, Level::Info, "pomodoro::app", "etapa");
        let text = fs::read_to_string(&book.path).unwrap();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(lines[0].contains("ERRO quebrou (winit)"));
        assert!(lines[1].contains("se repetiu 4x"));
        assert!(lines[2].contains("info etapa"));
    }

    #[test]
    fn troca_o_arquivo_ao_crescer() {
        let path = logbook("troca").path;
        for text in ["primeira\n", "segunda\n", "terceira\n"] {
            append(&path, text, 12).unwrap();
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "terceira\n");
        let old = fs::read_to_string(path.with_extension("antigo.log")).unwrap();
        assert_eq!(old, "primeira\nsegunda\n");
    }
}
