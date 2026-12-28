export type Report = 'answer-cohorts' | 'audit-history';
export type ReportFilters = Record<string, string | number>;
export interface SavedView {
  id: string;
  projectId: string;
  name: string;
  report: Report;
  filters: ReportFilters;
  revision: number;
  archivedAt: string | null;
  updatedAt: string;
  selections?: { baseline?: AuditReference; current?: AuditReference };
}
export interface AuditReference {
  id: string;
  series: string;
  createdAt: string;
}
export const reportLabel: Record<Report, string> = {
  'answer-cohorts': 'Answer comparisons',
  'audit-history': 'Audit history'
};
export const savedPath = (projectId: string) => 'projects/' + encodeURIComponent(projectId) + '/saved-views';
export const openView = (base: string, view: SavedView) =>
  base + '/' + view.report + '?view=' + encodeURIComponent(view.id);
