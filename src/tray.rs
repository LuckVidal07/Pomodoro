//! O ícone na bandeja. Cada sistema tem o seu protocolo, mas os dois mostram o
//! mesmo `Tray`, com o mesmo menu.

#[cfg(unix)]
#[path = "tray/linux.rs"]
mod platform;
#[cfg(windows)]
#[path = "tray/windows.rs"]
mod platform;

pub use platform::*;
