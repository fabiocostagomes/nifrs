//! Tipos públicos das consultas, partilhados pela CLI, pelo JSON e pelo MCP.
use serde::{Deserialize, Serialize};

use super::{
    BeneficiosFiscaisSummary, BpstatBenchmarkInfo, CategoriaCpv, ConsignacaoIrsInfo,
    ContextoEntidade, ConvitesBase, EuFtsSummary, GleifGroupInfo, GleifInfo,
    IneFinancasMunicipaisSummary, PortalBaseSummary, PrrSummary, Pt2020Summary, Pt2030Summary,
    SetorIne, StartupInfo, SubvencoesSummary,
};
use crate::nif::EntityKind;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SearchHit {
    pub nif: String,
    pub kind: EntityKind,
    pub nome_principal: String,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub is_startup: bool,
    #[serde(default)]
    pub is_consignacao_irs: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EntityProfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contexto: Option<ContextoEntidade>,
    pub nif: String,
    pub kind: EntityKind,
    pub nome_principal: String,
    pub nomes_alternativos: Vec<String>,
    pub cae: Option<String>,
    pub sede: Option<String>,
    pub pme: Option<bool>,
    pub pais: Option<String>,
    pub startup: Option<StartupInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consignacao_irs: Option<ConsignacaoIrsInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gleif: Option<GleifInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub financas_municipais: Option<IneFinancasMunicipaisSummary>,
    pub pt2030: Pt2030Summary,
    pub pt2020: Pt2020Summary,
    pub prr: PrrSummary,
    #[serde(default)]
    pub eu_fts: EuFtsSummary,
    pub portal_base: PortalBaseSummary,
    pub subvencoes: SubvencoesSummary,
    #[serde(default)]
    pub beneficios_fiscais: BeneficiosFiscaisSummary,
    #[serde(default)]
    pub analise: EntityAnalytics,
    pub built_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EntityAnalytics {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categorias_cpv: Vec<CategoriaCpv>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convites_base: Option<ConvitesBase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_como_adjudicatario: Option<BaseProcurementSignals>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_como_adjudicante: Option<BaseProcurementSignals>,
    #[serde(default)]
    pub top_compradores_base: Vec<PartnerSummary>,
    #[serde(default)]
    pub top_fornecedores_base: Vec<PartnerSummary>,
    #[serde(default)]
    pub top_parceiros_consorcio: Vec<PartnerSummary>,
    #[serde(default)]
    pub top_concedentes_igf: Vec<PartnerSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grupo_economico: Option<GleifGroupInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benchmark_setor: Option<BpstatBenchmarkInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indicadores_contratacao: Option<ProcurementIndicators>,
}

impl EntityAnalytics {
    pub fn is_empty(&self) -> bool {
        self.categorias_cpv.is_empty()
            && self.convites_base.is_none()
            && self.base_como_adjudicatario.is_none()
            && self.base_como_adjudicante.is_none()
            && self.top_compradores_base.is_empty()
            && self.top_fornecedores_base.is_empty()
            && self.top_parceiros_consorcio.is_empty()
            && self.top_concedentes_igf.is_empty()
            && self.grupo_economico.is_none()
            && self.benchmark_setor.is_none()
            && self
                .indicadores_contratacao
                .as_ref()
                .is_none_or(ProcurementIndicators::is_empty)
    }
}

/// Indicadores factuais e objetivos sobre padrões de contratação pública no Portal BASE.
/// Não constituem juízo de ilegalidade ou irregularidade.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ProcurementIndicators {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ajustes_diretos_acima_limiar: Vec<DirectAwardThresholdCluster>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub derrapagens_relevantes: Vec<SignificantModificationAlert>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concursos_concorrente_unico_adjudicatario: Option<SingleBidderStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concursos_concorrente_unico_adjudicante: Option<SingleBidderStats>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub concentracoes_elevadas: Vec<ConcentrationAlert>,
}

impl ProcurementIndicators {
    pub fn is_empty(&self) -> bool {
        self.ajustes_diretos_acima_limiar.is_empty()
            && self.derrapagens_relevantes.is_empty()
            && self.concursos_concorrente_unico_adjudicatario.is_none()
            && self.concursos_concorrente_unico_adjudicante.is_none()
            && self.concentracoes_elevadas.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct DirectAwardThresholdCluster {
    pub papel_entidade: String,
    pub contraparte_nif: String,
    pub contraparte_nome: String,
    pub ano: i64,
    pub categoria: String,
    pub limiar_ccp_eur: f64,
    pub num_contratos: u64,
    pub valor_total: f64,
    pub valor_medio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SignificantModificationAlert {
    pub id_contrato: String,
    pub papel_entidade: String,
    pub ano: Option<i64>,
    pub objeto: Option<String>,
    pub preco_inicial: Option<f64>,
    pub preco_alterado: Option<f64>,
    pub delta_preco: Option<f64>,
    pub delta_preco_pct: Option<f64>,
    pub prazo_inicial: Option<i64>,
    pub prazo_alterado: Option<i64>,
    pub delta_prazo_dias: Option<i64>,
    pub num_modificacoes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SingleBidderStats {
    pub total_concursos_com_dados: u64,
    pub concursos_1_concorrente: u64,
    pub pct_1_concorrente: f64,
    pub valor_1_concorrente: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ConcentrationAlert {
    pub papel_entidade: String,
    pub contraparte_nif: String,
    pub contraparte_nome: String,
    pub num_contratos_parceiro: u64,
    pub total_contratos_papel: u64,
    pub valor_parceiro: f64,
    pub quota_valor_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EntityAnalyticsReport {
    pub nif: String,
    pub kind: EntityKind,
    pub nome_principal: String,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub analise: EntityAnalytics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseProcurementSignals {
    pub total_contratos: u64,
    pub valor_total: f64,
    pub ajustes_diretos_count: u64,
    pub ajustes_diretos_pct: f64,
    pub ajustes_diretos_valor_pct: f64,
    pub consultas_previas_count: u64,
    pub consultas_previas_pct: f64,
    pub consultas_previas_valor_pct: f64,
    pub concursos_count: u64,
    pub concursos_pct: f64,
    pub concursos_valor_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variacao_media_vs_base_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_concorrentes: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_convidados: Option<f64>,
    pub contratos_modificados_count: u64,
    pub contratos_modificados_pct: f64,
    pub contratos_ecologicos_count: u64,
    pub contratos_ecologicos_pct: f64,
    pub contratos_regime_especial_count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concentracao_top1_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concentracao_top3_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PartnerSummary {
    pub nif: String,
    pub nome: String,
    pub contagem: u64,
    pub valor_total: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_valor_pct: Option<f64>,
    #[serde(default)]
    pub fontes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct DatabaseStatus {
    pub db_path: String,
    pub db_size_bytes: u64,
    pub built_at: Option<String>,
    pub total_entities: u64,
    pub sources: Vec<SourceSyncInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SourceSyncInfo {
    pub fonte: String,
    pub entidade_oficial: String,
    pub dataset_slug: String,
    pub resource_title: String,
    pub resource_url: String,
    pub license: String,
    pub last_modified: Option<String>,
    // A importação preenche sempre este campo, embora a coluna admita nulos.
    #[cfg_attr(test, schemars(with = "String"))]
    pub sha256: Option<String>,
    pub rows_total: u64,
    pub rows_kept: u64,
    pub rows_filtered_rgpd: u64,
    pub orphans: u64,
    pub synced_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum SearchSourceFilter {
    Prr,
    Pt2030,
    Pt2020,
    EuFts,
    Base,
    BaseModificacoes,
    BaseAnuncios,
    Igf,
    Bf,
    Startup,
    Consignacao,
    Gleif,
    Municipios,
    Freguesias,
    BaseConvites,
}

impl SearchSourceFilter {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "prr" => Some(Self::Prr),
            "pt2030" => Some(Self::Pt2030),
            "pt2020" | "mar2020" => Some(Self::Pt2020),
            "eu-fts" | "fts" | "fundos-ue" | "ue" => Some(Self::EuFts),
            "base" | "portal-base" | "contratos" => Some(Self::Base),
            "base-mod" | "modificacoes" | "derrapagens" | "base-modificacoes" => {
                Some(Self::BaseModificacoes)
            }
            "base-anuncios" | "anuncios" => Some(Self::BaseAnuncios),
            "igf" | "subvencoes" => Some(Self::Igf),
            "bf" | "beneficios" | "beneficios-fiscais" | "at" => Some(Self::Bf),
            "startup" | "startups" => Some(Self::Startup),
            "consignacao" | "consignacao-irs" | "irs" => Some(Self::Consignacao),
            "gleif" | "lei" => Some(Self::Gleif),
            "freguesias" | "dgal" => Some(Self::Freguesias),
            "base-convites" | "convites" => Some(Self::BaseConvites),
            "municipios" | "ine" | "financas-municipais" => Some(Self::Municipios),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SearchFilter {
    pub cpv: Option<String>,
    pub query: Option<String>,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub pme: Option<bool>,
    pub only_startup: bool,
    pub fonte: Option<SearchSourceFilter>,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EntityCompactSummary {
    pub nif: String,
    pub kind: EntityKind,
    pub nome_principal: String,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub pme: Option<bool>,
    pub is_startup: bool,
    #[serde(default)]
    pub is_consignacao_irs: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lei: Option<String>,
    pub prr_projetos_count: u64,
    pub prr_beneficiario_final_eur: f64,
    pub pt2030_operacoes_count: u64,
    pub pt2030_fundo_aprovado_eur: f64,
    pub pt2020_operacoes_count: u64,
    /// Operações sem uma quota de apoio aprovado estimável.
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub pt2020_sem_estimativa_count: u64,
    pub pt2020_quota_estimada_eur: f64,
    #[serde(default)]
    pub eu_fts_registos_count: u64,
    #[serde(default)]
    pub eu_fts_contratado_eur: f64,
    #[serde(default)]
    pub eu_fts_consumido_eur: f64,
    pub base_hist_adjudicatario_count: u64,
    pub base_hist_adjudicatario_eur: f64,
    pub base_hist_adjudicante_count: u64,
    pub base_hist_adjudicante_eur: f64,
    pub base_mod_count: u64,
    pub base_mod_delta_preco_eur: f64,
    pub base_anuncios_count: u64,
    pub base_anuncios_preco_base_eur: f64,
    pub igf_recebido_count: u64,
    pub igf_recebido_eur: f64,
    pub bf_registos_count: u64,
    pub bf_total_eur: f64,
}

impl EntityCompactSummary {
    pub fn pt2020_estimado(&self) -> Option<f64> {
        (self.pt2020_sem_estimativa_count == 0
            || self.pt2020_sem_estimativa_count < self.pt2020_operacoes_count)
            .then_some(self.pt2020_quota_estimada_eur)
    }
}

/// Contagens de valores ausentes nas séries em que a ausência não
/// equivale a zero. Só se incluem na comparação detalhada.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ComparisonCoverage {
    pub anuncios_sem_preco_base: u64,
    pub eu_fts_sem_contratado_ou_estimado: u64,
    pub eu_fts_sem_consumido: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct CompareEntityItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cobertura: Option<ComparisonCoverage>,
    pub nif: String,
    pub found: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<EntityCompactSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BatchStatus {
    Ok,
    NotFound,
    FilteredRgpd,
    Invalid,
}

impl BatchStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::NotFound => "not_found",
            Self::FilteredRgpd => "filtered_rgpd",
            Self::Invalid => "invalid",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BatchEntityRow {
    pub nif: String,
    pub status: BatchStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<EntityCompactSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum RankingSource {
    Bf,
    Base,
    BaseModificacoes,
    BaseAnuncios,
    Prr,
    Pt2030,
    Pt2020,
    EuFts,
    Igf,
}

impl RankingSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bf => "bf",
            Self::Base => "base",
            Self::BaseModificacoes => "base-mod",
            Self::BaseAnuncios => "base-anuncios",
            Self::Prr => "prr",
            Self::Pt2030 => "pt2030",
            Self::Pt2020 => "pt2020",
            Self::EuFts => "eu-fts",
            Self::Igf => "igf",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "bf" | "beneficios" | "beneficios-fiscais" | "at" => Some(Self::Bf),
            "base" | "portal-base" | "contratos" => Some(Self::Base),
            "base-mod" | "modificacoes" | "derrapagens" | "base-modificacoes" => {
                Some(Self::BaseModificacoes)
            }
            "base-anuncios" | "anuncios" => Some(Self::BaseAnuncios),
            "prr" => Some(Self::Prr),
            "pt2030" => Some(Self::Pt2030),
            "pt2020" | "mar2020" => Some(Self::Pt2020),
            "eu-fts" | "fts" | "fundos-ue" | "ue" => Some(Self::EuFts),
            "igf" | "subvencoes" => Some(Self::Igf),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RankingFilter {
    pub source: RankingSource,
    pub ano: Option<i64>,
    pub imposto: Option<String>,
    pub papel: Option<String>,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub pme: Option<bool>,
    pub only_startup: bool,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct RankingResult {
    pub fonte: String,
    pub metrica: String,
    pub entries: Vec<RankingEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct RankingEntry {
    pub rank: usize,
    pub nif: String,
    pub kind: EntityKind,
    pub nome_principal: String,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub pme: Option<bool>,
    pub is_startup: bool,
    pub registos: u64,
    pub valor_principal: f64,
    pub valor_secundario: Option<f64>,
}

/// Uma medida só existe quando a entidade tem registos nessa fonte.
/// Sem valores conhecidos o total é nulo. Parcial inclui qualquer parcela em falta.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct CohortMeasure {
    pub registos: u64,
    pub valor_eur: Option<f64>,
    pub parcial: bool,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct CohortMember {
    pub nif: String,
    pub nome_principal: String,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub pme: Option<bool>,
    pub is_startup: bool,
    pub base_fornecedor: Option<CohortMeasure>,
    pub base_comprador: Option<CohortMeasure>,
    pub prr_final: Option<CohortMeasure>,
    pub pt2030: Option<CohortMeasure>,
    pub pt2020: Option<CohortMeasure>,
    pub eu_fts: Option<CohortMeasure>,
    pub beneficios_fiscais: Option<CohortMeasure>,
    pub igf_recebido: Option<CohortMeasure>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EntityCohort {
    pub built_at: Option<String>,
    pub concelhos_normalizados: bool,
    pub total_na_base: u64,
    pub com_sede: u64,
    pub com_cae: u64,
    pub com_sede_e_cae: u64,
    pub entidades: Vec<CohortMember>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct CohortTotals {
    pub total_entidades: u64,
    pub entidades_pme: u64,
    pub entidades_nao_pme: u64,
    pub entidades_startup: u64,
    pub entidades_consignacao_irs: u64,
    pub entidades_gleif: u64,
    pub base_adjudicatario_contratos: u64,
    pub base_adjudicatario_eur: f64,
    pub base_adjudicante_contratos: u64,
    pub base_adjudicante_eur: f64,
    pub prr_entidades: u64,
    pub prr_contratado_eur: f64,
    pub prr_pago_eur: f64,
    pub pt2030_entidades: u64,
    pub pt2030_fundo_aprovado_eur: f64,
    pub pt2020_entidades: u64,
    pub pt2020_quota_estimada_eur: f64,
    pub eu_fts_entidades: u64,
    pub eu_fts_contratado_eur: f64,
    pub bf_entidades: u64,
    pub bf_total_eur: f64,
    pub igf_entidades: u64,
    pub igf_recebido_eur: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BucketCount {
    pub chave: String,
    pub designacao: String,
    pub contagem: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SectorRankEntry {
    pub cae_divisao: String,
    pub designacao: String,
    pub total_entidades: u64,
    pub entidades_pme: u64,
    pub base_adjudicatario_eur: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct RegionRankEntry {
    pub sede: String,
    pub total_entidades: u64,
    pub entidades_pme: u64,
    pub base_adjudicatario_eur: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SectorSummary {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ine_portugal: Vec<SetorIne>,
    pub cae_prefixo: String,
    pub designacao_divisao: String,
    pub totais: CohortTotals,
    #[serde(default)]
    pub top_sedes: Vec<BucketCount>,
    #[serde(default)]
    pub top_entidades: Vec<EntityCompactSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benchmark_setor: Option<BpstatBenchmarkInfo>,
    pub built_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct RegionSummary {
    pub sede_pesquisada: String,
    pub sede_canonica: String,
    pub correspondencia: String,
    pub totais: CohortTotals,
    #[serde(default)]
    pub top_caes: Vec<BucketCount>,
    #[serde(default)]
    pub top_entidades: Vec<EntityCompactSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub financas_municipais: Option<IneFinancasMunicipaisSummary>,
    pub built_at: Option<String>,
}
