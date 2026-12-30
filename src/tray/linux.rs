//! Bandeja pelo protocolo StatusNotifierItem.

use std::sync::mpsc::Sender;

use ksni::blocking::{Handle, TrayMethods};
pub use ksni::menu::{CheckmarkItem, RadioGroup, RadioItem, StandardItem, Submenu};
pub use ksni::{Icon, MenuItem, ToolTip, Tray};

use crate::app::Cmd;
use crate::system;

/// Tamanhos do ícone: 22/24 px para telas comuns, os demais para as com escala.
pub const ICON_SIZES: [usize; 4] = [22, 24, 48, 64];

/// Mostra o ícone. `quit` recebe `Cmd::Quit` quando o sistema pede para sair.
pub fn spawn<T: Tray>(app: T, quit: Sender<Cmd>) -> Result<Handle<T>, Box<dyn std::error::Error>> {
    system::watch_signals(quit)?;
    // No login, o app pode abrir antes do painel: nesse caso ele espera.
    Ok(app.assume_sni_available(true).spawn()?)
}

/// Em menus D-Bus, "_" marca a tecla de atalho e "__" é o caractere em si.
pub fn escape_label(text: &str) -> String {
    text.replace('_', "__")
}
