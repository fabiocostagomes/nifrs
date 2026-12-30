//! F4 consulta códigos publicados sem substituir a pesquisa ou o plano de origem.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use nifrs_core::query::{Database, EntityProfile, FonteOperacao, Operacao, Participacao};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph, Wrap};

use super::app::DetailTab;
use crate::format::{fmt_amount, fmt_pct};

pub(super) enum Action {
    Stay,
    Close,
    Entity(String, DetailTab),
}

struct Entry {
    tab: DetailTab,
    code: String,
    description: String,
}

struct Selection {
    data: Operacao,
    participant: usize,
}

#[derive(Default)]
pub(super) struct Operations {
    origin: Option<String>,
    entries: Vec<Entry>,
    selected: usize,
    detail: Option<Selection>,
    editing: Option<String>,
    error: Option<String>,
}

fn moved(key: KeyCode, index: usize, total: usize) -> usize {
    let last = total.saturating_sub(1);
    match key {
        KeyCode::Up | KeyCode::Char('k') => index.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => (index + 1).min(last),
        KeyCode::PageUp => index.saturating_sub(8),
        KeyCode::PageDown => (index + 8).min(last),
        KeyCode::Home | KeyCode::Char('g') => 0,
        KeyCode::End | KeyCode::Char('G') => last,
        _ => index,
    }
}

impl Operations {
    pub fn new(profile: Option<&EntityProfile>, tab: DetailTab) -> Self {
        let mut this = Self::default();
        if let Some(p) = profile {
            this.origin = Some(p.nif.clone());
            this.entries
                .extend(p.pt2030.operacoes.iter().map(|op| Entry {
                    tab: DetailTab::Pt2030,
                    code: op.codigo_operacao.clone(),
                    description: format!(
                        "PT2030 · Aprovado {}  {}",
                        fmt_amount(op.entidade_fundo_aprovado),
                        op.aviso_codigo.as_deref().unwrap_or("")
                    ),
                }));
            this.entries.extend(p.prr.projetos.iter().map(|op| Entry {
                tab: DetailTab::Prr,
                code: op.cd_projeto.clone(),
                description: format!(
                    "PRR · Contratado {}  {}",
                    fmt_amount(op.entidade_valor_contratado),
                    op.papel_entidade.as_deref().unwrap_or("")
                ),
            }));
            this.entries
                .extend(p.pt2020.operacoes.iter().map(|op| Entry {
                    tab: DetailTab::Pt2020,
                    code: op.codigo_operacao.clone(),
                    description: format!(
                        "{} · Estimativa {}",
                        op.programa_fonte,
                        fmt_amount(op.aprovado_estimado())
                    ),
                }));
            this.selected = this.entries.iter().position(|e| e.tab == tab).unwrap_or(0);
        }
        if this.entries.is_empty() {
            this.editing = Some(String::new());
        }
        this
    }

    fn lookup(&mut self, db: &Database, code: &str) {
        self.error = None;
        match db.operacao(code) {
            Ok(Some(data)) => {
                let participant = data
                    .participacoes
                    .iter()
                    .position(|p| Some(&p.nif) == self.origin.as_ref())
                    .unwrap_or(0);
                self.detail = Some(Selection { data, participant });
                self.editing = None;
            }
            Ok(None) => {
                self.error =
                    Some("Código ausente desta edição. Verifica maiúsculas e pontuação.".into())
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    pub fn handle(&mut self, key: KeyEvent, db: &Database) -> Action {
        if key.code == KeyCode::F(4) {
            return Action::Close;
        }
        self.error = None;
        if let Some(input) = &mut self.editing {
            match key.code {
                KeyCode::Esc => {
                    self.editing = None;
                    if self.entries.is_empty() && self.detail.is_none() {
                        return Action::Close;
                    }
                }
                KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    input.clear()
                }
                KeyCode::Char(c) if !c.is_control() && input.len() < 161 => input.push(c),
                KeyCode::Backspace => {
                    input.pop();
                }
                KeyCode::Enter => {
                    let code = input.clone();
                    self.lookup(db, &code);
                }
                _ => {}
            }
            return Action::Stay;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('q') => {
                if self.detail.take().is_none() || self.entries.is_empty() {
                    return Action::Close;
                }
            }
            KeyCode::Char('/') => self.editing = Some(String::new()),
            KeyCode::Enter => {
                if let Some(selected) = &self.detail {
                    if let Some(participant) = selected.data.participacoes.get(selected.participant)
                    {
                        let tab = match selected.data.fonte {
                            FonteOperacao::Prr => DetailTab::Prr,
                            FonteOperacao::Pt2030 => DetailTab::Pt2030,
                            FonteOperacao::Pt2020 | FonteOperacao::Mar2020 => DetailTab::Pt2020,
                        };
                        return Action::Entity(participant.nif.clone(), tab);
                    }
                } else if let Some(entry) = self.entries.get(self.selected) {
                    self.lookup(db, &entry.code.clone());
                }
            }
            code => {
                if let Some(selected) = &mut self.detail {
                    selected.participant = moved(
                        code,
                        selected.participant,
                        selected.data.participacoes.len(),
                    );
                } else {
                    self.selected = moved(code, self.selected, self.entries.len());
                }
            }
        }
        Action::Stay
    }

    pub fn render(&self, frame: &mut Frame<'_>) {
        let [main, footer] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(2)]).areas(frame.area());
        let keys = if let Some(input) = &self.editing {
            let code = format!("{}▏", input);
            let scroll =
                code.chars()
                    .count()
                    .saturating_sub(main.width.saturating_sub(5) as usize) as u16;
            let [field, help] =
                Layout::vertical([Constraint::Length(3), Constraint::Min(0)]).areas(main);
            frame.render_widget(
                Paragraph::new(code)
                    .cyan()
                    .scroll((0, scroll))
                    .block(Block::bordered().title(" Código exato da operação ")),
                field,
            );
            frame.render_widget(Paragraph::new(" Portugal 2030 · PRR · Portugal 2020 · MAR 2020\n Mantém as barras, os sinais + e as maiúsculas da fonte.\n Exemplo  COMPETE2030-FEDER-03125600").wrap(Wrap{trim:false}),help);
            " Enter Procurar · Ctrl+U Limpar · Esc Voltar · F4 Fechar"
        } else if let Some(selected) = &self.detail {
            selected.render(frame, main);
            if selected.data.participacoes.is_empty() {
                " / Outro código · Esc Voltar · F4 Fechar"
            } else {
                " ↑↓ Participação · Enter Abrir NIF · / Código · Esc Voltar · F4 Fechar"
            }
        } else {
            let rows = self.entries.iter().map(|entry| {
                ListItem::new(Line::from(vec![
                    entry.code.as_str().cyan(),
                    "  ".into(),
                    entry.description.as_str().into(),
                ]))
            });
            let title = format!(
                " Operações da ficha {} · {} de {} · Valores do NIF ",
                self.origin.as_deref().unwrap_or(""),
                self.selected + 1,
                self.entries.len()
            );
            render_list(frame, main, rows, title, self.selected);
            " ↑↓ Selecionar · Enter Abrir · / Outro código · Esc Voltar"
        };
        let note = self.error.as_deref().unwrap_or_else(|| if self.detail.is_none() && self.editing.is_none() {
            " Mostram-se as linhas da ficha (até 50 por fonte). Vários papéis podem referir-se ao mesmo projeto."
        }else{""});
        frame.render_widget(
            Paragraph::new(vec![Line::from(note).yellow(), Line::from(keys).cyan()]),
            footer,
        );
    }
}

fn render_list<'a>(
    frame: &mut Frame<'_>,
    area: Rect,
    items: impl Iterator<Item = ListItem<'a>>,
    title: String,
    index: usize,
) {
    let list = List::new(items)
        .block(Block::bordered().title(title))
        .highlight_symbol("▸ ")
        .highlight_style(Style::new().bg(Color::DarkGray).bold());
    frame.render_stateful_widget(
        list,
        area,
        &mut ListState::default().with_selected(Some(index)),
    );
}

fn participant_row(p: &Participacao, source: FonteOperacao) -> ListItem<'_> {
    let value = match source {
        FonteOperacao::Prr => format!(
            "Contratado {} · Pago {}",
            fmt_amount(p.contratado),
            fmt_amount(p.pago)
        ),
        FonteOperacao::Pt2030 => format!(
            "Aprovado {} · Pago {}",
            fmt_amount(p.aprovado),
            fmt_amount(p.pago)
        ),
        _ => format!(
            "Estimado {} · Executado {}",
            fmt_amount(p.aprovado),
            fmt_amount(p.executado)
        ),
    };
    let percent = p
        .percentagem
        .map(|x| format!(" · {}", fmt_pct(x)))
        .unwrap_or_default();
    let parcels = if p.parcelas > 1 {
        format!(" · {} parcelas", p.parcelas)
    } else {
        String::new()
    };
    ListItem::new(vec![
        Line::from(vec![
            p.nif.as_str().cyan(),
            "  ".into(),
            p.nome.as_str().into(),
        ]),
        Line::from(format!(
            "  {}{parcels}{percent}",
            p.papel.as_deref().unwrap_or("—")
        )),
        Line::from(format!("  {value}")),
    ])
}

impl Selection {
    fn render(&self, frame: &mut Frame<'_>, area: Rect) {
        let op = &self.data;
        let [header, body] = Layout::vertical([
            Constraint::Length(8.min(area.height.saturating_sub(5))),
            Constraint::Min(0),
        ])
        .areas(area);
        let edition = op.edicao.as_deref().unwrap_or("—");
        let entities = op.edicao_entidades.as_deref().unwrap_or("—");
        let title = if !op.beneficiario_identificado {
            "Sem beneficiário coletivo identificado. Título omitido."
        } else {
            op.designacao
                .as_deref()
                .unwrap_or("Sem designação publicada")
        };
        let dates = |actual: &Option<String>, expected: &Option<String>| match (actual, expected) {
            (Some(d), _) => d.clone(),
            (None, Some(d)) => format!("{d} (previsão)"),
            _ => "—".into(),
        };
        let totals = match op.fonte {
            FonteOperacao::Prr => format!(
                " Operação · Aprovado {} · Pago {}",
                fmt_amount(op.aprovado),
                fmt_amount(op.pago)
            ),
            FonteOperacao::Pt2020 | FonteOperacao::Mar2020 => format!(
                " Operação · Aprovado {} · Executado {}",
                fmt_amount(op.aprovado),
                fmt_amount(op.executado)
            ),
            FonteOperacao::Pt2030 => format!(
                " Aprovado {} · Executado {} · Pago {}",
                fmt_amount(op.aprovado),
                fmt_amount(op.executado),
                fmt_amount(op.pago)
            ),
        };
        let mut header_lines = vec![
            Line::from(format!(
                " {} · {} · {}",
                op.codigo,
                op.fonte.nome(),
                op.estado.as_deref().unwrap_or("—")
            ))
            .cyan()
            .bold(),
            Line::from(format!(" {title}")),
            Line::from(format!(
                " Aviso {} · {}",
                op.aviso_codigo.as_deref().unwrap_or("—"),
                op.programa
                    .as_deref()
                    .or(op.investimento.as_deref())
                    .unwrap_or("—")
            )),
            Line::from(totals).bold(),
            Line::from(format!(
                " Início {} · Conclusão {}",
                dates(&op.inicio, &op.inicio_previsto),
                dates(&op.conclusao, &op.conclusao_prevista)
            )),
            Line::from(format!(
                " Edições · Operação {edition} · Entidades {entities}"
            ))
            .dark_gray(),
        ];
        header_lines.push(
            Line::from(if op.quotas_estimadas {
                " Estimativas proporcionais ao apoio. O traço indica um valor desconhecido."
            } else if op.fonte == FonteOperacao::Prr {
                " O mesmo financiamento pode aparecer em vários papéis. Não os somes."
            } else {
                " As participações publicadas podem não cobrir toda a operação."
            })
            .yellow(),
        );
        frame.render_widget(Paragraph::new(header_lines), header);
        if op.participacoes.is_empty() {
            frame.render_widget(
                Paragraph::new(" Sem participações coletivas identificadas nesta edição."),
                body,
            );
            return;
        }
        let title = format!(
            " {} {} · Participação {} de {} ",
            op.total_entidades,
            if op.total_entidades == 1 {
                "entidade"
            } else {
                "entidades"
            },
            self.participant + 1,
            op.participacoes.len()
        );
        let items = op
            .participacoes
            .iter()
            .map(|p| participant_row(p, op.fonte));
        render_list(frame, body, items, title, self.participant);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::{app::App, ui};
    use ratatui::{Terminal, backend::TestBackend};

    fn screen(app: &App, width: u16, height: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
        term.draw(|frame| ui::render(frame, app)).unwrap();
        term.backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn operation_navigation_by_nif_code_and_participant_preserves_context() {
        let file = std::env::temp_dir().join(format!(
            "nifrs-tui-operacao-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let conn = rusqlite::Connection::open(&file).unwrap();
        nifrs_core::schema::init_schema(&conn).unwrap();
        conn.execute_batch("
            INSERT INTO entidades (nif,kind,nome_principal) VALUES
              ('500100144','pessoa_coletiva','ALFA'),('500391670','pessoa_coletiva','BETA');
            INSERT INTO pt2030_operacoes (codigo_operacao,nome,aviso_codigo,programa, fundo_aprovado) VALUES
              ('P-FSE+-001','Rede de ensaio','MPr-2024-5','P',1000),
              ('P-FSE+-002','Designação omitida por privacidade',NULL,'P',800);
            INSERT INTO pt2030_entidades(codigo_operacao,nif,designacao,papel,percentagem,fundo_aprovado)
              VALUES ('P-FSE+-001','500100144','ALFA','Principal',25,250),
                    ('P-FSE+-001','500391670','BETA','Outro',75,750);
            INSERT INTO pt2020_operacoes (codigo_operacao, programa_fonte,apoio_aprovado) VALUES
              ('P-2020-3','PT2020',500);
            INSERT INTO pt2020_beneficiarios(codigo_operacao,nif,percentagem,principal)
              VALUES ('P-2020-3','500100144',NULL,0);
        ").unwrap();
        nifrs_core::schema::finalize_canonical_and_fts(&conn).unwrap();
        let db = Database::open_readonly(&file).unwrap();
        let mut app = App::new(&db, None).unwrap();
        let run = |app: &mut App, key| app.handle_key(KeyEvent::new(key, KeyModifiers::NONE), &db);
        let input = |app: &mut App, code: &str| {
            for c in code.chars() {
                run(app, KeyCode::Char(c));
            }
            run(app, KeyCode::Enter);
        };
        run(&mut app, KeyCode::F(4));
        assert!(screen(&app, 80, 24).contains("Código exato"));
        input(&mut app, "P-FSE+-009");
        assert!(screen(&app, 80, 24).contains("ausente desta edição"));
        run(&mut app, KeyCode::Backspace);
        input(&mut app, "2");
        let text = screen(&app, 80, 24);
        assert!(text.contains("Título omitido") && !text.contains("Designação omitida"));
        run(&mut app, KeyCode::End);
        run(&mut app, KeyCode::Enter);
        assert!(app.operations.is_some());
        run(&mut app, KeyCode::Esc);
        assert!(app.operations.is_none());
        input(&mut app, "500100144");
        run(&mut app, KeyCode::Char('4'));
        run(&mut app, KeyCode::F(4));
        assert!(screen(&app, 80, 24).contains("P-2020-3"));
        run(&mut app, KeyCode::Enter);
        assert!(screen(&app, 80, 24).contains("Estimativas proporcionais"));
        run(&mut app, KeyCode::Esc);
        run(&mut app, KeyCode::Esc);
        assert_eq!(app.query, "500100144");
        assert_eq!(app.tab, DetailTab::Pt2020);
        run(&mut app, KeyCode::Char('3'));
        run(&mut app, KeyCode::F(4));
        run(&mut app, KeyCode::Enter);
        let text = screen(&app, 80, 24);
        for label in ["MPr-2024-5", "ALFA", "BETA", "2 entidades", "1 000,00"] {
            assert!(text.contains(label), "falta {label} em {text}");
        }
        let narrow = screen(&app, 80, 24);
        assert!(narrow.contains("Aprovado 250,00 €") && !narrow.contains("s/ preço"));
        let _ = screen(&app, 39, 9);
        let _ = screen(&app, 8, 2);
        run(&mut app, KeyCode::Char('/'));
        input(&mut app, "1/C15-i05/2021.P1");
        assert!(screen(&app, 80, 24).contains("ausente desta edição"));
        run(&mut app, KeyCode::Esc);
        let others = app.operations.as_mut().unwrap().detail.as_ref().unwrap();
        let selected = others.participant;
        run(
            &mut app,
            if selected == 0 {
                KeyCode::Down
            } else {
                KeyCode::Up
            },
        );
        run(&mut app, KeyCode::Enter);
        assert_eq!(app.query, "500391670");
        assert_eq!(app.tab, DetailTab::Pt2030);
        assert!(app.operations.is_none());
        run(&mut app, KeyCode::F(2));
        run(&mut app, KeyCode::F(4));
        assert!(screen(&app, 80, 24).contains("Código exato"));
        run(&mut app, KeyCode::Esc);
        assert!(app.planner.as_ref().unwrap().visible);
        drop((db, conn));
        std::fs::remove_file(file).unwrap();
    }
}
