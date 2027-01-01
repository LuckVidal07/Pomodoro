// No Windows, um app de janela não abre um terminal junto.
#![cfg_attr(windows, windows_subsystem = "windows")]

// Primeiro, porque os outros módulos usam as macros dele.
#[macro_use]
mod i18n;

mod achievements;
mod agenda;
mod app;
mod backup;
mod cleared;
mod config;
mod fire;
mod history;
mod icon;
mod ipc;
mod logbook;
mod mascot;
mod report;
mod streak;
mod sync;
mod system;
mod theme;
mod timer;
mod tips;
mod tray;
mod window;

use std::error::Error;
use std::fs::{self, File, TryLockError};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use chrono::Local;

use app::{App, Cmd, count};
use config::Config;
use history::{History, format_duration};
use i18n::{Language, Text, pick};
use ipc::{Connection, Tab, Windows};
use system::{APP_ID, APP_NAME, AUTHOR, VERSION, xdg_dir};

const HELP: Text = (
    "\
Pomodoro com janela e ícone na bandeja, com registro de estudo por matéria.

Uso: pomodoro [opção]

  (sem opção)   abre a janela e o ícone na bandeja
  --bandeja     abre só o ícone na bandeja
  --resumo      mostra o estudo de hoje e dos últimos 7 dias
  --ajuda       mostra esta ajuda
  --versao      mostra a versão e o autor

Na bandeja: clique esquerdo mostra a janela, clique do meio inicia ou
pausa e clique direito abre o menu.",
    "\
Pomodoro timer with a window and a tray icon that tracks study time by subject.

Usage: pomodoro [option]

  (no option)   open the window and the tray icon
  --tray        open only the tray icon
  --summary     show study time for today and the last 7 days
  --help        show this help
  --version     show the version and author

In the tray: left click shows the window, middle click starts or pauses,
and right click opens the menu.",
);

fn main() -> ExitCode {
    i18n::set(saved_language());
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !matches!(
        args.first().map(String::as_str),
        None | Some("--bandeja" | "--janela")
    ) {
        system::attach_console();
    }
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => open_window(Tab::Timer),
        ["--bandeja" | "--tray"] => run_tray(),
        // Usado pela bandeja para abrir direto em uma aba.
        ["--janela", tab] => match Tab::from_arg(tab) {
            Some(tab) => open_window(tab),
            None => Err(t!("aba desconhecida", "unknown tab").into()),
        },
        ["--resumo" | "--summary"] => print_summary(),
        ["--ajuda" | "--help" | "-h"] => {
            println!("{}", pick(HELP));
            Ok(())
        }
        ["--versao" | "--version" | "-V"] => {
            println!("{APP_ID} {VERSION}");
            println!("{}", tf!("Criado por {AUTHOR}", "Created by {AUTHOR}"));
            Ok(())
        }
        _ => Err(t!(
            "opção desconhecida. Veja --ajuda.",
            "unknown option. See --help."
        )
        .into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}: {e}", t!("Erro", "Error"));
            // Sem efeito antes de o registro começar, como em `--ajuda`.
            log::error!(
                "{}",
                tf!("Encerrado com erro: {e}", "Ended with an error: {e}")
            );
            ExitCode::FAILURE
        }
    }
}

/// O idioma escolhido. Um arquivo ausente ou com erro vale como automático.
fn saved_language() -> Language {
    Config::load(&config_path()).map_or(Language::Auto, |config| config.idioma)
}

fn config_path() -> PathBuf {
    xdg_dir("XDG_CONFIG_HOME", ".config")
        .join(APP_ID)
        .join("config.toml")
}

fn history_path() -> PathBuf {
    xdg_dir("XDG_DATA_HOME", ".local/share")
        .join(APP_ID)
        .join("historico.csv")
}

/// Abre a janela, iniciando antes o app da bandeja se preciso.
fn open_window(tab: Tab) -> Result<(), Box<dyn Error>> {
    logbook::start(t!("janela", "window"));
    let mut connection = Connection::open();
    if connection.is_err() {
        system::start_daemon()?;
        for _ in 0..50 {
            thread::sleep(Duration::from_millis(100));
            connection = Connection::open();
            if connection.is_ok() {
                break;
            }
        }
    }
    let connection =
        connection.map_err(|e| tf!("o app não respondeu: {e}", "the app did not respond: {e}"))?;
    window::run(connection, tab)?;
    log::info!(
        "{}",
        tf!("Janela encerrada normalmente", "Window closed normally")
    );
    Ok(())
}

fn run_tray() -> Result<(), Box<dyn Error>> {
    // A trava vale enquanto `_lock` existir; o sistema a solta se o app cair.
    let _lock = lock_single_instance()?;
    logbook::start(t!("bandeja", "tray"));
    let mut history = History::load(&history_path())?;
    match history.recover() {
        Ok(Some(record)) => {
            let (time, subject) = (format_duration(record.seconds), record.subject);
            log::info!(
                "{}",
                tf!(
                    "Foco recuperado: {time} de {subject}",
                    "Focus recovered: {time} of {subject}"
                )
            );
        }
        Ok(None) => {}
        Err(e) => log::error!(
            "{}",
            tf!(
                "Não consegui recuperar o foco: {e}",
                "Could not recover the focus: {e}"
            )
        ),
    }

    let (tx, rx) = mpsc::channel();
    let windows = Windows::listen(tx.clone())?;

    let app = App::new(config_path(), history, tx.clone());
    let tray = tray::spawn(app, tx)?;

    loop {
        let cmd = match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(cmd) => Some(cmd),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        match cmd {
            Some(Cmd::OpenWindow(tab)) if !windows.show(Some(tab)) => system::open_window(tab),
            Some(Cmd::ShowWindow) if !windows.show(None) => system::open_window(Tab::Timer),
            _ => {}
        }
        let quitting = matches!(cmd, Some(Cmd::Quit));
        let has_window = !windows.is_empty();
        let snapshot = tray.update(|app| {
            app.tick();
            if let Some(cmd) = cmd {
                app.handle(cmd);
            }
            has_window.then(|| app.snapshot())
        });
        match snapshot {
            None => {
                return Err(t!(
                    "a conexão com a bandeja foi encerrada",
                    "the connection to the tray was closed"
                )
                .into());
            }
            Some(Some(snapshot)) => windows.send(snapshot),
            Some(None) => {}
        }
        if quitting {
            log::info!("{}", tf!("Encerrado normalmente", "Closed normally"));
            windows.close_all();
            tray.shutdown().wait();
            break;
        }
    }
    Ok(())
}

fn lock_single_instance() -> Result<File, Box<dyn Error>> {
    let dir = xdg_dir("XDG_RUNTIME_DIR", ".cache");
    fs::create_dir_all(&dir)?;
    let file = File::create(dir.join(format!("{APP_ID}.lock")))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(tf!(
            "o {APP_NAME} já está aberto na bandeja",
            "{APP_NAME} is already open in the tray"
        )
        .into()),
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

fn print_summary() -> Result<(), Box<dyn Error>> {
    let history = History::load(&history_path())?;
    let today = Local::now().date_naive();
    for (title, s) in [
        (t!("Hoje", "Today"), history.summary(today, today)),
        (
            t!("Últimos 7 dias", "Last 7 days"),
            history.last_7_days(today),
        ),
    ] {
        println!(
            "{title}: {}, {}",
            format_duration(s.seconds),
            count(s.pomodoros as u64, "pomodoro", "pomodoros")
        );
        for (subject, seconds) in s.by_subject {
            println!("  {:>6}  {subject}", format_duration(seconds));
        }
    }
    let streak = history.streak(today).days.into();
    println!(
        "{}: {}",
        t!("Ofensiva", "Streak"),
        count(streak, t!("dia", "day"), t!("dias", "days"))
    );
    Ok(())
}
