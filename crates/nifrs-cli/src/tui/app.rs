use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::env;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use nifrs_core::query::{
    Database, DatabaseStatus, EntityProfile, SearchFilter, SearchHit, SearchSourceFilter,
};

use super::operacao::{Action, Operations};
use super::plano::{PlanAction, Planner};
use crate::tui::export::{export_csv, export_json, export_report_html};

const PROFILE_CACHE_CAPACITY: usize = 64;
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(120);
const NAV_PROFILE_DEBOUNCE: Duration = Duration::from_millis(80);
const IDLE_POLL_TIMEOUT: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Search,
    Results,
    Detail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailTab {
    Resumo,
    Prr,
    Pt2030,
    Pt2020,
    FundosUe,
    Base,
    Igf,
    BeneficiosFiscais,
    Analise,
    Fontes,
}

impl DetailTab {
    pub const ALL: [DetailTab; 10] = [
        DetailTab::Resumo,
        DetailTab::Prr,
        DetailTab::Pt2030,
        DetailTab::Pt2020,
        DetailTab::FundosUe,
        DetailTab::Base,
        DetailTab::Igf,
        DetailTab::BeneficiosFiscais,
        DetailTab::Analise,
        DetailTab::Fontes,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&t| t == self).unwrap_or(0)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Resumo => "1 Resumo",
            Self::Prr => "2 PRR",
            Self::Pt2030 => "3 PT2030",
            Self::Pt2020 => "4 PT2020",
            Self::FundosUe => "5 Fundos UE",
            Self::Base => "6 BASE",
            Self::Igf => "7 IGF",
            Self::BeneficiosFiscais => "8 Benef. Fisc.",
            Self::Analise => "9 Análise",
            Self::Fontes => "0 Fontes",
        }
    }

    pub fn short_title(self) -> &'static str {
        match self {
            Self::Resumo => "1 Res",
            Self::Prr => "2 PRR",
            Self::Pt2030 => "3 2030",
            Self::Pt2020 => "4 2020",
            Self::FundosUe => "5 UE",
            Self::Base => "6 BASE",
            Self::Igf => "7 IGF",
            Self::BeneficiosFiscais => "8 BF",
            Self::Analise => "9 Anál",
            Self::Fontes => "0 Font",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseRoleFilter {
    Adjudicatario,
    Adjudicante,
}

pub struct App {
    pub(super) operations: Option<Operations>,
    pub(super) planner: Option<Planner>,
    pub query: String,
    pub focus: Focus,
    pub tab: DetailTab,
    pub base_role: BaseRoleFilter,
    pub hits: Vec<SearchHit>,
    pub selected: usize,
    pub profile: Option<Arc<EntityProfile>>,
    pub detail_scroll: u16,
    /// Máximo de linhas roláveis no último frame (preenchido pelo renderer para `G`/`End` e clamp)
    pub max_detail_scroll: Cell<u16>,
    pub status: DatabaseStatus,
    pub toast: Option<String>,
    pub show_help: bool,
    pub should_quit: bool,
    /// Prazo de debounce para executar a pesquisa FTS após digitar
    pending_search_at: Option<Instant>,
    /// Prazo de debounce para carregar o perfil selecionado
    pending_profile_at: Option<Instant>,
    /// Cache LRU em memória de perfis já consultados (revisitas em 0 ms, zero clones profundos)
    profile_cache: HashMap<String, Arc<EntityProfile>>,
    cache_order: VecDeque<String>,
}

impl App {
    pub fn new(db: &Database, initial_query: Option<String>) -> nifrs_core::error::Result<Self> {
        let status = db.sources_status()?;
        let mut app = Self {
            operations: None,
            planner: None,
            query: initial_query.unwrap_or_default(),
            focus: Focus::Search,
            tab: DetailTab::Resumo,
            base_role: BaseRoleFilter::Adjudicatario,
            hits: Vec::new(),
            selected: 0,
            profile: None,
            detail_scroll: 0,
            max_detail_scroll: Cell::new(0),
            status,
            toast: None,
            show_help: false,
            should_quit: false,
            pending_search_at: None,
            pending_profile_at: None,
            profile_cache: HashMap::new(),
            cache_order: VecDeque::new(),
        };

        if !app.query.trim().is_empty() {
            app.run_search(db, true);
            if !app.hits.is_empty() {
                app.focus = Focus::Results;
            }
        }
        Ok(app)
    }

    /// Período coberto pelos contratos detalhados do Portal BASE presentes na base local,
    /// agrupando apenas anos consecutivos (ex.: `2024, 2026` ou `2024–2026`).
    pub fn base_period_label(&self) -> String {
        let mut years: Vec<u16> = self
            .status
            .sources
            .iter()
            .filter_map(|s| s.fonte.strip_prefix("base_contratos_"))
            .filter_map(|y| y.parse::<u16>().ok())
            .collect();
        years.sort_unstable();
        years.dedup();
        if years.is_empty() {
            return "período disponível".to_string();
        }
        let mut ranges: Vec<String> = Vec::new();
        let mut start = years[0];
        let mut prev = years[0];
        for &y in &years[1..] {
            if y == prev + 1 {
                prev = y;
            } else {
                ranges.push(if start == prev {
                    start.to_string()
                } else {
                    format!("{start}–{prev}")
                });
                start = y;
                prev = y;
            }
        }
        ranges.push(if start == prev {
            start.to_string()
        } else {
            format!("{start}–{prev}")
        });
        ranges.join(", ")
    }

    pub fn is_profile_pending(&self) -> bool {
        self.pending_search_at.is_some() || self.pending_profile_at.is_some()
    }

    /// Tempo ideal de espera no `event::poll`: acorda no instante exato do próximo debounce ou dorme 250 ms em repouso.
    pub fn next_poll_timeout(&self) -> Duration {
        let now = Instant::now();
        let next_deadline = match (self.pending_search_at, self.pending_profile_at) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        };
        match next_deadline {
            Some(deadline) => deadline
                .saturating_duration_since(now)
                .clamp(Duration::from_millis(5), Duration::from_millis(50)),
            None => IDLE_POLL_TIMEOUT,
        }
    }

    fn schedule_search(&mut self) {
        self.toast = None;
        self.detail_scroll = 0;
        self.pending_profile_at = None;
        if self.query.trim().is_empty() {
            self.pending_search_at = None;
            self.hits.clear();
            self.selected = 0;
            self.profile = None;
            return;
        }
        self.pending_search_at = Some(Instant::now() + SEARCH_DEBOUNCE);
    }

    /// Chamado pelo event loop para concluir pesquisas FTS e carregamentos após o debounce.
    /// Devolve `true` se o estado visual mudou e requer redesenho.
    pub fn tick(&mut self, db: &Database) -> bool {
        let now = Instant::now();
        if let Some(deadline) = self.pending_search_at
            && now >= deadline
        {
            self.pending_search_at = None;
            self.run_search(db, true);
            return true;
        }
        if let Some(deadline) = self.pending_profile_at
            && now >= deadline
        {
            self.pending_profile_at = None;
            self.load_selected_profile(db);
            return true;
        }
        false
    }

    pub fn run_search(&mut self, db: &Database, immediate_profile: bool) {
        self.toast = None;
        self.selected = 0;
        self.detail_scroll = 0;
        self.pending_search_at = None;
        self.pending_profile_at = None;

        let trimmed = self.query.trim();
        if trimmed.is_empty() {
            self.hits.clear();
            self.profile = None;
            return;
        }

        let mut filter = SearchFilter {
            limit: 50,
            ..Default::default()
        };
        match trimmed
            .split_once(':')
            .map(|(key, value)| (key.to_ascii_lowercase(), value.trim()))
        {
            Some((key, value)) if !value.is_empty() && key == "cpv" => {
                filter.cpv = Some(value.into())
            }
            Some((key, value)) if !value.is_empty() && key == "cae" => {
                filter.cae = Some(value.into())
            }
            Some((key, value)) if !value.is_empty() && key == "freguesias" => {
                filter.fonte = Some(SearchSourceFilter::Freguesias);
                filter.sede = Some(value.into());
                filter.limit = 200;
            }
            _ => filter.query = Some(trimmed.into()),
        }
        match db.search_entities_filtered(&filter) {
            Ok(hits) => {
                self.hits = hits;
                if let Some(first_nif) = self.hits.first().map(|h| h.nif.clone()) {
                    if let Some(cached) = self.cache_get(&first_nif) {
                        // Cache hit: atualiza instantaneamente em 0 ms sem aguardar debounce
                        self.apply_profile(Some(cached));
                    } else if immediate_profile {
                        self.load_selected_profile(db);
                    } else {
                        // Limpa perfil anterior para nunca apresentar dados de outro NIF durante o debounce
                        if self.profile.as_ref().map(|p| p.nif.as_str()) != Some(first_nif.as_str())
                        {
                            self.profile = None;
                        }
                        self.pending_profile_at = Some(Instant::now() + SEARCH_DEBOUNCE);
                    }
                } else {
                    self.profile = None;
                }
            }
            Err(e) => {
                self.hits.clear();
                self.profile = None;
                self.toast = Some(format!("Erro na pesquisa: {e}"));
            }
        }
    }

    fn apply_profile(&mut self, prof: Option<Arc<EntityProfile>>) {
        if let Some(p) = &prof {
            let per_adj = p.portal_base.como_adjudicatario.total_no_periodo;
            let per_buy = p.portal_base.como_adjudicante.total_no_periodo;
            if per_adj > 0 || per_buy > 0 {
                self.base_role = if per_buy > per_adj {
                    BaseRoleFilter::Adjudicante
                } else {
                    BaseRoleFilter::Adjudicatario
                };
            } else if let Some(h) = &p.portal_base.resumo_historico {
                self.base_role = if h.tot_adjudicante > h.tot_adjudicatario {
                    BaseRoleFilter::Adjudicante
                } else {
                    BaseRoleFilter::Adjudicatario
                };
            } else if p.portal_base.anuncios.total_anuncios > 0 {
                self.base_role = BaseRoleFilter::Adjudicante;
            } else {
                self.base_role = BaseRoleFilter::Adjudicatario;
            }
        }
        self.profile = prof;
    }

    fn cache_get(&mut self, nif: &str) -> Option<Arc<EntityProfile>> {
        let prof = self.profile_cache.get(nif).cloned()?;
        self.cache_order.retain(|k| k != nif);
        self.cache_order.push_back(nif.to_string());
        Some(prof)
    }

    fn cache_insert(&mut self, prof: Arc<EntityProfile>) {
        let nif = prof.nif.clone();
        if self.profile_cache.contains_key(&nif) {
            self.cache_order.retain(|k| k != &nif);
        } else if self.profile_cache.len() >= PROFILE_CACHE_CAPACITY
            && let Some(evicted) = self.cache_order.pop_front()
        {
            self.profile_cache.remove(&evicted);
        }
        self.cache_order.push_back(nif.clone());
        self.profile_cache.insert(nif, prof);
    }

    /// Navegação rápida na lista de resultados: serve em 0 ms se o NIF estiver em cache,
    /// ou agenda um debounce curto (80 ms) para não bloquear ao percorrer várias entidades seguidas.
    fn select_hit_debounced(&mut self) {
        self.detail_scroll = 0;
        self.pending_profile_at = None;
        let Some(target_nif) = self.hits.get(self.selected).map(|h| h.nif.clone()) else {
            self.profile = None;
            return;
        };
        if let Some(cached) = self.cache_get(&target_nif) {
            self.apply_profile(Some(cached));
            return;
        }
        if self.profile.as_ref().map(|p| p.nif.as_str()) != Some(target_nif.as_str()) {
            self.profile = None;
        }
        self.pending_profile_at = Some(Instant::now() + NAV_PROFILE_DEBOUNCE);
    }

    pub fn load_selected_profile(&mut self, db: &Database) {
        self.detail_scroll = 0;
        self.pending_profile_at = None;
        let Some(hit) = self.hits.get(self.selected) else {
            self.profile = None;
            return;
        };
        let target_nif = hit.nif.clone();
        if let Some(cached) = self.cache_get(&target_nif) {
            self.apply_profile(Some(cached));
            return;
        }
        match db.lookup_nif(&target_nif, 50) {
            Ok(prof) => {
                let arc_prof = prof.map(Arc::new);
                if let Some(p) = &arc_prof {
                    self.cache_insert(Arc::clone(p));
                }
                self.apply_profile(arc_prof);
            }
            Err(e) => {
                self.profile = None;
                self.toast = Some(format!("Erro ao carregar NIF: {e}"));
            }
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent, db: &Database) {
        // Ctrl+C sai sempre
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }

        // Modal de ajuda: fecha com Esc, ? ou q
        if self.show_help {
            if matches!(
                key.code,
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter
            ) {
                self.show_help = false;
            }
            return;
        }

        if let Some(operations) = self.operations.as_mut() {
            match operations.handle(key, db) {
                Action::Stay => {}
                Action::Close => self.operations = None,
                Action::Entity(nif, tab) => {
                    self.operations = None;
                    if let Some(plan) = &mut self.planner {
                        plan.visible = false;
                    }
                    self.query = nif;
                    self.run_search(db, true);
                    self.focus = Focus::Results;
                    self.set_tab(tab);
                }
            }
            return;
        }

        if key.code == KeyCode::F(4) {
            let from_plan = self.planner.as_ref().is_some_and(|p| p.visible);
            if self.pending_search_at.is_some() {
                self.run_search(db, true);
            } else if self.pending_profile_at.is_some() {
                self.load_selected_profile(db);
            }
            let profile = if from_plan {
                None
            } else {
                self.profile.as_deref()
            };
            self.operations = Some(Operations::new(profile, self.tab));
            return;
        }

        if key.code == KeyCode::F(2) {
            if let Some(planner) = &mut self.planner {
                planner.visible = !planner.visible;
            } else {
                self.planner = Some(Planner::new(db, String::new(), String::new(), None));
            }
            return;
        }
        if let Some(plan) = self.planner.as_mut().filter(|p| p.visible) {
            match plan.handle_key(key, db) {
                PlanAction::Continue => {}
                PlanAction::Quit => self.should_quit = true,
                PlanAction::Entity(nif) => {
                    plan.visible = false;
                    self.query = nif;
                    self.run_search(db, true);
                    self.focus = Focus::Results;
                    self.set_tab(DetailTab::Pt2030);
                }
            }
            return;
        }

        if key.code == KeyCode::F(3) && self.focus != Focus::Search {
            if let Some(hit) = self.hits.get(self.selected) {
                self.planner = Some(Planner::new(
                    db,
                    String::new(),
                    String::new(),
                    Some(hit.nif.clone()),
                ));
            } else {
                self.toast = Some("Seleciona uma entidade para cruzar com o plano.".into());
            }
            return;
        }

        if self.focus == Focus::Search {
            match key.code {
                KeyCode::Esc => {
                    if self.pending_search_at.is_some() {
                        self.run_search(db, true);
                    } else if self.pending_profile_at.is_some() {
                        self.load_selected_profile(db);
                    }
                    self.focus = Focus::Results;
                }
                KeyCode::Enter => {
                    self.run_search(db, true);
                    if !self.hits.is_empty() {
                        self.focus = Focus::Results;
                    }
                }
                KeyCode::Backspace => {
                    self.query.pop();
                    self.schedule_search();
                }
                KeyCode::Down => {
                    if self.pending_search_at.is_some() {
                        self.run_search(db, true);
                    } else if self.pending_profile_at.is_some() {
                        self.load_selected_profile(db);
                    }
                    if !self.hits.is_empty() {
                        self.focus = Focus::Results;
                    }
                }
                KeyCode::Tab => {
                    self.tab = self.tab.next();
                    self.detail_scroll = 0;
                }
                KeyCode::Char(c) => {
                    self.query.push(c);
                    self.schedule_search();
                }
                _ => {}
            }
            return;
        }

        // Modo navegação (Results ou Detail)
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('?') => self.show_help = true,
            KeyCode::Char('/') => {
                self.focus = Focus::Search;
                self.toast = None;
            }
            KeyCode::Esc => {
                self.focus = Focus::Results;
            }
            KeyCode::Enter => {
                if self.pending_profile_at.is_some() {
                    self.load_selected_profile(db);
                }
                self.focus = if self.focus == Focus::Results {
                    Focus::Detail
                } else {
                    Focus::Results
                };
            }
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                self.tab = self.tab.next();
                self.detail_scroll = 0;
            }
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                self.tab = self.tab.prev();
                self.detail_scroll = 0;
            }
            KeyCode::Char('1') => self.set_tab(DetailTab::Resumo),
            KeyCode::Char('2') => self.set_tab(DetailTab::Prr),
            KeyCode::Char('3') => self.set_tab(DetailTab::Pt2030),
            KeyCode::Char('4') => self.set_tab(DetailTab::Pt2020),
            KeyCode::Char('5') => self.set_tab(DetailTab::FundosUe),
            KeyCode::Char('6') => self.set_tab(DetailTab::Base),
            KeyCode::Char('7') => self.set_tab(DetailTab::Igf),
            KeyCode::Char('8') => self.set_tab(DetailTab::BeneficiosFiscais),
            KeyCode::Char('9') => self.set_tab(DetailTab::Analise),
            KeyCode::Char('0') => self.set_tab(DetailTab::Fontes),
            KeyCode::Char('a') if self.tab == DetailTab::Base => {
                if self.pending_profile_at.is_some() {
                    self.load_selected_profile(db);
                }
                self.base_role = match self.base_role {
                    BaseRoleFilter::Adjudicatario => BaseRoleFilter::Adjudicante,
                    BaseRoleFilter::Adjudicante => BaseRoleFilter::Adjudicatario,
                };
                self.detail_scroll = 0;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.focus == Focus::Detail {
                    let max_s = self.max_detail_scroll.get();
                    self.detail_scroll = self.detail_scroll.saturating_add(1).min(max_s);
                } else if !self.hits.is_empty() && self.selected + 1 < self.hits.len() {
                    self.selected += 1;
                    self.select_hit_debounced();
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.focus == Focus::Detail {
                    let max_s = self.max_detail_scroll.get();
                    self.detail_scroll = self.detail_scroll.min(max_s).saturating_sub(1);
                } else if self.selected > 0 {
                    self.selected -= 1;
                    self.select_hit_debounced();
                }
            }
            KeyCode::PageDown => {
                if self.focus == Focus::Results && !self.hits.is_empty() {
                    let next = (self.selected + 10).min(self.hits.len() - 1);
                    if next != self.selected {
                        self.selected = next;
                        self.select_hit_debounced();
                    }
                } else {
                    let max_s = self.max_detail_scroll.get();
                    self.detail_scroll =
                        self.detail_scroll.min(max_s).saturating_add(12).min(max_s);
                }
            }
            KeyCode::PageUp => {
                if self.focus == Focus::Results && !self.hits.is_empty() {
                    let prev = self.selected.saturating_sub(10);
                    if prev != self.selected {
                        self.selected = prev;
                        self.select_hit_debounced();
                    }
                } else {
                    let max_s = self.max_detail_scroll.get();
                    self.detail_scroll = self.detail_scroll.min(max_s).saturating_sub(12);
                }
            }
            KeyCode::Home | KeyCode::Char('g') => {
                if self.focus == Focus::Results && !self.hits.is_empty() {
                    if self.selected != 0 {
                        self.selected = 0;
                        self.select_hit_debounced();
                    }
                } else {
                    self.detail_scroll = 0;
                }
            }
            KeyCode::End | KeyCode::Char('G') => {
                if self.focus == Focus::Results && !self.hits.is_empty() {
                    let last = self.hits.len() - 1;
                    if self.selected != last {
                        self.selected = last;
                        self.select_hit_debounced();
                    }
                } else {
                    self.detail_scroll = self.max_detail_scroll.get();
                }
            }
            KeyCode::Char('e') => self.do_export_json(db),
            KeyCode::Char('c') => self.do_export_csv(db),
            KeyCode::Char('r') => self.do_export_report_html(db),
            _ => {}
        }
    }

    fn set_tab(&mut self, tab: DetailTab) {
        self.tab = tab;
        self.detail_scroll = 0;
    }

    fn load_for_export(&mut self, db: &Database, limit: usize) -> Option<EntityProfile> {
        let nif = self
            .hits
            .get(self.selected)
            .map(|h| h.nif.clone())
            .or_else(|| self.profile.as_ref().map(|p| p.nif.clone()));
        let Some(nif) = nif else {
            self.toast = Some("Seleciona primeiro uma entidade para exportar.".into());
            return None;
        };
        match db.lookup_nif(&nif, limit) {
            Ok(Some(p)) => Some(p),
            Ok(None) => {
                self.toast = Some("Entidade não encontrada para exportação.".into());
                None
            }
            Err(e) => {
                self.toast = Some(format!("Erro ao carregar entidade para exportação: {e}"));
                None
            }
        }
    }

    fn do_export_json(&mut self, db: &Database) {
        let Some(full) = self.load_for_export(db, 1_000_000) else {
            return;
        };
        let cwd = env::current_dir().unwrap_or_else(|_| ".".into());
        match export_json(&full, &cwd) {
            Ok(path) => {
                self.toast = Some(format!("JSON completo exportado: {}", path.display()));
            }
            Err(e) => {
                self.toast = Some(format!("Erro ao exportar JSON: {e}"));
            }
        }
    }

    fn do_export_csv(&mut self, db: &Database) {
        let Some(full) = self.load_for_export(db, 1_000_000) else {
            return;
        };
        let cwd = env::current_dir().unwrap_or_else(|_| ".".into());
        match export_csv(&full, &cwd) {
            Ok(path) => {
                self.toast = Some(format!("CSV completo exportado: {}", path.display()));
            }
            Err(e) => {
                self.toast = Some(format!("Erro ao exportar CSV: {e}"));
            }
        }
    }

    fn do_export_report_html(&mut self, db: &Database) {
        let Some(profile) = self.load_for_export(db, 25) else {
            return;
        };
        let cwd = env::current_dir().unwrap_or_else(|_| ".".into());
        match export_report_html(db, &profile, &cwd) {
            Ok(path) => {
                self.toast = Some(format!("Relatório HTML/PDF exportado: {}", path.display()));
            }
            Err(e) => {
                self.toast = Some(format!("Erro ao exportar relatório HTML: {e}"));
            }
        }
    }
}

#[cfg(test)]
impl App {
    /// Construtor auxiliar para testes headless sem precisar de abrir SQLite em disco.
    pub(crate) fn from_test_parts(
        query: String,
        hits: Vec<SearchHit>,
        profile: Option<EntityProfile>,
        status: DatabaseStatus,
    ) -> Self {
        let mut app = Self {
            operations: None,
            planner: None,
            query,
            focus: Focus::Results,
            tab: DetailTab::Resumo,
            base_role: BaseRoleFilter::Adjudicatario,
            hits,
            selected: 0,
            profile: None,
            detail_scroll: 0,
            max_detail_scroll: Cell::new(0),
            status,
            toast: None,
            show_help: false,
            should_quit: false,
            pending_search_at: None,
            pending_profile_at: None,
            profile_cache: HashMap::new(),
            cache_order: VecDeque::new(),
        };
        app.apply_profile(profile.map(Arc::new));
        app
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventState;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: crossterm::event::KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    #[test]
    fn debounces_search_caches_profiles_and_handles_help_and_navigation() {
        let dir = std::env::temp_dir().join(format!("nifrs-tui-app-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let db_path = dir.join("tui.sqlite");
        let _ = std::fs::remove_file(&db_path);
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            nifrs_core::schema::init_schema(&conn).unwrap();
            conn.execute(
                "INSERT INTO entidades (nif, kind, nome_principal, sede) VALUES ('500391670', 'pessoa_coletiva', 'AGUA DO FASTIO SA', 'Terras de Bouro')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO entidades (nif, kind, nome_principal, sede) VALUES ('500051070', 'administracao_publica', 'MUNICIPIO DE LISBOA', 'Lisboa')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO base_entidades_resumo (nif, designacao, num_contratos, tot_adjudicatario, tot_valor_adjudicatario, tot_adjudicante, tot_valor_adjudicante) VALUES ('500051070', 'MUNICIPIO DE LISBOA', 100, 2, 1000.0, 98, 500000.0)",
                [],
            )
            .unwrap();
            nifrs_core::schema::finalize_canonical_and_fts(&conn).unwrap();
        }

        let db = Database::open_readonly(&db_path).unwrap();
        let mut app = App::new(&db, None).unwrap();

        // Escrever na pesquisa não executa FTS nem lookup sincronamente (usa debounce de 120 ms)
        for ch in "lisboa".chars() {
            app.handle_key(key(KeyCode::Char(ch)), &db);
        }
        assert!(app.is_profile_pending());
        assert!(app.hits.is_empty());
        assert!(app.profile.is_none());

        // Enter força pesquisa e carregamento imediato, selecionando papel Adjudicante dominante
        app.handle_key(key(KeyCode::Enter), &db);
        assert!(!app.is_profile_pending());
        assert_eq!(app.hits.len(), 1);
        assert_eq!(app.focus, Focus::Results);
        assert_eq!(
            app.profile.as_ref().map(|p| p.nif.as_str()),
            Some("500051070")
        );
        assert_eq!(app.base_role, BaseRoleFilter::Adjudicante);

        // Mudar pesquisa com debounce para outra entidade não mantém perfil stale durante carregamento
        app.query = "500391670".into();
        app.run_search(&db, false);
        assert!(app.is_profile_pending());
        assert!(app.profile.is_none());

        // Modal de ajuda abre com '?' e fecha com Esc
        app.focus = Focus::Results;
        app.handle_key(key(KeyCode::Char('?')), &db);
        assert!(app.show_help);
        app.handle_key(key(KeyCode::Esc), &db);
        assert!(!app.show_help);

        // Nova pesquisa pelo NIF já em cache serve instantaneamente (0 ms, sem pending)
        app.query = "500051070".into();
        app.run_search(&db, false);
        assert!(!app.is_profile_pending());
        assert_eq!(
            app.profile.as_ref().map(|p| p.nif.as_str()),
            Some("500051070")
        );

        // Na aba BASE, premir 'a' durante carregamento diferido de entidade fora da cache
        // conclui o carregamento primeiro e preserva a escolha do papel feita pelo utilizador.
        app.query = "500391670".into();
        app.run_search(&db, false);
        assert!(app.is_profile_pending());
        app.tab = DetailTab::Base;
        app.focus = Focus::Results;
        app.handle_key(key(KeyCode::Char('a')), &db);
        assert!(!app.is_profile_pending());
        assert_eq!(
            app.profile.as_ref().map(|p| p.nif.as_str()),
            Some("500391670")
        );
        // 500391670 tem papel default Adjudicatario; premir 'a' alterna para Adjudicante e mantém-no
        assert_eq!(app.base_role, BaseRoleFilter::Adjudicante);
        assert!(!app.tick(&db));
        assert_eq!(app.base_role, BaseRoleFilter::Adjudicante);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
