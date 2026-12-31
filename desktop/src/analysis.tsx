import { GroupMembers } from './group-members'
import type { MemberFilter } from './cohort'
import { useState } from 'react'
import { ArrowLeft, ArrowRight, ChevronRight } from 'lucide-react'
import { count, matches, money, compact, includesSource } from './model'
import {
  Choice,
  EntityLink,
  Nif,
  Notice,
  PageTitle,
  SearchBox,
  entityId,
  useDesk,
  useQuery,
} from './shared'
import { Options, Pick } from './entities'
import { coverage, rankingGroup, type Group } from './coverage'
import { sources } from './types'
import type { Benchmark, Budget, Catalog, CatalogRow, Ranking, RankOptions } from './types'

const roles: Partial<Record<Ranking, Record<string, string>>> = {
  base: { adjudicatario: 'Fornecedores', adjudicante: 'Compradores' },
  'base-mod': { adjudicatario: 'Fornecedores', adjudicante: 'Compradores' },
  prr: {
    'Beneficiário Final': 'Beneficiário final',
    'Beneficiário Intermediário': 'Beneficiário intermediário',
    'Beneficiário Direto': 'Beneficiário direto',
    Parceiro: 'Parceiro',
    Fornecedor: 'Fornecedor',
  },
  igf: { recebidas: 'Recebidas', concedidas: 'Concedidas' },
}
export function Rankings({ initial = 'base' }: { initial?: Ranking }) {
  const { db, open } = useDesk()
  const [source, pick] = useState<Ranking>(initial)
  const [options, set] = useState<RankOptions>({})
  const [query, change] = useState('')
  const key = JSON.stringify([source, options])
  const { value, error } = useQuery(key, () => window.nifrs.leaders(source, options), 240)
  const rows = value?.entries.filter((e) =>
    matches([e.nome_principal, e.nif, e.sede].join(' '), query),
  )
  const max = Math.max(1, ...(value?.entries || []).map((e) => Math.abs(e.valor_principal)))
  const { years, available } = coverage(db, rankingGroup[source])
  const choices = roles[source]
  const secondary =
    source === 'eu-fts'
      ? 'Consumido'
      : source === 'pt2020'
        ? 'Executado · est.'
        : source === 'prr' || source === 'pt2030'
          ? 'Pago'
          : ''
  return (
    <>
      <PageTitle title="Rankings">
        <SearchBox hint="Filtrar a classificação" value={query} change={change} />
        <Choice
          label="Fonte da classificação"
          options={sources}
          value={source}
          change={(s) => {
            pick(s)
            set({})
            change('')
          }}
        />
      </PageTitle>
      <div className="toolbar">
        {choices && (
          <Choice
            label="Papel"
            options={choices}
            value={options.role || Object.keys(choices)[0]}
            change={(role) => set({ ...options, role })}
          />
        )}
        {years.length > 0 && (
          <select
            className="control"
            aria-label="Ano"
            value={options.year || ''}
            onChange={(e) => set({ ...options, year: e.target.value })}
          >
            <option value="">Todos os anos</option>
            {years.map((y) => (
              <option key={y}>{y}</option>
            ))}
          </select>
        )}
        {source === 'bf' && (
          <Choice
            label="Imposto"
            options={{
              '': 'Impostos',
              IRC: 'IRC',
              IEC: 'IEC',
              IMI: 'IMI',
              IMT: 'IMT',
              IVA: 'IVA',
              ISV: 'ISV',
              IS: 'IS',
              IUC: 'IUC',
            }}
            value={options.tax || ''}
            change={(tax) => set({ ...options, tax })}
          />
        )}
        <Options value={options} change={set} />
        <button
          className="link"
          onClick={() => {
            set({})
            change('')
          }}
        >
          Repor
        </button>
      </div>
      {!available || (options.startup && !includesSource(db, 'startup')) ? (
        <Notice>Esta edição não inclui todas as fontes necessárias para a classificação.</Notice>
      ) : !rows || !value ? (
        <Notice error={error} />
      ) : (
        <div className="page-scroll" key={key + query}>
          <p className="muted">{value.metrica} · Até 100 entidades</p>
          {!rows.length ? (
            <Notice>Sem resultados para estes critérios.</Notice>
          ) : (
            <table>
              <thead>
                <tr>
                  <th>#</th>
                  <th>Entidade</th>
                  <th className="num">Registos</th>
                  <th className="num">Valor</th>
                  {secondary && <th className="num">{secondary}</th>}
                  <th />
                </tr>
              </thead>
              <tbody>
                {rows.map((e) => (
                  <tr key={e.nif} className="action-row" onClick={() => open(entityId(e.nif))}>
                    <td className="subtle">{e.rank}</td>
                    <td>
                      <button className="record-link">{e.nome_principal}</button>
                      <small>
                        {[e.nif, e.sede, e.cae && 'CAE ' + e.cae].filter(Boolean).join(' · ')}
                      </small>
                    </td>
                    <td className="num">{count(e.registos)}</td>
                    <td className="num">
                      {money(e.valor_principal)}
                      <meter
                        min={0}
                        max={max}
                        value={Math.abs(e.valor_principal)}
                        aria-label="Valor absoluto"
                      />
                    </td>
                    {secondary && <td className="num">{money(e.valor_secundario)}</td>}
                    <td>
                      <Pick entity={e} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}
    </>
  )
}
export function Budgets({ data }: { data: Budget }) {
  return (
    <>
      <h3>Finanças municipais · INE</h3>
      <table>
        <thead>
          <tr>
            <th>Ano</th>
            <th className="num">Receita</th>
            <th className="num">Despesa</th>
            <th className="num">Pessoal</th>
            <th className="num">Investimento</th>
          </tr>
        </thead>
        <tbody>
          {data.evolucao_anual.map((r) => (
            <tr key={r.ano}>
              <td>{r.ano}</td>
              {[
                r.receitas_total_eur,
                r.despesas_total_eur,
                r.despesas_pessoal_eur,
                r.investimento_bens_cap_eur,
              ].map((n, i) => (
                <td key={i} title={money(n)} className="num">
                  {compact(n)}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </>
  )
}
export function Reference({ data }: { data: Benchmark }) {
  const measures = {
    num_empresas: 'Empresas',
    volume_negocios_medio_eur: 'Volume de negócios médio',
    margem_ebitda_pct: 'Margem EBITDA',
    margem_liquida_pct: 'Margem líquida',
    autonomia_financeira_pct: 'Autonomia financeira',
    endividamento_pct: 'Endividamento',
    custo_financiamento_pct: 'Custo de financiamento',
    prazo_medio_receb_dias: 'Prazo de recebimento',
    prazo_medio_pag_dias: 'Prazo de pagamento',
  }
  return (
    <>
      <h3>Banco de Portugal · {data.ano}</h3>
      <p className="muted">
        {data.setor_nome} · Médias do setor e das sociedades não financeiras em Portugal.
      </p>
      <table>
        <thead>
          <tr>
            <th>Indicador</th>
            <th className="num">Setor</th>
            <th className="num">Portugal</th>
          </tr>
        </thead>
        <tbody>
          {Object.entries(measures).map(([field, title]) => {
            const format = (n?: number) =>
              n == null
                ? '—'
                : field.endsWith('_eur')
                  ? money(n)
                  : count(n) +
                    (field.endsWith('_pct') ? ' %' : field.endsWith('_dias') ? ' dias' : '')
            return (
              <tr key={field}>
                <td>{title}</td>
                <td className="num">{format(data.setor[field])}</td>
                <td className="num">{format(data.media_nacional_snf?.[field])}</td>
              </tr>
            )
          })}
        </tbody>
      </table>
    </>
  )
}
function Cohort({ data, code }: { data: Catalog; code: string }) {
  const [detail, explore] = useState<Partial<MemberFilter> | null>(null)
  const { db } = useDesk()
  const t = data.totais
  if (!t.total_entidades) return <Notice>Sem entidades para esta pesquisa.</Notice>
  const group = { cae: data.cae_prefixo ?? '', region: data.sede_canonica ?? '' }
  const name =
    group.region ||
    ['CAE ' + (group.cae || code), data.designacao_divisao].filter(Boolean).join(' · ')
  if (detail)
    return (
      <GroupMembers
        query={group}
        title={name}
        countInSummary={t.total_entidades}
        initial={detail}
        back={() => explore(null)}
      />
    )
  const amounts: [string, number, Group][] = [
    ['BASE · fornecedores', t.base_adjudicatario_eur, 'historical'],
    ['BASE · compradores', t.base_adjudicante_eur, 'historical'],
    ['PRR · contratado', t.prr_contratado_eur, 'prr'],
    ['Portugal 2030 · aprovado', t.pt2030_fundo_aprovado_eur, 'pt2030'],
    ['Portugal 2020 · estimativa', t.pt2020_quota_estimada_eur, 'earlier'],
    ['UE · contratado', t.eu_fts_contratado_eur, 'eu'],
    ['Benefícios fiscais', t.bf_total_eur, 'tax'],
    ['IGF · recebido', t.igf_recebido_eur, 'grants'],
  ]
  return (
    <div className="page-scroll">
      <div className="row spread group-title">
        <h2>{name}</h2>
        <button className="control" onClick={() => explore({})}>
          Explorar entidades <ArrowRight size={14} />
        </button>
      </div>
      <p className="muted">
        {count(t.total_entidades)} entidades na base · {count(t.entidades_pme)} PME ·{' '}
        {count(t.entidades_startup)} startups · Cobertura parcial da sede e da CAE
      </p>
      <dl className="summary-list">
        {amounts.map(([k, n, group]) => (
          <div key={k}>
            <dt>{k}</dt>
            {coverage(db, group).available ? (
              <dd title={money(n)}>{compact(n)}</dd>
            ) : (
              <dd className="muted">Sem fonte</dd>
            )}
          </div>
        ))}
      </dl>
      {!!data.ine_portugal?.length && (
        <>
          <h3>Portugal · INE, CAE Rev. 3</h3>
          <table>
            <thead>
              <tr>
                <th>Ano</th>
                <th className="num">Empresas</th>
                <th className="num">Pessoas</th>
                <th className="num">Volume de negócios</th>
                <th className="num">VAB</th>
              </tr>
            </thead>
            <tbody>
              {data.ine_portugal.map((r) => (
                <tr key={r.ano}>
                  <td>{r.ano}</td>
                  <td className="num">{r.empresas == null ? '—' : count(r.empresas)}</td>
                  <td className="num">
                    {r.pessoal_ao_servico == null ? '—' : count(r.pessoal_ao_servico)}
                  </td>
                  <td className="num">{compact(r.volume_negocios_eur)}</td>
                  <td className="num">{compact(r.vab_eur)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      {data.financas_municipais && <Budgets data={data.financas_municipais} />}
      {data.benchmark_setor && <Reference data={data.benchmark_setor} />}
      <h3>Principais entidades no conjunto das fontes</h3>
      <table>
        <thead>
          <tr>
            <th>Nome</th>
            <th>NIF</th>
            <th className="num">BASE · fornecedor</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {data.top_entidades.map((e) => (
            <tr key={e.nif}>
              <td>
                <EntityLink nif={e.nif}>{e.nome_principal}</EntityLink>
              </td>
              <td>
                <Nif value={e.nif} />
              </td>
              <td className="num">{money(e.base_hist_adjudicatario_eur)}</td>
              <td>
                <Pick entity={e} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <h3>{data.top_caes ? 'Setores' : 'Sedes'} com mais entidades</h3>
      <p className="muted">
        Escolhe uma linha para consultar apenas as entidades comuns aos dois grupos.
      </p>
      <div className="source-menu">
        {(data.top_caes || data.top_sedes || []).map((r) => (
          <button
            key={r.chave}
            title={'Ver entidades em ' + r.chave}
            onClick={() => explore(data.top_caes ? { cae: r.chave } : { region: r.chave })}
          >
            {r.designacao || r.chave}
            <span>
              {count(r.contagem)} <ArrowRight size={13} />
            </span>
          </button>
        ))}
      </div>
    </div>
  )
}
type Kind = 'sector' | 'region'
export function Directory({ kind, initial = '' }: { kind: Kind; initial?: string }) {
  const [query, change] = useState(initial)
  const [key, pick] = useState(initial)
  const data = useQuery(key, () => window.nifrs.catalog(kind, key))
  const sector = kind === 'sector'
  function load(v: string) {
    change(v)
    pick(v)
  }
  function select(r: CatalogRow) {
    load((r.sede || r.cae_divisao)!)
  }
  const list = Array.isArray(data.value)
    ? data.value.filter((r) => matches([r.designacao, r.sede, r.cae_divisao].join(' '), query))
    : null
  return (
    <>
      <PageTitle title={sector ? 'Setores' : 'Concelhos'}>
        {key && (
          <button className="link" onClick={() => load('')}>
            <ArrowLeft size={14} />
            Todos
          </button>
        )}
        <form
          className="row"
          onSubmit={(e) => {
            e.preventDefault()
            load(query.trim())
          }}
        >
          <SearchBox
            hint={sector ? 'Setor ou código CAE' : 'Nome do concelho'}
            value={query}
            change={(v) => {
              change(v)
              if (key) pick('')
            }}
          />
          <button
            type="submit"
            className="control"
            disabled={!query.trim()}
            onClick={(e) => {
              if (sector && !/^\d{2,5}$/.test(query) && list?.length === 1) {
                e.preventDefault()
                select(list[0])
              }
            }}
          >
            Consultar
          </button>
        </form>
      </PageTitle>
      {!data.value ? (
        <Notice error={data.error} />
      ) : !Array.isArray(data.value) ? (
        <Cohort key={key} data={data.value} code={key} />
      ) : (
        <div className="page-scroll" key={query}>
          <p className="muted">
            {sector
              ? 'Divisões com CAE na base. Para consultar uma atividade específica, introduz um código de dois a cinco algarismos.'
              : count(data.value.length) +
                ' concelhos ou sedes nesta lista. Para procurar na base inteira, indica o nome completo.'}
          </p>
          {!list?.length ? (
            <Notice>
              {query ? 'Usa «Consultar» para procurar em toda a base.' : 'Sem dados nesta edição.'}
            </Notice>
          ) : (
            <table>
              <thead>
                <tr>
                  <th>{sector ? 'Divisão CAE' : 'Concelho'}</th>
                  <th className="num">Entidades</th>
                  <th className="num">PME</th>
                  <th className="num">BASE · fornecedores</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {list.map((r) => (
                  <tr
                    key={r.sede || r.cae_divisao}
                    className="action-row"
                    onClick={() => select(r)}
                  >
                    <td>
                      <button className="record-link">
                        {r.sede || r.cae_divisao + ' · ' + r.designacao}
                      </button>
                    </td>
                    <td className="num">{count(r.total_entidades)}</td>
                    <td className="num">{count(r.entidades_pme)}</td>
                    <td className="num">{money(r.base_adjudicatario_eur)}</td>
                    <td>
                      <ChevronRight size={16} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}
    </>
  )
}
