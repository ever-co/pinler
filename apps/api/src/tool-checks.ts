import type { ArticleTool } from '@ever-pinler/providers';
import type { ArticleCheck } from './schema.js';

export const toolTitleMaxLength = 120;
export const toolHtmlMaxLength = 100_000;
export const toolHeightRange = { min: 120, max: 2000, fallback: 480 };

const fullDocument = /<!doctype\b|<\s*(html|head|body)\b/i;
const outsideSource = /\bsrc\s*=\s*["']?\s*(https?:)?\/\//i;
const linkedFile = /<\s*link\b/i;
const importedStyle = /@import\b/i;
const outsideUrl = /url\(\s*["']?\s*(https?:)?\/\//i;
const networkCall = /\b(fetch|XMLHttpRequest|WebSocket|EventSource|sendBeacon|RTCPeerConnection)\b|\bimport\s*\(/;
const storage = /\b(localStorage|sessionStorage|indexedDB)\b|document\.cookie/;
const scriptedNavigation = /\blocation\s*(\.\s*(href|assign|replace)\b|=(?!=))|\.href\s*=(?!=)|setAttribute\s*\(\s*["']href["']/;
const refreshTag = /\bhttp-equiv\s*=\s*["']?\s*refresh\b/i;
const outsideLink = /<\s*a\b[^>]*\bhref\s*=\s*["']?\s*(https?:)?\/\//i;
const form = /<\s*form\b/i;
const dialog = /\b(alert|confirm|prompt)\s*\(/;

function movesFrame(html: string) {
  if (scriptedNavigation.test(html)) return true;
  return refreshTag.test(html);
}

function loadsOutsideFile(html: string) {
  if (outsideSource.test(html)) return true;
  if (linkedFile.test(html)) return true;
  if (importedStyle.test(html)) return true;
  return outsideUrl.test(html);
}

// The frame enforces all of this. The checks say what will not work before anyone approves it.
export function toolChecks(tool: ArticleTool): ArticleCheck[] {
  const checks: ArticleCheck[] = [];
  const { html } = tool;
  if (fullDocument.test(html)) {
    checks.push({ code: 'tool-document', severity: 'blocking',
      message: 'The mini-tool is a whole page. Give only what goes inside <body>: Pinler adds the page around it.' });
  }
  if (loadsOutsideFile(html)) {
    checks.push({ code: 'tool-outside-file', severity: 'blocking',
      message: 'The mini-tool loads a file from another site, which its frame blocks. Put the script, styles and images in the tool itself.' });
  }
  const call = networkCall.exec(html);
  if (call) {
    checks.push({ code: 'tool-network', severity: 'blocking',
      message: 'The mini-tool calls the network (' + call[0].replace(/\s*\($/, '') + '), which its frame blocks. A tool works only with what the visitor enters.' });
  }
  if (movesFrame(html)) {
    checks.push({ code: 'tool-navigation', severity: 'blocking',
      message: 'The mini-tool moves its frame to another address, which could send what the visitor typed to another site. A tool stays on its own page.' });
  }
  if (storage.test(html)) {
    checks.push({ code: 'tool-storage', severity: 'blocking',
      message: 'The mini-tool uses browser storage or cookies, which its frame refuses, so its script stops there. Keep values in variables.' });
  }
  if (form.test(html)) {
    checks.push({ code: 'tool-form', severity: 'warning',
      message: 'The mini-tool has a form, and its frame never submits forms. Work out the result when a field changes or a button is pressed.' });
  }
  if (dialog.test(html)) {
    checks.push({ code: 'tool-dialog', severity: 'warning',
      message: 'The mini-tool opens an alert, confirm or prompt box, which its frame blocks. Show the message in the tool.' });
  }
  if (outsideLink.test(html)) {
    checks.push({ code: 'tool-link', severity: 'warning',
      message: 'A link in the mini-tool opens the other site inside the small frame. Link to it from the article text instead.' });
  }
  return checks;
}
