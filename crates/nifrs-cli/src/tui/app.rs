use std::env;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use nifrs_core::query::{Database, DatabaseStatus, EntityProfile, SearchHit};

use crate::tui::export::{export_csv, export_json};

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
            Self::BeneficiosFiscais => "8 Benef. Fiscais",
            Self::Analise => "9 Análise",
            Self::Fontes => "0 Fontes",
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
    pub query: String,
    pub focus: Focus,
    pub tab: DetailTab,
    pub base_role: BaseRoleFilter,
    pub hits: Vec<SearchHit>,
    pub selected: usize,
    pub profile: Option<EntityProfile>,
    pub detail_scroll: u16,
    pub status: DatabaseStatus,
    pub toast: Option<String>,
    pub should_quit: bool,
}

impl App {
    pub fn new(db: &Database, initial_query: Option<String>) -> nifrs_core::error::Result<Self> {
        let status = db.sources_status()?;
        let mut app = Self {
            query: initial_query.unwrap_or_default(),
            focus: Focus::Search,
            tab: DetailTab::Resumo,
            base_role: BaseRoleFilter::Adjudicatario,
            hits: Vec::new(),
            selected: 0,
            profile: None,
            detail_scroll: 0,
            status,
            toast: None,
            should_quit: false,
        };

        if !app.query.trim().is_empty() {
            app.run_search(db);
            if !app.hits.is_empty() {
                app.focus = Focus::Results;
            }
        }
        Ok(app)
    }

    pub fn run_search(&mut self, db: &Database) {
        self.toast = None;
        self.selected = 0;
        self.detail_scroll = 0;

        let trimmed = self.query.trim();
        if trimmed.is_empty() {
            self.hits.clear();
            self.profile = None;
            return;
        }

        match db.search_entities(trimmed, 50) {
            Ok(hits) => {
                self.hits = hits;
                self.load_selected_profile(db);
            }
            Err(e) => {
                self.hits.clear();
                self.profile = None;
                self.toast = Some(format!("Erro na pesquisa: {e}"));
            }
        }
    }

    pub fn load_selected_profile(&mut self, db: &Database) {
        self.detail_scroll = 0;
        let Some(hit) = self.hits.get(self.selected) else {
            self.profile = None;
            return;
        };
        match db.lookup_nif(&hit.nif, 50) {
            Ok(prof) => {
                // Seleciona automaticamente o papel BASE com mais contratos para melhor UX
                if let Some(p) = &prof {
                    if p.portal_base.como_adjudicatario.total_no_periodo == 0
                        && p.portal_base.como_adjudicante.total_no_periodo > 0
                    {
                        self.base_role = BaseRoleFilter::Adjudicante;
                    } else {
                        self.base_role = BaseRoleFilter::Adjudicatario;
                    }
                }
                self.profile = prof;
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

        if self.focus == Focus::Search {
            match key.code {
                KeyCode::Esc => {
                    self.focus = Focus::Results;
                }
                KeyCode::Enter => {
                    self.run_search(db);
                    if !self.hits.is_empty() {
                        self.focus = Focus::Results;
                    }
                }
                KeyCode::Backspace => {
                    self.query.pop();
                    self.run_search(db);
                }
                KeyCode::Down => {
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
                    self.run_search(db);
                }
                _ => {}
            }
            return;
        }

        // Modo navegação (Results ou Detail)
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('/') => {
                self.focus = Focus::Search;
                self.toast = None;
            }
            KeyCode::Esc => {
                self.focus = Focus::Results;
            }
            KeyCode::Enter => {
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
                self.base_role = match self.base_role {
                    BaseRoleFilter::Adjudicatario => BaseRoleFilter::Adjudicante,
                    BaseRoleFilter::Adjudicante => BaseRoleFilter::Adjudicatario,
                };
                self.detail_scroll = 0;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.focus == Focus::Detail {
                    self.detail_scroll = self.detail_scroll.saturating_add(1);
                } else if !self.hits.is_empty() && self.selected + 1 < self.hits.len() {
                    self.selected += 1;
                    self.load_selected_profile(db);
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.focus == Focus::Detail {
                    self.detail_scroll = self.detail_scroll.saturating_sub(1);
                } else if self.selected > 0 {
                    self.selected -= 1;
                    self.load_selected_profile(db);
                }
            }
            KeyCode::PageDown => {
                self.detail_scroll = self.detail_scroll.saturating_add(10);
            }
            KeyCode::PageUp => {
                self.detail_scroll = self.detail_scroll.saturating_sub(10);
            }
            KeyCode::Char('e') => self.do_export_json(db),
            KeyCode::Char('c') => self.do_export_csv(db),
            _ => {}
        }
    }

    fn set_tab(&mut self, tab: DetailTab) {
        self.tab = tab;
        self.detail_scroll = 0;
    }

    fn do_export_json(&mut self, db: &Database) {
        let Some(nif) = self.profile.as_ref().map(|p| p.nif.clone()) else {
            self.toast = Some("Seleciona primeiro uma entidade para exportar.".into());
            return;
        };
        let full = match db.lookup_nif(&nif, 1_000_000) {
            Ok(Some(p)) => p,
            Ok(None) => {
                self.toast = Some("Entidade não encontrada para exportação.".into());
                return;
            }
            Err(e) => {
                self.toast = Some(format!("Erro ao carregar entidade completa: {e}"));
                return;
            }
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
        let Some(nif) = self.profile.as_ref().map(|p| p.nif.clone()) else {
            self.toast = Some("Seleciona primeiro uma entidade para exportar.".into());
            return;
        };
        let full = match db.lookup_nif(&nif, 1_000_000) {
            Ok(Some(p)) => p,
            Ok(None) => {
                self.toast = Some("Entidade não encontrada para exportação.".into());
                return;
            }
            Err(e) => {
                self.toast = Some(format!("Erro ao carregar entidade completa: {e}"));
                return;
            }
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
}
