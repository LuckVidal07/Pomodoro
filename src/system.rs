//! Integração com o desktop: notificações, som, diálogos e início automático.
//! Tudo que pode demorar roda em outra thread, para não travar a bandeja.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::{env, thread};

use crate::app::Cmd;
use crate::ipc::Tab;

#[cfg(unix)]
#[path = "system/linux.rs"]
mod platform;
#[cfg(windows)]
#[path = "system/windows.rs"]
mod platform;

pub use platform::*;

/// Conteúdo de um arquivo de fonte e a posição dela dentro dele.
pub type Font = (Vec<u8>, u32);

pub const APP_ID: &str = "pomodoro";
pub const APP_NAME: &str = "Pomodoro";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const AUTHOR: &str = env!("CARGO_PKG_AUTHORS");

/// Avisa de um erro e o guarda no registro.
pub fn notify_error(title: &str, body: &str) {
    log::error!("{title}: {body}");
    notify(title, body);
}

fn open_failed(path: &Path) {
    notify_error(
        t!("Não consegui abrir o arquivo", "Could not open the file"),
        &path.to_string_lossy(),
    );
}

/// Pergunta um arquivo e envia a resposta ao app. Com `save`, pergunta onde
/// salvar, sugerindo esse nome.
pub fn choose_file(save: Option<String>, tx: Sender<Cmd>) {
    let answer = if save.is_some() {
        Cmd::ExportTo
    } else {
        Cmd::ImportFrom
    };
    choose(move || ask_file(save.as_deref()), answer, tx);
}

/// Pergunta a pasta por onde sincronizar.
pub fn choose_folder(tx: Sender<Cmd>) {
    choose(ask_folder, Cmd::SyncFolder, tx);
}

fn choose(
    ask: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    cmd: fn(PathBuf) -> Cmd,
    tx: Sender<Cmd>,
) {
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Ordering::SeqCst) {
        return; // já há um diálogo na tela
    }
    thread::spawn(move || {
        let answer = ask();
        OPEN.store(false, Ordering::SeqCst);
        match answer {
            Ok(Some(path)) => {
                let _ = tx.send(cmd(path));
            }
            Ok(None) => {} // cancelado
            Err(e) => notify_error(
                t!(
                    "Não consegui abrir a escolha de arquivo",
                    "Could not open the file chooser"
                ),
                &e,
            ),
        }
    });
}

/// Abre a janela em outro processo: se ela falhar, o timer continua.
pub fn open_window(tab: Tab) {
    thread::spawn(move || {
        let result = env::current_exe()
            .and_then(|exe| Command::new(exe).args(["--janela", tab.arg()]).status());
        let problem = match result {
            Ok(status) if status.success() => return,
            Ok(status) if was_asked_to_quit(status) => return,
            // Mostra também o sinal, se o sistema derrubou a janela.
            Ok(status) => status.to_string(),
            Err(e) => e.to_string(),
        };
        log::error!(
            "{}",
            tf!(
                "A janela terminou com erro: {problem}",
                "The window ended with an error: {problem}"
            )
        );
        notify(
            t!(
                "A janela fechou por um erro",
                "The window closed because of an error"
            ),
            t!(
                "O timer continua na bandeja. Veja Opções > Registro de erros.",
                "The timer is still in the tray. See Options > Error log."
            ),
        );
    });
}

/// Pasta XDG vinda do ambiente ou, sem ela, a de costume do sistema.
pub fn xdg_dir(var: &str, fallback: &str) -> PathBuf {
    env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| default_dir(var, fallback))
}
