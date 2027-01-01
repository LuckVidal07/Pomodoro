//! Estado do app e a sua interface na bandeja.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use chrono::{Local, NaiveDate, NaiveDateTime, Timelike};

use crate::achievements;
use crate::agenda::{self, Planned, Slot, Upcoming};
use crate::backup::Backup;
use crate::cleared::{self, Cleared};
use crate::config::{Config, Item, PRESETS, clean_subject, shorten};
use crate::history::{History, Record, format_duration};
use crate::i18n::{self, Language, pick};
use crate::icon::{self, Glyph, Look};
use crate::ipc::{GoalProgress, Request, Snapshot, Tab, item_seconds};
use crate::logbook;
use crate::report::{Period, Report};
use crate::streak::{Streak, monday_of};
use crate::sync::{Found, Job, Outcome, Sync};
use crate::system;
use crate::theme::Watcher;
use crate::timer::{Phase, Timer};
use crate::tray::{
    CheckmarkItem, Icon, MenuItem, RadioGroup, RadioItem, StandardItem, Submenu, ToolTip, Tray,
    escape_label,
};

/// Foco interrompido antes disso não entra no histórico.
const MIN_PARTIAL: Duration = Duration::from_secs(60);
const EXTRA: Duration = Duration::from_secs(5 * 60);

/// O laço principal chama `tick` a cada segundo: mais que isso é PC suspenso.
const SLEEP_GAP: Duration = Duration::from_secs(20);

/// Quanto a saída espera pela pasta de sincronização.
const QUIT_LIMIT: Duration = Duration::from_secs(2);

const REMINDER_HOUR: u32 = 20;

/// Pedidos enviados ao laço principal por outras threads.
#[derive(Debug)]
pub enum Cmd {
    /// Inicia a etapa, se ela ainda for a mesma de quando o pedido foi criado.
    Start {
        stage: u64,
    },
    /// Aceitou o aviso de um horário do cronograma.
    Study(String),
    /// Pedido vindo da janela.
    Window(Request),
    ExportTo(PathBuf),
    ImportFrom(PathBuf),
    SyncFolder(PathBuf),
    Synced(Box<Outcome>),
    OpenWindow(Tab),
    /// Abre a janela ou, se já estiver aberta, traz para a frente.
    ShowWindow,
    /// Algo mudou pela bandeja: atualiza a janela sem esperar o próximo segundo.
    Refresh,
    Quit,
}

pub struct App {
    config: Config,
    config_path: PathBuf,
    cleared: Vec<Cleared>,
    config_modified: Option<SystemTime>,
    /// Falso se o arquivo tem erro. Nesse caso nunca o sobrescrevemos.
    config_valid: bool,
    history: History,
    timer: Timer,
    /// Parte do foco atual que já foi para o histórico.
    credited: Duration,
    /// Muda a cada troca de etapa, para ignorar cliques em avisos antigos.
    stage: u64,
    tx: Sender<Cmd>,
    /// Dia do último lembrete, para avisar uma vez só.
    reminded: Option<NaiveDate>,
    theme: Watcher,
    /// Última chamada de `tick`.
    ticked: Instant,
    /// Até quando os horários do cronograma já foram verificados.
    agenda_checked: NaiveDateTime,
    /// Último dia visto por `tick`, para dividir um foco à meia-noite.
    day: NaiveDate,
    /// O relatório aberto na janela: período e quantos atrás.
    report: (Period, u32),
    /// Último ícone desenhado, reaproveitado enquanto nada muda.
    drawn: RefCell<Option<(Look, Vec<Icon>)>>,
    sync: Sync,
}

impl App {
    pub fn new(config_path: PathBuf, history: History, tx: Sender<Cmd>) -> Self {
        let mut app = Self {
            timer: Timer::new(Config::default().durations()),
            config: Config::default(),
            config_modified: None,
            config_valid: true,
            cleared: cleared::load(&cleared::path(&config_path)),
            config_path,
            history,
            credited: Duration::ZERO,
            stage: 0,
            tx,
            reminded: None,
            theme: Watcher::new(true),
            ticked: Instant::now(),
            agenda_checked: Local::now().naive_local(),
            day: Local::now().date_naive(),
            report: (Period::Week, 0),
            drawn: RefCell::new(None),
            sync: Sync::new(),
        };
        if app.config_path.exists() {
            app.reload_config();
        } else {
            app.save_config();
        }
        app
    }

    /// Chamado pelo laço principal cerca de uma vez por segundo.
    pub fn tick(&mut self) {
        let now = Instant::now();
        // No Linux o relógio já para com o PC suspenso; no Windows, não. Um
        // salto grande entre duas chamadas é o tempo em que ele dormiu.
        let gap = now.duration_since(std::mem::replace(&mut self.ticked, now));
        if cfg!(windows) && gap > SLEEP_GAP {
            self.timer.discount(gap);
        }
        self.theme.refresh();
        let local = Local::now().naive_local();
        self.split_at_midnight(now, local.date());
        if self.timer.is_finished(now) {
            self.finish_phase(now);
        }
        if self.modified_time() != self.config_modified {
            self.reload_config();
        }
        self.track_focus(now, local);
        self.remind_streak(local);
        self.remind_agenda(local);
        self.follow_agenda();
        self.sync(now);
    }

    /// O estudo feito antes da meia-noite pertence ao dia que acabou.
    fn split_at_midnight(&mut self, now: Instant, today: NaiveDate) {
        let day = std::mem::replace(&mut self.day, today);
        if today > day
            && self.pending(now) >= MIN_PARTIAL
            && let Some(end) = day.and_hms_opt(23, 59, 59)
        {
            self.credit(now, end, false);
        }
    }

    /// Mantém os totais e a cópia em disco em dia com o foco em andamento.
    fn track_focus(&mut self, now: Instant, local: NaiveDateTime) {
        let pending = self.pending(now);
        let record = (pending >= MIN_PARTIAL).then(|| Record {
            end: local,
            seconds: pending.as_secs(),
            completed: false,
            subject: self.config.materia_atual.clone(),
            item: self.config.focus_item().into(),
        });
        // Uma falha de gravação já foi avisada: aqui só tenta de novo, sem
        // repetir o aviso.
        let _ = self.history.retry();
        if let Err(e) = self.history.set_pending(record) {
            log::warn!(
                "{}",
                tf!(
                    "Não consegui guardar o foco em andamento: {e}",
                    "Could not save the focus in progress: {e}"
                )
            );
        }
    }

    /// Avisa quando começa um horário do cronograma.
    fn remind_agenda(&mut self, now: NaiveDateTime) {
        let from = std::mem::replace(&mut self.agenda_checked, now);
        if !self.config.aviso_agenda {
            return;
        }
        for slot in agenda::starting(self.config.agenda(), from, now) {
            let title = tf!("Hora de estudar {}", "Time to study {}", slot.materia);
            let mut body = tf!(
                "Na sua agenda: {}.",
                "On your schedule: {}.",
                slot.time_text()
            );
            // O conteúdo da sessão diz mais que a descrição da matéria.
            let note = Some(slot.conteudo.as_str()).filter(|c| !c.is_empty());
            if let Some(note) = note.or_else(|| self.config.note_of(&slot.materia)) {
                body += &format!("\n{}", escape_markup(&shorten(note, 120)));
            }
            if self.config.som {
                system::play_sound();
            }
            // Com o timer rodando, o botão trocaria a matéria no meio do foco.
            if self.timer.is_running() {
                system::notify(&title, &body);
            } else {
                let cmd = Cmd::Study(slot.materia.clone());
                system::notify_with_action(
                    &title,
                    &body,
                    t!("Começar", "Start"),
                    cmd,
                    self.tx.clone(),
                );
            }
        }
    }

    /// Começa um foco da matéria, se o timer estiver parado.
    fn study(&mut self, subject: String) {
        if self.timer.is_running() || !self.config.materias.contains(&subject) {
            return;
        }
        self.select_subject(subject);
        if self.timer.phase() != Phase::Focus {
            self.skip();
        }
        self.timer.start(Instant::now());
    }

    /// Avisa à noite se a ofensiva vai se perder ou gastar um bloqueio.
    fn remind_streak(&mut self, now: NaiveDateTime) {
        let today = now.date();
        let studying = self.timer.is_running() && self.timer.phase() == Phase::Focus;
        if !self.config.lembrete_ofensiva
            || now.hour() < REMINDER_HOUR
            || self.reminded == Some(today)
            || studying
        {
            return;
        }
        self.reminded = Some(today);
        let streak = self.history.streak(today);
        if streak.days == 0 || streak.done_today {
            return;
        }
        let days = count(streak.days.into(), t!("dia", "day"), t!("dias", "days"));
        let risk = if streak.freezes > 0 {
            t!(
                "Se não der, um bloqueio salva o dia.",
                "If you can't, a freeze will save the day."
            )
        } else {
            t!(
                "Você não tem bloqueios: sem estudo hoje, ela volta a zero.",
                "You have no freezes: without studying today, it goes back to zero."
            )
        };
        system::notify(
            &tf!(
                "Sua ofensiva de {days} está em risco",
                "Your streak of {days} is at risk"
            ),
            &tf!(
                "Um foco ainda hoje já mantém a sequência. {risk}",
                "One focus today is enough to keep it. {risk}"
            ),
        );
    }

    pub fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Start { stage } if stage == self.stage => self.timer.start(Instant::now()),
            Cmd::Start { .. } => {}
            Cmd::Study(subject) => self.study(subject),
            Cmd::Window(request) => self.handle_window(request),
            Cmd::ExportTo(path) => self.export(&path),
            Cmd::ImportFrom(path) => self.import(&path),
            Cmd::SyncFolder(path) => self.set_sync_folder(path.to_string_lossy().into()),
            Cmd::Synced(outcome) => self.synced(*outcome),
            // Tratados no laço principal.
            Cmd::OpenWindow(_) | Cmd::ShowWindow | Cmd::Refresh => {}
            Cmd::Quit => {
                self.credit_partial(Instant::now());
                let _ = self.history.retry();
                self.sync_before_quitting();
            }
        }
    }

    fn handle_window(&mut self, request: Request) {
        match request {
            Request::Toggle => self.toggle(),
            Request::Skip => self.skip(),
            Request::Restart => self.restart(),
            Request::Extend => self.timer.extend(EXTRA),
            Request::SelectSubject(name) => {
                if self.config.materias.contains(&name) {
                    self.choose_subject(name);
                }
            }
            Request::FollowAgenda(on) => self.set_follow(on),
            Request::RemoveMastery(name) => {
                let removed = &mut self.config.conquistas_removidas;
                if !self.config.materias.contains(&name) && !removed.contains(&name) {
                    removed.push(name);
                    self.save_config();
                }
            }
            Request::RestoreMasteries => {
                self.config.conquistas_removidas.clear();
                self.save_config();
            }
            Request::AddSubject(name) => self.add_subject(&name),
            Request::RemoveSubject(name) => self.remove_subject(&name),
            Request::AddGroup(name) => {
                self.config.add_group(&name);
                self.save_config();
            }
            Request::RemoveGroup(name) => {
                self.config.remove_group(&name);
                self.save_config();
            }
            Request::FilterGroup(group) => {
                self.config.set_filter(&group);
                self.save_config();
            }
            Request::SetGroup(subject, group) => {
                self.config.set_group(&subject, group.as_deref());
                self.save_config();
            }
            Request::SetNote(subject, text) => {
                self.config.set_note(&subject, &text);
                self.save_config();
            }
            Request::AddItem(subject, text) => {
                self.config.add_items(&subject, vec![Item::new(&text)]);
                self.save_config();
            }
            Request::CheckItem(subject, text, done) => {
                self.change_items(|config| config.check_item(&subject, &text, done));
            }
            Request::RemoveItem(subject, text) => {
                self.change_items(|config| config.remove_item(&subject, &text));
            }
            Request::FocusItem(subject, text) => {
                self.change_items(|config| config.set_focus_item(&subject, &text));
            }
            Request::SetItemHours(subject, text, hours) => {
                self.config.set_item_hours(&subject, &text, hours);
                self.save_config();
            }
            Request::SetGoal(goal) => {
                self.config.set_goal(goal);
                self.save_config();
            }
            Request::AddSlots(slots) => self.add_slots(slots),
            Request::RemoveSlots(slots) => {
                for monthly in [false, true] {
                    let own = self.config.agenda_mut(monthly);
                    own.retain(|s| !slots.contains(s));
                }
                self.save_config();
            }
            Request::ChangeSlot(change) => {
                let (old, new) = *change;
                if self.config.change_slot(&old, new) {
                    self.save_config();
                }
            }
            Request::ClearAgenda(monthly) => self.clear_agenda(monthly),
            Request::RestoreAgenda(when) => {
                if cleared::restore(&mut self.cleared, &mut self.config, when) {
                    self.save_config();
                    let _ = self.save_cleared(&self.cleared);
                }
            }
            Request::UseMonthly(monthly) => {
                self.use_monthly(monthly);
            }
            Request::SetConfig(config) => self.set_options(*config),
            Request::SetAutostart(on) => set_autostart(on),
            Request::ShowReport(period, back) => self.report = (period, back),
            Request::OpenHistory => self.open_history(),
            Request::OpenLog => system::open(&logbook::path()),
            Request::Export => {
                let name = format!("pomodoro-{}.json", Local::now().format("%Y-%m-%d"));
                system::choose_file(Some(name), self.tx.clone());
            }
            Request::ChooseSyncFolder => system::choose_folder(self.tx.clone()),
            Request::SyncNow => self.sync.soon(),
            Request::BringLists => self.sync.bring(),
            Request::StopSync => self.set_sync_folder(String::new()),
            Request::Import => system::choose_file(None, self.tx.clone()),
        }
    }

    /// Só limpa depois de a cópia estar gravada.
    fn clear_agenda(&mut self, monthly: bool) {
        let now = Local::now().naive_local();
        let Some(list) = cleared::with_copy(&self.cleared, &self.config, monthly, now) else {
            return;
        };
        if self.save_cleared(&list).is_ok() {
            self.cleared = list;
            self.config.agenda_mut(monthly).clear();
            self.save_config();
        }
    }

    fn save_cleared(&self, list: &[Cleared]) -> std::io::Result<()> {
        let result = cleared::save(&cleared::path(&self.config_path), list);
        if let Err(e) = &result {
            system::notify_error(
                t!(
                    "Não consegui guardar a cópia da agenda",
                    "Could not save the schedule copy"
                ),
                &e.to_string(),
            );
        }
        result
    }

    /// Tudo que a janela precisa para se desenhar.
    pub fn snapshot(&self) -> Snapshot {
        let now = Instant::now();
        let today = Local::now().date_naive();
        let week = self.history.last_7_days(today);
        let today_summary = self.history.summary(today, today);
        let this_week = self.history.summary(monday_of(today), today);
        let (period, back) = self.report;
        Snapshot {
            phase: self.timer.phase(),
            running: self.timer.is_running(),
            fresh: self.timer.is_fresh(),
            remaining_ms: self.timer.remaining(now).as_millis() as u64,
            total_ms: self.timer.total().as_millis() as u64,
            cycle_position: self.timer.cycle_position().0,
            config: self.config.clone(),
            config_valid: self.config_valid,
            autostart: system::autostart_enabled(),
            today_seconds: today_summary.seconds,
            today_pomodoros: today_summary.pomodoros,
            today_subjects: self.history.finished(today).by_subject,
            week_seconds: this_week.seconds,
            week_pomodoros: this_week.pomodoros,
            week_subjects: week.by_subject,
            focus_seconds: self.history.pending_seconds(),
            report: Report::new(&self.history, &self.config, period, back, today),
            items: self.history.items(),
            streak: self.history.streak(today),
            mastery: self.history.all_subjects(),
            goals: self.goals(),
            cleared: self.cleared.clone(),
            sync: self.sync.status(),
        }
    }

    // --- Etapas ---

    fn finish_phase(&mut self, now: Instant) {
        let finished = self.timer.phase();
        log::info!(
            "{}",
            tf!(
                "Etapa concluída: {}",
                "Stage finished: {}",
                finished.label()
            )
        );
        let mut extended = None;
        let mut achieved = Vec::new();
        if finished == Phase::Focus {
            let today = Local::now().date_naive();
            let first_today = !self.history.streak(today).done_today;
            let subject = self.config.materia_atual.clone();
            // Os totais de antes não podem incluir este foco.
            self.history.drop_pending();
            let studied = |app: &Self| {
                let all = app.history.all_subjects();
                (
                    app.history.studied(&subject, None),
                    all.iter().map(|(_, seconds)| seconds).sum::<u64>(),
                )
            };
            let before = studied(self);
            self.credit(now, Local::now().naive_local(), true);
            let after = studied(self);
            achieved = achievements::news(&subject, (before.0, after.0), (before.1, after.1));
            extended = first_today.then(|| self.history.streak(today));
        }
        self.timer.complete();
        self.new_stage();
        if self.config.iniciar_automaticamente {
            self.timer.start(now);
        }
        self.announce(finished, extended, &achieved, now);
    }

    fn announce(
        &self,
        finished: Phase,
        extended: Option<Streak>,
        achieved: &[String],
        now: Instant,
    ) {
        if self.config.som {
            system::play_sound();
        }
        let next = self.timer.phase();
        let minutes = self.timer.remaining(now).as_secs() / 60;
        let (title, body) = if finished == Phase::Focus {
            (
                t!("Foco concluído!", "Focus complete!"),
                tf!(
                    "{} de {minutes} min: levante, beba água e descanse a vista.\n{}{}{}",
                    "{}, {minutes} min: stand up, drink water and rest your eyes.\n{}{}{}",
                    next.label(),
                    escape_markup(&self.progress_text()),
                    extended.map_or(String::new(), |s| streak_news(&s)),
                    achieved
                        .iter()
                        .map(|a| format!("\n{}", escape_markup(a)))
                        .collect::<String>()
                ),
            )
        } else {
            (
                t!("Fim da pausa", "Break is over"),
                tf!(
                    "Próximo: {minutes} min de {}.",
                    "Next: {minutes} min of {}.",
                    escape_markup(&self.config.materia_atual)
                ),
            )
        };
        if self.timer.is_running() {
            system::notify(title, &body);
        } else {
            let button = match next {
                Phase::Focus => t!("Iniciar foco", "Start focus"),
                _ => t!("Iniciar pausa", "Start break"),
            };
            let cmd = Cmd::Start { stage: self.stage };
            system::notify_with_action(title, &body, button, cmd, self.tx.clone());
        }
    }

    fn toggle(&mut self) {
        let now = Instant::now();
        // Um clique no instante final não pode "pausar" uma etapa já terminada.
        if self.timer.is_finished(now) {
            self.finish_phase(now);
        } else {
            self.timer.toggle(now);
        }
    }

    fn skip(&mut self) {
        let now = Instant::now();
        // Terminou entre duas verificações: a etapa está completa, não pulada.
        if self.timer.is_finished(now) {
            self.finish_phase(now);
            return;
        }
        self.credit_partial(now);
        self.timer.skip();
        self.new_stage();
    }

    fn restart(&mut self) {
        self.credit_partial(Instant::now());
        self.timer.restart();
        self.new_stage();
    }

    fn new_stage(&mut self) {
        self.credited = Duration::ZERO;
        self.stage += 1;
    }

    // --- Histórico ---

    /// Registra um foco interrompido, se tiver durado o suficiente.
    fn credit_partial(&mut self, now: Instant) {
        if self.pending(now) >= MIN_PARTIAL {
            self.credit(now, Local::now().naive_local(), false);
        }
    }

    /// Estudo do foco atual que ainda não foi para o histórico.
    fn pending(&self, now: Instant) -> Duration {
        if self.timer.phase() != Phase::Focus {
            return Duration::ZERO;
        }
        self.timer.elapsed(now).saturating_sub(self.credited)
    }

    fn credit(&mut self, now: Instant, end: NaiveDateTime, completed: bool) {
        let elapsed = self.timer.elapsed(now);
        let record = Record {
            end,
            seconds: elapsed.saturating_sub(self.credited).as_secs(),
            completed,
            subject: self.config.materia_atual.clone(),
            item: self.config.focus_item().into(),
        };
        self.credited = elapsed;
        if let Err(e) = self.history.add(record) {
            system::notify_error(
                t!(
                    "Não consegui gravar o histórico",
                    "Could not save the history"
                ),
                &e.to_string(),
            );
        }
        self.sync.soon();
    }

    // --- Sincronização ---

    /// Troca arquivos com a pasta em outra thread: se ela for lenta, o timer
    /// não espera.
    fn sync(&mut self, now: Instant) {
        if !self.sync.is_due(&self.config.pasta_sincronia, now) {
            return;
        }
        if let Some(job) = self.sync_job() {
            let tx = self.tx.clone();
            thread::spawn(move || {
                let _ = tx.send(Cmd::Synced(Box::new(job.run())));
            });
        }
    }

    fn sync_job(&mut self) -> Option<Job> {
        let backup = Backup::new(self.config.clone(), self.history.records().to_vec());
        let data = self.history.path().parent().unwrap_or(Path::new("."));
        self.sync.job(backup, data)
    }

    fn synced(&mut self, outcome: Outcome) {
        let all = outcome.all;
        let Some(found) = self.sync.finish(outcome) else {
            return;
        };
        match self.absorb(&found) {
            Ok(0) => {}
            Ok(new) => log::info!(
                "{}",
                tf!(
                    "Sincronização: {new} registros novos",
                    "Sync: {new} new records"
                )
            ),
            // Sem marcar como lidos, para tentar de novo.
            Err(e) => return self.sync.fail(e),
        }
        if all {
            for (_, backup) in &found.files {
                self.add_backup(backup.clone());
            }
        }
        self.sync.done(found, Local::now().naive_local());
    }

    /// Soma o tempo e as marcas do checklist. Devolve quantos registros entraram.
    fn absorb(&mut self, found: &Found) -> Result<usize, String> {
        let mut new = 0;
        for (device, backup) in &found.files {
            let added = self.history.import(backup.registros.clone());
            new += added.map_err(|e| e.to_string())?.len();
            if self.sync.is_own(device) {
                continue;
            }
            let lists = &backup.checklists;
            if self.config.clone().merge_marks(lists) {
                self.change_items(|config| {
                    config.merge_marks(lists);
                });
            }
        }
        Ok(new)
    }

    /// Envia o último foco, sem segurar a saída por mais que uns segundos.
    fn sync_before_quitting(&mut self) {
        self.sync.soon();
        if !self
            .sync
            .is_due(&self.config.pasta_sincronia, Instant::now())
        {
            return;
        }
        // A primeira vez pode trazer novidades, e a segunda é a que grava.
        for _ in 0..2 {
            let Some(job) = self.sync_job() else {
                return;
            };
            let (tx, rx) = channel();
            thread::spawn(move || {
                let _ = tx.send(job.run());
            });
            let Ok(outcome) = rx.recv_timeout(QUIT_LIMIT) else {
                return;
            };
            self.synced(outcome);
        }
    }

    fn set_sync_folder(&mut self, folder: String) {
        self.config.pasta_sincronia = folder;
        self.save_config();
        self.sync.soon();
    }

    // --- Backup ---

    fn export(&self, path: &Path) {
        let records = self.history.records().to_vec();
        let total = count(
            records.len() as u64,
            t!("registro", "record"),
            t!("registros", "records"),
        );
        match Backup::new(self.config.clone(), records).save(path) {
            Ok(()) => system::notify(
                t!("Backup exportado", "Backup exported"),
                &tf!(
                    "{total} em {}",
                    "{total} in {}",
                    escape_markup(&path.to_string_lossy())
                ),
            ),
            Err(e) => system::notify_error(
                t!("Não consegui exportar", "Could not export"),
                &e.to_string(),
            ),
        }
    }

    /// Soma o backup aos dados atuais. Nada do que já existe é apagado.
    fn import(&mut self, path: &Path) {
        match Backup::load(path) {
            Ok(backup) => self.add_backup(backup),
            Err(e) => system::notify_error(
                t!("Não consegui importar", "Could not import"),
                &escape_markup(&e),
            ),
        }
    }

    fn add_backup(&mut self, backup: Backup) {
        let records = match self.history.import(backup.registros) {
            Ok(records) => records,
            Err(e) => {
                system::notify_error(
                    t!("Não consegui importar", "Could not import"),
                    &e.to_string(),
                );
                return;
            }
        };
        let slots = [backup.cronograma, backup.cronograma_mensal].concat();
        let (subjects, goals, groups) = (backup.materias, backup.metas, backup.grupos);
        let (notes, checklists) = (backup.descricoes, backup.checklists);
        let current = &mut self.config.materias;
        let before = current.len();
        for subject in subjects {
            if !current.contains(&subject) {
                current.push(subject);
            }
        }
        let new_subjects = current.len() - before;
        // As metas daqui têm prioridade sobre as do arquivo.
        let current = &mut self.config.metas;
        let before = current.len();
        for goal in goals {
            let exists = current.iter().any(|g| g.materia == goal.materia);
            if !exists && self.config.materias.contains(&goal.materia) {
                current.push(goal);
            }
        }
        let new_goals = current.len() - before;
        let new_slots = slots
            .into_iter()
            .filter(|slot| self.config.add_slot(slot.clone()))
            .count();
        // Só entram em grupos as matérias que aqui ainda não têm um.
        let (before, old_groups) = (self.config.grupos.len(), self.config.grupos.clone());
        for group in groups {
            self.config.add_group(&group.nome);
            for subject in &group.materias {
                if self.config.group_of(subject).is_none() {
                    self.config.set_group(subject, Some(&group.nome));
                }
            }
        }
        let new_groups = self.config.grupos.len() - before;
        let before = self.config.descricoes.len();
        for note in notes {
            if self.config.note_of(&note.materia).is_none() {
                self.config.set_note(&note.materia, &note.texto);
            }
        }
        let new_notes = self.config.descricoes.len() - before;
        let before = self.config.checklists.len();
        for list in checklists {
            if self.config.checklist_of(&list.materia).is_empty() {
                self.config.add_items(&list.materia, list.itens);
            }
        }
        let new_lists = self.config.checklists.len() - before;
        let new_settings =
            new_subjects + new_goals + new_slots + new_groups + new_notes + new_lists;
        if new_settings > 0 || self.config.grupos != old_groups {
            self.save_config();
        }
        let body = if records.is_empty() && new_settings == 0 {
            t!(
                "Tudo que está no arquivo já estava aqui.",
                "Everything in the file was already here."
            )
            .into()
        } else {
            let time = format_duration(records.iter().map(|r| r.seconds).sum());
            let parts = [
                (
                    records.len(),
                    t!("registro", "record"),
                    t!("registros", "records"),
                ),
                (
                    new_subjects,
                    t!("matéria", "subject"),
                    t!("matérias", "subjects"),
                ),
                (
                    new_notes,
                    t!("descrição", "description"),
                    t!("descrições", "descriptions"),
                ),
                (new_lists, "checklist", "checklists"),
                (new_groups, t!("grupo", "group"), t!("grupos", "groups")),
                (new_goals, t!("meta", "goal"), t!("metas", "goals")),
                (
                    new_slots,
                    t!("horário", "time slot"),
                    t!("horários", "time slots"),
                ),
            ];
            let added: Vec<String> = parts
                .into_iter()
                .filter(|(n, ..)| *n > 0)
                .map(|(n, one, many)| count(n as u64, one, many))
                .collect();
            tf!(
                "Novidades: {} ({time} de estudo).",
                "New here: {} ({time} of study).",
                added.join(", ")
            )
        };
        system::notify(t!("Backup importado", "Backup imported"), &body);
    }

    // --- Configuração ---

    fn modified_time(&self) -> Option<SystemTime> {
        fs::metadata(&self.config_path)
            .and_then(|m| m.modified())
            .ok()
    }

    fn reload_config(&mut self) {
        self.config_modified = self.modified_time();
        match Config::load(&self.config_path) {
            Ok(config) => {
                i18n::set(config.idioma);
                self.config_valid = true;
                if config.materia_atual != self.config.materia_atual
                    || config.focus_item() != self.config.focus_item()
                {
                    self.credit_partial(Instant::now());
                }
                self.config = config;
                self.timer.set_durations(self.config.durations());
            }
            Err(e) => {
                self.config_valid = false;
                system::notify_error(
                    t!(
                        "Erro no arquivo de configuração",
                        "Error in the settings file"
                    ),
                    &tf!(
                        "Mantive os valores anteriores.\n{}",
                        "The previous values were kept.\n{}",
                        escape_markup(&e)
                    ),
                );
            }
        }
    }

    fn save_config(&mut self) {
        i18n::set(self.config.idioma);
        if !self.config_valid {
            system::notify_error(
                t!(
                    "Mudança válida só até fechar o app",
                    "Change lasts only until the app closes"
                ),
                t!(
                    "O arquivo de configuração tem um erro. Corrija-o para voltar a salvar.",
                    "The settings file has an error. Fix it to save again."
                ),
            );
            return;
        }
        if let Err(e) = self.config.save(&self.config_path) {
            system::notify_error(
                t!(
                    "Não consegui salvar a configuração",
                    "Could not save the settings"
                ),
                &e.to_string(),
            );
        }
        self.config_modified = self.modified_time();
    }

    fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    /// Escolha do usuário, que vale mais do que a agenda.
    fn choose_subject(&mut self, name: String) {
        self.set_follow(false);
        // De outro grupo, o Timer a esconderia atrás do filtro.
        self.config.show(&name);
        self.select_subject(name);
        self.save_config();
    }

    fn set_follow(&mut self, on: bool) {
        if on != self.config.seguir_agenda {
            self.config.seguir_agenda = on;
            if !on {
                self.config.show(&self.config.materia_atual.clone());
            }
            self.save_config();
            self.follow_agenda();
        }
    }

    /// Troca para a matéria do horário da agenda, mas nunca no meio de um foco.
    fn follow_agenda(&mut self) {
        let in_focus = self.timer.phase() == Phase::Focus && !self.timer.is_fresh();
        if !self.config.seguir_agenda || in_focus {
            return;
        }
        let (plan, minute) = self.day_plan();
        let slot = agenda::current(&plan, minute).map(|p| &p.slot);
        let next = self.upcoming().map(|u| u.slot);
        if let Some(slot) = slot.or(next.filter(|_| plan.is_empty())) {
            self.select_subject(slot.materia.clone());
        }
    }

    fn upcoming(&self) -> Option<Upcoming<'_>> {
        agenda::upcoming(self.config.agenda(), Local::now().date_naive())
    }

    /// Os horários de hoje e o minuto atual do dia.
    fn day_plan(&self) -> (Vec<Planned>, u32) {
        let now = Local::now();
        let today = now.date_naive();
        let studied = self.history.finished(today).by_subject;
        let mut plan = agenda::plan(self.config.agenda(), today, &studied);
        let minute = now.hour() * 60 + now.minute();
        let focus = self.history.pending_seconds();
        agenda::add_focus(&mut plan, minute, &self.config.materia_atual, focus);
        (plan, minute)
    }

    /// O que dizer quando não há horário para seguir hoje.
    fn empty_agenda_text(&self) -> &'static str {
        if self.config.agenda().is_empty() {
            t!("Sua agenda está vazia", "Your schedule is empty")
        } else {
            t!("Nada na agenda de hoje", "Nothing scheduled today")
        }
    }

    /// Liga ou desliga pelo menu, avisando se não há o que seguir.
    fn toggle_follow(&mut self) {
        self.set_follow(!self.config.seguir_agenda);
        if self.config.seguir_agenda && self.day_plan().0.is_empty() {
            let subject = escape_markup(&self.config.materia_atual);
            let body = match self.upcoming() {
                Some(next) => tf!(
                    "{}. Até lá, o foco conta para {subject}.",
                    "{}. Until then, focus time counts toward {subject}.",
                    next.text()
                ),
                None => tf!(
                    "Até ter um horário, o foco conta para {subject}.",
                    "Until there is a time slot, focus time counts toward {subject}."
                ),
            };
            let cmd = Cmd::OpenWindow(Tab::Agenda);
            let title = self.empty_agenda_text();
            system::notify_with_action(
                title,
                &body,
                t!("Montar a agenda", "Set up the schedule"),
                cmd,
                self.tx.clone(),
            );
        }
    }

    fn select_subject(&mut self, name: String) {
        if name != self.config.materia_atual {
            // O tempo até aqui pertence à matéria anterior.
            self.credit_partial(Instant::now());
            self.config.select(name);
            self.save_config();
        }
    }

    /// Muda o checklist. Se o item em foco deixa de ser o mesmo, o tempo até
    /// aqui fica com o anterior.
    fn change_items(&mut self, change: impl FnOnce(&mut Config)) {
        let mut config = self.config.clone();
        change(&mut config);
        if config.focus_item() != self.config.focus_item() {
            self.credit_partial(Instant::now());
        }
        self.config = config;
        self.save_config();
        self.sync.soon();
    }

    fn add_subject(&mut self, name: &str) {
        let name = clean_subject(name);
        if name.is_empty() {
            return;
        }
        if !self.config.materias.contains(&name) {
            self.config.materias.push(name.clone());
            self.config.conquistas_removidas.retain(|s| *s != name);
            // Com um filtro ligado, a nova entra no grupo e continua à vista.
            let group = Some(self.config.filtro_grupo.clone());
            self.config.set_group(&name, group.as_deref());
            self.save_config();
        }
        if !self.config.seguir_agenda {
            self.choose_subject(name);
        }
    }

    /// A lista nunca fica vazia, e o histórico da matéria é mantido.
    fn remove_subject(&mut self, name: &str) {
        let others = self.config.materias.iter().filter(|s| *s != name);
        // De preferência uma do grupo que está no filtro.
        let next = others.min_by_key(|s| !self.config.in_filter(s));
        let Some(next) = next.cloned() else {
            return;
        };
        if self.config.materia_atual == name {
            self.credit_partial(Instant::now());
            self.config.materia_atual = next;
            self.config.show(&self.config.materia_atual.clone());
        }
        self.config.materias.retain(|s| s != name);
        self.config.metas.retain(|g| g.materia != name);
        self.config.set_group(name, None);
        self.config.set_note(name, "");
        self.config.checklists.retain(|c| c.materia != name);
        self.config.cronograma.retain(|s| s.materia != name);
        self.config.cronograma_mensal.retain(|s| s.materia != name);
        self.save_config();
    }

    fn use_monthly(&mut self, monthly: bool) {
        self.config.agenda_mensal = monthly;
        self.save_config();
        self.follow_agenda();
    }

    fn add_slots(&mut self, slots: Vec<Slot>) {
        // Com a agenda em uso vazia, a que recebe sessões passa a valer.
        let unused = self.config.agenda().is_empty();
        for slot in slots {
            let monthly = slot.is_monthly();
            if self.config.add_slot(slot) && unused {
                self.config.agenda_mensal = monthly;
            }
        }
        self.save_config();
    }

    fn goals(&self) -> Vec<GoalProgress> {
        let subjects = self.config.materias.iter();
        subjects.filter_map(|s| self.goal_of(s)).collect()
    }

    fn goal_of(&self, subject: &str) -> Option<GoalProgress> {
        let goal = self.config.metas.iter().find(|g| g.materia == subject)?;
        let since = goal
            .por_semana
            .then(|| monday_of(Local::now().date_naive()));
        Some(GoalProgress {
            studied_seconds: self.history.studied(subject, since),
            goal: goal.clone(),
        })
    }

    /// Aplica os ajustes da janela. As matérias têm pedidos próprios.
    fn set_options(&mut self, new: Config) {
        let new = Config {
            materia_atual: self.config.materia_atual.clone(),
            seguir_agenda: self.config.seguir_agenda,
            conquistas_removidas: self.config.conquistas_removidas.clone(),
            materias: self.config.materias.clone(),
            descricoes: self.config.descricoes.clone(),
            checklists: self.config.checklists.clone(),
            filtro_grupo: self.config.filtro_grupo.clone(),
            grupos: self.config.grupos.clone(),
            metas: self.config.metas.clone(),
            cronograma: self.config.cronograma.clone(),
            cronograma_mensal: self.config.cronograma_mensal.clone(),
            agenda_mensal: self.config.agenda_mensal,
            pasta_sincronia: self.config.pasta_sincronia.clone(),
            ..new
        };
        if let Ok(new) = new.validated()
            && new != self.config
        {
            self.config = new;
            self.timer.set_durations(self.config.durations());
            self.save_config();
        }
    }

    fn open_history(&self) {
        match self.history.ensure_file() {
            Ok(()) => system::open(self.history.path()),
            Err(e) => system::notify_error(
                t!(
                    "Não consegui criar o histórico",
                    "Could not create the history"
                ),
                &e.to_string(),
            ),
        }
    }

    /// O índice seguinte aos modelos é o ritmo personalizado.
    fn apply_preset(&mut self, index: usize) {
        let pace = match PRESETS.get(index) {
            Some(p) => [p.1, p.2, p.3],
            None => self.config.custom_pace(),
        };
        self.config.set_pace(pace);
        self.timer.set_durations(self.config.durations());
        self.save_config();
    }

    // --- Textos ---

    fn status_text(&self) -> String {
        let left = self.timer.remaining(Instant::now());
        // Arredonda para cima: 25:00 no início e 00:01 no último segundo.
        let seconds = left.as_millis().div_ceil(1000);
        let state = if self.timer.is_running() || self.timer.is_fresh() {
            ""
        } else {
            t!(" (pausado)", " (paused)")
        };
        format!(
            "{} {:02}:{:02}{state}",
            self.timer.phase().label(),
            seconds / 60,
            seconds % 60
        )
    }

    /// Total do dia e, se houver meta, o que falta da matéria atual.
    fn progress_text(&self) -> String {
        let mut text = self.today_text();
        if let Some(goal) = self.goal_of(&self.config.materia_atual) {
            text += &format!(
                "\n{}: {} {}",
                goal.goal.materia,
                goal.missing_text(),
                goal.period()
            );
        }
        text
    }

    fn today_text(&self) -> String {
        let today = Local::now().date_naive();
        let s = self.history.summary(today, today);
        let goal = u64::from(self.config.meta_diaria_min) * 60;
        let goal_text = match goal {
            0 => String::new(),
            g if s.seconds >= g => tf!(
                " (meta de {} batida!)",
                " (goal of {} reached!)",
                format_duration(g)
            ),
            g => tf!(" de {}", " of {}", format_duration(g)),
        };
        tf!(
            "Hoje: {}{goal_text}, {}",
            "Today: {}{goal_text}, {}",
            format_duration(s.seconds),
            count(s.pomodoros as u64, "pomodoro", "pomodoros")
        )
    }

    // --- Submenus ---

    /// Lista de matérias ou, seguindo a agenda, os horários de hoje.
    fn subject_menu(&self) -> MenuItem<Self> {
        let following = self.config.seguir_agenda;
        let (label, mut submenu) = if following {
            self.agenda_items()
        } else {
            let label = tf!("Matéria: {}", "Subject: {}", self.config.materia_atual);
            (label, self.subject_options())
        };
        submenu.extend([
            MenuItem::Separator,
            RadioGroup {
                selected: usize::from(following),
                select: Box::new(|app: &mut Self, i, _| {
                    if (i == 1) != app.config.seguir_agenda {
                        app.toggle_follow();
                        app.send(Cmd::Refresh);
                    }
                }),
                options: vec![
                    radio(t!("Matéria livre", "Free choice")),
                    radio(t!("Seguir agenda", "Follow schedule")),
                ],
            }
            .into(),
            MenuItem::Separator,
            RadioGroup {
                selected: usize::from(self.config.agenda_mensal),
                select: Box::new(|app: &mut Self, i, _| {
                    app.use_monthly(i == 1);
                    app.send(Cmd::Refresh);
                }),
                options: vec![
                    radio(t!("Agenda semanal", "Weekly schedule")),
                    radio(t!("Agenda mensal", "Monthly schedule")),
                ],
            }
            .into(),
            item(
                t!("Abrir a agenda…", "Open the schedule…"),
                "view-calendar",
                |app| {
                    app.send(Cmd::OpenWindow(Tab::Agenda));
                },
            ),
            item(
                t!("Gerenciar matérias…", "Manage subjects…"),
                "document-edit",
                |app| {
                    app.send(Cmd::OpenWindow(Tab::Subjects));
                },
            ),
        ]);
        Submenu {
            label: escape_label(&label),
            icon_name: if following {
                "view-calendar".into()
            } else {
                "applications-education".into()
            },
            submenu,
            ..Default::default()
        }
        .into()
    }

    /// Os itens da matéria atual, para marcar sem abrir a janela.
    fn checklist_menu(&self) -> MenuItem<Self> {
        let subject = &self.config.materia_atual;
        let items = self.config.checklist_of(subject);
        let mut submenu: Vec<_> = items
            .iter()
            .map(|item| {
                let (subject, text) = (subject.clone(), item.texto.clone());
                let done = item.feito;
                check(&shorten(&item.title(), 60), done, move |app| {
                    app.change_items(|config| config.check_item(&subject, &text, !done));
                })
            })
            .collect();
        if !submenu.is_empty() {
            submenu.push(MenuItem::Separator);
        }
        let open: Vec<String> = items
            .iter()
            .filter(|i| !i.feito)
            .map(|i| i.texto.clone())
            .collect();
        if !open.is_empty() {
            submenu.push(self.focus_item_menu(open));
        }
        submenu.push(item(
            t!("Editar no Timer…", "Edit in the Timer…"),
            "document-edit",
            |app| {
                app.send(Cmd::OpenWindow(Tab::Timer));
            },
        ));
        Submenu {
            label: self.config.checklist_title(subject),
            icon_name: "view-task".into(),
            submenu,
            ..Default::default()
        }
        .into()
    }

    /// Em qual item do checklist o foco conta, além da matéria.
    fn focus_item_menu(&self, open: Vec<String>) -> MenuItem<Self> {
        let subject = self.config.materia_atual.clone();
        let current = self.config.focus_item();
        let whole = t!("Só na matéria", "Subject only");
        let label = match current {
            "" => t!("Contar o foco em um item", "Count focus toward an item").into(),
            text => tf!("Foco em: {}", "Focus on: {}", shorten(text, 50)),
        };
        let times = self.history.items();
        let options = std::iter::once(radio(whole)).chain(open.iter().map(|text| {
            let time = item_seconds(&times, &subject, text);
            let text = shorten(text, 60);
            radio(&match time {
                0 => text,
                time => format!("{text} ({})", format_duration(time)),
            })
        }));
        let options = options.collect();
        let selected = open.iter().position(|t| t == current).map_or(0, |i| i + 1);
        Submenu {
            label: escape_label(&label),
            icon_name: "chronometer".into(),
            submenu: vec![
                RadioGroup {
                    selected,
                    select: Box::new(move |app: &mut Self, i, _| {
                        let text = i.checked_sub(1).and_then(|i| open.get(i));
                        let text = text.map_or("", String::as_str);
                        app.change_items(|config| config.set_focus_item(&subject, text));
                        app.send(Cmd::Refresh);
                    }),
                    options,
                }
                .into(),
            ],
            ..Default::default()
        }
        .into()
    }

    /// Título e linhas do menu ao seguir a agenda.
    fn agenda_items(&self) -> (String, Vec<MenuItem<Self>>) {
        let subject = &self.config.materia_atual;
        let (plan, minute) = self.day_plan();
        let mut items: Vec<_> = agenda::lines(&plan, minute)
            .iter()
            .map(|line| info(line))
            .collect();
        let extra = tf!(
            "O foco conta para {subject}",
            "Focus time counts toward {subject}"
        );
        let label = match agenda::current(&plan, minute) {
            Some(planned) => {
                // Um foco já começado termina na matéria em que começou.
                if planned.slot.materia != *subject {
                    items.push(info(&tf!(
                        "Este foco continua em {subject}",
                        "This focus stays on {subject}"
                    )));
                }
                tf!("Agenda: {subject}", "Schedule: {subject}")
            }
            None if plan.is_empty() => {
                items.push(info(self.empty_agenda_text()));
                if let Some(next) = self.upcoming() {
                    let title = shorten(&next.slot.title(), 60);
                    items.push(info(&format!("{}, {title}", next.text())));
                }
                items.push(info(&extra));
                t!("Agenda: nada hoje", "Schedule: nothing today").into()
            }
            None => {
                items.push(info(&extra));
                t!("Agenda: concluída hoje", "Schedule: done for today").into()
            }
        };
        (label, items)
    }

    /// As matérias, com um submenu para cada grupo.
    fn subject_options(&self) -> Vec<MenuItem<Self>> {
        let current = &self.config.materia_atual;
        let sections = self.config.subjects_by_group().into_iter();
        sections
            .map(|(group, subjects)| {
                let selected = subjects.iter().position(|s| *s == current);
                let names: Vec<String> = subjects.into_iter().cloned().collect();
                let options = names
                    .iter()
                    .map(|s| match self.goal_of(s) {
                        Some(goal) => radio(&format!("{s} ({})", goal.missing_text())),
                        None => radio(s),
                    })
                    .collect();
                let radios = RadioGroup {
                    // Fora da lista: nenhuma marcada neste grupo.
                    selected: selected.unwrap_or(usize::MAX),
                    select: Box::new(move |app: &mut Self, i, _| {
                        if let Some(name) = names.get(i) {
                            app.choose_subject(name.clone());
                            app.send(Cmd::Refresh);
                        }
                    }),
                    options,
                };
                let Some(group) = group else {
                    return radios.into();
                };
                let label = match selected {
                    Some(_) => format!("{group}: {current}"),
                    None => group.into(),
                };
                Submenu {
                    label: escape_label(&label),
                    icon_name: "folder".into(),
                    submenu: vec![radios.into()],
                    ..Default::default()
                }
                .into()
            })
            .collect()
    }

    /// Linha da agenda na dica do ícone. Vazia no modo livre.
    fn agenda_tip(&self) -> String {
        if !self.config.seguir_agenda {
            return String::new();
        }
        let (plan, minute) = self.day_plan();
        let text = match agenda::current(&plan, minute) {
            Some(p) if p.slot.materia == self.config.materia_atual => p.status_text(minute),
            Some(p) => tf!(
                "Depois deste foco: {}",
                "After this focus: {}",
                p.slot.materia
            ),
            None if plan.is_empty() => match self.upcoming() {
                Some(next) => next.text(),
                None => self.empty_agenda_text().into(),
            },
            None => t!("Agenda de hoje concluída", "Today's schedule is done").into(),
        };
        format!("{}<br>", escape_markup(&text))
    }

    fn rhythm_menu(&self) -> MenuItem<Self> {
        let selected = self.config.preset().unwrap_or(PRESETS.len());
        let mut options: Vec<RadioItem> = PRESETS
            .iter()
            .map(|(name, focus, short, _)| radio(&format!("{} ({focus}/{short})", pick(*name))))
            .collect();
        let [focus, short, _] = self.config.custom_pace();
        options.push(radio(&tf!(
            "Personalizado ({focus}/{short})",
            "Custom ({focus}/{short})"
        )));
        Submenu {
            label: t!("Ritmo", "Pace").into(),
            icon_name: "chronometer".into(),
            submenu: vec![
                RadioGroup {
                    selected,
                    select: Box::new(|app: &mut Self, i, _| {
                        app.apply_preset(i);
                        app.send(Cmd::Refresh);
                    }),
                    options,
                }
                .into(),
                check(
                    t!(
                        "Emendar as etapas sem perguntar",
                        "Start the next stage automatically"
                    ),
                    self.config.iniciar_automaticamente,
                    |app| {
                        app.config.iniciar_automaticamente = !app.config.iniciar_automaticamente;
                        app.save_config();
                    },
                ),
            ],
            ..Default::default()
        }
        .into()
    }

    fn stats_menu(&self) -> MenuItem<Self> {
        let today = Local::now().date_naive();
        let week = self.history.summary(monday_of(today), today);
        let mut submenu = vec![info(&tf!(
            "Esta semana: {}, {}",
            "This week: {}, {}",
            format_duration(week.seconds),
            count(week.pomodoros as u64, "pomodoro", "pomodoros")
        ))];
        submenu.extend(
            week.by_subject
                .iter()
                .map(|(name, secs)| info(&format!("    {name}: {}", format_duration(*secs)))),
        );
        let streak = self.history.streak(today);
        submenu.push(info(&tf!(
            "Ofensiva: {}{}",
            "Streak: {}{}",
            count(streak.days.into(), t!("dia", "day"), t!("dias", "days")),
            if streak.days > 0 && !streak.done_today {
                t!(" (falta estudar hoje)", " (no study yet today)")
            } else {
                ""
            }
        )));
        submenu.push(MenuItem::Separator);
        submenu.push(item(
            t!("Abrir o Progresso…", "Open Progress…"),
            "office-chart-bar",
            |app| {
                app.send(Cmd::OpenWindow(Tab::Stats));
            },
        ));
        submenu.push(item(
            t!("Abrir histórico (CSV)", "Open history (CSV)"),
            "document-open",
            |app| {
                app.open_history();
            },
        ));
        Submenu {
            label: escape_label(&self.today_text()),
            icon_name: "office-chart-bar".into(),
            submenu,
            ..Default::default()
        }
        .into()
    }

    fn options_menu(&self) -> MenuItem<Self> {
        let sync = self.sync.status();
        let mut sync_now = Vec::new();
        if !sync.folder.is_empty() {
            sync_now.push(item(
                t!("Sincronizar agora", "Sync now"),
                "view-refresh",
                |app| {
                    app.sync.soon();
                    app.send(Cmd::Refresh);
                },
            ));
            if !sync.error.is_empty() {
                sync_now.push(info(&format!("    {}", sync.error)));
            }
        }
        // Os mesmos interruptores de Ajustes > Geral, na mesma ordem.
        let mut submenu = vec![
            check(
                t!("Som ao terminar", "Sound when finished"),
                self.config.som,
                |app| {
                    app.config.som = !app.config.som;
                    app.save_config();
                },
            ),
            check(
                t!("Lembrar da ofensiva às 20h", "Streak reminder at 20:00"),
                self.config.lembrete_ofensiva,
                |app| {
                    app.config.lembrete_ofensiva = !app.config.lembrete_ofensiva;
                    app.save_config();
                },
            ),
            check(
                t!("Avisar nos horários da agenda", "Notify at scheduled times"),
                self.config.aviso_agenda,
                |app| {
                    app.config.aviso_agenda = !app.config.aviso_agenda;
                    app.save_config();
                },
            ),
            check(
                t!(
                    "Fogo no anel durante o foco",
                    "Fire on the ring while focusing"
                ),
                self.config.efeito_fogo,
                |app| {
                    app.config.efeito_fogo = !app.config.efeito_fogo;
                    app.save_config();
                },
            ),
            check(
                t!("Abrir ao ligar o PC", "Open when the PC starts"),
                system::autostart_enabled(),
                |_| {
                    set_autostart(!system::autostart_enabled());
                },
            ),
            MenuItem::Separator,
            Submenu {
                label: "Idioma / Language".into(),
                icon_name: "preferences-desktop-locale".into(),
                submenu: vec![
                    RadioGroup {
                        selected: Language::ALL
                            .iter()
                            .position(|l| *l == self.config.idioma)
                            .unwrap_or(0),
                        select: Box::new(|app: &mut Self, i, _| {
                            app.config.idioma = Language::ALL[i];
                            app.save_config();
                            app.send(Cmd::Refresh);
                        }),
                        options: Language::ALL.iter().map(|l| radio(l.label())).collect(),
                    }
                    .into(),
                ],
                ..Default::default()
            }
            .into(),
        ];
        submenu.extend(sync_now);
        submenu.extend([
            item(
                t!("Abrir os Ajustes…", "Open Settings…"),
                "configure",
                |app| {
                    app.send(Cmd::OpenWindow(Tab::Settings));
                },
            ),
            item(
                t!("Editar configuração", "Edit settings file"),
                "document-edit",
                |app| {
                    system::open(&app.config_path);
                },
            ),
            item(
                t!("Abrir registro de erros", "Open error log"),
                "text-x-log",
                |_| {
                    system::open(&logbook::path());
                },
            ),
        ]);
        Submenu {
            label: t!("Opções", "Options").into(),
            icon_name: "configure".into(),
            submenu,
            ..Default::default()
        }
        .into()
    }
}

impl Tray for App {
    fn id(&self) -> String {
        system::APP_ID.into()
    }

    fn title(&self) -> String {
        system::APP_NAME.into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        let now = Instant::now();
        let fresh = self.timer.is_fresh();
        let minutes = self.timer.remaining(now).as_millis().div_ceil(60_000);
        let theme = self.theme.theme();
        let phase = self.timer.phase();
        let look = Look {
            // No foco, a cor do texto do painel, como os ícones vizinhos. As
            // pausas ganham cor para serem reconhecidas de relance.
            color: match phase {
                Phase::Focus => theme.text,
                _ => theme.phase(phase),
            },
            paused: !self.timer.is_running() && !fresh,
            glyph: if fresh {
                Glyph::Clock
            } else {
                Glyph::Minutes(minutes as u32)
            },
            // Em 60 passos, para não redesenhar o ícone a cada segundo.
            remaining: (self.timer.remaining_fraction(now) * 60.0).ceil() / 60.0,
        };
        let mut drawn = self.drawn.borrow_mut();
        match &*drawn {
            Some((last, icons)) if *last == look => icons.clone(),
            _ => {
                let icons = icon::render(look);
                *drawn = Some((look, icons.clone()));
                icons
            }
        }
    }

    fn tool_tip(&self) -> ToolTip {
        let (n, cycle) = self.timer.cycle_position();
        let position = match self.timer.phase() {
            Phase::Focus => tf!("Foco {n} de {cycle}<br>", "Focus {n} of {cycle}<br>"),
            _ => String::new(),
        };
        ToolTip {
            title: self.status_text(),
            description: format!(
                "{}<br>{}{}{position}{}",
                escape_markup(&self.config.materia_atual),
                match self.config.focus_item() {
                    "" => String::new(),
                    text => format!("{}<br>", escape_markup(&shorten(text, 60))),
                },
                self.agenda_tip(),
                escape_markup(&self.progress_text()).replace('\n', "<br>")
            ),
            ..Default::default()
        }
    }

    /// Clique esquerdo.
    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        self.send(Cmd::ShowWindow);
    }

    /// Clique do meio.
    fn secondary_activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        self.toggle();
        self.send(Cmd::Refresh);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let (label, icon) = if self.timer.is_running() {
            (t!("Pausar", "Pause"), "media-playback-pause")
        } else if self.timer.is_fresh() {
            (t!("Iniciar", "Start"), "media-playback-start")
        } else {
            (t!("Continuar", "Resume"), "media-playback-start")
        };
        let mut items = vec![
            info(&self.status_text()),
            item(t!("Abrir janela", "Open window"), "window-new", |app| {
                app.send(Cmd::OpenWindow(Tab::Timer));
            }),
            MenuItem::Separator,
            item(label, icon, Self::toggle),
            item(
                t!("Pular etapa", "Skip stage"),
                "media-skip-forward",
                Self::skip,
            ),
            item(
                t!("Reiniciar etapa", "Restart stage"),
                "view-refresh",
                Self::restart,
            ),
            item(t!("Mais 5 minutos", "5 more minutes"), "list-add", |app| {
                app.timer.extend(EXTRA)
            }),
            MenuItem::Separator,
            self.subject_menu(),
        ];
        // Sem sessão para seguir, o checklist seria o de uma matéria antiga.
        let nothing = self.day_plan().0.is_empty() && self.upcoming().is_none();
        let hidden = self.config.seguir_agenda && nothing;
        if !hidden || !self.config.focus_item().is_empty() {
            items.push(self.checklist_menu());
        }
        items.extend([
            self.rhythm_menu(),
            self.stats_menu(),
            self.options_menu(),
            MenuItem::Separator,
            item(t!("Sair", "Quit"), "application-exit", |app| {
                app.send(Cmd::Quit);
            }),
        ]);
        items
    }
}

/// Boa notícia do primeiro foco do dia.
fn streak_news(streak: &Streak) -> String {
    let days = count(streak.days.into(), t!("dia", "day"), t!("dias", "days"));
    let milestone = if streak.at_milestone() {
        t!(" Nova marca!", " New milestone!")
    } else {
        ""
    };
    tf!(
        "\nOfensiva: {days}.{milestone}",
        "\nStreak: {days}.{milestone}"
    )
}

fn set_autostart(on: bool) {
    if on != system::autostart_enabled()
        && let Err(e) = system::set_autostart(on)
    {
        system::notify_error(
            t!(
                "Não consegui mudar o início automático",
                "Could not change the automatic start"
            ),
            &e.to_string(),
        );
    }
}

// --- Ajudantes de menu ---

fn item(label: &str, icon: &str, action: impl Fn(&mut App) + Send + 'static) -> MenuItem<App> {
    StandardItem {
        label: escape_label(label),
        icon_name: icon.into(),
        activate: Box::new(move |app: &mut App, _| {
            action(app);
            app.send(Cmd::Refresh);
        }),
        ..Default::default()
    }
    .into()
}

fn info(label: &str) -> MenuItem<App> {
    StandardItem {
        label: escape_label(label),
        enabled: false,
        ..Default::default()
    }
    .into()
}

fn check(label: &str, checked: bool, action: impl Fn(&mut App) + Send + 'static) -> MenuItem<App> {
    CheckmarkItem {
        label: escape_label(label),
        checked,
        activate: Box::new(move |app: &mut App, _| {
            action(app);
            app.send(Cmd::Refresh);
        }),
        ..Default::default()
    }
    .into()
}

fn radio(label: &str) -> RadioItem {
    RadioItem {
        label: escape_label(label),
        ..Default::default()
    }
}

fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn count(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    /// Um app com um foco que começou há `elapsed`.
    fn focusing(name: &str, elapsed: Duration) -> (App, Instant, PathBuf) {
        let dir = std::env::temp_dir().join(format!("pomodoro-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let history = History::load(&dir.join("historico.csv")).unwrap();
        let (tx, _) = std::sync::mpsc::channel();
        let mut app = App::new(dir.join("config.toml"), history, tx);
        let start = Instant::now();
        app.timer.start(start);
        (app, start + elapsed, dir)
    }

    #[test]
    fn foco_que_passa_da_meia_noite_conta_nos_dois_dias() {
        let (mut app, now, dir) = focusing("meia-noite", 10 * MIN);
        let yesterday = app.day;
        let today = yesterday.succ_opt().unwrap();
        app.split_at_midnight(now, today);
        // O mesmo dia de novo não divide outra vez.
        app.split_at_midnight(now + MIN, today);
        app.credit(now + 15 * MIN, today.and_hms_opt(0, 15, 0).unwrap(), true);
        let records = app.history.records();
        let parts: Vec<_> = records
            .iter()
            .map(|r| (r.end.date(), r.seconds, r.completed))
            .collect();
        assert_eq!(parts, [(yesterday, 600, false), (today, 900, true)]);
        assert_eq!(app.history.streak(today).days, 2);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn foco_conta_para_o_item_escolhido_sem_mudar_o_total() {
        let (mut app, now, dir) = focusing("item", 10 * MIN);
        let subject = app.config.materia_atual.clone();
        let items = ["Ohm", "Kirchhoff"].map(Item::new);
        app.config.add_items(&subject, items.into());
        let local = Local::now().naive_local();
        let times = |app: &App| {
            let items = app.history.items();
            ["Ohm", "Kirchhoff"].map(|i| item_seconds(&items, &subject, i))
        };
        app.config.set_focus_item(&subject, "Ohm");
        app.track_focus(now, local);
        assert_eq!(times(&app), [600, 0]);
        app.credit(now, local, false);
        app.config.set_focus_item(&subject, "Kirchhoff");
        app.credit(now + 5 * MIN, local, false);
        // Sem item, o tempo continua contando só para a matéria.
        app.config.set_focus_item(&subject, "");
        app.credit(now + 15 * MIN, local, true);
        assert_eq!(times(&app), [600, 300]);
        assert_eq!(app.history.studied(&subject, None), 1500);
        let saved = History::load(&dir.join("historico.csv")).unwrap();
        assert_eq!(saved.items(), app.history.items());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn foco_em_andamento_entra_nos_totais_uma_vez_so() {
        let (mut app, now, dir) = focusing("andamento", 10 * MIN);
        let local = Local::now().naive_local();
        let today = |app: &App| app.history.summary(local.date(), local.date()).seconds;
        app.track_focus(now, local);
        assert_eq!(today(&app), 600);
        app.track_focus(now + 5 * MIN, local);
        assert_eq!(today(&app), 900);
        // A matéria trocada no meio fica com o que já foi estudado dela.
        app.credit(now + 5 * MIN, local, false);
        app.config.materia_atual = "Outra".into();
        app.track_focus(now + 10 * MIN, local);
        assert_eq!(today(&app), 1200);
        assert_eq!(app.history.studied("Outra", None), 300);
        app.credit(now + 15 * MIN, local, true);
        app.timer.complete();
        app.track_focus(now + 15 * MIN, local);
        assert_eq!((today(&app), app.history.records().len()), (1500, 2));
        fs::remove_dir_all(dir).unwrap();
    }
}
