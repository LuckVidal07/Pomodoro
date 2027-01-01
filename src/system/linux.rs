//! O que é próprio do Linux: serviços do desktop pelo D-Bus e programas do
//! sistema para som, diálogos e fontes.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::mpsc::Sender;
use std::time::{Duration, SystemTime};
use std::{env, fs, io, thread};

use notify_rust::Notification;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use zbus::zvariant::OwnedValue;

use super::{APP_ID, APP_NAME, Font, xdg_dir};
use crate::app::Cmd;
use crate::theme::Theme;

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
            super::open_failed(&path);
        }
    });
}

fn run(command: &mut Command) -> io::Result<ExitStatus> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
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

/// Sem a variável do ambiente, vale `fallback` dentro da home.
pub fn default_dir(_var: &str, fallback: &str) -> PathBuf {
    env::home_dir().unwrap_or_default().join(fallback)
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

/// Pergunta um arquivo com kdialog ou zenity. `None` se a pessoa desistiu.
pub fn ask_file(save: Option<&str>) -> Result<Option<PathBuf>, String> {
    let home = env::home_dir().unwrap_or_default();
    let start = home.join(save.unwrap_or("."));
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
    answer(output)
}

/// Pergunta uma pasta. `None` se a pessoa desistiu.
pub fn ask_folder() -> Result<Option<PathBuf>, String> {
    let home = env::home_dir().unwrap_or_default();
    let output = Command::new("kdialog")
        .args(["--title", APP_NAME, "--getexistingdirectory"])
        .arg(&home)
        .output()
        .or_else(|_| {
            Command::new("zenity")
                .args(["--file-selection", "--directory", "--title", APP_NAME])
                .output()
        });
    answer(output)
}

fn answer(output: io::Result<Output>) -> Result<Option<PathBuf>, String> {
    match output {
        Ok(out) if out.status.success() => {
            let name = out.stdout.strip_suffix(b"\n").unwrap_or(&out.stdout);
            Ok(Some(PathBuf::from(OsStr::from_bytes(name))))
        }
        Ok(_) => Ok(None),
        Err(_) => Err(t!(
            "Instale o kdialog ou o zenity.",
            "Install kdialog or zenity."
        )
        .into()),
    }
}

/// Verdadeiro se a janela recebeu um pedido normal de encerramento, como ao
/// sair da sessão.
pub fn was_asked_to_quit(status: ExitStatus) -> bool {
    status.signal() == Some(SIGTERM)
}

/// Encerra o app direito quando o sistema pede.
pub fn watch_signals(tx: Sender<Cmd>) -> io::Result<()> {
    let mut signals = Signals::new([SIGINT, SIGTERM, SIGHUP])?;
    thread::spawn(move || {
        for signal in signals.forever() {
            log::info!(
                "{}",
                tf!(
                    "O sistema pediu para encerrar (sinal {signal})",
                    "The system asked to quit (signal {signal})"
                )
            );
            let _ = tx.send(Cmd::Quit);
        }
    });
    Ok(())
}

/// Idioma do sistema, como "pt_BR.UTF-8".
pub fn locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| env::var(v).ok())
        .find(|v| !v.is_empty())
        .unwrap_or_default()
}

/// No Linux quem dá o foco é o KWin, então não há o que ceder.
pub fn share_focus() {}

/// A saída no terminal já funciona.
pub fn attach_console() {}

/// Lê o esquema de cores do KDE quando ele muda.
pub struct ThemeSource {
    path: PathBuf,
    modified: Option<SystemTime>,
}

impl ThemeSource {
    /// O painel e as janelas usam o mesmo esquema.
    pub fn new(_panel: bool) -> Self {
        Self {
            path: xdg_dir("XDG_CONFIG_HOME", ".config").join("kdeglobals"),
            modified: None,
        }
    }

    /// `None` se nada mudou desde a última leitura.
    pub fn read(&mut self) -> Option<Theme> {
        let modified = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if modified == self.modified {
            return None;
        }
        self.modified = modified;
        Some(Theme::parse(
            &fs::read_to_string(&self.path).unwrap_or_default(),
        ))
    }
}

/// Fonte normal e em negrito da família, achadas pelo fontconfig.
pub fn fonts(family: Option<&str>) -> Option<[Font; 2]> {
    // No fontconfig, "-" e ":" separam campos e precisam de escape.
    let family = family.unwrap_or("sans-serif");
    let family = family.replace('-', "\\-").replace(':', "\\:");
    Some([font(&family)?, font(&format!("{family}:bold"))?])
}

fn font(pattern: &str) -> Option<Font> {
    let out = Command::new("fc-match")
        .args(["-f", "%{index}\n%{file}", pattern])
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let (index, file) = text.split_once('\n')?;
    let is_font = [".ttf", ".otf", ".ttc"].iter().any(|e| file.ends_with(e));
    let data = fs::read(file).ok().filter(|_| is_font)?;
    // Os bits altos indicam instâncias de fontes variáveis.
    Some((data, index.parse::<u32>().ok()? & 0xffff))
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
