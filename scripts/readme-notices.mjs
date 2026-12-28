function heading(lines, index) {
  const text = lines[index].trimEnd();
  const atx = /^ {0,3}(#{1,6})[ \t]+(.+?)(?:[ \t]+#+)?$/.exec(text);
  if (atx) return { level: atx[1].length, text: atx[2], underline: false };
  if (!text.trim() || /^\s/.test(text)) return null;
  const setext = /^ {0,3}(=+|-+)\s*$/.exec(lines[index + 1] ?? '');
  return setext ? { level: setext[1][0] === '=' ? 1 : 2, text, underline: true } : null;
}

// Some published packages ship their original copyright and grant inside the README.
// Limit extraction to an explicitly titled section and retain the original line endings.
export function readmeNotices(text) {
  const lines = text.match(/[^\n]+\n?|\n/g) ?? [];
  const sections = [];
  let fence = null,
    section = null;
  function finish(end) {
    if (!section) return;
    const contents = lines.slice(section.start, end).join('');
    if (
      !section.hasFence &&
      /copyright[\s\S]+?permission\s+is\s+hereby\s+granted[\s\S]+?(?:software\s+is\s+provided|software\s+is\s+supplied)[\s\S]+?dealings\s+in\s+the\s+software/i.test(
        contents,
      )
    ) {
      sections.push({ contents, startLine: section.start + 1, endLine: end });
    }
    section = null;
  }
  for (let index = 0; index < lines.length; index++) {
    const marker = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(lines[index].trimEnd());
    if (marker) {
      if (section) section.hasFence = true;
      if (!fence) fence = marker[1];
      else if (marker[1].startsWith(fence) && !marker[2].trim()) fence = null;
      continue;
    }
    if (fence) continue;
    const found = heading(lines, index);
    if (!found) continue;
    if (section && found.level <= section.level) finish(index);
    if (!section && /^(?:the\s+)?(?:MIT\s+)?licen[cs]e(?:\s*\(MIT\))?$/i.test(found.text.trim()))
      section = { start: index, level: found.level, hasFence: false };
    if (found.underline) index++;
  }
  finish(lines.length);
  return sections;
}
