import { contextBridge, ipcRenderer } from 'electron'
import type { Bridge } from './types'

const api: Bridge = {
  linux: process.platform === 'linux',
  palette: () => ipcRenderer.invoke('palette'),
  status: () => ipcRenderer.invoke('status'),
  doctor: () => ipcRenderer.invoke('doctor'),
  choose: () => ipcRenderer.invoke('choose'),
  plan: () => ipcRenderer.invoke('plan'),
  portfolio: (raw) => ipcRenderer.invoke('portfolio', raw),
  exportPortfolio: (rows) => ipcRenderer.invoke('exportPortfolio', rows),
  exportBrief: (data) => ipcRenderer.invoke('exportBrief', data),
  planCalendar: (refs) => ipcRenderer.invoke('planCalendar', refs),
  reminderCalendar: (chosen) => ipcRenderer.invoke('reminderCalendar', chosen),
  savedNotices: () => ipcRenderer.invoke('savedNotices'),
  books: () => ipcRenderer.invoke('books'),
  openBook: (id) => ipcRenderer.invoke('openBook', id),
  bookFunding: (query) => ipcRenderer.invoke('bookFunding', query),
  bookContracts: (book) => ipcRenderer.invoke('bookContracts', book),
  exportBookFunding: (query, filter, view, expected, format) =>
    ipcRenderer.invoke('exportBookFunding', query, filter, view, expected, format),
  saveBook: (edit) => ipcRenderer.invoke('saveBook', edit),
  removeBook: (id, revision) => ipcRenderer.invoke('removeBook', id, revision),
  noticeNote: (ref, revision) => ipcRenderer.invoke('noticeNote', ref, revision),
  saveNotice: (edit) => ipcRenderer.invoke('saveNotice', edit),
  onReminders: (listener) => {
    const onEvent = (_event: Electron.IpcRendererEvent, open: boolean) => listener(open)
    ipcRenderer.on('reminders', onEvent)
    return () => ipcRenderer.off('reminders', onEvent)
  },
  history: () => ipcRenderer.invoke('history'),
  findOperation: (code) => ipcRenderer.invoke('findOperation', code),
  operation: (code) => ipcRenderer.invoke('operation', code),
  saveParticipations: (code, filter, expected) =>
    ipcRenderer.invoke('saveParticipations', code, filter, expected),
  exportBeneficiaries: (data, ids) => ipcRenderer.invoke('exportBeneficiaries', data, ids),
  call: (code) => ipcRenderer.invoke('call', code),
  search: (text, fund, filters) => ipcRenderer.invoke('search', text, fund, filters),
  profile: (nif) => ipcRenderer.invoke('profile', nif),
  open: (page) => ipcRenderer.invoke('open', page),
  leaders: (source, filters) => ipcRenderer.invoke('leaders', source, filters),
  exportComparison: (entries, edition, format) =>
    ipcRenderer.invoke('exportComparison', entries, edition, format),
  compare: (ids) => ipcRenderer.invoke('compare', ids),
  group: (q) => ipcRenderer.invoke('group', q),
  exportGroup: (q, filter, ids, edition) =>
    ipcRenderer.invoke('exportGroup', q, filter, ids, edition),
  catalog: (kind, text) => ipcRenderer.invoke('catalog', kind, text),
  market: (nif, cpv) => ipcRenderer.invoke('market', nif, cpv),
  indicators: (nif) => ipcRenderer.invoke('indicators', nif),
  months: (year) => ipcRenderer.invoke('months', year),
  baseRecord: (record) => ipcRenderer.invoke('baseRecord', record),
  operations: (filter) => ipcRenderer.invoke('operations', filter),
  exportOperations: (filter, expected, format) =>
    ipcRenderer.invoke('exportOperations', filter, expected, format),
  exportContracts: (filter, expected, format) =>
    ipcRenderer.invoke('exportContracts', filter, expected, format),
  cancelExport: () => ipcRenderer.invoke('cancelExport'),
  onExportProgress: (listener) => {
    const event = (_e: Electron.IpcRendererEvent, count: number) => listener(count)
    ipcRenderer.on('export-progress', event)
    return () => ipcRenderer.off('export-progress', event)
  },
  contractTotals: (filter) => ipcRenderer.invoke('contractTotals', filter),
  contracts: (filters, origin) => ipcRenderer.invoke('contracts', filters, origin),
  report: (nif, format) => ipcRenderer.invoke('report', nif, format),
  batch: () => ipcRenderer.invoke('batch'),
  verify: (nif, service) => ipcRenderer.invoke('verify', nif, service),
  watchList: () => ipcRenderer.invoke('watchList'),
  syncWatch: () => ipcRenderer.invoke('syncWatch'),
  changes: (filter) => ipcRenderer.invoke('changes', filter),
  exportChanges: (q, summary) => ipcRenderer.invoke('exportChanges', q, summary),
  follow: (nif) => ipcRenderer.invoke('follow', nif),
  remove: (nif) => ipcRenderer.invoke('remove', nif),
  notifications: (mode) => ipcRenderer.invoke('notifications', mode),
}
contextBridge.exposeInMainWorld('nifrs', api)
