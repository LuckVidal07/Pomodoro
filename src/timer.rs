//! Máquina de estados do pomodoro. Não acessa relógio nem disco: o instante
//! atual sempre vem de fora, o que permite testar tudo sem esperar.
//!
//! No Linux, `Instant` não avança com o computador suspenso, então tempo de
//! notebook fechado não conta como estudo.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Focus,
    ShortBreak,
    LongBreak,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Focus => t!("Foco", "Focus"),
            Phase::ShortBreak => t!("Pausa curta", "Short break"),
            Phase::LongBreak => t!("Pausa longa", "Long break"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Durations {
    pub focus: Duration,
    pub short_break: Duration,
    pub long_break: Duration,
    /// Quantos focos completos até a pausa longa.
    pub cycle: u32,
}

impl Durations {
    fn of(&self, phase: Phase) -> Duration {
        match phase {
            Phase::Focus => self.focus,
            Phase::ShortBreak => self.short_break,
            Phase::LongBreak => self.long_break,
        }
    }
}

pub struct Timer {
    durations: Durations,
    phase: Phase,
    total: Duration,
    /// Tempo acumulado antes da última retomada.
    accumulated: Duration,
    running_since: Option<Instant>,
    completed_focuses: u32,
}

impl Timer {
    pub fn new(durations: Durations) -> Self {
        Self {
            durations,
            phase: Phase::Focus,
            total: durations.focus,
            accumulated: Duration::ZERO,
            running_since: None,
            completed_focuses: 0,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn is_running(&self) -> bool {
        self.running_since.is_some()
    }

    /// Verdadeiro se a etapa atual ainda não começou.
    pub fn is_fresh(&self) -> bool {
        self.running_since.is_none() && self.accumulated.is_zero()
    }

    pub fn elapsed(&self, now: Instant) -> Duration {
        let current = self
            .running_since
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        (self.accumulated + current).min(self.total)
    }

    pub fn remaining(&self, now: Instant) -> Duration {
        self.total - self.elapsed(now)
    }

    pub fn total(&self) -> Duration {
        self.total
    }

    /// Fração restante, de 1.0 (início) a 0.0 (fim).
    pub fn remaining_fraction(&self, now: Instant) -> f32 {
        self.remaining(now).as_secs_f32() / self.total.as_secs_f32().max(1.0)
    }

    /// Posição do foco atual no ciclo, por exemplo (2, 4).
    pub fn cycle_position(&self) -> (u32, u32) {
        let cycle = self.durations.cycle;
        (self.completed_focuses % cycle + 1, cycle)
    }

    pub fn start(&mut self, now: Instant) {
        self.running_since.get_or_insert(now);
    }

    pub fn pause(&mut self, now: Instant) {
        self.accumulated = self.elapsed(now);
        self.running_since = None;
    }

    /// Tira da etapa um tempo que não deve contar, como o do PC suspenso.
    pub fn discount(&mut self, time: Duration) {
        if let Some(since) = &mut self.running_since {
            *since += time;
        }
    }

    pub fn toggle(&mut self, now: Instant) {
        if self.is_running() {
            self.pause(now);
        } else {
            self.start(now);
        }
    }

    pub fn is_finished(&self, now: Instant) -> bool {
        self.is_running() && self.remaining(now).is_zero()
    }

    /// Conclui a etapa atual e prepara a próxima, parada.
    pub fn complete(&mut self) {
        let next = if self.phase == Phase::Focus {
            self.completed_focuses += 1;
            if self.completed_focuses.is_multiple_of(self.durations.cycle) {
                Phase::LongBreak
            } else {
                Phase::ShortBreak
            }
        } else {
            Phase::Focus
        };
        self.enter(next);
    }

    /// Pula a etapa atual. Um foco pulado não conta para o ciclo.
    pub fn skip(&mut self) {
        self.enter(match self.phase {
            Phase::Focus => Phase::ShortBreak,
            Phase::ShortBreak | Phase::LongBreak => Phase::Focus,
        });
    }

    /// Volta a etapa atual ao início, parada.
    pub fn restart(&mut self) {
        self.enter(self.phase);
    }

    pub fn extend(&mut self, extra: Duration) {
        self.total += extra;
    }

    /// Aplica novas durações. Uma etapa em andamento mantém a duração antiga.
    pub fn set_durations(&mut self, durations: Durations) {
        let changed = self.durations != durations;
        self.durations = durations;
        // Sem mudança, um "+5 min" dado antes de iniciar continua valendo.
        if changed && self.is_fresh() {
            self.restart();
        }
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.total = self.durations.of(phase);
        self.accumulated = Duration::ZERO;
        self.running_since = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    fn durations() -> Durations {
        Durations {
            focus: 25 * MIN,
            short_break: 5 * MIN,
            long_break: 15 * MIN,
            cycle: 4,
        }
    }

    #[test]
    fn pausar_congela_o_tempo() {
        let t0 = Instant::now();
        let mut t = Timer::new(durations());
        t.start(t0);
        t.toggle(t0 + 10 * MIN);
        assert_eq!(t.remaining(t0 + 60 * MIN), 15 * MIN);
        t.toggle(t0 + 60 * MIN);
        assert_eq!(t.remaining(t0 + 65 * MIN), 10 * MIN);
    }

    #[test]
    fn iniciar_duas_vezes_nao_reinicia_a_contagem() {
        let t0 = Instant::now();
        let mut t = Timer::new(durations());
        t.start(t0);
        t.start(t0 + 5 * MIN);
        assert_eq!(t.elapsed(t0 + 10 * MIN), 10 * MIN);
    }

    #[test]
    fn termina_na_hora_certa_e_nao_passa_do_total() {
        let t0 = Instant::now();
        let mut t = Timer::new(durations());
        assert!(!t.is_finished(t0 + 99 * MIN), "parado nunca termina");
        t.start(t0);
        assert!(!t.is_finished(t0 + 25 * MIN - Duration::from_millis(1)));
        assert!(t.is_finished(t0 + 25 * MIN));
        assert_eq!(t.elapsed(t0 + 99 * MIN), 25 * MIN);
    }

    #[test]
    fn quarto_foco_leva_a_pausa_longa() {
        let mut t = Timer::new(durations());
        for n in 1..=8 {
            assert_eq!(t.phase(), Phase::Focus);
            assert_eq!(t.cycle_position(), ((n - 1) % 4 + 1, 4));
            t.complete();
            let expected = if n % 4 == 0 {
                Phase::LongBreak
            } else {
                Phase::ShortBreak
            };
            assert_eq!(t.phase(), expected, "após o foco {n}");
            t.complete();
        }
    }

    #[test]
    fn foco_pulado_nao_conta_no_ciclo() {
        let mut t = Timer::new(durations());
        t.skip();
        assert_eq!(t.phase(), Phase::ShortBreak);
        t.skip();
        assert_eq!(t.cycle_position(), (1, 4));
    }

    #[test]
    fn nova_duracao_so_afeta_etapa_nao_iniciada() {
        let t0 = Instant::now();
        let longer = Durations {
            focus: 50 * MIN,
            ..durations()
        };
        let mut t = Timer::new(durations());
        t.set_durations(longer);
        assert_eq!(t.remaining(t0), 50 * MIN);
        t.extend(5 * MIN);
        t.set_durations(longer);
        assert_eq!(t.remaining(t0), 55 * MIN);

        let mut t = Timer::new(durations());
        t.start(t0);
        t.set_durations(longer);
        assert_eq!(t.remaining(t0), 25 * MIN);
    }

    #[test]
    fn estender_soma_ao_restante() {
        let t0 = Instant::now();
        let mut t = Timer::new(durations());
        t.start(t0);
        t.extend(5 * MIN);
        assert_eq!(t.remaining(t0 + 25 * MIN), 5 * MIN);
    }
}
