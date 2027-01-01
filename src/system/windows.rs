//! O que é próprio do Windows: avisos, som, diálogos, registro e janelas.

use std::mem::{size_of, zeroed};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::ptr::{null, null_mut};
use std::sync::mpsc::Sender;
use std::{env, fs, io, thread};

use tauri_winrt_notification::Toast;
use windows_registry::CURRENT_USER;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_FILENAME, SND_NODEFAULT};
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::Threading::{
    CREATE_NEW_PROCESS_GROUP, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST,
    OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Shell::{
    BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW,
    SHGetPathFromIDListEx, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, FindWindowExW, GetWindowThreadProcessId, IsIconic,
    SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
};

use super::{APP_NAME, Font, xdg_dir};
use crate::app::Cmd;
use crate::theme::{Rgb, Theme};

/// Desenho do app, usado na janela e nos avisos.
pub const ICON_PNG: &[u8] = include_bytes!("../../pacotes/windows/pomodoro.png");

/// Nome com que o Windows reconhece de quem é um aviso.
const NOTIFIER_ID: &str = "LucasVidal.Pomodoro";
const AUTOSTART_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Texto em UTF-16 terminado em zero, como a API do Windows espera.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Desfaz o escape dos textos preparados para os avisos do Linux.
pub fn plain_text(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Registra o nome e o ícone que aparecem nos avisos.
fn register_notifier() -> io::Result<()> {
    let icon = xdg_dir("XDG_STATE_HOME", "").join("pomodoro\\aviso.png");
    if !icon.exists() {
        if let Some(dir) = icon.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&icon, ICON_PNG)?;
    }
    let key = CURRENT_USER.create(format!(r"Software\Classes\AppUserModelId\{NOTIFIER_ID}"))?;
    key.set_string("DisplayName", APP_NAME)?;
    key.set_string("IconUri", icon.to_string_lossy())?;
    Ok(())
}

fn toast(title: &str, body: &str) -> Toast {
    // O som do app tem ajuste próprio, então o aviso é mudo.
    Toast::new(NOTIFIER_ID)
        .title(title)
        .text1(&plain_text(body))
        .sound(None)
}

/// O aviso é montado já na thread dele, pois não pode trocar de uma para outra.
fn show(build: impl FnOnce() -> Toast + Send + 'static) {
    thread::spawn(move || {
        let registered = register_notifier().map_err(|e| e.to_string());
        let shown = registered.and_then(|()| build().show().map_err(|e| e.to_string()));
        if let Err(e) = shown {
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

pub fn notify(title: &str, body: &str) {
    let (title, body) = (title.to_owned(), body.to_owned());
    show(move || toast(&title, &body));
}

/// Notifica com um botão que envia `cmd` ao app quando clicado.
pub fn notify_with_action(title: &str, body: &str, button: &str, cmd: Cmd, tx: Sender<Cmd>) {
    let cmd = std::sync::Mutex::new(Some(cmd));
    let (title, body, button) = (title.to_owned(), body.to_owned(), button.to_owned());
    show(move || {
        toast(&title, &body)
            .add_button(&button, "iniciar")
            .on_activated(move |action| {
                // Clicar no texto do aviso, fora do botão, só o fecha.
                if action.as_deref() == Some("iniciar")
                    && let Ok(mut cmd) = cmd.lock()
                    && let Some(cmd) = cmd.take()
                {
                    let _ = tx.send(cmd);
                }
                Ok(())
            })
    });
}

pub fn play_sound() {
    thread::spawn(|| {
        let file = windows_dir().join(r"Media\chimes.wav");
        let file = wide(&file.to_string_lossy());
        // SAFETY: o caminho termina em zero e vive até o som acabar.
        let played = unsafe { PlaySoundW(file.as_ptr(), null_mut(), SND_FILENAME | SND_NODEFAULT) };
        if played == 0 {
            log::warn!(
                "{}",
                tf!("Não consegui tocar o som", "Could not play the sound")
            );
        }
    });
}

fn windows_dir() -> PathBuf {
    env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), PathBuf::from)
}

/// Abre um arquivo no programa padrão ou, se não houver um, no Bloco de Notas.
pub fn open(path: &Path) {
    let path = path.to_owned();
    thread::spawn(move || {
        let (verb, file) = (wide("open"), wide(&path.to_string_lossy()));
        // SAFETY: os textos terminam em zero e vivem durante a chamada.
        let code = unsafe {
            ShellExecuteW(
                null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                null(),
                null(),
                SW_SHOW,
            )
        };
        // Até 32 são códigos de erro.
        if code as usize <= 32 && Command::new("notepad.exe").arg(&path).spawn().is_err() {
            super::open_failed(&path);
        }
    });
}

/// Pergunta um arquivo. `None` se a pessoa desistiu.
pub fn ask_file(save: Option<&str>) -> Result<Option<PathBuf>, String> {
    let filter = t!(
        "Backup do Pomodoro (*.json)\0*.json\0",
        "Pomodoro backup (*.json)\0*.json\0"
    );
    let (filter, title) = (wide(filter), wide(APP_NAME));
    let folder = env::home_dir().unwrap_or_default().join("Documents");
    let (folder, extension) = (wide(&folder.to_string_lossy()), wide("json"));
    let mut file = wide(save.unwrap_or_default());
    file.resize(32 * 1024, 0);
    let flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_HIDEREADONLY | OFN_PATHMUSTEXIST;
    // SAFETY: os textos terminam em zero e vivem até o diálogo fechar, e o
    // tamanho informado é o de `file`.
    unsafe {
        let mut dialog = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: file.as_mut_ptr(),
            nMaxFile: file.len() as u32,
            lpstrInitialDir: folder.as_ptr(),
            lpstrTitle: title.as_ptr(),
            lpstrDefExt: extension.as_ptr(),
            Flags: flags,
            ..zeroed()
        };
        let chosen = if save.is_some() {
            dialog.Flags |= OFN_OVERWRITEPROMPT;
            GetSaveFileNameW(&mut dialog)
        } else {
            dialog.Flags |= OFN_FILEMUSTEXIST;
            GetOpenFileNameW(&mut dialog)
        };
        if chosen == 0 {
            // Zero quer dizer que a pessoa cancelou.
            return match CommDlgExtendedError() {
                0 => Ok(None),
                code => Err(format!("{code:#x}")),
            };
        }
    }
    Ok(Some(PathBuf::from(text(&file))))
}

/// Pergunta uma pasta. `None` se a pessoa desistiu.
pub fn ask_folder() -> Result<Option<PathBuf>, String> {
    let title = wide(t!(
        "Escolha uma pasta do OneDrive, do Google Drive ou parecida",
        "Choose a folder in OneDrive, Google Drive or similar"
    ));
    let mut path = vec![0_u16; 32 * 1024];
    // SAFETY: o título e o caminho vivem até o fim do bloco, o tamanho
    // informado é o de `path`, e a lista devolvida é solta uma vez só.
    let found = unsafe {
        // O diálogo precisa do COM nesta thread, que só existe para ele.
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let info = BROWSEINFOW {
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            ..zeroed()
        };
        let list = SHBrowseForFolderW(&info);
        let found = !list.is_null()
            && SHGetPathFromIDListEx(list, path.as_mut_ptr(), path.len() as u32, 0) != 0;
        if !list.is_null() {
            CoTaskMemFree(list.cast());
        }
        if com >= 0 {
            CoUninitialize();
        }
        found
    };
    Ok(found.then(|| PathBuf::from(text(&path))))
}

/// O texto até o primeiro zero.
fn text(units: &[u16]) -> String {
    let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

/// Inicia o app da bandeja em segundo plano.
pub fn start_daemon() -> io::Result<()> {
    Command::new(env::current_exe()?)
        .arg("--bandeja")
        .creation_flags(CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map(drop)
}

/// Pastas do Windows que fazem o papel das XDG.
pub fn default_dir(var: &str, _fallback: &str) -> PathBuf {
    let (var, fallback) = match var {
        "XDG_CONFIG_HOME" | "XDG_DATA_HOME" => ("APPDATA", r"AppData\Roaming"),
        _ => ("LOCALAPPDATA", r"AppData\Local"),
    };
    env::var_os(var).map_or_else(
        || env::home_dir().unwrap_or_default().join(fallback),
        PathBuf::from,
    )
}

pub fn autostart_enabled() -> bool {
    CURRENT_USER
        .open(AUTOSTART_KEY)
        .and_then(|key| key.get_string(APP_NAME))
        .is_ok()
}

pub fn set_autostart(enabled: bool) -> io::Result<()> {
    let key = CURRENT_USER.create(AUTOSTART_KEY)?;
    if enabled {
        let exe = env::current_exe()?;
        key.set_string(APP_NAME, format!("\"{}\" --bandeja", exe.display()))?;
    } else {
        key.remove_value(APP_NAME)?;
    }
    Ok(())
}

/// O Windows não derruba a janela com sinais.
pub fn was_asked_to_quit(_status: ExitStatus) -> bool {
    false
}

/// Traz a janela do app para a frente, mesmo minimizada.
pub fn raise_window() -> bool {
    let title = wide(APP_NAME);
    let own = env::current_exe().ok();
    let mut window = null_mut();
    // SAFETY: o título termina em zero, e uma janela que feche no meio do
    // caminho só faz as chamadas falharem.
    unsafe {
        loop {
            window = FindWindowExW(null_mut(), window, null(), title.as_ptr());
            if window.is_null() {
                // Ainda está abrindo: nesse caso ela já virá na frente.
                return true;
            }
            // Outros programas podem ter o mesmo título.
            let mut process = 0;
            GetWindowThreadProcessId(window, &mut process);
            if own.is_some() && program_of(process) == own {
                if IsIconic(window) != 0 {
                    ShowWindow(window, SW_RESTORE);
                }
                SetForegroundWindow(window);
                return true;
            }
        }
    }
}

unsafe fn program_of(process: u32) -> Option<PathBuf> {
    let mut name = vec![0_u16; 32 * 1024];
    let mut size = name.len() as u32;
    let found = unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return None;
        }
        let found = QueryFullProcessImageNameW(handle, 0, name.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        found
    };
    (found != 0).then(|| PathBuf::from(text(&name)))
}

/// Só o programa em uso pode dar o foco a outro: deixa a bandeja trazer a
/// janela ou um diálogo para a frente.
pub fn share_focus() {
    // SAFETY: não recebe ponteiros.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

/// Um app de janela não escreve no terminal que o abriu sem pedir.
pub fn attach_console() {
    // SAFETY: não recebe ponteiros.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// Idioma da interface do Windows, como "pt-BR".
pub fn locale() -> String {
    let (mut count, mut names) = (0, [0_u16; 512]);
    let mut size = names.len() as u32;
    // SAFETY: o tamanho informado é o de `names`.
    let found = unsafe {
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, names.as_mut_ptr(), &mut size)
    };
    if found == 0 {
        return String::new();
    }
    // Vários nomes separados por zeros: o primeiro é o preferido.
    text(&names)
}

/// Lê o modo claro ou escuro e a cor de destaque do Windows.
pub struct ThemeSource {
    panel: bool,
    last: Option<Theme>,
}

impl ThemeSource {
    /// O Windows tem um modo para o painel e outro para as janelas.
    pub fn new(panel: bool) -> Self {
        Self { panel, last: None }
    }

    /// `None` se nada mudou desde a última leitura.
    pub fn read(&mut self) -> Option<Theme> {
        let mode = if self.panel {
            "SystemUsesLightTheme"
        } else {
            "AppsUseLightTheme"
        };
        let light = CURRENT_USER
            .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|key| key.get_u32(mode))
            .is_ok_and(|on| on == 1);
        let accent = CURRENT_USER
            .open(r"Software\Microsoft\Windows\DWM")
            .and_then(|key| key.get_u32("AccentColor"))
            .ok();
        let theme = theme(light, accent);
        if self.last.as_ref() == Some(&theme) {
            return None;
        }
        self.last = Some(theme.clone());
        Some(theme)
    }
}

/// `accent` vem como 0xAABBGGRR.
fn theme(light: bool, accent: Option<u32>) -> Theme {
    let accent: Rgb = accent.map_or([0, 95, 184], |c| {
        let [r, g, b, _] = c.to_le_bytes();
        [r, g, b]
    });
    let [r, g, b] = accent.map(u32::from);
    let bright = r * 3 + g * 6 + b > 10 * 150;
    let on_accent = if bright { [0; 3] } else { [255; 3] };
    if light {
        Theme {
            window: [243; 3],
            view: [255; 3],
            text: [26; 3],
            muted: [96; 3],
            accent,
            on_accent,
            font: None,
        }
    } else {
        Theme {
            window: [32; 3],
            view: [20; 3],
            text: [255; 3],
            muted: [160; 3],
            accent,
            on_accent,
            font: None,
        }
    }
}

/// Segoe UI, a fonte da interface do Windows.
pub fn fonts(_family: Option<&str>) -> Option<[Font; 2]> {
    let folder = windows_dir().join("Fonts");
    let font = |name| fs::read(folder.join(name)).ok().map(|data| (data, 0));
    Some([font("segoeui.ttf")?, font("segoeuib.ttf")?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tema_segue_o_modo_e_o_destaque() {
        let t = theme(true, Some(0xff_30_20_10));
        assert!(!t.is_dark());
        assert_eq!((t.accent, t.on_accent), ([0x10, 0x20, 0x30], [255; 3]));
        let t = theme(false, Some(0xff_00_ff_ff));
        assert!(t.is_dark());
        assert_eq!(t.on_accent, [0; 3]);
    }

    #[test]
    fn textos_para_a_api() {
        assert_eq!(text(&wide("Estudo á")), "Estudo á");
        assert_eq!(plain_text("a &amp;lt; b &lt;c&gt;"), "a &lt; b <c>");
    }

    #[test]
    fn le_o_idioma_e_as_fontes_do_sistema() {
        assert!(locale().len() >= 2);
        assert!(fonts(None).is_some());
    }

    #[test]
    fn liga_e_desliga_o_inicio_automatico() {
        let before = autostart_enabled();
        set_autostart(true).unwrap();
        assert!(autostart_enabled());
        set_autostart(false).unwrap();
        assert!(!autostart_enabled());
        if before {
            set_autostart(true).unwrap();
        }
    }
}
