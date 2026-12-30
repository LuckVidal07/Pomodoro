//! Bandeja do Windows, direto na API do sistema. Uma janela invisível recebe os
//! cliques no ícone, e o menu é montado na hora em que é aberto.

use std::error::Error;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CheckMenuRadioItem, CreateIconIndirect, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
    GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, HICON, HMENU, ICONINFO,
    MF_BYCOMMAND, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, PostMessageW,
    PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SetForegroundWindow,
    SetWindowLongPtrW, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_APP,
    WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_ENDSESSION, WM_MBUTTONUP, WM_NULL, WNDCLASSW,
    WS_EX_TOOLWINDOW,
};

use crate::app::Cmd;
use crate::system::wide;

/// Tamanhos do ícone: 16 px na escala de 100%, até 32 px na de 200%.
pub const ICON_SIZES: [usize; 4] = [16, 20, 24, 32];

/// Aviso de clique no ícone.
const CLICKED: u32 = WM_APP + 1;
/// Algo pode ter mudado: atualiza o ícone e a dica.
const REFRESH: u32 = WM_APP + 2;
const SHUTDOWN: u32 = WM_APP + 3;
const ICON_ID: u32 = 1;

// --- O mesmo modelo do `ksni`, que faz esse papel no Linux ---
// Os ícones dos itens existem só lá: os menus do Windows não os mostram.

type Action<T> = Box<dyn Fn(&mut T, ()) + Send>;
type Select<T> = Box<dyn Fn(&mut T, usize, ()) + Send>;

#[allow(dead_code)]
pub trait Tray: Send + Sized + 'static {
    fn id(&self) -> String;
    fn title(&self) -> String;
    fn icon_pixmap(&self) -> Vec<Icon>;
    fn tool_tip(&self) -> ToolTip;
    fn activate(&mut self, x: i32, y: i32, token: Option<String>);
    fn secondary_activate(&mut self, x: i32, y: i32, token: Option<String>);
    fn menu(&self) -> Vec<MenuItem<Self>>;
}

/// Imagem com 4 bytes por ponto: opacidade, vermelho, verde e azul.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    pub width: i32,
    pub height: i32,
    pub data: Vec<u8>,
}

#[derive(Default)]
pub struct ToolTip {
    pub title: String,
    /// Com `<br>` e caracteres especiais escapados.
    pub description: String,
    #[allow(dead_code)]
    pub icon_name: String,
}

#[allow(dead_code)]
pub struct StandardItem<T> {
    pub label: String,
    pub icon_name: String,
    pub enabled: bool,
    pub activate: Action<T>,
}

pub struct CheckmarkItem<T> {
    pub label: String,
    pub checked: bool,
    pub activate: Action<T>,
    pub enabled: bool,
}

#[allow(dead_code)]
#[derive(Default)]
pub struct RadioItem {
    pub label: String,
    pub icon_name: String,
}

pub struct RadioGroup<T> {
    pub selected: usize,
    pub select: Select<T>,
    pub options: Vec<RadioItem>,
}

#[allow(dead_code)]
pub struct Submenu<T> {
    pub label: String,
    pub icon_name: String,
    pub enabled: bool,
    pub submenu: Vec<MenuItem<T>>,
}

pub enum MenuItem<T> {
    Standard(StandardItem<T>),
    Checkmark(CheckmarkItem<T>),
    Radio(RadioGroup<T>),
    Submenu(Submenu<T>),
    Separator,
}

impl<T> Default for StandardItem<T> {
    fn default() -> Self {
        Self {
            label: String::new(),
            icon_name: String::new(),
            enabled: true,
            activate: Box::new(|_, _| {}),
        }
    }
}

impl<T> Default for CheckmarkItem<T> {
    fn default() -> Self {
        Self {
            label: String::new(),
            checked: false,
            activate: Box::new(|_, _| {}),
            enabled: true,
        }
    }
}

impl<T> Default for Submenu<T> {
    fn default() -> Self {
        Self {
            label: String::new(),
            icon_name: String::new(),
            enabled: true,
            submenu: Vec::new(),
        }
    }
}

impl<T> From<StandardItem<T>> for MenuItem<T> {
    fn from(item: StandardItem<T>) -> Self {
        Self::Standard(item)
    }
}

impl<T> From<CheckmarkItem<T>> for MenuItem<T> {
    fn from(item: CheckmarkItem<T>) -> Self {
        Self::Checkmark(item)
    }
}

impl<T> From<RadioGroup<T>> for MenuItem<T> {
    fn from(item: RadioGroup<T>) -> Self {
        Self::Radio(item)
    }
}

impl<T> From<Submenu<T>> for MenuItem<T> {
    fn from(item: Submenu<T>) -> Self {
        Self::Submenu(item)
    }
}

/// Em menus do Windows, "&" marca a tecla de atalho e "&&" é o caractere em si.
pub fn escape_label(text: &str) -> String {
    text.replace('&', "&&")
}

// --- Lado do app ---

pub struct Handle<T> {
    app: Arc<Mutex<T>>,
    /// Zero depois que a bandeja terminou.
    window: Arc<AtomicIsize>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

pub struct Shutdown(Option<JoinHandle<()>>);

impl Shutdown {
    pub fn wait(self) {
        if let Some(thread) = self.0 {
            let _ = thread.join();
        }
    }
}

impl<T: Tray> Handle<T> {
    /// `None` se a bandeja terminou.
    pub fn update<R>(&self, change: impl FnOnce(&mut T) -> R) -> Option<R> {
        if self.window.load(Ordering::SeqCst) == 0 {
            return None;
        }
        let result = change(&mut lock(&self.app));
        self.post(REFRESH);
        Some(result)
    }

    pub fn shutdown(&self) -> Shutdown {
        self.post(SHUTDOWN);
        let mut thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        Shutdown(thread.take())
    }

    fn post(&self, message: u32) {
        let window = self.window.load(Ordering::SeqCst);
        if window != 0 {
            // SAFETY: a mensagem não leva ponteiros; uma janela que já fechou
            // só faz a chamada falhar.
            unsafe { PostMessageW(window as HWND, message, 0, 0) };
        }
    }
}

fn lock<T>(app: &Mutex<T>) -> MutexGuard<'_, T> {
    app.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Mostra o ícone. `quit` recebe `Cmd::Quit` quando o sistema pede para sair.
pub fn spawn<T: Tray>(app: T, quit: Sender<Cmd>) -> Result<Handle<T>, Box<dyn Error>> {
    let app = Arc::new(Mutex::new(app));
    let window = Arc::new(AtomicIsize::new(0));
    let (ready_tx, ready) = channel();
    let (thread_app, thread_window) = (app.clone(), window.clone());
    let thread = thread::spawn(move || {
        let host = Box::new(Host {
            app: thread_app,
            quit,
            // SAFETY: o nome é uma cadeia terminada em zero.
            taskbar_created: unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
            shown: Mutex::new(None),
        });
        // SAFETY: `host` vive nesta função, que só termina depois da janela.
        unsafe { host.run(&thread_window, &ready_tx) };
        thread_window.store(0, Ordering::SeqCst);
    });
    ready.recv()??;
    Ok(Handle {
        app,
        window,
        thread: Mutex::new(Some(thread)),
    })
}

// --- Lado da bandeja, em uma thread própria ---

struct Host<T> {
    app: Arc<Mutex<T>>,
    quit: Sender<Cmd>,
    /// Mensagem enviada quando o painel reinicia e perde os ícones.
    taskbar_created: u32,
    /// O que já está na bandeja, para só mexer nela quando muda.
    shown: Mutex<Option<Shown>>,
}

struct Shown {
    image: Icon,
    tip: String,
    icon: HICON,
}

impl<T: Tray> Host<T> {
    unsafe fn run(&self, shared: &AtomicIsize, ready: &Sender<std::io::Result<()>>) {
        unsafe {
            let class_name = wide("PomodoroTray");
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc::<T>),
                hInstance: instance,
                lpszClassName: class_name.as_ptr(),
                ..zeroed()
            };
            RegisterClassW(&class);
            // Uma janela comum, nunca mostrada: as do tipo "só mensagens" não
            // recebem os avisos de fim de sessão nem de painel reiniciado.
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if window.is_null() {
                let _ = ready.send(Err(std::io::Error::last_os_error()));
                return;
            }
            SetWindowLongPtrW(window, GWLP_USERDATA, std::ptr::from_ref(self) as isize);
            shared.store(window as isize, Ordering::SeqCst);
            self.refresh(window);
            let _ = ready.send(Ok(()));

            let mut message: MSG = zeroed();
            while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        }
    }

    fn shown(&self) -> MutexGuard<'_, Option<Shown>> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    unsafe fn refresh(&self, window: HWND) {
        let (images, tip) = {
            let app = lock(&self.app);
            (app.icon_pixmap(), tip_text(&app.tool_tip()))
        };
        unsafe {
            let wanted = GetSystemMetrics(SM_CXSMICON);
            let best = images.iter().find(|i| i.width >= wanted);
            let Some(image) = best.or(images.last()) else {
                return;
            };
            let mut shown = self.shown();
            if let Some(s) = &*shown
                && s.image == *image
                && s.tip == tip
            {
                return;
            }
            let icon = create_icon(image);
            let mut data = icon_data(window);
            data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
            data.uCallbackMessage = CLICKED;
            data.hIcon = icon;
            // O último lugar fica com o zero que termina o texto.
            let limit = data.szTip.len() - 1;
            for (place, unit) in data.szTip[..limit].iter_mut().zip(tip.encode_utf16()) {
                *place = unit;
            }
            let done = if shown.is_some() {
                Shell_NotifyIconW(NIM_MODIFY, &data) != 0
            } else {
                let added = Shell_NotifyIconW(NIM_ADD, &data) != 0;
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                added && Shell_NotifyIconW(NIM_SETVERSION, &data) != 0
            };
            let old = if done {
                shown.replace(Shown {
                    image: image.clone(),
                    tip,
                    icon,
                })
            } else {
                // No login, o painel pode ainda não existir: tenta de novo na
                // próxima atualização.
                DestroyIcon(icon);
                shown.take()
            };
            if let Some(old) = old {
                DestroyIcon(old.icon);
            }
        }
    }

    unsafe fn open_menu(&self, window: HWND) {
        let items = lock(&self.app).menu();
        let mut actions = Vec::new();
        unsafe {
            let menu = CreatePopupMenu();
            fill_menu(menu, &items, &mut actions);
            let mut at = POINT { x: 0, y: 0 };
            GetCursorPos(&mut at);
            // Sem o foco, o menu não fecharia ao clicar fora dele.
            SetForegroundWindow(window);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
            let chosen = TrackPopupMenuEx(menu, flags, at.x, at.y, window, null());
            PostMessageW(window, WM_NULL, 0, 0);
            DestroyMenu(menu);
            if chosen > 0
                && let Some(action) = actions.get(chosen as usize - 1)
            {
                let mut app = lock(&self.app);
                match action {
                    Chosen::Item(activate) => activate(&mut app, ()),
                    Chosen::Option(select, i) => select(&mut app, *i, ()),
                }
            }
        }
    }
}

/// O que fazer com cada item, na ordem dos códigos dados a eles no menu.
enum Chosen<'a, T> {
    Item(&'a Action<T>),
    Option(&'a (dyn Fn(&mut T, usize, ()) + Send), usize),
}

unsafe fn fill_menu<'a, T>(
    menu: HMENU,
    items: &'a [MenuItem<T>],
    actions: &mut Vec<Chosen<'a, T>>,
) {
    let add = |flags, id: usize, label: &str| {
        // SAFETY: o texto termina em zero e é copiado pelo sistema.
        unsafe { AppendMenuW(menu, flags, id, wide(label).as_ptr()) };
    };
    let state = |enabled: bool, checked: bool| {
        MF_STRING | if enabled { 0 } else { MF_GRAYED } | if checked { MF_CHECKED } else { 0 }
    };
    for item in items {
        match item {
            MenuItem::Separator => add(MF_SEPARATOR, 0, ""),
            MenuItem::Standard(i) => {
                actions.push(Chosen::Item(&i.activate));
                add(state(i.enabled, false), actions.len(), &i.label);
            }
            MenuItem::Checkmark(i) => {
                actions.push(Chosen::Item(&i.activate));
                add(state(i.enabled, i.checked), actions.len(), &i.label);
            }
            MenuItem::Radio(group) => {
                let first = actions.len() + 1;
                for (n, option) in group.options.iter().enumerate() {
                    actions.push(Chosen::Option(&*group.select, n));
                    add(MF_STRING, actions.len(), &option.label);
                }
                if group.selected < group.options.len() {
                    let (first, last) = (first as u32, actions.len() as u32);
                    let checked = first + group.selected as u32;
                    // SAFETY: os códigos são os dos itens recém-criados.
                    unsafe { CheckMenuRadioItem(menu, first, last, checked, MF_BYCOMMAND) };
                }
            }
            MenuItem::Submenu(i) => {
                // SAFETY: o submenu passa a ser do menu, que o destrói junto.
                let submenu = unsafe { CreatePopupMenu() };
                unsafe { fill_menu(submenu, &i.submenu, actions) };
                let flags = state(i.enabled, false) | MF_POPUP;
                add(flags, submenu as usize, &i.label);
            }
        }
    }
}

unsafe extern "system" fn window_proc<T: Tray>(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let host = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Host<T>;
        // Mensagens de criação chegam antes de o ponteiro ser guardado.
        let Some(host) = host.as_ref() else {
            return DefWindowProcW(window, message, wparam, lparam);
        };
        match message {
            CLICKED => match (lparam & 0xffff) as u32 {
                NIN_SELECT => lock(&host.app).activate(0, 0, None),
                WM_MBUTTONUP => lock(&host.app).secondary_activate(0, 0, None),
                WM_CONTEXTMENU => host.open_menu(window),
                _ => {}
            },
            REFRESH => host.refresh(window),
            // O instalador e o Gerenciador de Tarefas pedem para sair assim.
            WM_CLOSE => {
                let _ = host.quit.send(Cmd::Quit);
            }
            // Ao desligar o PC, o app some assim que esta função retorna: dá
            // tempo de o laço principal guardar o foco em andamento.
            WM_ENDSESSION if wparam != 0 => {
                let _ = host.quit.send(Cmd::Quit);
                thread::sleep(Duration::from_secs(1));
            }
            SHUTDOWN => {
                Shell_NotifyIconW(NIM_DELETE, &icon_data(window));
                if let Some(shown) = host.shown().take() {
                    DestroyIcon(shown.icon);
                }
                DestroyWindow(window);
            }
            WM_DESTROY => PostQuitMessage(0),
            m if m == host.taskbar_created => {
                if let Some(shown) = host.shown().take() {
                    DestroyIcon(shown.icon);
                }
                host.refresh(window);
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
        0
    }
}

fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ICON_ID,
        // SAFETY: zero é válido em todos os campos desta estrutura.
        ..unsafe { zeroed() }
    }
}

unsafe fn create_icon(image: &Icon) -> HICON {
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: image.width,
                // Negativo: a primeira linha é a de cima.
                biHeight: -image.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            },
            ..zeroed()
        };
        let mut bits: *mut c_void = null_mut();
        let color = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if color.is_null() || bits.is_null() {
            return null_mut();
        }
        let points = std::slice::from_raw_parts_mut(bits.cast::<u8>(), image.data.len());
        let (from, to) = (image.data.as_chunks().0, points.as_chunks_mut().0);
        for (to, [alpha, red, green, blue]) in to.iter_mut().zip(from) {
            *to = [*blue, *green, *red, *alpha];
        }
        // A máscara é exigida, mas a opacidade da imagem é que vale.
        let empty = vec![0_u8; (image.width as usize).div_ceil(16) * 2 * image.height as usize];
        let mask = CreateBitmap(image.width, image.height, 1, 1, empty.as_ptr().cast());
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        });
        DeleteObject(color);
        DeleteObject(mask);
        icon
    }
}

/// A dica do Windows é texto puro.
fn tip_text(tip: &ToolTip) -> String {
    let description = crate::system::plain_text(&tip.description.replace("<br>", "\n"));
    format!("{}\n{description}", tip.title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dica_vira_texto_puro() {
        let tip = ToolTip {
            title: "Foco 25:00".into(),
            description: "C &amp; D<br>Hoje: 0min".into(),
            ..Default::default()
        };
        assert_eq!(tip_text(&tip), "Foco 25:00\nC & D\nHoje: 0min");
    }

    #[test]
    fn menu_numera_os_itens_na_ordem_das_acoes() {
        let item = |label: &str| StandardItem::<Vec<u8>> {
            label: label.into(),
            activate: Box::new(|v, _| v.push(9)),
            ..Default::default()
        };
        let items = [
            item("a").into(),
            MenuItem::Separator,
            Submenu {
                label: "b".into(),
                submenu: vec![
                    RadioGroup {
                        selected: 1,
                        select: Box::new(|v: &mut Vec<u8>, i, _| v.push(i as u8)),
                        options: vec![RadioItem::default(), RadioItem::default()],
                    }
                    .into(),
                ],
                ..Default::default()
            }
            .into(),
            item("c").into(),
        ];
        let mut actions = Vec::new();
        unsafe {
            let menu = CreatePopupMenu();
            fill_menu(menu, &items, &mut actions);
            DestroyMenu(menu);
        }
        let mut log = Vec::new();
        for action in &actions {
            match action {
                Chosen::Item(f) => f(&mut log, ()),
                Chosen::Option(f, i) => f(&mut log, *i, ()),
            }
        }
        assert_eq!(log, [9, 0, 1, 9]);
    }

    #[test]
    fn cria_o_icone() {
        let image = Icon {
            width: 16,
            height: 16,
            data: vec![255; 16 * 16 * 4],
        };
        unsafe {
            let icon = create_icon(&image);
            assert!(!icon.is_null());
            DestroyIcon(icon);
        }
    }
}
