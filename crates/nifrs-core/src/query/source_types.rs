//! Dados de cada fonte incluídos na ficha e na análise de uma entidade.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct StartupInfo {
    pub firma: String,
    pub estatuto: String,
    pub file_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ConsignacaoIrsInfo {
    pub designacao: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub localidade: Option<String>,
    pub anos_autorizados: Vec<i64>,
    pub ultimo_ano: i64,
    pub ativo_ultimo_ano_disponivel: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ultima_atualizacao: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct GleifInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forma_juridica: Option<String>,
    pub lei: String,
    pub legal_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_form_elf: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_city: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_region: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_postal_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hq_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hq_city: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hq_postal_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hq_country: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creation_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_update_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bic: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct GleifGroupInfo {
    pub lei: String,
    #[serde(default)]
    pub empresa_mae_direta: Vec<GleifRelationNode>,
    #[serde(default)]
    pub empresa_mae_ultima: Vec<GleifRelationNode>,
    pub total_subsidiarias: u64,
    #[serde(default)]
    pub subsidiarias: Vec<GleifRelationNode>,
    #[serde(default)]
    pub outras_relacoes: Vec<GleifRelationNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct GleifRelationNode {
    pub lei: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nif: Option<String>,
    pub nome: String,
    pub pais: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_status: Option<String>,
    pub rel_type: String,
    pub rel_label_pt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ownership_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BpstatBenchmarkInfo {
    pub cae_entidade: String,
    pub cae_cat_id: String,
    pub setor_nome: String,
    pub ano: i64,
    pub setor: BpstatSectorMetrics,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_nacional_snf: Option<BpstatSectorMetrics>,
    #[serde(default)]
    pub serie_historica: Vec<BpstatYearPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BpstatSectorMetrics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_empresas: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_pessoas: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margem_ebitda_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margem_liquida_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autonomia_financeira_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endividamento_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendibilidade_cp_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendibilidade_ativo_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peso_gastos_pessoal_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cobertura_gastos_fin: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custo_financiamento_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub financiamentos_ativo_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prazo_medio_receb_dias: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prazo_medio_pag_dias: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pct_cp_negativo: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pct_rl_negativo: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pct_gastos_fin_gt_ebitda: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_negocios_medio_eur: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BpstatYearPoint {
    pub ano: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margem_ebitda_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autonomia_financeira_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendibilidade_cp_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endividamento_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct IneFinancasMunicipaisSummary {
    pub dico: String,
    pub municipio_nome: String,
    pub ultimo_ano: i64,
    pub ultimo: IneFinancasMunicipaisAno,
    pub evolucao_anual: Vec<IneFinancasMunicipaisAno>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct IneFinancasMunicipaisAno {
    pub ano: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receitas_total_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receitas_correntes_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receitas_capital_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imi_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imt_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iuc_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derrama_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despesas_total_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despesas_correntes_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despesas_pessoal_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despesas_capital_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub investimento_bens_cap_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receitas_proprias_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despesas_pessoal_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub racio_rec_desp_nf_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peso_impostos_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receita_nf_por_habitante_eur: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EuFtsSummary {
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub sem_contratado_ou_estimado: u64,
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub sem_consumido: u64,
    pub total_registos: u64,
    pub total_projetos_distintos: u64,
    pub montante_contratado_total: f64,
    pub montante_consumido_total: f64,
    pub anos_abrangidos: Vec<i64>,
    pub totais_por_programa: Vec<EuFtsProgramaTotal>,
    pub registos: Vec<EuFtsGrantItem>,
}

/// Apresenta a soma apenas quando existe pelo menos um valor publicado.
/// A contagem refere-se a toda a seleção, independentemente do limite de detalhe.
pub fn covered_amount(value: f64, total: u64, missing: u64, format: fn(f64) -> String) -> String {
    if total == 0 {
        return "Sem registos".into();
    }
    if missing >= total {
        return format!("Sem valor (0 de {total})");
    }
    if missing > 0 {
        return format!("{} ({} de {total})", format(value), total - missing);
    }
    format(value)
}

impl EuFtsSummary {
    pub fn format_contracted(&self, euros: fn(f64) -> String) -> String {
        covered_amount(
            self.montante_contratado_total,
            self.total_registos,
            self.sem_contratado_ou_estimado,
            euros,
        )
    }
    pub fn format_consumed(&self, euros: fn(f64) -> String) -> String {
        covered_amount(
            self.montante_consumido_total,
            self.total_registos,
            self.sem_consumido,
            euros,
        )
    }
    pub fn comparable(&self) -> bool {
        self.total_registos > 0 && self.sem_consumido == 0 && self.sem_contratado_ou_estimado == 0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EuFtsProgramaTotal {
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub sem_contratado_ou_estimado: u64,
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub sem_consumido: u64,
    pub programa: String,
    pub num_registos: u64,
    pub montante_contratado: f64,
    pub montante_consumido: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EuFtsGrantItem {
    pub ano: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ref_compromisso_legal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub programa: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub departamento: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_contrato: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_gestao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_beneficiario: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nfpo: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ngo: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordenador: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acronimo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assunto: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_inicio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_fim: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub montante_contratado: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub montante_estimado: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub montante_consumido: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compromisso_total: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub morada: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cidade: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codigo_postal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nuts2: Option<String>,
}

impl EuFtsGrantItem {
    pub fn format_contracted(&self, euros: fn(f64) -> String) -> String {
        match (self.montante_contratado, self.montante_estimado) {
            (Some(value), _) => euros(value),
            (None, Some(value)) => format!("{} (est.)", euros(value)),
            (None, None) => "—".into(),
        }
    }

    pub fn format_consumed(&self, euros: fn(f64) -> String) -> String {
        self.montante_consumido
            .map(euros)
            .unwrap_or_else(|| "—".into())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Pt2030Summary {
    pub total_operacoes: u64,
    pub entidade_valor_contratualizado_total: f64,
    pub entidade_fundo_aprovado_total: f64,
    pub entidade_fundo_executado_total: f64,
    pub entidade_fundo_pago_total: f64,
    pub operacoes: Vec<Pt2030Operation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Pt2030Operation {
    pub codigo_operacao: String,
    pub nome: Option<String>,
    pub programa: Option<String>,
    pub fundo_sigla: Option<String>,
    pub estado: Option<String>,
    pub papel: Option<String>,
    pub percentagem: Option<f64>,
    pub entidade_valor_contratualizado: Option<f64>,
    pub entidade_fundo_aprovado: Option<f64>,
    pub entidade_fundo_executado: Option<f64>,
    pub entidade_fundo_pago: Option<f64>,
    pub operacao_fundo_aprovado_total: Option<f64>,
    pub data_inicio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_inicio_prevista: Option<String>,
    pub data_conclusao_prevista: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custo_elegivel_executado: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cofinanciamento_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objetivo_estrategico: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objetivo_especifico: Option<String>,
    /// Aviso em que a operação foi aprovada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aviso_codigo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aviso_designacao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nota_candidatura: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Pt2020Summary {
    pub total_operacoes: u64,
    /// Operações sem percentagem completa para o NIF. Contam para o total
    /// de operações e ficam fora das somas proporcionais.
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub operacoes_sem_percentagem: u64,
    /// Faltam a quota completa ou o montante aprovado da operação.
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub operacoes_sem_aprovado_estimado: u64,
    /// Faltam a quota completa ou o montante executado da operação.
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub operacoes_sem_executado_estimado: u64,
    pub apoio_aprovado_proporcional_estimado: f64,
    pub apoio_executado_proporcional_estimado: f64,
    pub operacoes: Vec<Pt2020Operation>,
}

impl Pt2020Summary {
    /// Só os montantes com percentagem conhecida contribuem para a estimativa.
    pub fn aprovado_estimado(&self) -> Option<f64> {
        (self.total_operacoes > self.operacoes_sem_aprovado_estimado)
            .then_some(self.apoio_aprovado_proporcional_estimado)
    }
    pub fn executado_estimado(&self) -> Option<f64> {
        (self.total_operacoes > self.operacoes_sem_executado_estimado)
            .then_some(self.apoio_executado_proporcional_estimado)
    }

    /// Evita dividir montantes que cobrem conjuntos diferentes de operações.
    pub fn cobertura_completa(&self) -> bool {
        self.operacoes_sem_aprovado_estimado == 0 && self.operacoes_sem_executado_estimado == 0
    }

    pub fn nota_cobertura(&self) -> Option<String> {
        if self.cobertura_completa() {
            return None;
        }
        let total = self.total_operacoes;
        let mut nota = format!(
            "Estimativas em {}/{} operações para o aprovado e {}/{} para o executado",
            total.saturating_sub(self.operacoes_sem_aprovado_estimado),
            total,
            total.saturating_sub(self.operacoes_sem_executado_estimado),
            total
        );
        if self.operacoes_sem_percentagem > 0 {
            nota.push_str(&format!(
                " · Sem percentagem em {} de {} operações",
                self.operacoes_sem_percentagem, total
            ));
        }
        Some(nota)
    }
}

impl Pt2020Operation {
    pub fn aprovado_estimado(&self) -> Option<f64> {
        Some(self.operacao_apoio_aprovado? * self.percentagem? / 100.)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Pt2020Operation {
    pub codigo_operacao: String,
    pub programa_fonte: String,
    pub designacao: Option<String>,
    pub programa_operacional: Option<String>,
    pub fundo_sigla: Option<String>,
    pub estado: Option<String>,
    pub percentagem: Option<f64>,
    pub principal: Option<bool>,
    pub operacao_apoio_aprovado: Option<f64>,
    pub operacao_apoio_executado: Option<f64>,
    pub data_conclusao_efetiva: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub natureza_investimento: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nuts2: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distrito: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concelho: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PrrSummary {
    pub totais_por_papel: Vec<PrrRoleTotal>,
    pub projetos: Vec<PrrProjectItem>,
    pub contratualizacao: Vec<PrrContratualizacaoItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PrrRoleTotal {
    pub papel: String,
    pub num_projetos: u64,
    pub valor_contratado: f64,
    pub valor_pago: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PrrProjectItem {
    pub cd_projeto: String,
    /// Aviso em que o projeto foi aprovado. Falta nos contratos diretos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aviso_codigo: Option<String>,
    pub ds_projeto: Option<String>,
    pub cd_investimento: Option<String>,
    pub papel_entidade: Option<String>,
    pub entidade_valor_contratado: Option<f64>,
    pub entidade_valor_pago: Option<f64>,
    pub projeto_valor_aprovado_total: Option<f64>,
    pub projeto_valor_pago_total: Option<f64>,
    pub dt_inicio: Option<String>,
    pub dt_efetiva_conclusao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nota_final_candidatura: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PrrContratualizacaoItem {
    pub cd_contrato: Option<String>,
    pub ds_contrato: Option<String>,
    pub cd_investimento: Option<String>,
    pub dt_assinatura: Option<String>,
    pub montante_contratualizado: Option<f64>,
    pub valor_transferido: Option<f64>,
    pub valor_pago: Option<f64>,
    pub estado: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PortalBaseSummary {
    pub resumo_historico: Option<BaseHistoricalTotals>,
    pub como_adjudicatario: BaseRoleContracts,
    pub como_adjudicante: BaseRoleContracts,
    #[serde(default)]
    pub modificacoes: BaseModificacoesSummary,
    #[serde(default)]
    pub anuncios: BaseAnunciosSummary,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseAnunciosSummary {
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub sem_preco_base: u64,
    pub total_anuncios: u64,
    pub preco_base_total: f64,
    pub registos: Vec<BaseAnuncioItem>,
}

impl BaseAnunciosSummary {
    pub fn format_prices(&self, euros: fn(f64) -> String) -> String {
        covered_amount(
            self.preco_base_total,
            self.total_anuncios,
            self.sem_preco_base,
            euros,
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseAnuncioItem {
    pub id_anuncio: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n_anuncio: Option<String>,
    pub ano: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo_anuncio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_ato: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipos_contrato: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descricao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_publicacao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_limite_propostas: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prazo_propostas: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preco_base: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpv: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acordo_quadro: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub criterio_ambiental: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sistema_dinamico: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_dr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_pecas: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseModificacoesSummary {
    pub total_modificacoes: u64,
    pub total_contratos_modificados: u64,
    pub delta_preco_total: f64,
    pub delta_prazo_dias_total: i64,
    pub registos: Vec<BaseModificacaoItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseModificacaoItem {
    pub id_contrato: String,
    pub papel: String,
    pub objeto: Option<String>,
    pub data_modificacao: Option<String>,
    pub tipo_ato: Option<String>,
    pub fundamento: Option<String>,
    pub preco_inicial: Option<f64>,
    pub preco_alterado: Option<f64>,
    pub delta_preco: Option<f64>,
    pub delta_preco_pct: Option<f64>,
    pub prazo_inicial: Option<i64>,
    pub prazo_alterado: Option<i64>,
    pub delta_prazo_dias: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcontratados: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justif_nao_escrito: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseHistoricalTotals {
    pub num_contratos: u64,
    pub tot_adjudicatario: u64,
    pub tot_valor_adjudicatario: f64,
    pub tot_adjudicante: u64,
    pub tot_valor_adjudicante: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseRoleContracts {
    pub total_no_periodo: u64,
    pub valor_total_contratos_no_periodo: f64,
    pub contratos: Vec<BaseContractItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseContractItem {
    pub id_contrato: String,
    pub ano: Option<i64>,
    pub tipo_procedimento: Option<String>,
    pub objeto: Option<String>,
    pub data_celebracao: Option<String>,
    pub preco_contratual: Option<f64>,
    pub preco_total_efetivo: Option<f64>,
    pub estado: Option<String>,
    pub cpv: Option<String>,
    pub prr_linked: bool,
    pub num_adjudicatarios: u64,
    #[serde(default)]
    pub num_modificacoes: u64,
    #[serde(default)]
    pub preco_alterado_final: Option<f64>,
    #[serde(default)]
    pub delta_preco: Option<f64>,
    #[serde(default)]
    pub delta_preco_pct: Option<f64>,
    #[serde(default)]
    pub prazo_alterado_final: Option<i64>,
    #[serde(default)]
    pub delta_prazo_dias: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preco_base: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preco_estimado: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variacao_vs_base_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_decisao_adjudicacao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_fecho: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_fim_contrato: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fundamentacao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fundamento_ajuste_direto: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub criterios_materiais: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_mec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_anuncio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n_anuncio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acordo_quadro: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub centralizado: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compra_conjunta: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ecologico: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_concorrentes: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_convidados: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub causas_altera_preco: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub causas_altera_prazo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_pecas: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SubvencoesSummary {
    pub total_recebidas: u64,
    pub valor_total_recebido: f64,
    pub total_concedidas: u64,
    pub valor_total_concedido: f64,
    pub recebidas: Vec<SubvencaoItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SubvencaoItem {
    pub ano: i64,
    pub tipo: String,
    pub contraparte_nif: Option<String>,
    pub contraparte_nome: Option<String>,
    pub valor: Option<f64>,
    pub data_decisao: Option<String>,
    pub finalidade: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BeneficiosFiscaisSummary {
    pub total_registos: u64,
    pub valor_total: f64,
    pub anos_abrangidos: Vec<i64>,
    pub totais_por_ano: Vec<BeneficioFiscalAnoTotal>,
    pub totais_por_imposto: Vec<BeneficioFiscalImpostoTotal>,
    pub registos: Vec<BeneficioFiscalItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BeneficioFiscalAnoTotal {
    pub ano: i64,
    pub num_registos: u64,
    pub valor_total: f64,
    pub retgs: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BeneficioFiscalImpostoTotal {
    pub imposto: String,
    pub num_registos: u64,
    pub valor_total: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BeneficioFiscalItem {
    pub ano: i64,
    pub imposto: String,
    pub sub_imposto: Option<String>,
    pub categoria: Option<String>,
    pub beneficio: String,
    pub valor: f64,
    pub retgs: Option<bool>,
}
