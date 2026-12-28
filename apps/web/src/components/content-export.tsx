'use client';
import { useMutation } from '@tanstack/react-query';
import { ArrowDownToLine } from 'lucide-react';
import { research } from '../lib/client';
import {
  articleRows, contentExportPath, exportFileName, keywordRows, publishingRows, type ContentExport, type ExportTable,
} from '../lib/content-export';
import { downloadFile, toCsv, type CsvRow } from '../lib/export';
import type { Project } from '../lib/models';
import { ErrorMessage } from './shared';
import styles from './content.module.css';

interface Download {
  table: ExportTable;
  label: string;
  rows?: (document: ContentExport) => CsvRow[];
}

const downloads: Download[] = [
  { table: 'content', label: 'Everything (JSON)' },
  { table: 'articles', label: 'Articles (CSV)', rows: articleRows },
  { table: 'keywords', label: 'Keywords (CSV)', rows: keywordRows },
  { table: 'publishing', label: 'Publishing history (CSV)', rows: publishingRows },
];

function save(document: ContentExport, download: Download) {
  if (!download.rows) {
    downloadFile(exportFileName(document, 'content', 'json'), JSON.stringify(document, null, 2), 'application/json');
    return;
  }
  downloadFile(exportFileName(document, download.table, 'csv'), toCsv(download.rows(document)),
    'text/csv;charset=utf-8');
}

// Each download reads the export again, so every file shows the project as it is at that moment.
export function ContentExportPanel({ project }: { project: Project }) {
  const exporting = useMutation({
    mutationFn: async (download: Download) => {
      const document = await research<ContentExport>(contentExportPath(project.id), 'GET');
      save(document, download);
    }
  });
  let preparing: ExportTable | null = null;
  if (exporting.isPending && exporting.variables) preparing = exporting.variables.table;
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Export content</h2>
      </div>
      <p className="muted">
        Keep or move what Pinler holds for {project.domain}: every headline with its keyword figures, every article
        with all its versions, and what was sent to each site. The JSON file holds all of it. The CSV files open in a
        spreadsheet.
      </p>
      <div className={styles.exportActions}>
        {downloads.map(download => (
          <button key={download.table} disabled={exporting.isPending} onClick={() => exporting.mutate(download)}>
            <ArrowDownToLine aria-hidden="true" />
            <ButtonLabel download={download} preparing={preparing} />
          </button>
        ))}
      </div>
      <ErrorMessage error={exporting.error} />
    </section>
  );
}

function ButtonLabel({ download, preparing }: { download: Download; preparing: ExportTable | null }) {
  if (preparing === download.table) return <>Preparing…</>;
  return <>{download.label}</>;
}
