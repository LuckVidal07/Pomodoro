//! Configuração em TOML, editável pelo menu ou à mão.

use std::path::Path;
use std::time::Duration;
use std::{fs, io};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::agenda::{self, Slot};
use crate::i18n::{Language, Text, pick};
use crate::timer::Durations;

const DEFAULT_SUBJECTS: [Text; 4] = [
    ("Estudo", "Study"),
    ("Leitura", "Reading"),
    ("Exercícios", "Exercises"),
    ("Projeto", "Project"),
];

/// (nome, foco, pausa curta, pausa longa), em minutos.
pub const PRESETS: [(Text, u32, u32, u32); 3] = [
    (("Clássico", "Classic"), 25, 5, 15),
    (("Teoria e leitura", "Theory and reading"), 50, 10, 20),
    (("Lista de exercícios", "Problem set"), 90, 20, 30),
];

/// Horas que se quer estudar de uma matéria.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub materia: String,
    pub horas: u32,
    /// Recomeça toda segunda-feira. Se falso, vale para todo o histórico.
    #[serde(default)]
    pub por_semana: bool,
}

/// Matérias reunidas sob um nome, como "Música". Cada uma fica em um grupo só.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub nome: String,
    #[serde(default)]
    pub materias: Vec<String>,
    /// A última escolhida, para voltar a ela ao abrir o grupo.
    #[serde(default)]
    pub ultima: String,
}

/// O que estudar em uma matéria, escrito pelo usuário.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub materia: String,
    pub texto: String,
}

/// O que falta e o que já foi estudado em uma matéria.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Checklist {
    pub materia: String,
    /// O item que recebe o tempo dos focos. Vazio: o foco conta só para a matéria.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub atual: String,
    #[serde(default)]
    pub itens: Vec<Item>,
}

/// Dentro de uma matéria, cada texto aparece uma vez só.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub texto: String,
    #[serde(default)]
    pub feito: bool,
    /// Horas previstas. A soma delas é a meta total da matéria. Zero não conta.
    #[serde(default)]
    pub horas: u32,
    /// Quando `feito` mudou, em segundos desde 1970. Entre dois computadores,
    /// vale a mudança mais nova. Zero: nunca mudou.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub marcado: i64,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

impl Item {
    pub fn new(text: &str) -> Self {
        Self {
            texto: text.into(),
            feito: false,
            horas: 0,
            marcado: 0,
        }
    }

    /// Arruma o texto e tira dele as horas, como em "Capítulo 1 (3h)".
    pub fn clean(mut self) -> Self {
        self.texto = clean_item(&self.texto);
        if self.horas == 0
            && let Some((text, hours)) = split_hours(&self.texto)
        {
            (self.texto, self.horas) = (text, hours);
        }
        self.horas = self.horas.min(MAX_ITEM_HOURS);
        self
    }

    /// "Capítulo 1 (3h)".
    pub fn title(&self) -> String {
        match self.horas {
            0 => self.texto.clone(),
            hours => format!("{} ({hours}h)", self.texto),
        }
    }
}

fn split_hours(text: &str) -> Option<(String, u32)> {
    text.match_indices('(').find_map(|(start, _)| {
        let end = start + text[start..].find(')')?;
        let hours = text[start + 1..end].trim().strip_suffix('h')?;
        let hours = hours.trim().parse().ok().filter(|h| *h > 0)?;
        let rest = format!("{}{}", text[..start].trim_end(), &text[end + 1..]);
        (!rest.is_empty()).then_some((rest, hours))
    })
}

pub const MAX_ITEM_HOURS: u32 = 999;

pub const MAX_ITEMS: usize = 200;
/// Em caracteres.
const MAX_ITEM: usize = 200;

/// Tamanho máximo de uma descrição, em caracteres.
pub const MAX_NOTE: usize = 500;

pub const MAX_GOAL_HOURS: u32 = 1000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub foco_min: u32,
    pub pausa_curta_min: u32,
    pub pausa_longa_min: u32,
    /// Foco, pausa curta e pausa longa do último ritmo que não é um modelo.
    pub ritmo_personalizado: [u32; 3],
    pub focos_por_ciclo: u32,
    pub meta_diaria_min: u32,
    pub iniciar_automaticamente: bool,
    pub som: bool,
    pub efeito_fogo: bool,
    pub lembrete_ofensiva: bool,
    pub aviso_agenda: bool,
    /// Pasta por onde o tempo passa entre os computadores. Vazia: desligado.
    pub pasta_sincronia: String,
    pub idioma: Language,
    /// A matéria atual acompanha os horários do cronograma.
    pub seguir_agenda: bool,
    pub materia_atual: String,
    pub materias: Vec<String>,
    /// Matérias que o usuário tirou da tela de conquistas. O tempo delas
    /// continua no histórico e no total.
    pub conquistas_removidas: Vec<String>,
    pub descricoes: Vec<Note>,
    pub checklists: Vec<Checklist>,
    /// Grupo que filtra as listas de matérias. Vazio mostra todas.
    pub filtro_grupo: String,
    pub grupos: Vec<Group>,
    pub metas: Vec<Goal>,
    pub cronograma: Vec<Slot>,
    /// Sessões em datas certas, separadas dos horários da semana.
    pub cronograma_mensal: Vec<Slot>,
    /// Qual dos dois o Timer, os avisos e a bandeja seguem.
    pub agenda_mensal: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            foco_min: 25,
            pausa_curta_min: 5,
            pausa_longa_min: 15,
            ritmo_personalizado: [45, 10, 20],
            focos_por_ciclo: 4,
            meta_diaria_min: 120,
            iniciar_automaticamente: false,
            som: true,
            efeito_fogo: true,
            lembrete_ofensiva: true,
            materia_atual: pick(DEFAULT_SUBJECTS[0]).into(),
            materias: DEFAULT_SUBJECTS.iter().map(|s| pick(*s).into()).collect(),
            conquistas_removidas: Vec::new(),
            descricoes: Vec::new(),
            checklists: Vec::new(),
            filtro_grupo: String::new(),
            grupos: Vec::new(),
            metas: Vec::new(),
            aviso_agenda: true,
            pasta_sincronia: String::new(),
            idioma: Language::Auto,
            seguir_agenda: false,
            cronograma: Vec::new(),
            cronograma_mensal: Vec::new(),
            agenda_mensal: false,
        }
    }
}

impl Config {
    /// Lê a configuração. Se o arquivo não existir, devolve o padrão.
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn parse(text: &str) -> Result<Self, String> {
        toml::from_str::<Self>(text)
            .map_err(|e| e.to_string())?
            .validated()
    }

    /// Confere os limites e arruma a lista de matérias.
    pub fn validated(self) -> Result<Self, String> {
        let mut config = self;
        for (name, value) in [
            ("foco_min", config.foco_min),
            ("pausa_curta_min", config.pausa_curta_min),
            ("pausa_longa_min", config.pausa_longa_min),
        ] {
            if !(1..=600).contains(&value) {
                return Err(tf!(
                    "{name} deve estar entre 1 e 600",
                    "{name} must be between 1 and 600"
                ));
            }
        }
        for minutes in &mut config.ritmo_personalizado {
            *minutes = (*minutes).clamp(1, 600);
        }
        config.ritmo_personalizado = config.custom_pace();
        if !(1..=20).contains(&config.focos_por_ciclo) {
            return Err(t!(
                "focos_por_ciclo deve estar entre 1 e 20",
                "focos_por_ciclo must be between 1 and 20"
            )
            .into());
        }
        let mut subjects: Vec<String> = Vec::new();
        for subject in config.materias.iter().map(|s| clean_subject(s)) {
            if !subject.is_empty() && !subjects.contains(&subject) {
                subjects.push(subject);
            }
        }
        let Some(first) = subjects.first() else {
            return Err(t!(
                "a lista de matérias está vazia",
                "the subject list is empty"
            )
            .into());
        };
        config.materia_atual = clean_subject(&config.materia_atual);
        if !subjects.contains(&config.materia_atual) {
            config.materia_atual = first.clone();
        }
        config.materias = subjects;
        let mut groups: Vec<Group> = Vec::new();
        for group in config.grupos {
            let name = clean_subject(&group.nome);
            if name.is_empty() || groups.iter().any(|g| g.nome == name) {
                continue;
            }
            let mut members: Vec<String> = Vec::new();
            for subject in group.materias.iter().map(|s| clean_subject(s)) {
                let taken = groups.iter().any(|g| g.materias.contains(&subject));
                if !taken && !members.contains(&subject) && config.materias.contains(&subject) {
                    members.push(subject);
                }
            }
            groups.push(Group {
                nome: name,
                ultima: clean_subject(&group.ultima),
                materias: members,
            });
        }
        config.grupos = groups;
        config.set_filter(&config.filtro_grupo.clone());
        for note in std::mem::take(&mut config.descricoes) {
            let subject = clean_subject(&note.materia);
            if config.note_of(&subject).is_none() {
                config.set_note(&subject, &note.texto);
            }
        }
        for list in std::mem::take(&mut config.checklists) {
            let subject = clean_subject(&list.materia);
            for item in list.itens {
                config.insert_item(&subject, item);
            }
            if !list.atual.is_empty() {
                config.set_focus_item(&subject, &list.atual);
            }
        }
        let mut goals: Vec<Goal> = Vec::new();
        for mut goal in config.metas {
            goal.materia = clean_subject(&goal.materia);
            if !(1..=MAX_GOAL_HOURS).contains(&goal.horas) {
                return Err(tf!(
                    "a meta de {} deve ter de 1 a {MAX_GOAL_HOURS} horas",
                    "the goal for {} must be 1 to {MAX_GOAL_HOURS} hours",
                    goal.materia
                ));
            }
            // Uma meta por matéria, e só das que estão na lista.
            let repeated = goals.iter().any(|g| g.materia == goal.materia);
            if !repeated && config.materias.contains(&goal.materia) {
                goals.push(goal);
            }
        }
        config.metas = goals;
        for subject in config.materias.clone() {
            config.sync_goal(&subject);
        }
        // Uma matéria que voltou para a lista volta também às conquistas.
        let subjects = &config.materias;
        config
            .conquistas_removidas
            .retain(|s| !subjects.contains(s));
        let subjects = config.materias.clone();
        for monthly in [false, true] {
            let slots = config.agenda_mut(monthly);
            for slot in &mut *slots {
                slot.clean();
                if !slot.is_valid() || slot.is_monthly() != monthly {
                    return Err(tf!(
                        "horário inválido no cronograma: {} {} ({})",
                        "invalid time slot in the schedule: {} {} ({})",
                        slot.dia,
                        slot.inicio,
                        slot.materia
                    ));
                }
            }
            slots.retain(|s| subjects.contains(&s.materia));
            agenda::sort(slots);
        }
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        // Grava ao lado e renomeia, para nunca deixar um arquivo pela metade.
        let temp = path.with_extension("toml.tmp");
        fs::write(&temp, self.to_toml())?;
        fs::rename(temp, path)
    }

    /// As matérias separadas por grupo, na ordem da lista, e por fim as que
    /// não têm um. Grupos vazios ficam de fora.
    pub fn subjects_by_group(&self) -> Vec<(Option<&str>, Vec<&String>)> {
        let of = |group: Option<&str>| -> Vec<&String> {
            let subjects = self.materias.iter();
            subjects.filter(|s| self.group_of(s) == group).collect()
        };
        let names = self.grupos.iter().map(|g| Some(g.nome.as_str()));
        names
            .chain([None])
            .map(|group| (group, of(group)))
            .filter(|(_, subjects)| !subjects.is_empty())
            .collect()
    }

    pub fn group_of(&self, subject: &str) -> Option<&str> {
        let group = self
            .grupos
            .iter()
            .find(|g| g.materias.iter().any(|s| s == subject));
        group.map(|g| g.nome.as_str())
    }

    /// As mesmas seções, só com as do grupo escolhido no filtro.
    pub fn filtered_subjects(&self) -> Vec<(Option<&str>, Vec<&String>)> {
        let mut sections = self.subjects_by_group();
        if !self.filtro_grupo.is_empty() {
            sections.retain(|(group, _)| *group == Some(&self.filtro_grupo));
        }
        sections
    }

    pub fn agenda_of(&self, monthly: bool) -> &[Slot] {
        if monthly {
            &self.cronograma_mensal
        } else {
            &self.cronograma
        }
    }

    pub fn agenda_mut(&mut self, monthly: bool) -> &mut Vec<Slot> {
        if monthly {
            &mut self.cronograma_mensal
        } else {
            &mut self.cronograma
        }
    }

    /// A agenda em uso.
    pub fn agenda(&self) -> &[Slot] {
        self.agenda_of(self.agenda_mensal)
    }

    /// Guarda no cronograma certo, se a sessão cabe nele.
    pub fn add_slot(&mut self, slot: Slot) -> bool {
        let known = self.materias.contains(&slot.materia);
        let slots = self.agenda_mut(slot.is_monthly());
        let free = !slots.iter().any(|s| s.overlaps(&slot));
        let fits = known && free && slot.is_valid();
        if fits {
            slots.push(slot);
            agenda::sort(slots);
        }
        fits
    }

    /// Troca uma sessão por outra. Se a nova não couber, a antiga fica.
    pub fn change_slot(&mut self, old: &Slot, new: Slot) -> bool {
        let slots = self.agenda_mut(old.is_monthly());
        let Some(at) = slots.iter().position(|s| s == old) else {
            return false;
        };
        let old = slots.remove(at);
        let monthly = old.is_monthly();
        let changed = self.add_slot(new);
        if !changed {
            self.agenda_mut(monthly).insert(at, old);
        }
        changed
    }

    /// Se a matéria aparece com o filtro atual.
    pub fn in_filter(&self, subject: &str) -> bool {
        self.filtro_grupo.is_empty() || self.group_of(subject) == Some(&self.filtro_grupo)
    }

    /// Troca a matéria atual e guarda a anterior como a última do grupo dela.
    pub fn select(&mut self, subject: String) {
        let previous = std::mem::replace(&mut self.materia_atual, subject);
        for group in &mut self.grupos {
            if group.materias.contains(&previous) {
                group.ultima.clone_from(&previous);
            }
        }
    }

    /// Ajusta o filtro para que a matéria apareça nas listas.
    pub fn show(&mut self, subject: &str) {
        if !self.in_filter(subject) {
            self.filtro_grupo = self.group_of(subject).unwrap_or_default().into();
        }
    }

    /// A matéria do grupo escolhida por último, se ela ainda faz parte dele.
    pub fn last_of(&self, group: &str) -> Option<&String> {
        let group = self.grupos.iter().find(|g| g.nome == group)?;
        let find = |name: &String| group.materias.iter().find(|s| *s == name);
        find(&self.materia_atual).or_else(|| find(&group.ultima))
    }

    /// Um grupo que não existe mostra todas.
    pub fn set_filter(&mut self, group: &str) {
        let exists = self.grupos.iter().any(|g| g.nome == group);
        self.filtro_grupo = if exists { group.into() } else { String::new() };
    }

    pub fn remove_group(&mut self, name: &str) {
        self.grupos.retain(|g| g.nome != name);
        self.set_filter(&self.filtro_grupo.clone());
    }

    pub fn pace(&self) -> [u32; 3] {
        [self.foco_min, self.pausa_curta_min, self.pausa_longa_min]
    }

    pub fn set_pace(&mut self, pace: [u32; 3]) {
        [self.foco_min, self.pausa_curta_min, self.pausa_longa_min] = pace;
    }

    /// A posição do ritmo atual em `PRESETS`, se ele é um dos modelos.
    pub fn preset(&self) -> Option<usize> {
        let pace = self.pace();
        PRESETS.iter().position(|p| [p.1, p.2, p.3] == pace)
    }

    /// O ritmo do usuário: o atual, ou o último antes de escolher um modelo.
    pub fn custom_pace(&self) -> [u32; 3] {
        match self.preset() {
            Some(_) => self.ritmo_personalizado,
            None => self.pace(),
        }
    }

    pub fn checklist_of(&self, subject: &str) -> &[Item] {
        let list = self.checklists.iter().find(|c| c.materia == subject);
        list.map_or(&[], |c| &c.itens)
    }

    /// "Checklist 2/7", ou só o nome se ainda não há itens.
    pub fn checklist_title(&self, subject: &str) -> String {
        let items = self.checklist_of(subject);
        if items.is_empty() {
            return "Checklist".into();
        }
        let done = items.iter().filter(|i| i.feito).count();
        format!("Checklist {done}/{}", items.len())
    }

    /// Ignora textos vazios ou repetidos e matérias fora da lista.
    pub fn add_items(&mut self, subject: &str, items: Vec<Item>) {
        for item in items {
            self.insert_item(subject, item);
        }
        self.sync_goal(subject);
    }

    fn insert_item(&mut self, subject: &str, item: Item) {
        let item = item.clean();
        let items = self.checklist_of(subject);
        if item.texto.is_empty()
            || items.len() >= MAX_ITEMS
            || items.iter().any(|i| i.texto == item.texto)
            || !self.materias.iter().any(|s| s == subject)
        {
            return;
        }
        match self.checklists.iter_mut().find(|c| c.materia == subject) {
            Some(list) => list.itens.push(item),
            None => self.checklists.push(Checklist {
                materia: subject.into(),
                atual: String::new(),
                itens: vec![item],
            }),
        }
    }

    /// Soma das horas dos itens, feitos ou não.
    pub fn checklist_hours(&self, subject: &str) -> u32 {
        self.checklist_of(subject).iter().map(|i| i.horas).sum()
    }

    /// Com horas no checklist, a meta total é a soma delas. A semanal continua
    /// sendo a que o usuário escolheu.
    fn sync_goal(&mut self, subject: &str) {
        let hours = self.checklist_hours(subject).min(MAX_GOAL_HOURS);
        if hours == 0 {
            return;
        }
        match self.metas.iter_mut().find(|g| g.materia == subject) {
            Some(goal) if goal.por_semana => {}
            Some(goal) => goal.horas = hours,
            None => self.metas.push(Goal {
                materia: subject.into(),
                horas: hours,
                por_semana: false,
            }),
        }
    }

    /// Depois de mudar o checklist. Sem mais horas nele, a meta que era a soma
    /// deixa de existir.
    fn update_goal(&mut self, subject: &str, before: u32) {
        if before > 0 && self.checklist_hours(subject) == 0 {
            self.metas.retain(|g| g.materia != subject || g.por_semana);
        }
        self.sync_goal(subject);
    }

    pub fn set_item_hours(&mut self, subject: &str, text: &str, hours: u32) {
        let before = self.checklist_hours(subject);
        if let Some(item) = self.item_mut(subject, text) {
            item.horas = hours.min(MAX_ITEM_HOURS);
        }
        self.update_goal(subject, before);
    }

    fn item_mut(&mut self, subject: &str, text: &str) -> Option<&mut Item> {
        let list = self.checklists.iter_mut().find(|c| c.materia == subject)?;
        list.itens.iter_mut().find(|i| i.texto == text)
    }

    /// Zero horas remove a meta.
    pub fn set_goal(&mut self, goal: Goal) {
        if !self.materias.contains(&goal.materia) {
            return;
        }
        let subject = goal.materia.clone();
        let goal = Goal {
            horas: goal.horas.min(MAX_GOAL_HOURS),
            ..goal
        };
        match self.metas.iter_mut().find(|g| g.materia == subject) {
            _ if goal.horas == 0 => self.metas.retain(|g| g.materia != subject),
            Some(current) => *current = goal,
            None => self.metas.push(goal),
        }
        self.sync_goal(&subject);
    }

    pub fn check_item(&mut self, subject: &str, text: &str, done: bool) {
        if let Some(item) = self.item_mut(subject, text)
            && item.feito != done
        {
            item.feito = done;
            // Com o relógio do PC atrasado, ainda é mais nova que a anterior.
            item.marcado = Utc::now().timestamp().max(item.marcado + 1);
        }
        if done {
            self.drop_focus_item(subject, text);
        }
    }

    /// Traz de outro computador o que foi feito e desfeito lá depois da última
    /// mudança daqui. Não cria nem remove itens. Devolve se algo mudou.
    pub fn merge_marks(&mut self, lists: &[Checklist]) -> bool {
        let mut changed = false;
        for list in lists {
            for theirs in &list.itens {
                let Some(ours) = self.item_mut(&list.materia, &theirs.texto) else {
                    continue;
                };
                // No empate, feito vale mais, para os dois lados concordarem.
                if (theirs.marcado, theirs.feito) <= (ours.marcado, ours.feito) {
                    continue;
                }
                (ours.marcado, ours.feito) = (theirs.marcado, theirs.feito);
                changed = true;
                if theirs.feito {
                    self.drop_focus_item(&list.materia, &theirs.texto);
                }
            }
        }
        changed
    }

    /// O item da matéria atual que recebe o tempo do foco. Vazio se nenhum.
    pub fn focus_item(&self) -> &str {
        self.focus_item_of(&self.materia_atual)
    }

    pub fn focus_item_of(&self, subject: &str) -> &str {
        let list = self.checklists.iter().find(|c| c.materia == subject);
        list.map_or("", |c| &c.atual)
    }

    /// Só vale um item que existe e ainda não foi feito. Outro texto, ou
    /// nenhum, deixa o foco contar só para a matéria.
    pub fn set_focus_item(&mut self, subject: &str, text: &str) {
        let text = clean_item(text);
        if let Some(list) = self.checklists.iter_mut().find(|c| c.materia == subject) {
            let open = list.itens.iter().any(|i| i.texto == text && !i.feito);
            list.atual = if open { text } else { String::new() };
        }
    }

    fn drop_focus_item(&mut self, subject: &str, text: &str) {
        if self.focus_item_of(subject) == text {
            self.set_focus_item(subject, "");
        }
    }

    pub fn remove_item(&mut self, subject: &str, text: &str) {
        self.drop_focus_item(subject, text);
        let before = self.checklist_hours(subject);
        for list in &mut self.checklists {
            if list.materia == subject {
                list.itens.retain(|i| i.texto != text);
            }
        }
        self.checklists.retain(|c| !c.itens.is_empty());
        self.update_goal(subject, before);
    }

    /// O que o usuário escreveu sobre a matéria, se algo.
    pub fn note_of(&self, subject: &str) -> Option<&str> {
        let note = self.descricoes.iter().find(|n| n.materia == subject);
        note.map(|n| n.texto.as_str())
    }

    /// Troca a descrição de uma matéria da lista. Um texto vazio a remove.
    pub fn set_note(&mut self, subject: &str, text: &str) {
        self.descricoes.retain(|n| n.materia != subject);
        let text: String = text.trim().chars().take(MAX_NOTE).collect();
        if !text.is_empty() && self.materias.iter().any(|s| s == subject) {
            self.descricoes.push(Note {
                materia: subject.into(),
                texto: text,
            });
        }
    }

    pub fn add_group(&mut self, name: &str) {
        let nome = clean_subject(name);
        if !nome.is_empty() && !self.grupos.iter().any(|g| g.nome == nome) {
            self.grupos.push(Group {
                nome,
                materias: Vec::new(),
                ultima: String::new(),
            });
        }
    }

    /// Muda a matéria de grupo ou, com `None`, tira do grupo em que está.
    pub fn set_group(&mut self, subject: &str, group: Option<&str>) {
        for g in &mut self.grupos {
            g.materias.retain(|s| s != subject);
            if group == Some(&g.nome) && self.materias.iter().any(|s| s == subject) {
                g.materias.push(subject.into());
            }
        }
    }

    fn to_toml(&self) -> String {
        let quote = |s: &str| toml::Value::String(s.into()).to_string();
        let subjects: String = self
            .materias
            .iter()
            .map(|s| format!("    {},\n", quote(s)))
            .collect();
        let removed = self.conquistas_removidas.iter().map(|s| quote(s));
        let removed: Vec<String> = removed.collect();
        let notes: String = self
            .descricoes
            .iter()
            .map(|n| {
                let (subject, text) = (quote(&n.materia), quote(&n.texto));
                format!("\n[[descricoes]]\nmateria = {subject}\ntexto = {text}\n")
            })
            .collect();
        let checklists: String = self
            .checklists
            .iter()
            .map(|c| {
                let items = c.itens.iter().map(|i| {
                    let text = quote(&i.texto);
                    let (done, hours) = (i.feito, i.horas);
                    let changed = match i.marcado {
                        0 => String::new(),
                        time => format!(", marcado = {time}"),
                    };
                    format!("    {{ texto = {text}, feito = {done}, horas = {hours}{changed} }},\n")
                });
                let (subject, items) = (quote(&c.materia), items.collect::<String>());
                let current = match c.atual.as_str() {
                    "" => String::new(),
                    text => format!("atual = {}\n", quote(text)),
                };
                format!("\n[[checklists]]\nmateria = {subject}\n{current}itens = [\n{items}]\n")
            })
            .collect();
        let groups: String = self
            .grupos
            .iter()
            .map(|g| {
                let members: Vec<_> = g.materias.iter().map(|s| quote(s)).collect();
                let (name, members) = (quote(&g.nome), members.join(", "));
                let last = quote(&g.ultima);
                format!("\n[[grupos]]\nnome = {name}\nmaterias = [{members}]\nultima = {last}\n")
            })
            .collect();
        let goals: String = self
            .metas
            .iter()
            .map(|g| {
                format!(
                    "\n[[metas]]\nmateria = {}\nhoras = {}\npor_semana = {}\n",
                    quote(&g.materia),
                    g.horas,
                    g.por_semana
                )
            })
            .collect();
        let slots = |table: &str, slots: &[Slot]| -> String {
            let slots = slots.iter().map(|s| {
                let content = match s.conteudo.as_str() {
                    "" => String::new(),
                    text => format!("conteudo = {}\n", quote(text)),
                };
                format!(
                    "\n[[{table}]]\ndia = {}\ninicio = {}\nminutos = {}\nmateria = {}\n{content}",
                    quote(&s.dia),
                    quote(&s.inicio),
                    s.minutos,
                    quote(&s.materia)
                )
            });
            slots.collect()
        };
        format!(
            "# Pomodoro. As mudanças são aplicadas assim que você salva.\n\
             # O app regrava este arquivo: comentários seus serão perdidos.\n\n\
             # Durações em minutos (1 a 600)\n\
             foco_min = {}\n\
             pausa_curta_min = {}\n\
             pausa_longa_min = {}\n\
             # Seu ritmo: foco, pausa curta e pausa longa\n\
             ritmo_personalizado = [{}]\n\n\
             # Focos completos até a pausa longa\n\
             focos_por_ciclo = {}\n\n\
             # Meta de estudo por dia, em minutos (0 desativa)\n\
             meta_diaria_min = {}\n\n\
             # Começar a próxima etapa sem esperar um clique\n\
             iniciar_automaticamente = {}\n\
             som = {}\n\
             # Chamas no anel do timer durante o foco\n\
             efeito_fogo = {}\n\
             # Avisar às 20h se a ofensiva estiver em risco\n\
             lembrete_ofensiva = {}\n\
             # Avisar no começo de cada horário do cronograma\n\
             aviso_agenda = {}\n\
             # Pasta que leva o tempo estudado entre computadores (vazia desliga)\n\
             pasta_sincronia = {}\n\
             # Idioma / Language: \"auto\", \"pt\", \"en\"\n\
             idioma = \"{}\"\n\
             # Escolher a matéria pelo cronograma do dia\n\
             seguir_agenda = {}\n\
             # Seguir o cronograma mensal no lugar do semanal\n\
             agenda_mensal = {}\n\n\
             materia_atual = {}\n\
             materias = [\n{}]\n\n\
             # Matérias tiradas da tela de conquistas (o histórico fica)\n\
             conquistas_removidas = [{}]\n\n\
             # Mostrar só as matérias deste grupo (vazio mostra todas)\n\
             filtro_grupo = {}\n\n\
             # O que estudar em cada matéria (opcional)\n{}\n\
             # Itens a estudar em cada matéria (opcional)\n{}\n\
             # Grupos de matérias. Cada matéria fica em um grupo só\n{}\n\
             # Horas a estudar de cada matéria, por semana ou no total\n{}\n\
             # Cronograma semanal: dia de \"seg\" a \"dom\"\n{}\n\
             # Cronograma mensal: dia como \"2027-01-15\"\n{}",
            self.foco_min,
            self.pausa_curta_min,
            self.pausa_longa_min,
            self.ritmo_personalizado.map(|m| m.to_string()).join(", "),
            self.focos_por_ciclo,
            self.meta_diaria_min,
            self.iniciar_automaticamente,
            self.som,
            self.efeito_fogo,
            self.lembrete_ofensiva,
            self.aviso_agenda,
            quote(&self.pasta_sincronia),
            self.idioma.code(),
            self.seguir_agenda,
            self.agenda_mensal,
            quote(&self.materia_atual),
            subjects,
            removed.join(", "),
            quote(&self.filtro_grupo),
            notes,
            checklists,
            groups,
            goals,
            slots("cronograma", &self.cronograma),
            slots("cronograma_mensal", &self.cronograma_mensal),
        )
    }

    pub fn durations(&self) -> Durations {
        let minutes = |m: u32| Duration::from_secs(u64::from(m) * 60);
        Durations {
            focus: minutes(self.foco_min),
            short_break: minutes(self.pausa_curta_min),
            long_break: minutes(self.pausa_longa_min),
            cycle: self.focos_por_ciclo,
        }
    }
}

/// O começo do texto, em uma linha.
pub fn shorten(text: &str, max: usize) -> String {
    let line = clean_subject(text);
    match line.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
        None => line,
    }
}

/// Tira quebras de linha e espaços repetidos.
pub fn clean_subject(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn clean_item(text: &str) -> String {
    let text: String = clean_subject(text).chars().take(MAX_ITEM).collect();
    text.trim_end().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entre_computadores_vale_a_marca_mais_nova() {
        let item = |feito, marcado| Item {
            feito,
            marcado,
            ..Item::new("x")
        };
        let list = |item| Checklist {
            materia: "A".into(),
            atual: String::new(),
            itens: vec![item, Item::new("só lá")],
        };
        let merged = |ours: Item, theirs: Item| {
            let mut config = Config::parse("materias = ['A']").unwrap();
            config.add_items("A", vec![ours]);
            config.set_focus_item("A", "x");
            config.merge_marks(&[list(theirs)]);
            assert_eq!(config.checklist_of("A").len(), 1);
            let item = config.checklist_of("A")[0].clone();
            assert!(!item.feito || config.focus_item().is_empty());
            (item.feito, item.marcado)
        };
        for (a, b, expected) in [
            (item(false, 0), item(true, 5), (true, 5)),
            (item(true, 5), item(false, 9), (false, 9)),
            (item(false, 0), item(true, 0), (true, 0)),
            (item(false, 7), item(true, 7), (true, 7)),
        ] {
            // Os dois lados chegam ao mesmo resultado.
            assert_eq!(merged(a.clone(), b.clone()), expected);
            assert_eq!(merged(b, a), expected);
        }
    }

    #[test]
    fn item_em_foco_precisa_existir_e_estar_por_fazer() {
        let mut config = Config::parse(
            "materias = ['A', 'B']\nmateria_atual = 'A'\n[[checklists]]\nmateria = 'A'\n\
             atual = 'x'\nitens = [{ texto = 'x' }, { texto = 'y' }]\n\
             [[checklists]]\nmateria = 'B'\natual = 'sumiu'\nitens = [{ texto = 'z' }]",
        )
        .unwrap();
        assert_eq!((config.focus_item(), config.focus_item_of("B")), ("x", ""));
        config.check_item("A", "y", true);
        assert_eq!(config.focus_item(), "x");
        // Feito ou removido, deixa de receber tempo.
        config.check_item("A", "x", true);
        assert_eq!(config.focus_item(), "");
        config.set_focus_item("A", "x");
        assert_eq!(config.focus_item(), "");
        config.check_item("A", "y", false);
        config.set_focus_item("A", "y");
        assert_eq!(config.focus_item(), "y");
        config.remove_item("A", "y");
        assert_eq!(config.focus_item(), "");
    }

    #[test]
    fn grava_e_le_de_volta() {
        let config = Config {
            foco_min: 50,
            som: false,
            materia_atual: "Lab. \"RLC\" \\ C:".into(),
            materias: vec!["Física".into(), "Lab. \"RLC\" \\ C:".into()],
            descricoes: vec![Note {
                materia: "Física".into(),
                texto: "Ler o \"cap. 2\"\\n\n- lista '''3''' \\ \"\"\"".into(),
            }],
            ritmo_personalizado: [50, 5, 15],
            checklists: vec![Checklist {
                materia: "Física".into(),
                atual: "Lista 2".into(),
                itens: vec![
                    Item {
                        texto: "Leis de \"Newton\" \\ {1}, [2]".into(),
                        feito: true,
                        horas: 0,
                        marcado: 1_767_222_000,
                    },
                    Item {
                        texto: "Lista 2".into(),
                        feito: false,
                        horas: 0,
                        marcado: 1_767_222_000,
                    },
                ],
            }],
            grupos: vec![Group {
                nome: "Exatas \"1\"".into(),
                materias: vec!["Física".into()],
                ultima: "Física".into(),
            }],
            metas: vec![Goal {
                materia: "Lab. \"RLC\" \\ C:".into(),
                horas: 12,
                por_semana: true,
            }],
            cronograma: vec![Slot::new(5, 480, 90, "Física")],
            cronograma_mensal: vec![Slot::on(
                "2027-01-15".parse().unwrap(),
                480,
                300,
                "Física",
                "Óptica \"cap. 3\"",
            )],
            agenda_mensal: true,
            conquistas_removidas: vec!["Antiga \"1\"".into(), "Outra".into()],
            ..Config::default()
        };
        assert_eq!(Config::parse(&config.to_toml()).unwrap(), config);
    }

    #[test]
    fn grupo_lembra_a_ultima_materia() {
        let mut config = Config::parse(
            "materias = ['A', 'B', 'C']\nmateria_atual = 'B'\n\
             [[grupos]]\nnome = 'G'\nmaterias = ['A', 'B']\n\
             [[grupos]]\nnome = 'H'\nmaterias = ['C']",
        )
        .unwrap();
        assert_eq!(config.last_of("H"), None);
        config.select("C".into());
        assert_eq!(config.last_of("G").unwrap(), "B");
        assert_eq!(config.last_of("H").unwrap(), "C");
        config.set_filter("G");
        assert!(config.in_filter("B") && !config.in_filter("C"));
        // Fora do grupo, ela deixa de valer.
        config.set_group("B", None);
        assert_eq!(config.last_of("G"), None);
    }

    #[test]
    fn cada_cronograma_guarda_o_seu() {
        let mut config = Config::default();
        let date = "2027-01-15".parse().unwrap();
        let session = Slot::on(date, 480, 240, "Leitura", "Edital");
        assert!(config.add_slot(Slot::new(4, 480, 60, "Estudo")));
        assert!(
            config.add_slot(session.clone()),
            "não conflita com a semana"
        );
        assert!(!config.add_slot(session), "repetida");
        assert_eq!(config.agenda()[0].materia, "Estudo");
        config.agenda_mensal = true;
        assert_eq!(config.agenda()[0].materia, "Leitura");
        let wrong = "[[cronograma]]\ndia = '2027-01-15'\ninicio = '19:00'\nminutos = 60\nmateria = 'Estudo'";
        assert!(Config::parse(wrong).is_err());
        assert!(Config::parse(&wrong.replace("cronograma", "cronograma_mensal")).is_ok());
    }

    #[test]
    fn ritmo_personalizado_e_lembrado() {
        let mut config = Config::parse("foco_min = 40\npausa_curta_min = 8").unwrap();
        assert_eq!(config.custom_pace(), [40, 8, 15]);
        config.set_pace([25, 5, 15]);
        let config = config.validated().unwrap();
        assert_eq!(config.preset(), Some(0));
        assert_eq!(config.custom_pace(), [40, 8, 15]);
    }

    #[test]
    fn meta_total_e_a_soma_do_checklist() {
        let mut config = Config::parse(
            "materias = ['A', 'B']\n[[checklists]]\nmateria = 'A'\n\
             itens = [{ texto = 'Leis (10h): Ohm' }, { texto = 'Nós ( 14h )' }]\n\
             [[metas]]\nmateria = 'A'\nhoras = 90",
        )
        .unwrap();
        let goal = |c: &Config, s: &str| {
            let goal = c.metas.iter().find(|g| g.materia == s);
            goal.map(|g| (g.horas, g.por_semana))
        };
        assert_eq!(config.checklist_of("A")[0].title(), "Leis: Ohm (10h)");
        assert_eq!(config.checklist_of("A")[1].texto, "Nós");
        assert_eq!(goal(&config, "A"), Some((24, false)));
        config.set_item_hours("A", "Nós", 5);
        assert_eq!(goal(&config, "A"), Some((15, false)));
        config.add_items("B", vec![Item::new("sem horas (a revisar)")]);
        assert_eq!(goal(&config, "B"), None);
        config.set_item_hours("B", "sem horas (a revisar)", 2);
        assert_eq!(goal(&config, "B"), Some((2, false)));
        // A semanal é escolhida à mão; ao voltar para o total, vale a soma.
        let weekly = |horas, por_semana| Goal {
            materia: "A".into(),
            horas,
            por_semana,
        };
        config.set_goal(weekly(4, true));
        assert_eq!(goal(&config, "A"), Some((4, true)));
        config.set_goal(weekly(4, false));
        assert_eq!(goal(&config, "A"), Some((15, false)));
        config.remove_item("A", "Leis: Ohm");
        assert_eq!(goal(&config, "A"), Some((5, false)));
        config.remove_item("A", "Nós");
        assert_eq!(goal(&config, "A"), None);
    }

    #[test]
    fn checklist_sem_repetidos_nem_vazios() {
        let mut config = Config::parse(
            "materias = ['A', 'B']\n[[checklists]]\nmateria = ' A '\n\
             itens = [{ texto = ' um  dois ', feito = true }, { texto = 'um dois' }, { texto = ' ' }]\n\
             [[checklists]]\nmateria = 'Sumiu'\nitens = [{ texto = 'x' }]",
        )
        .unwrap();
        assert_eq!(config.checklists.len(), 1);
        assert_eq!(config.checklist_of("A").len(), 1);
        assert!(config.checklist_of("A")[0].feito);
        config.add_items("B", vec![Item::new("três")]);
        config.check_item("B", "três", true);
        config.check_item("B", "três", false);
        assert!(!config.checklist_of("B")[0].feito);
        config.remove_item("B", "três");
        assert!(config.checklist_of("B").is_empty());
        assert_eq!(config.checklists.len(), 1);
    }

    #[test]
    fn campos_ausentes_usam_o_padrao() {
        let config = Config::parse("foco_min = 40").unwrap();
        assert_eq!(config.foco_min, 40);
        assert_eq!(config.pausa_curta_min, 5);
    }

    #[test]
    fn rejeita_valores_invalidos() {
        for text in [
            "foco_min = 0",
            "pausa_longa_min = 9999",
            "focos_por_ciclo = 0",
            "materias = [\" \"]",
            "[[metas]]\nmateria = 'Estudo'\nhoras = 0",
            "[[cronograma]]\ndia = 'segunda'\ninicio = '19:00'\nminutos = 60\nmateria = 'Estudo'",
            "foco_mim = 25",
            "foco_min = ",
        ] {
            assert!(Config::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn cada_materia_fica_em_um_grupo_so() {
        let mut config = Config::parse(
            "materias = ['Violão', 'Canto', 'Cálculo']\n\
             [[grupos]]\nnome = ' Música '\nmaterias = ['Canto', 'Sumiu', 'Violão']\n\
             [[grupos]]\nnome = 'Exatas'\nmaterias = ['Canto']\n\
             [[grupos]]\nnome = 'Música'\n[[grupos]]\nnome = ' '",
        )
        .unwrap();
        assert_eq!(config.grupos.len(), 2);
        assert_eq!(config.grupos[0].materias, ["Canto", "Violão"]);
        assert!(config.grupos[1].materias.is_empty());
        config.set_group("Canto", Some("Exatas"));
        config.set_group("Sumiu", Some("Exatas"));
        let names = |c: &Config| -> Vec<(Option<String>, String)> {
            let sections = c.subjects_by_group();
            let text = |v: Vec<&String>| v.into_iter().cloned().collect::<Vec<_>>().join(",");
            sections
                .into_iter()
                .map(|(g, s)| (g.map(Into::into), text(s)))
                .collect()
        };
        let expected = [
            (Some("Música".into()), "Violão".into()),
            (Some("Exatas".into()), "Canto".into()),
            (None, "Cálculo".into()),
        ];
        assert_eq!(names(&config), expected);
        config.set_filter("Exatas");
        let shown = config.filtered_subjects();
        assert_eq!(shown, [(Some("Exatas"), vec![&"Canto".to_string()])]);
        config.remove_group("Exatas");
        assert_eq!(config.filtro_grupo, "");
        assert_eq!(config.filtered_subjects().len(), 2);
        config.set_group("Violão", None);
        assert_eq!(config.group_of("Violão"), None);
    }

    #[test]
    fn descricao_e_opcional_e_so_de_materias_da_lista() {
        let mut config = Config::parse(
            "materias = ['A', 'B']\n[[descricoes]]\nmateria = ' A '\ntexto = ' ler '\n\
             [[descricoes]]\nmateria = 'A'\ntexto = 'outra'\n\
             [[descricoes]]\nmateria = 'Sumiu'\ntexto = 'x'",
        )
        .unwrap();
        assert_eq!(config.descricoes.len(), 1);
        assert_eq!(config.note_of("A"), Some("ler"));
        assert_eq!(config.note_of("B"), None);
        config.set_note("B", &"á".repeat(MAX_NOTE + 9));
        assert_eq!(config.note_of("B").unwrap().chars().count(), MAX_NOTE);
        config.set_note("B", "  \n ");
        config.set_note("Sumiu", "x");
        assert_eq!(config.descricoes.len(), 1);
    }

    #[test]
    fn metas_repetidas_ou_de_materias_removidas_somem() {
        let goal = |name: &str, hours| Goal {
            materia: name.into(),
            horas: hours,
            por_semana: false,
        };
        let config = Config {
            metas: vec![goal("Estudo", 5), goal("Sumiu", 5), goal(" Estudo ", 9)],
            ..Config::default()
        };
        assert_eq!(config.validated().unwrap().metas, [goal("Estudo", 5)]);
    }

    #[test]
    fn materia_desconhecida_vira_a_primeira() {
        let config = Config::parse("materia_atual = 'X'\nmaterias = ['A', 'B', 'A']").unwrap();
        assert_eq!(config.materia_atual, "A");
        assert_eq!(config.materias, ["A", "B"]);
    }

    #[test]
    fn troca_uma_sessao_sem_perder_a_antiga() {
        let slot = |start, minutes, subject| Slot::new(0, start, minutes, subject);
        let mut config = Config {
            materias: vec!["A".into(), "B".into()],
            cronograma: vec![slot(480, 60, "A"), slot(600, 60, "B")],
            ..Config::default()
        };
        let before = config.cronograma.clone();
        let old = before[0].clone();
        for bad in [slot(570, 60, "A"), slot(480, 60, "C"), slot(1430, 60, "A")] {
            assert!(!config.change_slot(&old, bad));
            assert_eq!(config.cronograma, before);
        }
        // Pode encostar no próprio horário antigo e trocar de lugar na ordem.
        assert!(config.change_slot(&old, slot(510, 60, "B")));
        assert!(config.change_slot(&slot(510, 60, "B"), slot(700, 30, "A")));
        assert_eq!(config.cronograma, [slot(600, 60, "B"), slot(700, 30, "A")]);
        assert!(!config.change_slot(&old, slot(0, 30, "A")), "já não existe");
    }
}
