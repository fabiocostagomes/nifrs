import { useState } from 'react'
import { ArrowUpRight, Download, ChevronRight } from 'lucide-react'
import { coverage, estimatedShare, measured, support2020 } from './coverage'
import { StoreMembers } from './book-editor'
import { Follow, Pick } from './entities'
import { Reference, Budgets } from './analysis'
import { ProfileForecasts } from './crossings'
import { entityOperations } from './operations'
import { count, date, indicatorRows, money } from './model'
import {
  useDesk,
  useTask,
  useQuery,
  has,
  EntityLink,
  Limit,
  Notice,
  Toggle,
  OperationLink,
} from './shared'
import type { Profile as ProfileData } from './types'

export function Metric({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div>
      <span>{label}</span>
      <strong>{children}</strong>
    </div>
  )
}
function PreviousFunds({ p }: { p: ProfileData }) {
  const { open, db, visit } = useDesk()
  const a = p.pt2030,
    b = p.pt2020
  const estimate = support2020(b)
  return (
    <>
      <div className="row spread funding-links">
        <h3>Portugal 2030</h3>
        {a.total_operacoes > 0 && (
          <button
            className="link"
            onClick={() => visit('operations', entityOperations('pt2030', p.nif))}
          >
            Ver todas as operações PT2030
            <ChevronRight size={13} />
          </button>
        )}
      </div>
      {!has(db, 'pt2030_entidades') ? (
        <p>Fonte ausente da base.</p>
      ) : !a.total_operacoes ? (
        <p>Sem operações identificadas.</p>
      ) : (
        <>
          <div className="stats">
            <Metric label="Operações">{count(a.total_operacoes)}</Metric>
            <Metric label="Fundo individual aprovado">
              {money(a.entidade_fundo_aprovado_total)}
            </Metric>
            <Metric label="Pago à entidade">{money(a.entidade_fundo_pago_total)}</Metric>
          </div>
          {a.operacoes.length < a.total_operacoes && (
            <p>Primeiras {a.operacoes.length} operações.</p>
          )}
          <table>
            <thead>
              <tr>
                <th>Operação</th>
                <th>Aviso</th>
                <th className="num">Fundo individual</th>
              </tr>
            </thead>
            <tbody>
              {a.operacoes.map((op, i) => (
                <tr key={i}>
                  <td>
                    {op.nome}
                    <OperationLink code={op.codigo_operacao} nif={p.nif} />
                    <small>{op.estado}</small>
                  </td>
                  <td>
                    {op.aviso_codigo ? (
                      <button
                        className="link"
                        onClick={() => open({ type: 'call', id: op.aviso_codigo! })}
                      >
                        {op.aviso_codigo}
                        <ArrowUpRight size={13} />
                      </button>
                    ) : (
                      '—'
                    )}
                  </td>
                  <td className="num">{money(op.entidade_fundo_aprovado)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      <div className="row spread funding-links">
        <h3>Portugal 2020 e MAR 2020</h3>
        {b.total_operacoes > 0 && (
          <button
            className="link"
            onClick={() => visit('operations', entityOperations('earlier', p.nif))}
          >
            Ver todas as operações de 2020
            <ChevronRight size={13} />
          </button>
        )}
      </div>
      {!coverage(db, 'earlier').available ? (
        <p>Fonte ausente da base.</p>
      ) : !b.total_operacoes ? (
        <p>Sem operações identificadas.</p>
      ) : (
        <>
          <div className="stats">
            <Metric label="Operações">{count(b.total_operacoes)}</Metric>
            <Metric label="Apoio proporcional estimado">{money(estimate.approved)}</Metric>
            <Metric label="Executado estimado">{money(estimate.executed)}</Metric>
          </div>
          {estimate.coverage && <p>{estimate.coverage}</p>}
          {b.operacoes.length < b.total_operacoes && (
            <p>Primeiras {b.operacoes.length} operações.</p>
          )}
          <table aria-label="Participações no Portugal 2020 e MAR 2020">
            <thead>
              <tr>
                <th>Operação</th>
                <th className="num">Apoio à operação</th>
                <th className="num">Quota</th>
                <th className="num">Parte estimada</th>
              </tr>
            </thead>
            <tbody>
              {b.operacoes.map((op, i) => (
                <tr key={i}>
                  <td>
                    {op.designacao}
                    <OperationLink code={op.codigo_operacao} nif={p.nif} />
                    <small>{op.estado}</small>
                  </td>
                  <td className="num">{money(op.operacao_apoio_aprovado)}</td>
                  <td className="num">
                    {op.percentagem == null
                      ? '—'
                      : op.percentagem.toLocaleString('pt-PT', { maximumFractionDigits: 4 }) + ' %'}
                  </td>
                  <td className="num">
                    {money(estimatedShare(op.operacao_apoio_aprovado, op.percentagem))}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </>
  )
}

type Props = { p: ProfileData }
type Line = React.ReactNode[]
function Sheet({
  heading,
  head,
  rows,
  total,
  amount,
  missing = 0,
}: {
  missing?: number
  heading?: string
  head: string[]
  rows: Line[]
  total?: number
  amount?: number
}) {
  if (!rows.length && !total) return null
  return (
    <>
      {heading && (
        <h3>
          {heading}
          {total != null ? ' · ' + count(total) : ''}
          {amount != null ? ' · ' + (total && missing >= total ? 'Sem valor' : money(amount)) : ''}
          {total != null && missing > 0 && (
            <span className="muted">
              {' '}
              · {count(total - missing)} de {count(total)} com valor
            </span>
          )}
        </h3>
      )}
      {total != null && <Limit total={total} shown={rows.length} />}
      {!!rows.length && (
        <table>
          <thead>
            <tr>
              {head.map((h, i) => (
                <th key={i} className={h.startsWith('#') ? 'num' : ''}>
                  {h.replace(/^#/, '')}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((r, i) => (
              <tr key={i}>
                {r.map((v, j) => (
                  <td key={j} className={head[j].startsWith('#') ? 'num' : ''}>
                    {v ?? '—'}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </>
  )
}

function Summary({ p }: Props) {
  const { visit, db } = useDesk()
  const task = useTask()
  const base = p.portal_base,
    c = p.contexto,
    g = p.gleif
  const other = p.nomes_alternativos.filter((n) => n !== p.nome_principal)
  const values = [
    [
      'BASE · fornecedor',
      base.como_adjudicatario.total_no_periodo,
      base.como_adjudicatario.valor_total_contratos_no_periodo,
    ],
    [
      'BASE · comprador',
      base.como_adjudicante.total_no_periodo,
      base.como_adjudicante.valor_total_contratos_no_periodo,
    ],
    ...p.prr.totais_por_papel.map((r) => ['PRR · ' + r.papel, r.num_projetos, r.valor_contratado]),
    ['Portugal 2030 · aprovado', p.pt2030.total_operacoes, p.pt2030.entidade_fundo_aprovado_total],
    [
      'PT / MAR 2020 · estimativa' + (support2020(p.pt2020).partial ? ' parcial' : ''),
      p.pt2020.total_operacoes,
      support2020(p.pt2020).approved,
    ],
    [
      'Fundos UE · contratado ou estimado' +
        (p.eu_fts.sem_contratado_ou_estimado ? ' (parcial)' : ''),
      p.eu_fts.total_registos,
      p.eu_fts.sem_contratado_ou_estimado === p.eu_fts.total_registos
        ? null
        : p.eu_fts.montante_contratado_total,
    ],
    ['IGF · recebido', p.subvencoes.total_recebidas, p.subvencoes.valor_total_recebido],
    ['IGF · concedido', p.subvencoes.total_concedidas, p.subvencoes.valor_total_concedido],
    ['Benefícios fiscais', p.beneficios_fiscais.total_registos, p.beneficios_fiscais.valor_total],
  ].filter((r) => !!r[1])
  return (
    <>
      <div className="profile-summary">
        <div>
          <h3>Identificação</h3>
          <dl className="facts">
            <div>
              <dt>Sede</dt>
              <dd>
                {p.sede || '—'}
                {c?.sede_fonte && ' · ' + c.sede_fonte}
              </dd>
            </div>
            <div>
              <dt>CAE local</dt>
              <dd>
                {p.cae ? (
                  <button className="link" onClick={() => visit('sector', p.cae!)}>
                    {p.cae} <ArrowUpRight size={13} />
                  </button>
                ) : (
                  '—'
                )}
              </dd>
            </div>
            {c?.caes_operacoes_pt2030?.length ? (
              <div>
                <dt>CAE das operações PT2030</dt>
                <dd>{c.caes_operacoes_pt2030.join(', ')}</dd>
              </div>
            ) : null}
            <div>
              <dt>PME {c?.pme_ano}</dt>
              <dd>{p.pme == null ? 'Sem indicação' : p.pme ? 'Sim' : 'Não'}</dd>
            </div>
            {p.startup && (
              <div>
                <dt>Startup Portugal</dt>
                <dd>{p.startup.estatuto}</dd>
              </div>
            )}
            {p.consignacao_irs && (
              <div>
                <dt>Consignação IRS</dt>
                <dd>{p.consignacao_irs.anos_autorizados.join(', ')}</dd>
              </div>
            )}
            {c?.freguesia && (
              <div>
                <dt>Município · DGAL</dt>
                <dd>
                  <EntityLink nif={c.freguesia.municipio_nif}>{c.freguesia.municipio}</EntityLink>
                </dd>
              </div>
            )}
            {!!c?.total_freguesias && (
              <div>
                <dt>Freguesias · DGAL</dt>
                <dd>{c.total_freguesias}</dd>
              </div>
            )}
            {g && (
              <>
                <div>
                  <dt>LEI · GLEIF</dt>
                  <dd>
                    {g.lei}
                    <br />
                    {g.registration_status}
                  </dd>
                </div>
                {g.forma_juridica && (
                  <div>
                    <dt>Forma jurídica</dt>
                    <dd>{g.forma_juridica}</dd>
                  </div>
                )}
                {g.creation_date && (
                  <div>
                    <dt>Constituição</dt>
                    <dd>{date(g.creation_date)}</dd>
                  </div>
                )}
                {g.legal_address && (
                  <div>
                    <dt>Morada</dt>
                    <dd>
                      {g.legal_address} · {g.legal_city}
                    </dd>
                  </div>
                )}
              </>
            )}
          </dl>
          {!!other.length && (
            <details>
              <summary>
                <ChevronRight size={14} />
                Outros nomes ({other.length})
              </summary>
              {other.map((n, i) => (
                <p key={i}>{n}</p>
              ))}
            </details>
          )}
        </div>
        <div>
          <h3>Atividade registada</h3>
          {values.length ? (
            <Sheet
              head={['Fonte', '#Registos', '#Montante']}
              rows={values.map(([k, n, v]) => [k, count(n as number), money(v as number | null)])}
            />
          ) : (
            <p className="muted">Sem montantes identificados nesta edição.</p>
          )}
          <p className="caption-note">
            Valores das fontes disponíveis nesta base. Os contratos referem-se ao período detalhado.
            A mesma operação pode aparecer em várias fontes.
          </p>
        </div>
      </div>
      {!has(db, 'pt2030_entidades') && (
        <p className="caution">Esta edição não inclui a lista de entidades do Portugal 2030.</p>
      )}
      {p.financas_municipais && <Budgets data={p.financas_municipais} />}
      <h3>Verificações externas</h3>
      <p className="muted">
        Ao escolher um serviço, envias o NIF a esse organismo. O resultado não fica guardado.
      </p>
      <div className="row">
        <button
          className="control"
          disabled={task.pending}
          onClick={() => task.start(() => window.nifrs.verify(p.nif, 'ine'))}
        >
          Consultar CAE no INE <ArrowUpRight size={14} />
        </button>
        <button
          className="control"
          disabled={task.pending}
          onClick={() => task.start(() => window.nifrs.verify(p.nif, 'vies'))}
        >
          Validar IVA no VIES <ArrowUpRight size={14} />
        </button>
        {task.pending && 'A consultar…'}
      </div>
      {task.feedback}
    </>
  )
}
function Funding({ p }: Props) {
  const { open, db, visit } = useDesk()
  const { prr, eu_fts: eu } = p
  return (
    <>
      <h3>PRR</h3>
      {!has(db, 'prr_entidades') ? (
        <p className="muted">Fonte ausente da base.</p>
      ) : !prr.totais_por_papel.length ? (
        <p className="muted">Sem projetos identificados.</p>
      ) : (
        <p className="muted">
          Cada projeto conta uma vez por papel. Os montantes somam as parcelas atribuídas a esta
          entidade.
        </p>
      )}
      <Sheet
        head={['Papel', '#Projetos', '#Contratado', '#Pago']}
        rows={prr.totais_por_papel.map((r) => [
          r.papel,
          <button
            className="link"
            aria-label={'Ver projetos como ' + r.papel}
            onClick={() => visit('operations', entityOperations('prr', p.nif, r.papel))}
          >
            {count(r.num_projetos)}
            <ChevronRight size={13} />
          </button>,
          money(r.valor_contratado),
          money(r.valor_pago),
        ])}
      />
      <Sheet
        head={['Projeto', 'Aviso', '#Contratado', '#Pago']}
        rows={prr.projetos.map((t) => [
          <>
            {t.ds_projeto}
            <OperationLink code={t.cd_projeto} nif={p.nif} />
            <small>{t.papel_entidade}</small>
          </>,
          t.aviso_codigo ? (
            <button className="link" onClick={() => open({ type: 'call', id: t.aviso_codigo! })}>
              {t.aviso_codigo}
            </button>
          ) : (
            '—'
          ),
          money(t.entidade_valor_contratado),
          money(t.entidade_valor_pago),
        ])}
      />
      <Sheet
        heading="Contratualização"
        head={['Contrato', '#Contratualizado', '#Pago']}
        rows={prr.contratualizacao.map((t) => [
          t.ds_contrato || t.cd_contrato,
          money(t.montante_contratualizado),
          money(t.valor_pago),
        ])}
      />
      <PreviousFunds p={p} />
      <h3>Fundos europeus de gestão direta · EU FTS</h3>
      {!coverage(db, 'eu').available ? (
        <p className="muted">Fonte ausente da base.</p>
      ) : !eu.total_registos ? (
        <p className="muted">Sem registos nesta edição.</p>
      ) : (
        <>
          <p className="muted">
            Consumido ·{' '}
            {eu.sem_consumido === eu.total_registos
              ? 'Sem valor'
              : money(eu.montante_consumido_total)}
            {!!eu.sem_consumido &&
              ' · ' +
                count(eu.total_registos - eu.sem_consumido) +
                ' de ' +
                count(eu.total_registos) +
                ' com valor'}
          </p>
          <Sheet
            heading="Contratado ou estimado"
            missing={eu.sem_contratado_ou_estimado}
            amount={eu.montante_contratado_total}
            total={eu.total_registos}
            head={['Programa e projeto', 'Ano', '#Contratado', '#Consumido']}
            rows={eu.registos.map((t) => [
              <>
                {t.programa}
                <small>{t.assunto}</small>
              </>,
              t.ano,
              t.montante_contratado == null && t.montante_estimado != null
                ? money(t.montante_estimado) + ' (est.)'
                : money(t.montante_contratado),
              money(t.montante_consumido),
            ])}
          />
        </>
      )}
    </>
  )
}
function ContractLink({ id }: { id: string }) {
  const { visit } = useDesk()
  return (
    <button className="link contract-number" onClick={() => visit('contracts', 'contract:' + id)}>
      {id} <ArrowUpRight size={13} />
    </button>
  )
}

function ContractAnalysis({ p }: Props) {
  const { db } = useDesk()
  const history = p.portal_base.resumo_historico
  const a = p.analise
  const indicators = a.indicadores_contratacao
  const roles = [
    [
      'Fornecedor',
      a.base_como_adjudicatario,
      indicators?.concursos_concorrente_unico_adjudicatario,
    ],
    ['Comprador', a.base_como_adjudicante, indicators?.concursos_concorrente_unico_adjudicante],
  ] as const
  const average = (n?: number) => (n == null ? '—' : count(n))
  return (
    <>
      {history && (
        <Sheet
          heading="Histórico do Portal BASE"
          head={['Papel', '#Contratos', '#Valor contratual']}
          rows={[
            [
              'Fornecedor',
              count(history.tot_adjudicatario),
              money(history.tot_valor_adjudicatario),
            ],
            ['Comprador', count(history.tot_adjudicante), money(history.tot_valor_adjudicante)],
          ]}
        />
      )}
      {!coverage(db, 'contracts').available && (
        <Notice>Faltam os contratos anuais do Portal BASE para calcular os indicadores.</Notice>
      )}
      <p className="caption-note">
        O resumo histórico pode abranger mais anos do que os contratos detalhados. Os indicadores
        abaixo usam o período detalhado da base.
      </p>
      <Sheet
        heading="Procedimentos"
        head={[
          'Papel',
          '#Concorrentes¹',
          '#Convidados¹',
          '#Preço vs. base¹',
          '#Modificados',
          '#Ecológicos',
          '#Regime especial',
        ]}
        rows={roles.flatMap(([role, s]) =>
          s
            ? [
                [
                  role,
                  average(s.media_concorrentes),
                  average(s.media_convidados),
                  percent(s.variacao_media_vs_base_pct),
                  count(s.contratos_modificados_count),
                  count(s.contratos_ecologicos_count),
                  count(s.contratos_regime_especial_count),
                ],
              ]
            : [],
        )}
      />
      {roles.some(([, s]) => s) && (
        <p className="caption-note">¹ Média nos contratos com informação disponível.</p>
      )}
      <Sheet
        heading="Concursos com um só concorrente"
        head={[
          'Papel',
          '#Com dados',
          '#Com um concorrente',
          '#Proporção',
          '#Valor com um concorrente',
        ]}
        rows={roles.flatMap(([role, , s]) =>
          s
            ? [
                [
                  role,
                  count(s.total_concursos_com_dados),
                  count(s.concursos_1_concorrente),
                  percent(s.pct_1_concorrente),
                  money(s.valor_1_concorrente),
                ],
              ]
            : [],
        )}
      />
      <Sheet
        heading="Concentração por contraparte"
        head={['Papel', 'Entidade', '#Contratos', '#Valor', '#Quota']}
        rows={(indicators?.concentracoes_elevadas ?? []).map((r) => [
          roleName(r.papel_entidade),
          <EntityLink nif={r.contraparte_nif}>{r.contraparte_nome}</EntityLink>,
          count(r.num_contratos_parceiro) + ' de ' + count(r.total_contratos_papel),
          money(r.valor_parceiro),
          percent(r.quota_valor_pct),
        ])}
      />
      <Sheet
        heading="Alterações relevantes de preço ou prazo"
        head={['Contrato', '#Inicial', '#Alterado', '#Variação', '#Dias adicionais']}
        rows={(indicators?.derrapagens_relevantes ?? []).map((r) => [
          <>
            <ContractLink id={r.id_contrato} />
            <small>
              {roleName(r.papel_entidade)} · {r.objeto}
            </small>
          </>,
          money(r.preco_inicial),
          money(r.preco_alterado),
          percent(r.delta_preco_pct),
          r.delta_prazo_dias,
        ])}
      />
      {!!indicators?.ajustes_diretos_acima_limiar?.length && (
        <>
          <h3>Ajustes diretos agrupados por ano e contraparte</h3>
          <p className="caption-note">
            Seleção do motor de análise por montante acumulado e categoria. Para interpretar cada
            grupo é preciso consultar os procedimentos individuais.
          </p>
          <Sheet
            head={['Ano', 'Papel', 'Contraparte e categoria', '#Contratos', '#Média', '#Total']}
            rows={indicators.ajustes_diretos_acima_limiar.map((r) => [
              r.ano,
              roleName(r.papel_entidade),
              <>
                <EntityLink nif={r.contraparte_nif}>{r.contraparte_nome}</EntityLink>
                <small>
                  {r.categoria === 'bens_servicos'
                    ? 'Bens e serviços'
                    : r.categoria.replaceAll('_', ' ')}
                </small>
              </>,
              r.num_contratos,
              money(r.valor_medio),
              money(r.valor_total),
            ])}
          />
        </>
      )}
      {!history && !indicators && !roles.some(([, s]) => s) && (
        <Notice>Sem informação de contratação para esta entidade.</Notice>
      )}
    </>
  )
}

function Tenders({ p }: Props) {
  const { db, visit } = useDesk()
  const b = p.portal_base
  const [role, pick] = useState<'supplier' | 'buyer' | 'notices' | 'changes' | 'analysis'>(
    b.como_adjudicatario.total_no_periodo
      ? 'supplier'
      : b.como_adjudicante.total_no_periodo
        ? 'buyer'
        : b.anuncios.total_anuncios
          ? 'notices'
          : b.modificacoes.total_modificacoes
            ? 'changes'
            : 'analysis',
  )
  const d = role === 'supplier' ? b.como_adjudicatario : b.como_adjudicante
  const s =
    role === 'supplier' ? p.analise.base_como_adjudicatario : p.analise.base_como_adjudicante
  return (
    <>
      <div className="row spread role-tools">
        <Toggle
          label="Participação"
          options={{
            supplier: 'Fornecedor',
            buyer: 'Comprador',
            notices: 'Anúncios',
            changes: 'Modificações',
            analysis: 'Análise',
          }}
          value={role}
          change={pick}
        />
        {((role === 'buyer' || role === 'supplier') && d.total_no_periodo > 0) ||
        (role === 'notices' && b.anuncios.total_anuncios > 0) ? (
          <button
            className="link"
            onClick={() =>
              visit(
                'contracts',
                role === 'notices'
                  ? 'notices-by:' + p.nif
                  : role === 'supplier'
                    ? 'parties::' + p.nif
                    : 'parties:' + p.nif,
              )
            }
          >
            {role === 'notices' ? 'Ver todos os anúncios' : 'Ver todos os contratos'}{' '}
            <ArrowUpRight size={14} />
          </button>
        ) : null}
      </div>
      {role === 'analysis' ? (
        <ContractAnalysis p={p} />
      ) : !coverage(db, role === 'notices' ? 'calls' : role === 'changes' ? 'changes' : 'contracts')
          .available ? (
        <Notice>Faltam dados do Portal BASE para esta consulta.</Notice>
      ) : role === 'notices' ? (
        b.anuncios.total_anuncios ? (
          <Sheet
            heading="Anúncios · preço base"
            amount={b.anuncios.preco_base_total}
            missing={b.anuncios.sem_preco_base}
            total={b.anuncios.total_anuncios}
            head={['Anúncio', 'Prazo', '#Preço base']}
            rows={b.anuncios.registos.map((a) => [
              <>
                {a.descricao}
                <small>{a.n_anuncio}</small>
              </>,
              date(a.data_limite_propostas),
              money(a.preco_base),
            ])}
          />
        ) : (
          <Notice>Sem anúncios nesta edição.</Notice>
        )
      ) : role === 'changes' ? (
        b.modificacoes.total_modificacoes ? (
          <Sheet
            heading="Modificações · variação de preço"
            total={b.modificacoes.total_modificacoes}
            amount={b.modificacoes.delta_preco_total}
            head={['Contrato', 'Data', '#Variação']}
            rows={b.modificacoes.registos.map((a) => [
              <>
                {a.objeto}
                <ContractLink id={a.id_contrato} />
              </>,
              date(a.data_modificacao),
              money(a.delta_preco),
            ])}
          />
        ) : (
          <Notice>Sem modificações nesta edição.</Notice>
        )
      ) : !d.total_no_periodo ? (
        <Notice>Sem contratos neste papel e período.</Notice>
      ) : (
        <>
          {s && (
            <div className="stats">
              {(
                [
                  ['Ajustes diretos', s.ajustes_diretos_pct],
                  ['Concursos', s.concursos_pct],
                  ['Consultas prévias', s.consultas_previas_pct],
                  ['Valor nos três maiores', s.concentracao_top3_pct],
                ] as const
              ).map(([label, v]) => (
                <Metric key={label} label={label}>
                  {percent(v)}
                </Metric>
              ))}
            </div>
          )}
          <Sheet
            heading="Contratos no período"
            total={d.total_no_periodo}
            amount={d.valor_total_contratos_no_periodo}
            head={['Objeto', 'Celebração', '#Preço contratual']}
            rows={d.contratos.map((r) => [
              <>
                {r.objeto || r.id_contrato}
                <ContractLink id={r.id_contrato} />
                <small>{r.tipo_procedimento}</small>
                <small>{r.cpv}</small>
              </>,
              date(r.data_celebracao),
              money(r.preco_contratual),
            ])}
          />
        </>
      )}
    </>
  )
}
function Fiscal({ p }: Props) {
  const { db } = useDesk()
  const amount = (euros: number, records: number, group: 'tax' | 'grants') => {
    const value = measured(euros, records, coverage(db, group).available)
    return typeof value === 'number' ? money(value) : <span className="muted small">{value}</span>
  }
  const s = p.subvencoes,
    f = p.beneficios_fiscais
  return (
    <>
      <div className="stats">
        <Metric label="Benefícios fiscais">{amount(f.valor_total, f.total_registos, 'tax')}</Metric>
        <Metric label="IGF · recebido">
          {amount(s.valor_total_recebido, s.total_recebidas, 'grants')}
        </Metric>
        <Metric label="IGF · concedido">
          {amount(s.valor_total_concedido, s.total_concedidas, 'grants')}
        </Metric>
      </div>
      <Sheet
        heading="Benefícios fiscais · AT"
        total={f.total_registos}
        head={['Ano', 'Imposto', 'Benefício', '#Valor']}
        rows={f.registos.map((r) => [r.ano, r.imposto, r.beneficio, money(r.valor)])}
      />
      <Sheet
        heading="Subvenções e doações recebidas · IGF"
        total={s.total_recebidas}
        head={['Ano', 'Entidade concedente', 'Finalidade', '#Valor']}
        rows={s.recebidas.map((r) => [
          r.ano,
          <EntityLink nif={r.contraparte_nif}>{r.contraparte_nome}</EntityLink>,
          r.finalidade,
          money(r.valor),
        ])}
      />
    </>
  )
}
const percent = (v?: number | null) => (v == null ? '—' : count(v) + ' %')
function Relations({ p }: Props) {
  const { visit } = useDesk()
  const a = p.analise,
    g = a.grupo_economico
  const lists = [
    ['Compradores', a.top_compradores_base, (nif: string) => 'parties:' + nif + ':' + p.nif],
    ['Fornecedores', a.top_fornecedores_base, (nif: string) => 'parties:' + p.nif + ':' + nif],
    ['Parceiros de consórcio', a.top_parceiros_consorcio],
    ['Concedentes · IGF', a.top_concedentes_igf],
  ] as const
  const group = g
    ? [...g.empresa_mae_direta, ...g.empresa_mae_ultima, ...g.subsidiarias, ...g.outras_relacoes]
    : []
  return (
    <>
      <Sheet
        heading="Grupo económico · GLEIF"
        head={['Entidade', 'País', 'Relação']}
        rows={group.map((r) => [
          <EntityLink nif={r.nif}>{r.nome}</EntityLink>,
          r.pais,
          r.rel_label_pt,
        ])}
      />
      {lists.map(([label, rows, pair]) => (
        <Sheet
          key={label}
          heading={label}
          head={['Entidade', '#Registos', '#Valor associado', '#Quota']}
          rows={rows.map((r) => [
            <EntityLink nif={r.nif}>{r.nome}</EntityLink>,
            pair && r.nif ? (
              <button
                className="link"
                aria-label={'Ver contratos com ' + r.nome}
                title="Ver os contratos entre as duas entidades"
                onClick={() => visit('contracts', pair(r.nif))}
              >
                {count(r.contagem)}
                <ArrowUpRight size={13} />
              </button>
            ) : (
              r.contagem
            ),
            money(r.valor_total),
            percent(r.quota_valor_pct),
          ])}
        />
      ))}
      {a.convites_base && (
        <Sheet
          heading="Convites do BASE"
          head={['Comprador', '#Procedimentos']}
          rows={a.convites_base.compradores.map((e) => [
            <EntityLink nif={e.nif}>{e.nome}</EntityLink>,
            e.procedimentos,
          ])}
        />
      )}
      {!group.length && !a.convites_base && !lists.some(([, rows]) => rows.length) && (
        <Notice>Sem relações identificadas nesta edição.</Notice>
      )}
    </>
  )
}
const roleName = (s: string) => (s === 'adjudicante' ? 'Comprador' : 'Fornecedor')
const labels: Record<string, string> = {
  ano: 'Ano',
  area: 'Área',
  atos: 'Atos',
  requisicoes: 'Requisições',
  papel: 'Papel',
  projeto: 'Projeto',
  anuncio: 'Anúncio',
  contrato: 'Contrato',
  data: 'Data',
  prazo_medio_dias: 'Prazo médio de pagamento (dias)',
  registo: 'Registo de produtor',
  pais_comprador: 'País comprador',
}
function Indicators({ p }: Props) {
  const { value: v, error } = useQuery(p.nif, () => window.nifrs.indicators(p.nif))
  if (!v) return <Notice error={error} />
  return (
    <>
      <Sheet
        heading="Contratação anual · BASE"
        head={['Ano', 'Papel', '#Contratos', '#Valor']}
        rows={v.anos.map((a) => [
          a.ano,
          roleName(a.papel),
          count(a.contratos),
          money(a.valor_total),
        ])}
      />
      <Sheet
        heading="Do anúncio à assinatura"
        head={['Procedimento', '#Anúncios', '#Mediana em dias']}
        rows={v.prazos_assinatura.map((r) => [r.procedimento, r.anuncios, r.mediana_dias])}
      />
      {v.fontes.map((f, i) => {
        const values = indicatorRows(f.valores)
        const keys = [...new Set(values.flatMap((v) => Object.keys(v)))]
        return (
          <div key={i}>
            <Sheet
              heading={f.fonte.toUpperCase() + ' · ' + f.edicao}
              head={keys.map((k) => labels[k] || k.replaceAll('_', ' '))}
              rows={values.map((r) =>
                keys.map((k) => (typeof r[k] === 'number' ? count(r[k]) : r[k])),
              )}
            />
            <p className="caption-note">{f.atribuicao}</p>
          </div>
        )
      })}
      {p.analise.benchmark_setor && <Reference data={p.analise.benchmark_setor} />}
      {!v.anos.length &&
        !v.fontes.length &&
        !v.prazos_assinatura.length &&
        !p.analise.benchmark_setor && <Notice>Sem indicadores disponíveis.</Notice>}
    </>
  )
}
function Market({ p }: Props) {
  const [cpv, set] = useState('')
  const { value: v, error } = useQuery(p.nif + cpv, () => window.nifrs.market(p.nif, cpv), 250)
  return (
    <>
      <div className="row spread">
        <h3>Concentração e comparação</h3>
        <input
          className="control"
          maxLength={8}
          placeholder="CPV · automático"
          aria-label="CPV de mercado"
          value={cpv}
          onChange={(e) => set(e.target.value.replace(/\D/g, ''))}
        />
      </div>
      {!v ? (
        <Notice error={error} />
      ) : (
        <>
          {v.concentracao.map((g) => (
            <Sheet
              key={g.papel}
              heading={roleName(g.papel)}
              head={['Ano', 'Principal contraparte', '#Contratos', '#Valor', '#Top 1', '#Top 3']}
              rows={[g.periodo, ...g.anos].map((r) => [
                r.ano ? r.ano + (r.parcial ? ' · parcial' : '') : 'Período',
                r.principal ? (
                  <EntityLink nif={r.principal.nif}>{r.principal.nome}</EntityLink>
                ) : (
                  '—'
                ),
                count(r.contratos),
                money(r.valor_total),
                percent(r.top1_pct),
                percent(r.top3_pct),
              ])}
            />
          ))}
          {v.comparacao.map((c, i) => (
            <div key={i}>
              <h3>
                {roleName(c.papel)} · {c.cpv} · {c.descricao}
              </h3>
              <p className="muted">
                Posição {c.posicao} em {c.entidades} entidades · Quota {percent(c.quota_valor_pct)}
              </p>
              <Sheet
                head={['Entidades semelhantes', '#Contratos', '#Valor médio', '#Total']}
                rows={c.semelhantes.map((e) => [
                  <EntityLink nif={e.nif}>{e.nome}</EntityLink>,
                  e.contratos,
                  money(e.valor_medio),
                  money(e.valor_total),
                ])}
              />
            </div>
          ))}
          {!v.comparacao.length && (
            <p className="muted">Sem comparação por CPV para esta seleção.</p>
          )}
        </>
      )}
      <Sheet
        heading="Categorias de fornecimento"
        head={['CPV', 'Categoria', '#Contratos']}
        rows={(p.analise.categorias_cpv || []).map((r) => [
          <button className="link" onClick={() => set(r.codigo.slice(0, 8))}>
            {r.codigo}
          </button>,
          r.descricao,
          r.contratos,
        ])}
      />
    </>
  )
}
const views = {
  summary: 'Resumo',
  funds: 'Fundos',
  forecasts: 'Avisos',
  contracts: 'Contratos',
  fiscal: 'AT e IGF',
  relations: 'Relações',
  market: 'Mercado',
  indicators: 'Indicadores',
}
export function Profile({ id }: { id: string }) {
  const { value: p, error } = useQuery(id, () => window.nifrs.profile(id))
  const [view, pick] = useState<keyof typeof views>('summary')
  const task = useTask()
  if (!p) return <Notice error={error} />
  return (
    <>
      <div className="row spread">
        <p className="eyebrow">NIF {p.nif}</p>
        <div className="row">
          <Pick entity={p} full />
          <StoreMembers key={p.nif} parties={[{ nif: p.nif, name: p.nome_principal }]} />
          <Follow nif={p.nif} />
          <label className="control export">
            <Download size={15} />
            Dossiê
            <select
              aria-label="Exportar dossiê"
              disabled={task.pending}
              value=""
              onChange={(e) => {
                const format = e.target.value
                if (format === 'html' || format === 'md')
                  task.start(async () =>
                    (await window.nifrs.report(id, format)) ? 'Dossiê guardado.' : '',
                  )
              }}
            >
              <option disabled value="">
                Guardar como…
              </option>
              <option value="html">HTML para impressão</option>
              <option value="md">Markdown</option>
            </select>
          </label>
        </div>
      </div>
      {task.feedback}
      <h2>{p.nome_principal}</h2>
      <p className="muted">
        {[p.sede, p.cae && 'CAE ' + p.cae, p.pais].filter(Boolean).join(' · ')}
      </p>
      <div className="tabs">
        <Toggle label="Secção da ficha" options={views} value={view} change={pick} />
      </div>
      {view === 'summary' ? (
        <Summary p={p} />
      ) : view === 'funds' ? (
        <Funding p={p} />
      ) : view === 'forecasts' ? (
        <ProfileForecasts entity={p} />
      ) : view === 'contracts' ? (
        <Tenders p={p} />
      ) : view === 'fiscal' ? (
        <Fiscal p={p} />
      ) : view === 'relations' ? (
        <Relations p={p} />
      ) : view === 'market' ? (
        <Market p={p} />
      ) : (
        <Indicators p={p} />
      )}
      {view !== 'forecasts' && (
        <p className="caption-note">
          Até 200 registos detalhados por fonte. Os totais referem-se à edição completa da base.
        </p>
      )}
    </>
  )
}
