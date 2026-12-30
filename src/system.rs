//! Integração com o desktop: notificações, som, diálogos e início automático.
//! Tudo que pode demorar roda em outra thread, para não travar a bandeja.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;
use std::{env, fs, io, thread};

use notify_rust::Notification;
use signal_hook::consts::SIGTERM;
use zbus::zvariant::OwnedValue;

use crate::app::Cmd;
use crate::ipc::Tab;

pub const APP_ID: &str = "pomodoro";
pub const APP_NAME: &str = "Pomodoro";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const AUTHOR: &str = env!("CARGO_PKG_AUTHORS");
const ICON: &str = "pomodoro-chama";
const SOUND: &str = "/usr/share/sounds/freedesktop/stereo/complete.oga";

fn notification(title: &str, body: &str) -> Notification {
    let mut n = Notification::new();
    n.appname(APP_NAME).icon(ICON).summary(title).body(body);
    n
}

pub fn notify(title: &str, body: &str) {
    let n = notification(title, body);
    thread::spawn(move || {
        if let Err(e) = n.show() {
            log::error!(
                "{}",
                tf!(
                    "Falha ao notificar: {e}",
                    "Could not send a notification: {e}"
                )
            );
        }
    });
}

/// Avisa de um erro e o guarda no registro.
pub fn notify_error(title: &str, body: &str) {
    log::error!("{title}: {body}");
    notify(title, body);
}

/// Notifica com um botão que envia `cmd` ao app quando clicado.
pub fn notify_with_action(title: &str, body: &str, button: &str, cmd: Cmd, tx: Sender<Cmd>) {
    let mut n = notification(title, body);
    n.action("iniciar", button);
    thread::spawn(move || match n.show() {
        Ok(handle) => handle.wait_for_action(|action| {
            if action == "iniciar" {
                let _ = tx.send(cmd);
            }
        }),
        Err(e) => log::error!(
            "{}",
            tf!(
                "Falha ao notificar: {e}",
                "Could not send a notification: {e}"
            )
        ),
    });
}

pub fn play_sound() {
    thread::spawn(|| {
        let played = ["pw-play", "paplay"]
            .iter()
            .any(|player| run(Command::new(player).arg(SOUND)).is_ok_and(|s| s.success()));
        if !played {
            log::warn!(
                "{}",
                tf!("Não consegui tocar o som", "Could not play the sound")
            );
        }
    });
}

/// Abre um arquivo no programa padrão.
pub fn open(path: &Path) {
    let path = path.to_owned();
    thread::spawn(move || {
        if !run(Command::new("xdg-open").arg(&path)).is_ok_and(|s| s.success()) {
            notify_error(
                t!("Não consegui abrir o arquivo", "Could not open the file"),
                &path.to_string_lossy(),
            );
        }
    });
}

fn run(command: &mut Command) -> io::Result<std::process::ExitStatus> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
}

/// Pergunta um arquivo com kdialog ou zenity e envia a resposta ao app. Com
/// `save`, pergunta onde salvar, sugerindo esse nome.
pub fn choose_file(save: Option<String>, tx: Sender<Cmd>) {
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Ordering::SeqCst) {
        return; // já há um diálogo na tela
    }
    thread::spawn(move || {
        let home = env::home_dir().unwrap_or_default();
        let start = home.join(save.as_deref().unwrap_or("."));
        let (kdialog, zenity): (_, &[_]) = if save.is_some() {
            ("--getsavefilename", &["--file-selection", "--save"])
        } else {
            ("--getopenfilename", &["--file-selection"])
        };
        let output = Command::new("kdialog")
            .args(["--title", APP_NAME, kdialog])
            .arg(&start)
            .arg(t!(
                "Backup do Pomodoro (*.json)",
                "Pomodoro backup (*.json)"
            ))
            .output()
            .or_else(|_| {
                Command::new("zenity")
                    .args(zenity)
                    .args(["--title", APP_NAME, "--file-filter=*.json"])
                    .arg("--filename")
                    .arg(&start)
                    .output()
            });
        OPEN.store(false, Ordering::SeqCst);
        match output {
            Ok(out) if out.status.success() => {
                let name = out.stdout.strip_suffix(b"\n").unwrap_or(&out.stdout);
                let path = PathBuf::from(OsStr::from_bytes(name));
                let _ = tx.send(match save {
                    Some(_) => Cmd::ExportTo(path),
                    None => Cmd::ImportFrom(path),
                });
            }
            Ok(_) => {} // cancelado
            Err(_) => notify_error(
                t!(
                    "Não consegui abrir a escolha de arquivo",
                    "Could not open the file chooser"
                ),
                t!(
                    "Instale o kdialog ou o zenity.",
                    "Install kdialog or zenity."
                ),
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
            // Pedido normal de encerramento, como ao sair da sessão.
            Ok(status) if status.signal() == Some(SIGTERM) => return,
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

/// Inicia o app da bandeja em segundo plano.
pub fn start_daemon() -> io::Result<()> {
    Command::new(env::current_exe()?)
        .arg("--bandeja")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .process_group(0) // Ctrl+C no terminal fecha só a janela
        .spawn()
        .map(drop)
}

/// Pasta XDG vinda do ambiente, ou `fallback` dentro da home.
pub fn xdg_dir(var: &str, fallback: &str) -> PathBuf {
    env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| env::home_dir().unwrap_or_default().join(fallback))
}

fn autostart_file() -> PathBuf {
    xdg_dir("XDG_CONFIG_HOME", ".config").join(format!("autostart/{APP_ID}.desktop"))
}

pub fn autostart_enabled() -> bool {
    autostart_file().exists()
}

pub fn set_autostart(enabled: bool) -> io::Result<()> {
    let file = autostart_file();
    if !enabled {
        return fs::remove_file(file);
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let exe = env::current_exe()?;
    fs::write(
        file,
        format!(
            "[Desktop Entry]\nType=Application\nName={APP_NAME}\nExec={} --bandeja\nIcon={ICON}\n",
            quote_exec(&exe.to_string_lossy())
        ),
    )
}

/// Aspas no formato exigido pela chave Exec de arquivos .desktop.
fn quote_exec(path: &str) -> String {
    let mut quoted = String::from("\"");
    for c in path.chars() {
        match c {
            // A barra é escapada duas vezes: pela string e pelas aspas.
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                quoted.push_str(r"\\");
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// Traz a janela do app para a frente, mesmo minimizada. No Wayland um programa
/// não pode fazer isso sozinho, então quem faz é o KWin, pelo mesmo serviço que
/// a busca do KDE usa para trocar de janela. Devolve falso fora do KDE.
pub fn raise_window() -> bool {
    match activate_in_kwin() {
        // A janela pode ainda estar abrindo: nesse caso ela já virá na frente.
        Ok(found) => {
            if !found {
                log::info!(
                    "{}",
                    tf!(
                        "A janela conectada ainda não está na tela",
                        "The connected window is not on screen yet"
                    )
                );
            }
            true
        }
        Err(e) => {
            log::warn!(
                "{}",
                tf!(
                    "Não consegui trazer a janela para a frente: {e}",
                    "Could not bring the window to the front: {e}"
                )
            );
            false
        }
    }
}

fn activate_in_kwin() -> zbus::Result<bool> {
    const KWIN: Option<&str> = Some("org.kde.KWin");
    const RUNNER: Option<&str> = Some("org.kde.krunner1");
    type Info = HashMap<String, OwnedValue>;
    // (código, título, ícone, tipo, relevância, outros dados)
    type Match = (String, String, String, i32, f64, Info);

    let bus = zbus::blocking::connection::Builder::session()?
        .method_timeout(Duration::from_secs(2))
        .build()?;
    let reply = bus.call_method(KWIN, "/WindowsRunner", RUNNER, "Match", &APP_NAME)?;
    let matches: Vec<Match> = reply.body().deserialize()?;
    for (code, title, ..) in matches {
        // O código é "0_{uuid}". Outros programas podem ter o mesmo título.
        let Some((_, uuid)) = code.split_once('_').filter(|_| title == APP_NAME) else {
            continue;
        };
        let reply = bus.call_method(KWIN, "/KWin", KWIN, "getWindowInfo", &uuid)?;
        let info: Info = reply.body().deserialize()?;
        let class = info.get("resourceClass");
        if class.and_then(|c| <&str>::try_from(c).ok()) == Some(APP_ID) {
            bus.call_method(KWIN, "/WindowsRunner", RUNNER, "Run", &(&code, ""))?;
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_com_espacos_e_simbolos() {
        assert_eq!(quote_exec("/a b/100%/x"), "\"/a b/100%%/x\"");
        assert_eq!(quote_exec("/a$b"), r#""/a\\$b""#);
    }
}
