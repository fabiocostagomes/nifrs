//! O plano e as fichas de entidades mantêm pesquisas e seleções independentes.
use std::cell::Cell;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use nifrs_core::query::{Aviso, AvisoPrevisto, CorrespondenciaAviso, Database, PlanoAvisos};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph, Wrap};

use crate::format::{fmt_eur, fmt_pct};

pub(super) enum PlanAction {
    Continue,
    Entity(String),
    Quit,
}

enum Editing {
    Text(String),
    Date(String),
}

struct Portrait {
    call: Aviso,
    selected: usize,
}

pub(super) struct Planner {
    pub visible: bool,
    query: String,
    since: String,
    beneficiary: Option<String>,
    editing: Option<Editing>,
    plan: Option<PlanoAvisos>,
    selected: usize,
    edition: usize,
    portrait: Option<Portrait>,
    error: Option<String>,
    scroll: u16,
    max_scroll: Cell<u16>,
}

impl Planner {
    pub fn new(db: &Database, query: String, since: String, beneficiary: Option<String>) -> Self {
        let mut state = Self {
            visible: true,
            query,
            since,
            beneficiary,
            editing: None,
            plan: None,
            selected: 0,
            edition: 0,
            portrait: None,
            error: None,
            scroll: 0,
            max_scroll: Cell::new(0),
        };
        state.search(db);
        state
    }

    fn search(&mut self, db: &Database) {
        self.selected = 0;
        self.edition = 0;
        self.scroll = 0;
        self.error = None;
        let since = (!self.since.is_empty()).then_some(self.since.as_str());
        // O plano é uma lista anual curta. As setas nunca fazem pedidos à base.
        self.plan = match db.avisos_previstos_com_beneficiarios(
            Some(&self.query),
            since,
            usize::MAX,
            self.beneficiary.as_deref().into(),
        ) {
            Ok(plan) => Some(plan),
            Err(e) => {
                self.error = Some(e.to_string());
                None
            }
        };
    }

    fn item(&self) -> Option<&AvisoPrevisto> {
        self.plan.as_ref()?.avisos.get(self.selected)
    }

    fn edit(&mut self, key: KeyEvent, db: &Database) {
        let Some(edit) = &mut self.editing else {
            return;
        };
        let (input, field) = match edit {
            Editing::Text(s) => (s, &mut self.query),
            Editing::Date(s) => (s, &mut self.since),
        };
        match key.code {
            KeyCode::Esc => self.editing = None,
            KeyCode::Enter => {
                *field = input.trim().to_owned();
                self.editing = None;
                self.search(db);
            }
            KeyCode::Backspace => {
                input.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => input.clear(),
            KeyCode::Char(c) if !c.is_control() => input.push(c),
            _ => {}
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent, db: &Database) -> PlanAction {
        if self.editing.is_some() {
            self.edit(key, db);
            return PlanAction::Continue;
        }
        let (index, len) = match &mut self.portrait {
            Some(p) => (&mut p.selected, p.call.entidades.len()),
            None => (
                &mut self.selected,
                self.plan.as_ref().map_or(0, |p| p.avisos.len()),
            ),
        };
        let last = len.saturating_sub(1);
        let next = match key.code {
            KeyCode::Up | KeyCode::Char('k') => Some(index.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => Some((*index + 1).min(last)),
            KeyCode::Home | KeyCode::Char('g') => Some(0),
            KeyCode::End | KeyCode::Char('G') => Some(last),
            _ => None,
        };
        if let Some(next) = next {
            if next != *index {
                *index = next;
                if self.portrait.is_none() {
                    self.edition = 0;
                }
                self.scroll = 0;
            }
            return PlanAction::Continue;
        }
        match key.code {
            KeyCode::Char('q') => return PlanAction::Quit,
            KeyCode::Esc => {
                if self.portrait.take().is_none() {
                    self.visible = false;
                }
                self.scroll = 0;
            }
            KeyCode::PageDown => {
                self.scroll = self.scroll.saturating_add(5).min(self.max_scroll.get())
            }
            KeyCode::PageUp => {
                self.scroll = self.scroll.min(self.max_scroll.get()).saturating_sub(5)
            }
            KeyCode::Enter => {
                if let Some(p) = &self.portrait {
                    if let Some(e) = p.call.entidades.get(p.selected) {
                        return PlanAction::Entity(e.nif.clone());
                    }
                } else if let Some(entry) = self.item().and_then(|i| i.historico.get(self.edition))
                {
                    match db.aviso(&entry.aviso.codigo, usize::MAX) {
                        Ok(Some(call)) => {
                            let selected = match &self.beneficiary {
                                Some(nif) => {
                                    let Some(index) =
                                        call.entidades.iter().position(|e| e.nif == *nif)
                                    else {
                                        self.error = Some("O beneficiário já não consta da edição. Repete a consulta.".into());
                                        return PlanAction::Continue;
                                    };
                                    index
                                }
                                None => 0,
                            };
                            self.portrait = Some(Portrait { call, selected });
                            self.scroll = 0;
                            self.error = None;
                        }
                        Ok(None) => self.error = Some("Edição indisponível nesta base.".into()),
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
            }
            _ if self.portrait.is_some() => {}
            KeyCode::Char('/') => self.editing = Some(Editing::Text(self.query.clone())),
            KeyCode::Char('d') => self.editing = Some(Editing::Date(self.since.clone())),
            KeyCode::Char('x') => {
                self.query.clear();
                self.since.clear();
                self.beneficiary = None;
                self.search(db);
            }
            KeyCode::Left | KeyCode::Right => {
                let count = self.item().map_or(0, |item| item.historico.len());
                if count > 0 {
                    let step = if key.code == KeyCode::Right {
                        1
                    } else {
                        count - 1
                    };
                    self.edition = (self.edition + step) % count;
                    self.scroll = 0;
                }
            }
            _ => {}
        }
        PlanAction::Continue
    }

    fn preview(&self) -> Vec<Line<'_>> {
        let Some(item) = self.item() else {
            return vec![
                Line::from(
                    self.error.as_deref().unwrap_or(
                        "Sem previsões para estes filtros. Usa x para ver todo o plano.",
                    ),
                )
                .yellow(),
            ];
        };
        let mut lines = vec![
            Line::from(item.designacao.as_str()).bold(),
            Line::from(format!("{}  ·  ID {}", item.programa, item.id)).cyan(),
            Line::from(format!(
                "Previsão  {} → {}",
                item.inicio_previsto.as_deref().unwrap_or("—"),
                item.fim_previsto.as_deref().unwrap_or("—")
            )),
            Line::from(format!(
                "Dotação  {}  {}",
                item.dotacao_fundo.map_or_else(|| "—".into(), fmt_eur),
                item.fundo.as_deref().unwrap_or("")
            )),
        ];
        for field in [
            &item.regioes,
            &item.tipo_beneficiario,
            &item.modalidade,
            &item.natureza,
            &item.objetivo_especifico,
        ]
        .into_iter()
        .flatten()
        {
            lines.push(Line::from(field.as_str()).gray());
        }
        lines.push(Line::default());
        let Some(entry) = item.historico.get(self.edition) else {
            lines.push(Line::from("Sem histórico comparável na base.").yellow());
            return lines;
        };
        let c = &entry.aviso;
        lines.push(
            Line::from(format!(
                "◀ {}/{} ▶  {}  ·  Enter para abrir",
                self.edition + 1,
                item.historico.len(),
                c.codigo
            ))
            .cyan()
            .bold(),
        );
        lines.push(match entry.correspondencia {
            CorrespondenciaAviso::MesmaDesignacao => {
                Line::from("Mesma designação e programas").green()
            }
            CorrespondenciaAviso::SugestaoProgramas => {
                Line::from("Sugestão · aprovações em parte dos programas").yellow()
            }
            CorrespondenciaAviso::Sugestao => {
                Line::from(format!("Sugestão a confirmar · {}", c.designacao)).yellow()
            }
        });
        if self.beneficiary.is_some()
            && let Some(e) = entry.entidades.first()
        {
            let unit = if e.operacoes == 1 {
                "operação"
            } else {
                "operações"
            };
            lines.push(Line::from(format!("{} · {} {unit}", e.nome, e.operacoes)).cyan());
        }
        lines.push(Line::from(format!(
            "Operações da edição  {}  ·  Mediana  {}",
            c.total_operacoes,
            c.fundo_mediano.map_or_else(|| "—".into(), fmt_eur)
        )));
        lines.push(Line::from(format!(
            "Beneficiários identificados  {}",
            entry.total_entidades
        )));
        if self.beneficiary.is_none() {
            for e in &entry.entidades {
                lines.push(Line::from(format!("{}  {}", e.nif, e.nome)));
            }
        }
        lines
    }

    pub fn render(&self, frame: &mut Frame<'_>, has_pt2020: bool) {
        use Constraint::{Length, Min, Percentage};
        let [header, body, footer] =
            Layout::vertical([Length(3), Min(1), Length(2)]).areas(frame.area());
        let [left, right] = Layout::horizontal([Percentage(34), Percentage(66)]).areas(body);
        let title = match &self.editing {
            Some(Editing::Text(s)) => format!("Pesquisar  {s}▌"),
            Some(Editing::Date(s)) => format!("Desde (AAAA-MM-DD)  {s}▌"),
            None => match &self.portrait {
                Some(p) => format!("{} · {}", p.call.codigo, p.call.designacao),
                None => format!(
                    "{}  ·  Desde {}",
                    if self.query.is_empty() {
                        if self.beneficiary.is_some() {
                            "Todas as previsões comparáveis"
                        } else {
                            "Todo o plano"
                        }
                    } else {
                        &self.query
                    },
                    if self.since.is_empty() {
                        "qualquer data"
                    } else {
                        &self.since
                    }
                ),
            },
        };
        let border = |s: String| {
            Block::bordered()
                .title(format!(" {s} "))
                .border_style(Color::DarkGray)
        };
        let heading = match &self.beneficiary {
            Some(nif) => format!("Portugal 2030 · Avisos previstos · NIF {nif}"),
            None => "Portugal 2030 · Avisos previstos".into(),
        };
        frame.render_widget(
            Paragraph::new(title)
                .bold()
                .block(border(heading).border_style(Color::Cyan)),
            header,
        );
        let (selected, items, list_title, detail, detail_title) = if let Some(p) = &self.portrait {
            let items = p
                .call
                .entidades
                .iter()
                .map(|e| {
                    ListItem::new(vec![
                        Line::from(e.nif.as_str()).yellow(),
                        Line::from(e.nome.as_str()),
                    ])
                })
                .collect::<Vec<_>>();
            (
                p.selected,
                items,
                "Entidades",
                p.lines(has_pt2020),
                "Aprovações",
            )
        } else {
            let items = self
                .plan
                .iter()
                .flat_map(|plan| &plan.avisos)
                .map(|p| {
                    ListItem::new(vec![
                        Line::from(format!(
                            "{}  ·  {}",
                            p.inicio_previsto.as_deref().unwrap_or("Sem data"),
                            p.id
                        ))
                        .yellow(),
                        Line::from(p.designacao.as_str()),
                    ])
                })
                .collect::<Vec<_>>();
            (
                self.selected,
                items,
                "Previsões",
                self.preview(),
                "Aviso e histórico",
            )
        };
        let position = if items.is_empty() { 0 } else { selected + 1 };
        let list = List::new(items).highlight_symbol("▸ ").highlight_style(
            ratatui::style::Style::default()
                .bg(Color::DarkGray)
                .fg(Color::White),
        );
        let label = format!("{list_title}  {position}/{}", list.len());
        let list = list.block(border(label));
        frame.render_stateful_widget(
            list,
            left,
            &mut ListState::default().with_selected(Some(selected)),
        );
        let paragraph = Paragraph::new(detail).wrap(Wrap { trim: false });
        let max = paragraph
            .line_count(right.width.saturating_sub(2).max(1))
            .saturating_sub(right.height.saturating_sub(2) as usize)
            .min(u16::MAX as usize) as u16;
        self.max_scroll.set(max);
        let more = if max > 0 { " · PgUp/PgDn" } else { "" };
        frame.render_widget(
            paragraph
                .scroll((self.scroll.min(max), 0))
                .block(border(format!("{detail_title}{more}"))),
            right,
        );
        let note = if let Some(err) = &self.error {
            Line::from(err.as_str()).yellow()
        } else if let Some(plan) = &self.plan {
            Line::from(format!(
                " Plano {} · Aprovações {} · Confirmar abertura no portal",
                plan.edicao.as_deref().unwrap_or("—"),
                plan.edicao_operacoes.as_deref().unwrap_or("—")
            ))
        } else {
            Line::default()
        };
        let keys = if self.editing.is_some() {
            " Enter Aplicar · Ctrl+U Limpar campo · Esc Cancelar"
        } else if self.portrait.is_some() {
            " ↑↓ Entidade · Enter Ficha · Esc Previsão · F2 Entidades · q Sair"
        } else {
            " / Filtro · d Data · x Limpar · ↑↓ Aviso · ←→ Edição · Enter · F2 NIF · q Sair"
        };
        frame.render_widget(Paragraph::new(vec![note, Line::from(keys).cyan()]), footer);
    }
}

impl Portrait {
    fn lines(&self, has_pt2020: bool) -> Vec<Line<'_>> {
        let c = &self.call;
        let mut lines = vec![
            Line::from(c.designacao.as_str()).bold(),
            Line::from(c.programas.join(" · ")).cyan(),
            Line::from(format!(
                "Operações  {}  ·  Beneficiários  {}",
                c.total_operacoes, c.total_entidades
            )),
            Line::from(format!("Fundo aprovado  {}", fmt_eur(c.fundo_aprovado))),
            Line::from(format!("Fundo pago  {}", fmt_eur(c.fundo_pago))),
        ];
        if c.operacoes_sem_entidade > 0 {
            lines.push(
                Line::from(format!(
                    "Operações sem entidade identificada  {}",
                    c.operacoes_sem_entidade
                ))
                .yellow(),
            );
        }
        if c.operacoes_sem_atividade > 0 {
            lines.push(Line::from(format!(
                "Com atividade identificada  {} de {} operações",
                c.total_operacoes - c.operacoes_sem_atividade,
                c.total_operacoes
            )));
        }
        if has_pt2020 {
            lines.push(Line::from(format!(
                "Também no Portugal 2020 ou MAR 2020  {}",
                c.entidades_pt2020
            )));
        }
        if let Some(d) = &c.fundo_por_operacao {
            lines.push(
                Line::from(format!("Mediana  {}  ·  por operação", fmt_eur(d.mediana))).green(),
            );
            lines.push(Line::from(format!(
                "Metade central  {} – {}",
                fmt_eur(d.q1),
                fmt_eur(d.q3)
            )));
        }
        if let Some(pct) = c.cofinanciamento_pct {
            lines.push(Line::from(format!("Cofinanciamento  {}", fmt_pct(pct))));
        }
        if let Some(e) = c.entidades.get(self.selected) {
            lines.push(Line::default());
            lines.push(Line::from(format!("{} · {}", e.nif, e.nome)).cyan().bold());
            lines.push(Line::from(format!(
                "Operações  {}  ·  Fundo individual  {}",
                e.operacoes,
                fmt_eur(e.fundo_aprovado)
            )));
            if c.fundo_aprovado > 0. && c.entidades[0].fundo_aprovado == 0. {
                lines.push(Line::from("A base regista 0 € para cada entidade. A mediana usa os valores das operações.").yellow());
            }
        }
        for state in &c.estados {
            lines.push(Line::from(format!(
                "{}  ·  {}",
                state.estado, state.operacoes
            )));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::{
        app::{App, DetailTab},
        ui,
    };
    use ratatui::{Terminal, backend::TestBackend};

    fn screen(app: &App, width: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(width, 24)).unwrap();
        term.draw(|frame| ui::render(frame, app)).unwrap();
        term.backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn navegar_do_plano_ate_ao_nif_e_voltar_sem_perder_filtros() {
        let file =
            std::env::temp_dir().join(format!("nifrs-tui-plano-{}.sqlite", std::process::id()));
        let conn = rusqlite::Connection::open(&file).unwrap();
        nifrs_core::schema::init_schema(&conn).unwrap();
        let db = Database::open_readonly(&file).unwrap();
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let mut app = App::new(&db, None).unwrap();
        app.handle_key(key(KeyCode::F(2)), &db);
        assert!(screen(&app, 80).contains("nifrs update"));
        app.handle_key(key(KeyCode::Esc), &db);
        assert!(screen(&app, 80).contains("F2 Avisos previstos"));

        conn.execute_batch("
            INSERT INTO entidades (nif,kind,nome_principal) VALUES ('500051070','administracao_publica','Lisboa');
            INSERT INTO fontes_sync VALUES
              ('pt2030_plano','','','','https://portugal2030.pt/p.xlsx','','2026-09-14',NULL,2,2,0,0,''),
              ('pt2030_entidades','','','','','','2026-12-15',NULL,2,2,0,0,''),
              ('pt2030_operacoes','','','','','','2026-12-15',NULL,2,2,0,0,'');
            INSERT INTO pt2030_plano(id,designacao,programa,inicio_previsto) VALUES
              ('88','Apoio local','LISBOA2030','2027-01-03'), ('89','Formação','LISBOA2030','2027-01-10');
            INSERT INTO pt2030_operacoes(codigo_operacao,aviso_codigo,aviso_designacao,fundo_aprovado) VALUES
              ('P1','LISBOA2030-2025-1','Apoio local',100), ('P2','LISBOA2030-2026-2','Apoio local',200);
            INSERT INTO pt2030_entidades(codigo_operacao,nif,fundo_aprovado) VALUES ('P1','500051070',100);
        ").unwrap();
        nifrs_core::schema::finalize_canonical_and_fts(&conn).unwrap();
        let mut app = App::new(&db, None).unwrap();
        let run = |app: &mut App, code| app.handle_key(key(code), &db);
        run(&mut app, KeyCode::F(2));
        for s in ["d2027-01-01", "/apoio"] {
            for c in s.chars() {
                run(&mut app, KeyCode::Char(c));
            }
            run(&mut app, KeyCode::Enter);
        }
        assert!(screen(&app, 80).contains("LISBOA2030-2026-2"));
        run(&mut app, KeyCode::Right);
        run(&mut app, KeyCode::Enter);
        assert!(screen(&app, 80).contains("500051070"));
        run(&mut app, KeyCode::Enter);
        assert_eq!(app.tab, DetailTab::Pt2030);
        assert_eq!(app.profile.as_ref().unwrap().nif, "500051070");
        run(&mut app, KeyCode::F(2));
        run(&mut app, KeyCode::Esc);
        let text = screen(&app, 120);
        assert!(text.contains("apoio  ·  Desde 2027-01-01"));
        assert!(text.contains("LISBOA2030-2025-1"));
        run(&mut app, KeyCode::F(2));
        conn.execute_batch("
          INSERT INTO entidades (nif,kind,nome_principal) VALUES ('500330212','pessoa_coletiva','Outra');
          INSERT INTO pt2030_entidades(codigo_operacao,nif,fundo_aprovado) VALUES ('P1','500330212',200);
        ").unwrap();
        run(&mut app, KeyCode::F(3));
        let text = screen(&app, 120);
        assert!(text.contains("NIF 500051070"));
        assert!(text.contains("Previsões  1/1"));
        assert!(text.contains("LISBOA2030-2025-1"));
        assert!(!text.contains("LISBOA2030-2026-2"));
        run(&mut app, KeyCode::Enter);
        assert!(screen(&app, 120).contains("Entidades  2/2"));
        run(&mut app, KeyCode::Esc);
        run(&mut app, KeyCode::Char('x'));
        assert!(!screen(&app, 120).contains("NIF 500051070"));
        run(&mut app, KeyCode::End);
        assert!(screen(&app, 80).contains("Sem histórico"));
        run(&mut app, KeyCode::Char('d'));
        run(&mut app, KeyCode::Char('!'));
        run(&mut app, KeyCode::Enter);
        assert!(screen(&app, 80).contains("data válida"));
        run(&mut app, KeyCode::Char('q'));
        assert!(app.should_quit);
        drop((db, conn));
        std::fs::remove_file(file).unwrap();
    }
}
