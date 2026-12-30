//! Idioma da interface. Cada texto fica no código com as duas versões lado a
//! lado, em `t!` (texto fixo) ou `tf!` (com valores), então não há arquivo de
//! tradução a carregar nem texto que possa faltar.

use serde::{Deserialize, Serialize};

/// Texto fixo: `t!("português", "inglês")`.
macro_rules! t {
    ($pt:literal, $en:literal) => {
        if $crate::i18n::english() { $en } else { $pt }
    };
}

/// Como `format!`, com um modelo por idioma e os mesmos valores.
macro_rules! tf {
    ($pt:literal, $en:literal $(, $value:expr)* $(,)?) => {
        if $crate::i18n::english() {
            format!($en $(, $value)*)
        } else {
            format!($pt $(, $value)*)
        }
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// O idioma do sistema.
    #[default]
    Auto,
    Pt,
    En,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::Auto, Language::Pt, Language::En];

    /// Cada idioma aparece no próprio idioma, para ser achado por quem o fala.
    pub fn label(self) -> &'static str {
        match self {
            Language::Auto => t!("Automático", "Automatic"),
            Language::Pt => "Português",
            Language::En => "English",
        }
    }

    /// Nome usado no arquivo de configuração.
    pub fn code(self) -> &'static str {
        match self {
            Language::Auto => "auto",
            Language::Pt => "pt",
            Language::En => "en",
        }
    }

    fn is_english(self) -> bool {
        match self {
            Language::Auto => {
                let vars = ["LC_ALL", "LC_MESSAGES", "LANG"];
                let mut values = vars.iter().filter_map(|v| std::env::var(v).ok());
                !is_portuguese(&values.find(|v| !v.is_empty()).unwrap_or_default())
            }
            Language::Pt => false,
            Language::En => true,
        }
    }
}

fn is_portuguese(locale: &str) -> bool {
    locale.to_lowercase().starts_with("pt")
}

/// Texto em português e em inglês, para tabelas constantes.
pub type Text = (&'static str, &'static str);

pub fn pick((pt, en): Text) -> &'static str {
    if english() { en } else { pt }
}

#[cfg(not(test))]
mod current {
    use std::sync::atomic::{AtomicBool, Ordering};

    static ENGLISH: AtomicBool = AtomicBool::new(false);

    pub fn get() -> bool {
        ENGLISH.load(Ordering::Relaxed)
    }

    pub fn set(on: bool) {
        ENGLISH.store(on, Ordering::Relaxed);
    }
}

/// Nos testes, que rodam em paralelo, cada um tem o seu idioma.
#[cfg(test)]
mod current {
    use std::cell::Cell;

    thread_local!(static ENGLISH: Cell<bool> = const { Cell::new(false) });

    pub fn get() -> bool {
        ENGLISH.get()
    }

    pub fn set(on: bool) {
        ENGLISH.set(on);
    }
}

pub fn english() -> bool {
    current::get()
}

pub fn set(language: Language) {
    current::set(language.is_english());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escolhe_o_texto_do_idioma() {
        let name = "Ana";
        assert_eq!(tf!("Oi, {name}: {}", "Hi, {name}: {}", 1), "Oi, Ana: 1");
        set(Language::En);
        assert_eq!(tf!("Oi, {name}: {}", "Hi, {name}: {}", 1), "Hi, Ana: 1");
        assert_eq!(t!("sim", "yes"), "yes");
        assert_eq!(pick(("sim", "yes")), "yes");
    }

    #[test]
    fn reconhece_o_idioma_do_sistema() {
        assert!(is_portuguese("pt_BR.UTF-8") && is_portuguese("pt_PT"));
        assert!(!is_portuguese("en_US.UTF-8") && !is_portuguese("C") && !is_portuguese(""));
    }
}
