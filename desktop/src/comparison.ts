import { comparisonMeasure, coverage, indicators } from './coverage.ts'
import { csvCell } from './csv.ts'
import { count, date, money, today } from './model.ts'
import { printHead, text } from './print.ts'
import type { Compared, Figures, Status } from './types'

function columns(db: Status) {
  return (Object.keys(indicators) as (keyof Figures)[]).map((field) => {
    const { label, group } = indicators[field]
    const { available, period } = coverage(db, group)
    return { field, label, available, period }
  })
}

export function comparisonCsv(db: Status, entries: Compared[]) {
  const rows = [
    [
      'NIF',
      'Entidade',
      'Sede',
      'CAE',
      'LEI',
      'Referência',
      'Indicador',
      'Chave',
      'Período ou edição',
      'Edição da base',
      'Registos',
      'Sem valor',
      'Montante EUR',
      'Cobertura',
    ]
      .map(csvCell)
      .join(';'),
  ]
  const fields = columns(db)
  for (const entry of entries) {
    const s = entry.summary
    const prefix = [
      entry.nif,
      s?.nome_principal ?? null,
      s?.sede ?? null,
      s?.cae ?? null,
      s?.lei ?? null,
      entry === entries[0] ? 'Sim' : 'Não',
    ].map(csvCell)
    for (const { field, label, available, period } of fields) {
      const { value, records, missing, status } = comparisonMeasure(entry, field, available)
      rows.push(
        [
          ...prefix,
          ...[label, field, period, db.built_at].map(csvCell),
          records ?? '',
          missing ?? '',
          typeof value === 'number' ? String(value).replace('.', ',') : '',
          csvCell(status),
        ].join(';'),
      )
    }
  }
  return '\uFEFF' + rows.join('\r\n') + '\r\n'
}

const css = `
  article+article{margin-top:42px}
  th,td{overflow-wrap:anywhere;vertical-align:middle}
  th:not(:first-child),td{text-align:right}
  th:first-child{width:26%}
  th:nth-child(2){color:#075d53}
  tbody th{border-color:#c6d3d5}
  th small,td small{display:block;font:normal .85em/1.35 system-ui,sans-serif}
  thead th{vertical-align:bottom}
  thead .mono{display:block;margin:4px 0}
  table{margin-top:15px;table-layout:fixed}
  .partial{color:#874700}
  .amount{font-weight:550;white-space:nowrap;letter-spacing:-.03em}
  @media screen and (max-width:780px){table{min-width:685px}}
  @media print{
    article+article{margin:0;break-before:page}
    h1{margin-top:13px;font-size:16pt}
    th,td{padding:7px 4px}
    table{font-size:9pt;line-height:1.36}
    footer{margin-top:14px;font-size:8pt}
  }
`

export function printComparison(db: Status, entries: Compared[]) {
  const fields = columns(db)
  const issued = text(date(today()))
  const edition = text(date(db.built_at))
  const pages: string[] = []
  // Uma referência e até duas outras entidades por folha A4.
  for (let i = 1; i < entries.length; i += 2) {
    const group = [entries[0], ...entries.slice(i, i + 2)]
    const heading = group
      .map(
        ({ nif, summary: s }, j) => `<th scope="col">${text(s?.nome_principal ?? 'NIF ausente')}
  <span class="mono">${j === 0 ? 'Ref. · ' : ''}${text(nif)}</span>
  <small>${text(s?.sede ?? null)} · CAE ${text(s?.cae ?? null)}</small></th>`,
      )
      .join('')
    const rows = fields
      .map(({ field, label, available, period }) => {
        const cells = group
          .map((e) => {
            const { value, missing, covered } = comparisonMeasure(e, field, available)
            const amount =
              typeof value === 'number'
                ? `<span class="amount">${text(money(value))}</span>`
                : text(value)
            return `<td>${amount}${covered && (missing || typeof value === 'number') ? `<small class="${missing ? 'partial' : ''}">${text(covered)}</small>` : ''}</td>`
          })
          .join('')
        return `<tr><th scope="row">${text(label)}<small>${text(period)}</small></th>${cells}</tr>`
      })
      .join('')
    pages.push(`<article>
  <header><b>nifrs</b><span class="mono">Base de ${edition} · Emitido em ${issued}</span></header>
  <h1>Comparação de entidades</h1>
  <p class="sub">${count(entries.length)} entidades · Grupo ${pages.length + 1} de ${Math.ceil((entries.length - 1) / 2)} · Montantes em euros</p>
  <div class="grid"><table><thead><tr><th scope="col">Indicador<small>Período ou edição</small></th>${heading}</tr></thead><tbody>${rows}</tbody></table></div>
  <footer><p>Compara cada linha separadamente. As fontes cobrem períodos diferentes e podem incluir a mesma operação. No BASE, o preço de um contrato pode ser atribuído a vários intervenientes.</p>
  <p>Os montantes parciais incluem apenas os registos com valor. Nos fundos UE usa-se a estimativa quando falta o contratado. PT e MAR 2020 usam a quota da entidade. O traço indica um dado em falta.</p></footer></article>`)
  }
  return `${printHead('nifrs · Comparação de entidades', css)}
<body>${pages.join('\n')}</body></html>\n`
}
