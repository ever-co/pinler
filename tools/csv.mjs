// SPDX-License-Identifier: Apache-2.0
// Reads and writes the tables in port/: rows become objects named by the first line.
import { readFile } from 'node:fs/promises';

// Quotes a value only where it must, the way the scan of the old code writes the tables, so a written table
// differs from the scanned one only in the rows that changed.
function csvValue(value) {
  const text = String(value ?? '');
  const needsQuotes = /[",\r\n]/.test(text);
  if (!needsQuotes) return text;
  return '"' + text.replaceAll('"', '""') + '"';
}

export function formatCsv(columns, rows) {
  const lines = [columns, ...rows.map((row) => columns.map((column) => row[column]))];
  return lines.map((cells) => cells.map(csvValue).join(',')).join('\n') + '\n';
}

export function csvColumns(text) {
  const firstLine = text.split('\n', 1)[0].replace(/\r$/, '');
  return firstLine.split(',');
}

export function parseCsv(text) {
  const rows = [];
  let row = [];
  let field = '';
  let quoted = false;
  const endField = () => {
    row.push(field);
    field = '';
  };
  const endRow = () => {
    endField();
    rows.push(row);
    row = [];
  };
  for (let at = 0; at < text.length; at += 1) {
    const sign = text[at];
    const isDoubledQuote = quoted && sign === '"' && text[at + 1] === '"';
    if (isDoubledQuote) {
      field += '"';
      at += 1;
    } else if (sign === '"') {
      quoted = !quoted;
    } else if (quoted) {
      field += sign;
    } else if (sign === ',') {
      endField();
    } else if (sign === '\n') {
      endRow();
    } else if (sign !== '\r') {
      field += sign;
    }
  }
  if (quoted) throw new Error('A quoted value is never closed.');
  const endsWithoutNewline = field !== '' || row.length > 0;
  if (endsWithoutNewline) endRow();
  const [names, ...body] = rows;
  return body.map((cells, position) => {
    if (cells.length !== names.length) throw new Error('Row ' + (position + 2) + ' has ' + cells.length + ' values instead of ' + names.length + '.');
    return Object.fromEntries(names.map((name, column) => [name, cells[column]]));
  });
}

export async function readCsv(file) {
  try {
    return parseCsv(await readFile(file, 'utf8'));
  } catch (error) {
    throw new Error(file + ': ' + error.message);
  }
}
