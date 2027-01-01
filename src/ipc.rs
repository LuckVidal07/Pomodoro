//! Conversa entre o app da bandeja, que guarda o estado, e a janela, que só o
//! mostra: uma mensagem JSON por linha em um socket Unix do próprio usuário.

use std::io::{self, BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use std::{fs, thread};

#[cfg(windows)]
use uds_windows::{UnixListener, UnixStream};

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use crate::agenda::Slot;
use crate::app::Cmd;
use crate::cleared::Cleared;
use crate::config::{Config, Goal};
use crate::history::{ItemTime, format_duration};
use crate::report::{Period, Report};
use crate::streak::Streak;
use crate::sync;
use crate::system::{self, APP_ID, xdg_dir};
use crate::timer::Phase;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tab {
    Timer,
    Agenda,
    Stats,
    Achievements,
    Tips,
    Settings,
    About,
    /// Os Ajustes, já nas matérias.
    Subjects,
}

impl Tab {
    /// As abas com nome na barra. O Sobre fica à parte, no coração.
    pub const BAR: [Tab; 6] = [
        Tab::Timer,
        Tab::Agenda,
        Tab::Stats,
        Tab::Achievements,
        Tab::Tips,
        Tab::Settings,
    ];
    pub const ALL: [Tab; 7] = [
        Tab::Timer,
        Tab::Agenda,
        Tab::Stats,
        Tab::Achievements,
        Tab::Tips,
        Tab::Settings,
        Tab::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Timer => "Timer",
            Tab::Agenda => t!("Agenda", "Schedule"),
            Tab::Stats => t!("Progresso", "Progress"),
            Tab::Achievements => t!("Conquistas", "Achievements"),
            Tab::Tips => t!("Dicas", "Tips"),
            Tab::Settings | Tab::Subjects => t!("Ajustes", "Settings"),
            Tab::About => t!("Sobre e apoiar", "About and support"),
        }
    }

    /// Nome usado na linha de comando.
    pub fn arg(self) -> &'static str {
        match self {
            Tab::Timer => "timer",
            Tab::Agenda => "agenda",
            Tab::Stats => "estatisticas",
            Tab::Achievements => "conquistas",
            Tab::Tips => "dicas",
            Tab::Settings => "ajustes",
            Tab::About => "sobre",
            Tab::Subjects => "materias",
        }
    }

    pub fn from_arg(arg: &str) -> Option<Self> {
        let tabs = Self::ALL.into_iter().chain([Tab::Subjects]);
        tabs.into_iter().find(|t| t.arg() == arg)
    }
}

/// Da janela para o app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Request {
    Toggle,
    Skip,
    Restart,
    Extend,
    /// Escolha manual: deixa de seguir a agenda.
    SelectSubject(String),
    FollowAgenda(bool),
    /// Tira das conquistas uma matéria que já saiu da lista.
    RemoveMastery(String),
    RestoreMasteries,
    AddSubject(String),
    RemoveSubject(String),
    /// Zero horas remove a meta.
    AddGroup(String),
    /// As matérias do grupo continuam na lista.
    RemoveGroup(String),
    /// Mostra só as matérias de um grupo. Vazio mostra todas.
    FilterGroup(String),
    /// (matéria, grupo)
    SetGroup(String, Option<String>),
    /// (matéria, descrição). Um texto vazio a remove.
    SetNote(String, String),
    /// (matéria, item do checklist)
    AddItem(String, String),
    CheckItem(String, String, bool),
    RemoveItem(String, String),
    /// (matéria, item) que recebe o tempo dos focos. Vazio: nenhum.
    FocusItem(String, String),
    /// (matéria, item, horas)
    SetItemHours(String, String, u32),
    SetGoal(Goal),
    /// Entram as que cabem no cronograma delas, semanal ou mensal.
    AddSlots(Vec<Slot>),
    RemoveSlots(Vec<Slot>),
    /// Troca a primeira sessão pela segunda, se ela couber.
    ChangeSlot(Box<(Slot, Slot)>),
    /// Esvazia o cronograma mensal ou, se falso, o semanal, e guarda uma cópia.
    ClearAgenda(bool),
    /// Devolve a cópia feita nesse instante.
    RestoreAgenda(NaiveDateTime),
    /// Seguir o cronograma mensal ou, se falso, o semanal.
    UseMonthly(bool),
    SetConfig(Box<Config>),
    SetAutostart(bool),
    OpenHistory,
    /// O relatório a mostrar: período e quantos atrás.
    ShowReport(Period, u32),
    OpenLog,
    /// Pergunta a pasta e passa a sincronizar por ela.
    ChooseSyncFolder,
    SyncNow,
    /// Traz também as matérias, os checklists e a agenda dos outros computadores.
    BringLists,
    StopSync,
    /// Os dois perguntam o arquivo antes.
    Export,
    Import,
}

/// Do app para a janela.
#[derive(Debug, Serialize, Deserialize)]
pub enum Event {
    State(Box<Snapshot>),
    /// Muda de aba, a pedido da bandeja.
    Show(Tab),
    Close,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GoalProgress {
    pub goal: Goal,
    pub studied_seconds: u64,
}

impl GoalProgress {
    pub fn target(&self) -> u64 {
        u64::from(self.goal.horas) * 3600
    }

    pub fn missing(&self) -> u64 {
        self.target().saturating_sub(self.studied_seconds)
    }

    /// "faltam 3h20" ou "meta batida".
    pub fn missing_text(&self) -> String {
        match self.missing() {
            0 => t!("meta batida", "goal reached").into(),
            // Arredonda para cima: enquanto faltar algo, não mostra "0min".
            s => tf!("faltam {}", "{} left", format_duration(s.div_ceil(60) * 60)),
        }
    }

    pub fn period(&self) -> &'static str {
        if self.goal.por_semana {
            t!("nesta semana", "this week")
        } else {
            t!("no total", "in total")
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub phase: Phase,
    pub running: bool,
    pub fresh: bool,
    pub remaining_ms: u64,
    pub total_ms: u64,
    pub cycle_position: u32,
    pub config: Config,
    pub config_valid: bool,
    pub autostart: bool,
    /// Com o foco em andamento, como os outros totais.
    pub today_seconds: u64,
    pub today_pomodoros: usize,
    /// Sem o foco em andamento, para a agenda não pular de sessão no meio dele.
    pub today_subjects: Vec<(String, u64)>,
    /// O foco em andamento, da matéria atual.
    pub focus_seconds: u64,
    /// Semana atual, desde segunda-feira.
    pub week_seconds: u64,
    pub week_pomodoros: usize,
    /// Últimos 7 dias.
    pub week_subjects: Vec<(String, u64)>,
    pub report: Report,
    /// Tempo de cada item do checklist já estudado.
    pub items: Vec<ItemTime>,
    pub streak: Streak,
    /// Segundos de cada matéria em todo o histórico, da maior para a menor.
    pub mastery: Vec<(String, u64)>,
    /// Na ordem da lista de matérias.
    pub goals: Vec<GoalProgress>,
    /// Agendas limpas que ainda dá para restaurar, da mais nova para a mais antiga.
    pub cleared: Vec<Cleared>,
    pub sync: sync::Status,
}

/// Tempo estudado de um item do checklist.
pub fn item_seconds(items: &[ItemTime], subject: &str, item: &str) -> u64 {
    let found = items
        .iter()
        .find(|i| i.subject == subject && i.item == item);
    found.map_or(0, |i| i.seconds)
}

fn socket_path() -> PathBuf {
    xdg_dir("XDG_RUNTIME_DIR", ".cache").join(format!("{APP_ID}.sock"))
}

fn write_line(mut stream: &UnixStream, message: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    stream.write_all(&line)
}

/// Janelas conectadas, com um número para cada. Normalmente nenhuma ou uma.
#[derive(Clone, Default)]
pub struct Windows(Arc<Mutex<Vec<(u64, UnixStream)>>>);

impl Windows {
    /// Aceita conexões. Só chame com a trava de instância única em mãos, pois
    /// um socket deixado por uma execução anterior é substituído.
    pub fn listen(tx: Sender<Cmd>) -> io::Result<Self> {
        let path = socket_path();
        match fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let listener = UnixListener::bind(&path)?;
        // No Windows, a pasta do usuário já é fechada aos outros.
        #[cfg(unix)]
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        let windows = Self::default();
        let accepted = windows.clone();
        thread::spawn(move || {
            for (id, stream) in (0..).zip(listener.incoming().flatten()) {
                if let Err(e) = accepted.accept(id, stream, tx.clone()) {
                    log::error!(
                        "{}",
                        tf!(
                            "Falha ao conectar a janela: {e}",
                            "Could not connect the window: {e}"
                        )
                    );
                }
            }
        });
        Ok(windows)
    }

    fn accept(&self, id: u64, stream: UnixStream, tx: Sender<Cmd>) -> io::Result<()> {
        // Uma janela travada não pode segurar o timer.
        stream.set_write_timeout(Some(Duration::from_millis(200)))?;
        let reader = BufReader::new(stream.try_clone()?);
        // Só existe uma janela: se já há uma, ela vem para a frente e a nova
        // desiste. Onde não dá para fazer isso, a nova substitui a anterior.
        if self.show(None) {
            return write_line(&stream, &Event::Close);
        }
        self.close_all();
        self.lock().push((id, stream));
        log::info!("{}", tf!("Janela {id} conectada", "Window {id} connected"));
        let _ = tx.send(Cmd::Refresh);
        let windows = self.clone();
        thread::spawn(move || {
            for line in reader.lines() {
                let Ok(line) = line else { break };
                match serde_json::from_str(&line) {
                    Ok(request) => {
                        let _ = tx.send(Cmd::Window(request));
                    }
                    Err(e) => log::error!(
                        "{}",
                        tf!(
                            "Pedido inválido da janela: {e}",
                            "Invalid request from the window: {e}"
                        )
                    ),
                }
            }
            // Fechou: um novo pedido já deve abrir outra.
            windows.lock().retain(|(other, _)| *other != id);
            log::info!(
                "{}",
                tf!("Janela {id} desconectada", "Window {id} disconnected")
            );
        });
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    pub fn send(&self, snapshot: Snapshot) {
        let event = Event::State(Box::new(snapshot));
        self.lock().retain(|(id, s)| {
            let sent = write_line(s, &event);
            if let Err(e) = &sent {
                log::warn!(
                    "{}",
                    tf!(
                        "A janela {id} parou de responder: {e}",
                        "Window {id} stopped responding: {e}"
                    )
                );
            }
            sent.is_ok()
        });
    }

    /// Traz a janela aberta para a frente, se houver uma e o sistema deixar.
    pub fn show(&self, tab: Option<Tab>) -> bool {
        if self.is_empty() || !system::raise_window() {
            return false;
        }
        if let Some(tab) = tab {
            let event = Event::Show(tab);
            self.lock().retain(|(_, s)| write_line(s, &event).is_ok());
        }
        true
    }

    pub fn close_all(&self) {
        for (_, stream) in self.lock().drain(..) {
            let _ = write_line(&stream, &Event::Close);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<(u64, UnixStream)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Lado da janela.
pub struct Connection {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
}

impl Connection {
    pub fn open() -> io::Result<Self> {
        system::share_focus();
        let writer = UnixStream::connect(socket_path())?;
        Ok(Self {
            reader: BufReader::new(writer.try_clone()?),
            writer,
        })
    }

    /// Espera o próximo evento. Dá erro se o app caiu.
    pub fn next(&mut self) -> io::Result<Event> {
        let mut line = String::new();
        self.reader.read_line(&mut line)?;
        Ok(serde_json::from_str(&line)?)
    }

    pub fn sender(&self) -> io::Result<impl Fn(Request) + 'static> {
        let stream = self.writer.try_clone()?;
        Ok(move |request| {
            // O pedido pode abrir um diálogo, que deve vir na frente.
            system::share_focus();
            // Se o app caiu, a leitura termina e a janela fecha sozinha.
            let _ = write_line(&stream, &request);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horas_que_faltam() {
        let text = |studied_seconds| {
            let goal = Goal {
                materia: "Física".into(),
                horas: 10,
                por_semana: true,
            };
            GoalProgress {
                goal,
                studied_seconds,
            }
            .missing_text()
        };
        assert_eq!(text(0), "faltam 10h");
        assert_eq!(text(24_000), "faltam 3h20");
        assert_eq!(text(35_999), "faltam 1min");
        assert_eq!(text(40_000), "meta batida");
    }
}
