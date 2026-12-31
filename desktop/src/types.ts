import type { Act, DueFilter, Due, Trail, TrailFilter } from './proposals'
import type { Recurrence } from './recurrence'
import type { GroupQuery, MemberFilter } from './cohort'
import type { ChangeFilter, ChangeSummary } from './change-history'
import type { CompletionFilter, CompletionState } from './completion'
import type { NoticeEdit, NoticeRef, SavedNotice } from './saved'
import type { Book, BookEdit, OpenBook } from './books'
import type { BookQuery, FundingFilter, BookFunding, FundingView } from './book-funding'
import type { Deadline } from './deadlines'
import type { ContractBook, BookContracts } from './book-contracts'
import type { Brief } from './brief'
import type { ReminderSelection } from './calendar'
import type { BaseKey, BaseRecord } from './base-record'

// Subconjunto utilizado pela janela dos resultados JSON do nifrs.
export type Source = {
  fonte: string
  entidade_oficial: string
  resource_title: string
  license: string
  last_modified: string | null
  rows_total: number
  rows_kept: number
  rows_filtered_rgpd: number
  orphans: number
  synced_at: string | null
}
export type Status = {
  db_path: string
  built_at: string | null
  total_entities: number
  sources: Source[]
  source_age_days: Record<string, number | null>
  warnings: string[]
  schema_version: number
  variant: string
  db_size_bytes: number
}
export type Summary = {
  codigo: string
  designacao: string
  fonte: 'pt2030' | 'prr'
  total_operacoes: number
  fundo_aprovado: number
  fundo_mediano: number | null
  fundo_pago: number
}
type Beneficiary = {
  nif: string
  nome: string
  operacoes: number
  fundo_aprovado: number
}
type Distribution = {
  operacoes: number
  minimo: number
  maximo: number
  q1: number
  q3: number
  mediana: number
}
export type Call = Omit<Summary, 'fundo_mediano'> & {
  codigos_origem?: string[]
  edicao: string | null
  programas: string[]
  total_entidades: number
  entidades_pt2020: number
  operacoes_sem_entidade: number
  operacoes_sem_atividade?: number
  fundo_por_operacao: Distribution | null
  cofinanciamento_pct: number | null
  custo_elegivel_aprovado: number | null
  execucao_pct: number | null
  fundo_executado: number | null
  nota: Distribution | null
  entidades: Beneficiary[]
  avisos_relacionados: { aviso: Summary; entidades_comuns: number }[]
  estados: { estado: string; operacoes: number }[]
  atividades: {
    cae_divisao: string
    designacao: string
    operacoes: number
    operacoes_pct: number
  }[]
}
export type Edition = {
  aviso: Summary
  correspondencia: 'mesma_designacao' | 'sugestao' | 'sugestao_programas'
  total_entidades: number
  entidades: Beneficiary[]
}
export type Forecast = {
  id: string
  designacao: string
  programa: string
  inicio_previsto: string | null
  fim_previsto: string | null
  dotacao_fundo: number | null
  fundo: string | null
  regioes: string | null
  tipo_beneficiario: string | null
  modalidade: string | null
  natureza: string | null
  objetivo_especifico: string | null
  historico: Edition[]
}
export type Plan = {
  edicao: string | null
  edicao_operacoes: string | null
  avisos: Forecast[]
  total: number
}
export type Entity = {
  nif: string
  nome_principal: string
  is_startup?: boolean
  is_consignacao_irs?: boolean
  sede: string | null
  cae: string | null
}
export type ProjectSource = 'pt2030' | 'prr' | 'earlier'
export type ProjectsFilter = {
  completion?: CompletionFilter
  source: ProjectSource
  nif: string
  role: string
  text: string
  program: string
  status: string
  calls: string[]
  activity?: string
  page: number
}
export type ProjectRow = {
  completion?: CompletionState
  edition?: string | null
  code: string
  title: string | null
  source: Operation['fonte']
  call: string | null
  program: string | null
  status: string | null
  origin: string | null
  planned: string | null
  closed: string | null
  value: number | null
  executed: number | null
  paid: number | null
}
export type ProjectResults = {
  rows: ProjectRow[]
  programs: string[]
  statuses: string[]
  roles: string[]
  count: number
  covered: number
  total: number | null
  role: string | null
  nif: string | null
}
export type Participation = {
  nif: string
  nome: string
  papel: string | null
  parcelas: number
  percentagem: number | null
  contratado: number | null
  aprovado: number | null
  executado: number | null
  pago: number | null
}
export type Operation = {
  fonte: 'pt2030' | 'pt2020' | 'mar2020' | 'prr'
  codigo: string
  designacao: string | null
  edicao: string | null
  edicao_entidades: string | null
  programa: string | null
  fundo: string | null
  investimento: string | null
  estado: string | null
  aviso_codigo: string | null
  aviso_designacao: string | null
  area_tematica: string | null
  cae: string | null
  concelho: string | null
  inicio: string | null
  inicio_previsto: string | null
  conclusao_prevista: string | null
  conclusao: string | null
  nota: number | null
  custo_elegivel: number | null
  cofinanciamento_pct: number | null
  aprovado: number | null
  executado: number | null
  pago: number | null
  subvencoes: number | null
  emprestimos: number | null
  total_entidades: number
  beneficiario_identificado: boolean
  quotas_estimadas: boolean
  participacoes: Participation[]
}
export type Funds = Entity & {
  pt2030: {
    total_operacoes: number
    entidade_fundo_aprovado_total: number
    entidade_fundo_pago_total: number
    operacoes: {
      codigo_operacao: string
      nome: string | null
      aviso_codigo: string | null
      entidade_fundo_aprovado: number | null
      estado: string | null
    }[]
  }
  pt2020: {
    total_operacoes: number
    operacoes_sem_percentagem?: number
    operacoes_sem_aprovado_estimado?: number
    operacoes_sem_executado_estimado?: number
    apoio_aprovado_proporcional_estimado: number
    apoio_executado_proporcional_estimado: number
    operacoes: {
      codigo_operacao: string
      designacao: string | null
      programa_fonte: string | null
      operacao_apoio_aprovado: number | null
      percentagem: number | null
      estado: string | null
    }[]
  }
}

export const sources = {
  base: 'Portal BASE',
  'base-mod': 'Modificações de contratos',
  'base-anuncios': 'Anúncios do BASE',
  prr: 'PRR',
  pt2030: 'Portugal 2030',
  pt2020: 'Portugal 2020 e MAR 2020',
  'eu-fts': 'Fundos da UE',
  bf: 'Benefícios fiscais',
  igf: 'Subvenções e doações',
} as const
export const filters = {
  ...sources,
  'base-convites': 'Convites do BASE',
  startup: 'Startup Portugal',
  consignacao: 'Consignação do IRS',
  gleif: 'GLEIF · LEI',
  municipios: 'Municípios',
  freguesias: 'Freguesias',
} as const
export type Ranking = keyof typeof sources
export type Fund = keyof typeof filters | ''
export type Criteria = {
  sede?: string
  cae?: string
  pme?: string
  startup?: boolean
  cpv?: string
}
export type RankOptions = Criteria & { year?: string; role?: string; tax?: string }
export type Ranked = Entity & {
  rank: number
  registos: number
  valor_principal: number
  valor_secundario: number | null
}
export type Leaders = { fonte: string; metrica: string; entries: Ranked[] }
export type Figures = {
  prr_beneficiario_final_eur: number
  pt2030_fundo_aprovado_eur: number
  pt2020_quota_estimada_eur: number
  eu_fts_contratado_eur: number
  eu_fts_consumido_eur: number
  bf_total_eur: number
  igf_recebido_eur: number
  base_hist_adjudicante_eur: number
  base_hist_adjudicatario_eur: number
  base_mod_delta_preco_eur: number
  base_anuncios_preco_base_eur: number
}
export type Counts = {
  prr_projetos_count: number
  pt2030_operacoes_count: number
  pt2020_operacoes_count: number
  eu_fts_registos_count: number
  bf_registos_count: number
  igf_recebido_count: number
  base_hist_adjudicante_count: number
  base_hist_adjudicatario_count: number
  base_mod_count: number
  base_anuncios_count: number
}
export type Compared = {
  cobertura?: {
    anuncios_sem_preco_base: number
    eu_fts_sem_contratado_ou_estimado: number
    eu_fts_sem_consumido: number
  }
  nif: string
  found: boolean
  summary?: Entity &
    Figures &
    Counts & { pme: boolean | null; lei?: string; pt2020_sem_estimativa_count?: number }
}
export type CatalogRow = {
  total_entidades: number
  entidades_pme: number
  base_adjudicatario_eur: number
  sede?: string
  cae_divisao?: string
  designacao?: string
}
export type Budget = {
  evolucao_anual: {
    ano: number
    receitas_total_eur: number
    despesas_total_eur: number
    despesas_pessoal_eur: number
    investimento_bens_cap_eur: number
  }[]
}
export type Benchmark = {
  ano: number
  setor_nome: string
  setor: Record<string, number>
  media_nacional_snf?: Record<string, number>
}
export type Catalog = {
  totais: {
    total_entidades: number
    entidades_pme: number
    entidades_startup: number
    base_adjudicatario_eur: number
    base_adjudicante_eur: number
    bf_total_eur: number
    prr_contratado_eur: number
    pt2030_fundo_aprovado_eur: number
    pt2020_quota_estimada_eur: number
    eu_fts_contratado_eur: number
    igf_recebido_eur: number
  }
  designacao_divisao?: string
  sede_canonica?: string
  cae_prefixo?: string
  correspondencia?: string
  top_entidades: (Entity & Figures)[]
  top_sedes?: { chave: string; designacao: string; contagem: number }[]
  top_caes?: Catalog['top_sedes']
  benchmark_setor?: Benchmark
  financas_municipais?: Budget
  ine_portugal?: {
    ano: number
    empresas: number
    pessoal_ao_servico: number
    volume_negocios_eur: number
    vab_eur: number
  }[]
}
type Deal = {
  total_no_periodo: number
  valor_total_contratos_no_periodo: number
  contratos: {
    data_celebracao: string | null
    preco_contratual: number | null
    objeto: string
    tipo_procedimento: string
    id_contrato: string
    cpv?: string
  }[]
}
type Role = {
  nif: string
  nome: string
  valor_total: number
  contagem: number
  quota_valor_pct?: number
}
type Relation = { nif?: string; nome: string; lei: string; rel_label_pt: string; pais: string }
type Signals = {
  ajustes_diretos_pct?: number
  concursos_pct?: number
  consultas_previas_pct?: number
  concentracao_top3_pct?: number
  media_concorrentes?: number
  media_convidados?: number
  contratos_ecologicos_count: number
  contratos_modificados_count: number
  contratos_regime_especial_count: number
  variacao_media_vs_base_pct?: number
}
type SingleBidder = {
  total_concursos_com_dados: number
  concursos_1_concorrente: number
  pct_1_concorrente: number
  valor_1_concorrente: number
}
type Counterpart = { papel_entidade: string; contraparte_nif: string; contraparte_nome: string }
type ProcurementIndicators = {
  concursos_concorrente_unico_adjudicante?: SingleBidder
  concursos_concorrente_unico_adjudicatario?: SingleBidder
  ajustes_diretos_acima_limiar?: (Counterpart & {
    ano: number
    categoria: string
    num_contratos: number
    valor_total: number
    valor_medio: number
  })[]
  concentracoes_elevadas?: (Counterpart & {
    num_contratos_parceiro: number
    total_contratos_papel: number
    valor_parceiro: number
    quota_valor_pct: number
  })[]
  derrapagens_relevantes?: {
    id_contrato: string
    objeto: string | null
    papel_entidade: string
    preco_inicial: number | null
    preco_alterado: number | null
    delta_preco_pct: number | null
    delta_prazo_dias: number | null
  }[]
}
export type Profile = Funds & {
  nomes_alternativos: string[]
  pme: boolean | null
  pais: string | null
  startup?: { estatuto: string }
  consignacao_irs?: { anos_autorizados: number[] }
  contexto?: {
    caes_prr: string[]
    caes_operacoes_pt2030: string[]
    pme_ano?: number
    sede_fonte?: string
    freguesia?: { municipio_nif: string; municipio: string }
    total_freguesias: number
  }
  gleif?: {
    lei: string
    legal_name: string
    forma_juridica?: string
    creation_date?: string
    legal_address?: string
    legal_city?: string
    registration_status?: string
  }
  financas_municipais?: Budget
  prr: {
    totais_por_papel: {
      papel: string
      num_projetos: number
      valor_contratado: number
      valor_pago: number
    }[]
    projetos: {
      aviso_codigo?: string
      cd_projeto: string
      ds_projeto: string
      entidade_valor_contratado: number
      entidade_valor_pago: number
      papel_entidade: string
    }[]
    contratualizacao: {
      ds_contrato?: string
      cd_contrato?: string
      montante_contratualizado: number
      valor_pago: number
    }[]
  }
  eu_fts: {
    sem_contratado_ou_estimado?: number
    sem_consumido?: number
    total_registos: number
    montante_contratado_total: number
    montante_consumido_total: number
    registos: {
      assunto: string
      ano: number
      programa: string
      montante_contratado: number | null
      montante_estimado?: number | null
      montante_consumido: number | null
    }[]
  }
  portal_base: {
    resumo_historico?: {
      tot_adjudicante: number
      tot_adjudicatario: number
      tot_valor_adjudicante: number
      tot_valor_adjudicatario: number
    }
    como_adjudicatario: Deal
    como_adjudicante: Deal
    anuncios: {
      sem_preco_base?: number
      total_anuncios: number
      preco_base_total: number
      registos: {
        descricao: string
        preco_base: number | null
        data_limite_propostas: string | null
        n_anuncio: string
      }[]
    }
    modificacoes: {
      total_modificacoes: number
      delta_preco_total: number
      registos: {
        objeto: string
        data_modificacao: string
        delta_preco: number
        id_contrato: string
      }[]
    }
  }
  beneficios_fiscais: {
    total_registos: number
    valor_total: number
    registos: { ano: number; imposto: string; beneficio: string; valor: number }[]
  }
  subvencoes: {
    total_recebidas: number
    total_concedidas: number
    valor_total_concedido: number
    valor_total_recebido: number
    recebidas: {
      ano: number
      finalidade: string
      contraparte_nome: string
      contraparte_nif?: string
      valor: number
    }[]
  }
  analise: {
    indicadores_contratacao?: ProcurementIndicators
    top_compradores_base: Role[]
    top_fornecedores_base: Role[]
    top_concedentes_igf: Role[]
    top_parceiros_consorcio: Role[]
    convites_base?: {
      procedimentos: number
      compradores: { nif: string; nome: string; procedimentos: number }[]
    }
    categorias_cpv?: { codigo: string; descricao: string; contratos: number }[]
    base_como_adjudicante?: Signals
    base_como_adjudicatario?: Signals
    grupo_economico?: {
      empresa_mae_direta: Relation[]
      empresa_mae_ultima: Relation[]
      subsidiarias: Relation[]
      outras_relacoes: Relation[]
    }
    benchmark_setor?: Benchmark
  }
}
export type IndicatorRow = Record<string, string | number | null>
// A DGAL traz um só registo por município e a APA uma lista de identificadores.
export type IndicatorValues = IndicatorRow[] | IndicatorRow | { registos: string[] }
export type Indicators = {
  anos: { ano: number; papel: string; contratos: number; valor_total: number }[]
  prazos_assinatura: { procedimento: string; anuncios: number; mediana_dias: number }[]
  fontes: {
    fonte: string
    edicao: string
    atribuicao?: string
    valores: IndicatorValues
  }[]
}
type Concentration = {
  ano: number | null
  contratos: number
  valor_total: number
  top1_pct: number | null
  top3_pct: number | null
  principal?: { nome: string; nif: string }
  parcial: boolean
}
export type Market = {
  concentracao: { papel: string; periodo: Concentration; anos: Concentration[] }[]
  comparacao: {
    papel: string
    cpv: string
    descricao: string
    posicao: number
    entidades: number
    quota_valor_pct: number
    semelhantes: {
      nif: string
      nome: string
      contratos: number
      valor_total: number
      valor_medio: number
    }[]
  }[]
}
export type Watch = { nif: string; name: string; since: string; snapshot?: string }
export type Change = {
  nif: string
  source: string
  key: string
  detected_at: string
  snapshot: string | null
  kind: string
  current: Record<string, unknown>[]
  previous: Record<string, unknown>[] | null
}
export type Notifications = 'on' | 'off' | 'weekly'
export type Palette = { name: string; bg: string; fg: string; accent: string; dark: boolean }
export type ContractFilter = {
  trail?: TrailFilter
  due?: DueFilter
  act?: Act
  deadline?: Deadline
  book?: ContractBook
  mode: 'published' | 'ending' | 'notices'
  announcement?: string
  supplier?: string
  buyer?: string
  page?: number
  text: string
  from: string
  to: string
  cpv: string
}
export type Party = { nif: string; name: string; role: string }
export type Contract = {
  notice?: {
    trail?: Trail
    act: string | null
    number: string | null
    published: string | null
    due: Due
  }
  appliedDays?: number
  changeDay?: string | null
  initialEnd?: string | null
  id: string
  description: string
  date: string | null
  price: number | null
  cpv: string | null
  procedure: string | null
  parties: Party[]
  signed: string | null
  days: number | null
}
export type ContractTotal = {
  excluded?: number
  dated?: number
  review?: number
  year: string | null
  count: number
  priced: number
  value: number | null
  lowest: number | null
  highest: number | null
}
export type Month = { month: string; value: number; total: number }
export type OfficialPage = 'plan' | 'calls'
export type Bridge = Omit<
  ReturnType<typeof import('./queries').queries>,
  'report' | 'batch' | 'remove'
> & {
  choose(): Promise<boolean>
  open(page: OfficialPage): Promise<void>
  linux: boolean
  palette(): Promise<Palette | null>
  months(year: string): Promise<Month[]>
  contracts(filter: ContractFilter, origin?: 'agenda' | 'quick'): Promise<Contract[]>
  baseRecord(key: BaseKey): Promise<BaseRecord>
  saveParticipations(code: string, filter: string, expected: number): Promise<boolean>
  operations(filter: ProjectsFilter): Promise<ProjectResults>
  exportOperations(filter: ProjectsFilter, expected: number, format?: 'ics'): Promise<number | null>
  exportContracts(filter: ContractFilter, expected: number, format?: 'ics'): Promise<number | null>
  cancelExport(): Promise<void>
  onExportProgress(listener: (completed: number) => void): () => void
  contractTotals(filter: ContractFilter): Promise<ContractTotal[]>
  remove(nif: string): Promise<boolean>
  savedNotices(): Promise<SavedNotice[]>
  books(): Promise<Book[]>
  openBook(id: string): Promise<OpenBook>
  bookFunding(query: BookQuery): Promise<BookFunding>
  bookContracts(book: ContractBook): Promise<BookContracts>
  exportBookFunding(
    query: BookQuery,
    filter: FundingFilter,
    view: FundingView,
    expected: number,
    format?: 'ics',
  ): Promise<number | null>
  saveBook(edit: BookEdit): Promise<Book>
  removeBook(id: string, revision: string): Promise<boolean>
  exportBeneficiaries(expected: Recurrence, ids: string[]): Promise<boolean>
  exportComparison(
    entries: Compared[],
    edition: string | null,
    format: 'csv' | 'html',
  ): Promise<boolean>
  exportGroup(
    query: GroupQuery,
    filter: MemberFilter,
    expected: string[],
    edition: string | null,
  ): Promise<boolean>
  exportChanges(filter: ChangeFilter, summary: ChangeSummary): Promise<boolean>
  exportPortfolio(rows: (string | null)[][]): Promise<boolean>
  exportBrief(data: Brief): Promise<boolean>
  planCalendar(refs: NoticeRef[]): Promise<{ count: number; missing: number } | null>
  reminderCalendar(chosen: ReminderSelection[]): Promise<number | null>
  noticeNote(ref: NoticeRef, revision: string | null): Promise<string>
  saveNotice(edit: NoticeEdit): Promise<SavedNotice[]>
  onReminders(listener: (open: boolean) => void): () => void
  report(nif: string, format: 'html' | 'md'): Promise<boolean>
  batch(): Promise<boolean>
}
declare global {
  interface Window {
    nifrs: Bridge
  }
}
