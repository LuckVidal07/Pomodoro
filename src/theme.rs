//! Cores do esquema ativo no KDE, lidas do `kdeglobals`. Fora do KDE, ou se
//! faltar alguma cor, valem as do WhiteSur escuro.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Instant, SystemTime};

use crate::system::xdg_dir;
use crate::timer::Phase;

pub type Rgb = [u8; 3];

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub window: Rgb,
    /// Fundo de campos de texto e trilhos.
    pub view: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub on_accent: Rgb,
    /// Fonte escolhida no KDE, se houver.
    pub font: Option<String>,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            window: [54; 3],
            view: [36; 3],
            text: [252; 3],
            muted: [160; 3],
            accent: [49, 91, 239],
            on_accent: [255; 3],
            font: None,
        }
    }
}

impl Theme {
    fn parse(text: &str) -> Self {
        let mut values = HashMap::new();
        let mut group = "";
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                group = line;
            } else if let Some((key, value)) = line.split_once('=') {
                values.insert((group, key), value);
            }
        }
        let default = Self::default();
        let color = |group, key, fallback| {
            values
                .get(&(group, key))
                .and_then(|v| parse_rgb(v))
                .unwrap_or(fallback)
        };
        Self {
            window: color("[Colors:Window]", "BackgroundNormal", default.window),
            view: color("[Colors:View]", "BackgroundNormal", default.view),
            text: color("[Colors:Window]", "ForegroundNormal", default.text),
            muted: color("[Colors:Window]", "ForegroundInactive", default.muted),
            accent: color("[Colors:Selection]", "BackgroundNormal", default.accent),
            on_accent: color("[Colors:Selection]", "ForegroundNormal", default.on_accent),
            font: values
                .get(&("[General]", "font"))
                .and_then(|v| v.split(',').next())
                .filter(|name| !name.is_empty())
                .map(str::to_owned),
        }
    }

    pub fn is_dark(&self) -> bool {
        luma(self.window) < luma(self.text)
    }

    /// Cores de sistema do macOS para cada etapa, nas versões clara e escura.
    pub fn phase(&self, phase: Phase) -> Rgb {
        match (phase, self.is_dark()) {
            (Phase::Focus, true) => [255, 159, 10],
            (Phase::Focus, false) => [205, 92, 0],
            (Phase::ShortBreak, true) => [48, 209, 88],
            (Phase::ShortBreak, false) => [30, 142, 62],
            (Phase::LongBreak, true) => [100, 210, 255],
            (Phase::LongBreak, false) => [0, 122, 190],
        }
    }
}

fn parse_rgb(value: &str) -> Option<Rgb> {
    let mut parts = value.split(',').map(|p| p.trim().parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

fn luma([r, g, b]: Rgb) -> u32 {
    u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b)
}

/// Mistura duas cores: 0.0 devolve `a` e 1.0 devolve `b`.
pub fn mix(a: Rgb, b: Rgb, amount: f32) -> Rgb {
    std::array::from_fn(|i| {
        let (a, b) = (f32::from(a[i]), f32::from(b[i]));
        (a + (b - a) * amount).round() as u8
    })
}

/// Tema atual, relido quando o usuário troca as cores no KDE.
pub struct Watcher {
    path: PathBuf,
    modified: Option<SystemTime>,
    checked: Instant,
    theme: Theme,
}

impl Watcher {
    pub fn new() -> Self {
        let mut watcher = Self {
            path: xdg_dir("XDG_CONFIG_HOME", ".config").join("kdeglobals"),
            modified: None,
            checked: Instant::now(),
            theme: Theme::default(),
        };
        watcher.reload();
        watcher
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Verdadeiro se o tema mudou. Consulta o disco no máximo uma vez por segundo.
    pub fn refresh(&mut self) -> bool {
        if self.checked.elapsed().as_millis() < 900 {
            return false;
        }
        self.checked = Instant::now();
        self.reload()
    }

    fn reload(&mut self) -> bool {
        let modified = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if modified == self.modified {
            return false;
        }
        self.modified = modified;
        let theme = Theme::parse(&fs::read_to_string(&self.path).unwrap_or_default());
        let changed = theme != self.theme;
        self.theme = theme;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_as_cores_do_kde() {
        let t = Theme::parse(
            "[General]\nfont=Inter,10,-1,5\n[Colors:Window]\nBackgroundNormal=245,245,245\n\
             ForegroundNormal=36,36,36\n[Colors:Window][Inactive]\nBackgroundNormal=1,2,3\n\
             [Colors:Selection]\nBackgroundNormal=10, 20, 30\n",
        );
        assert_eq!(t.window, [245; 3]);
        assert_eq!(t.accent, [10, 20, 30]);
        assert_eq!(t.font.as_deref(), Some("Inter"));
        assert!(!t.is_dark());
    }

    #[test]
    fn valores_ausentes_ou_invalidos_usam_o_padrao() {
        let t = Theme::parse("[Colors:Window]\nBackgroundNormal=300,x\nForegroundNormal=\n");
        assert_eq!(t, Theme::default());
        assert!(t.is_dark());
    }

    #[test]
    fn mistura_cores() {
        assert_eq!(mix([0; 3], [200; 3], 0.5), [100; 3]);
        assert_eq!(mix([200; 3], [0; 3], 0.25), [150; 3]);
    }
}
