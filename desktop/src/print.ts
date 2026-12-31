export function text(value: string | null) {
  if (value === null || value === '') return '—'
  if (typeof value !== 'string' || value.length > 10000)
    throw new Error('Texto do relatório inválido.')
  return value
    .replace(/[\x00-\x1f]/g, ' ')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;')
}
const css = `
  @page{size:A4;margin:16mm 15mm}
  *{box-sizing:border-box}
  body{max-width:980px;margin:0 auto;padding:36px 44px 56px;font:15px/1.5 system-ui,sans-serif;color:#142832;background:white}
  a{color:inherit;text-underline-offset:.2em}
  h1,h2,h3,p{margin:0}
  header{display:flex;align-items:baseline;justify-content:space-between;border-bottom:2px solid #142832;padding-bottom:8px}
  header b{font:bold 23px monospace}
  h1{font-size:28px;line-height:1.2;letter-spacing:-.7px;margin:22px 0 6px}
  h2{font-size:20px;line-height:1.3;margin:6px 0 10px}
  h3{margin:18px 0 4px;font-size:14px}
  .mono,h3,small,code{font-family:ui-monospace,monospace;font-variant-ligatures:none}
  .mono,h3{font-size:.92em;color:#075d53}
  .sub,small{font-size:.88em;color:#48616b}
  aside{margin:16px 0;border-left:3px solid #0b7264;padding-left:14px}
  section{border-top:1px solid #8da49e;margin-top:24px;padding-top:16px}
  dl{display:grid;grid-template-columns:1fr 1fr;gap:6px 18px;font-size:.95em;margin:8px 0}
  dl div{display:flex;gap:8px}
  dt{color:#48616b}
  dd{margin:0;font-weight:550}
  table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums;font-size:.92em}
  th,td{padding:7px 8px;text-align:left;border-bottom:1px solid #c6d3d5;vertical-align:top}
  th{font-weight:550;color:#36505b;border-bottom:1px solid #889b9f}
  th:first-child,td:first-child{padding-left:0}
  .num{text-align:right;white-space:nowrap}
  .entity{width:52%}
  footer{margin-top:24px;padding-top:12px;border-top:1px solid #8da49e;font-size:.88em}
  h1,h2,h3,td,dd,p{overflow-wrap:anywhere}
  @media(max-width:680px){body{padding:16px;font-size:13px}dl{display:block}.grid{overflow:auto}header{flex-wrap:wrap}}
  @media print{
    body{padding:0;font-size:10pt} h1{font-size:17pt} h2{font-size:14pt}
    .lead, tr, footer, .intro{break-inside:avoid}
    header, .lead, h3, thead, h3+p{break-after:avoid}
    tr{page-break-inside:avoid} thead{display:table-header-group}
    th,td{padding:5px 4px}
    section{margin-top:16px;padding-top:12px}
    a{text-decoration:none}
  }
`

export function printHead(title: string, extraCss = '') {
  return `<!doctype html>
<html lang="pt-PT"><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<meta name="referrer" content="no-referrer">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${text(title)}</title>
<style>${css}${extraCss}</style></head>`
}
