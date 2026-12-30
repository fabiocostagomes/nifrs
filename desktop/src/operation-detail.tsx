import { review } from './completion'
import { useState } from 'react'
import { ArrowUpRight, Download, ChevronRight } from 'lucide-react'
import { count, date, money } from './model'
import { EntityLink, Notice, SearchBox, useDesk, useQuery, useTask } from './shared'
import { fundingColumns, fundingNames, selectedPeople } from './participations'
import type { Operation } from './types'

const pct = (value: number | null) => (value === null ? '—' : count(value) + ' %')

function Breakdown({ value: v, origin }: { value: Operation; origin?: string }) {
  const [query, filter] = useState('')
  const task = useTask()
  const people = selectedPeople(v, query).sort(
    (a, b) => Number(b.nif === origin) - Number(a.nif === origin),
  )
  const prr = v.fonte === 'prr'
  const columns = fundingColumns(v)
  const amountsMissing =
    !prr &&
    (v.aprovado ?? 0) > 0 &&
    v.participacoes.length > 0 &&
    v.participacoes.every((p) => !p.aprovado)
  return (
    <>
      <div className="row spread participant-actions">
        <h3>
          Participantes · {count(v.total_entidades)} {v.total_entidades === 1 ? 'NIF' : 'NIFs'}
        </h3>
        {v.total_entidades > 0 && (
          <div className="row">
            {v.participacoes.length > 1 && (
              <SearchBox small hint="NIF, nome ou papel" value={query} change={filter} />
            )}
            <button
              className="control"
              disabled={!people.length || task.pending}
              onClick={() =>
                task.start(async () => {
                  const ok = await window.nifrs.saveParticipations(v.codigo, query, people.length)
                  return ok ? 'Participações guardadas em CSV.' : ''
                })
              }
            >
              <Download size={14} />
              Exportar CSV
            </button>
          </div>
        )}
      </div>
      {task.feedback}
      {prr && (
        <p className="caption-note">
          Os montantes de vários papéis podem corresponder à mesma verba. As parcelas do mesmo NIF
          em cada papel já estão agrupadas.
        </p>
      )}
      {v.fonte === 'mar2020' ? (
        <p className="caption-note">
          No MAR 2020, a fonte identifica o beneficiário principal na operação. A estimativa atribui
          100 % do apoio a esse beneficiário quando está identificado.
        </p>
      ) : (
        v.quotas_estimadas && (
          <p className="caption-note">
            As quotas são estimativas proporcionais ao apoio do projeto. Sem uma percentagem
            publicada não é apresentada estimativa.
          </p>
        )
      )}
      {amountsMissing && (
        <p className="caution">
          Existe apoio aprovado para a operação. A fonte não apresenta um montante positivo para os
          participantes identificados.
        </p>
      )}
      {!!people.length ? (
        <table className="participants" aria-label="Valores individuais por participante">
          <thead>
            <tr>
              <th>Entidade e papel</th>
              <th className="num">{prr ? 'Parcelas' : 'Quota'}</th>
              {columns.map(([key, title]) => (
                <th key={key} className="num">
                  {title}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {people.map((p, i) => (
              <tr key={i} data-origin={p.nif === origin}>
                <td>
                  <EntityLink nif={p.nif}>{p.nome}</EntityLink>
                  <small>{[p.nif, p.papel].filter(Boolean).join(' · ')}</small>
                </td>
                <td className="num">{prr ? count(p.parcelas) : pct(p.percentagem)}</td>
                {columns.map(([key]) => (
                  <td className="num" key={key}>
                    {money(p[key])}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <p className="muted">
          {query
            ? 'Sem participantes para este filtro.'
            : 'Sem participantes coletivos identificados nesta edição.'}
        </p>
      )}
      {v.total_entidades > 0 && (
        <p className="caption-note">
          {query && count(people.length) + ' de ' + count(v.participacoes.length) + ' registos. '}O
          CSV contém os NIFs, nomes e valores individuais da seleção.
          {v.edicao_entidades && ' Participações de ' + date(v.edicao_entidades) + '.'}
        </p>
      )}
    </>
  )
}

export function OperationDetail({ code, origin }: { code: string; origin?: string }) {
  const { open } = useDesk()
  const { value: v, error } = useQuery(code, () => window.nifrs.operation(code))
  if (!v) return <Notice error={error} />
  const source = fundingNames[v.fonte]
  const extra = [
    ['Data de início prevista', v.inicio_previsto && date(v.inicio_previsto)],
    ['Conclusão efetiva', v.conclusao && date(v.conclusao)],
    ['Conclusão prevista', v.conclusao_prevista && date(v.conclusao_prevista)],
    ['Custo elegível aprovado', v.custo_elegivel !== null && money(v.custo_elegivel)],
    ['Cofinanciamento', v.cofinanciamento_pct !== null && pct(v.cofinanciamento_pct)],
    ['Subvenções', v.subvencoes !== null && money(v.subvencoes)],
    ['Empréstimos', v.emprestimos !== null && money(v.emprestimos)],
    ['Área temática', v.area_tematica],
    ['CAE da operação', v.cae],
    ['Concelho', v.concelho],
    ['Nota da candidatura', v.nota !== null && count(v.nota)],
  ].filter(([, val]) => val)
  const personal = !v.beneficiario_identificado
  const issue = review({
    origin: v.inicio,
    planned: v.conclusao_prevista,
    closed: v.conclusao,
    edition: v.edicao?.slice(0, 10) ?? null,
  })
  return (
    <section className="operation-detail">
      <p className="eyebrow">
        {source} · {v.codigo}
        {v.edicao && ' · ' + date(v.edicao)}
      </p>
      <h2>{v.designacao || 'Operação ' + v.codigo}</h2>
      <p className="muted">
        {[v.programa, v.fundo, v.investimento, v.estado].filter(Boolean).join(' · ')}
      </p>
      {personal && (
        <p className="caution">
          O título foi omitido por falta de um beneficiário coletivo identificado. Os valores da
          operação mantêm-se disponíveis.
        </p>
      )}
      {v.aviso_codigo && (
        <div className="operation-origin">
          <button className="link" onClick={() => open({ type: 'call', id: v.aviso_codigo! })}>
            Aviso {v.aviso_codigo} <ArrowUpRight size={13} />
          </button>
          <span className="subtle">{v.aviso_designacao}</span>
        </div>
      )}
      <div className="stats">
        <div>
          <span>Aprovado na operação</span>
          <strong>{money(v.aprovado)}</strong>
        </div>
        {v.fonte !== 'prr' && (
          <div>
            <span>Executado</span>
            <strong>{money(v.executado)}</strong>
          </div>
        )}
        {!v.quotas_estimadas && (
          <div>
            <span>Pago</span>
            <strong>{money(v.pago)}</strong>
          </div>
        )}
        {(v.inicio || v.inicio_previsto) && (
          <div>
            <span>{v.inicio ? 'Início' : 'Início previsto'}</span>
            <strong>{date(v.inicio || v.inicio_previsto)}</strong>
          </div>
        )}
      </div>
      {issue && <p className="caution">{issue} Confirma as datas na fonte.</p>}
      {extra.length > 0 && (
        <details className="breakdown">
          <summary>
            <ChevronRight size={15} />
            Datas e condições do financiamento
          </summary>
          <dl className="operation-facts">
            {extra.map(([label, val]) => (
              <div key={String(label)}>
                <dt>{label}</dt>
                <dd>{val}</dd>
              </div>
            ))}
          </dl>
        </details>
      )}
      <Breakdown value={v} origin={origin} />
    </section>
  )
}
