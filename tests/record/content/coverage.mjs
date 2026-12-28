// SPDX-License-Identifier: Apache-2.0
// A case file that never shows what it is named for proves nothing. Each rule here counts the cases that show one
// behaviour; the generator stops when a count stays under its floor, and the README keeps the counts.
const tool = '<figure class="pinler-tool">';
const player = '<figure class="pinler-video">';

const startsWithTool = (html) => html.startsWith(tool);
const toolAfterPlayer = (html) => html.indexOf(player) !== -1 && html.indexOf(player) < html.indexOf(tool);

export const renderRules = {
  'a video becomes a player': [20, ({ output }) => output.player.includes(player)],
  'a video stays its address': [20, ({ output }) => /<p>https:\/\/www\.youtube\.com\/watch\?v=[\w-]{11}<\/p>/.test(output.address)],
  'a video line that is no video stays a link': [5, ({ output }) => /<p><a href="https:\/\/youtu\.be\/[\w-]{10}">/.test(output.player)],
  'a link marked nofollow': [20, ({ output }) => output.playerTool.includes('rel="nofollow"')],
  'a link to the own site left followed': [10, ({ output }) => /<a href="https:\/\/(?:blog\.)?slotwise\.example\.com[^"]*">/.test(output.playerTool)],
  'a link to a followed site left followed': [10, ({ output }) => /<a href="https:\/\/(?:a\.)?followed\.test\/[^"]*">/.test(output.playerTool)],
  'a link to a followed site in other letters left followed': [5, ({ output }) => /<a href="https:\/\/xn--exmple-cua\.test\/[^"]*">/.test(output.playerTool)],
  'a link to a followed site in other letters marked': [5, ({ output }) => /<a href="https:\/\/xn--exmple-cua\.test\/[^"]*" rel="nofollow">/.test(output.playerTool)],
  'the tool first': [5, ({ output }) => startsWithTool(output.playerTool)],
  'the tool after the opening paragraph': [50, ({ output }) => !startsWithTool(output.playerTool)],
  'the tool after a player': [5, ({ output }) => toolAfterPlayer(output.playerTool)],
  'the tool in another place for addresses': [5, ({ output }) => output.playerTool.indexOf(tool) !== output.addressTool.indexOf(tool)],
  'raw HTML escaped': [20, ({ output }) => output.player.includes('&lt;')],
  'a table': [10, ({ output }) => output.player.includes('<table>')],
  'a task list': [10, ({ output }) => output.player.includes('type="checkbox"')],
  'a note': [10, ({ output }) => output.player.includes('data-footnote')],
};

export const fileRules = {
  'the tool first in the file': [5, ({ output }) => output.toolOffset === -1],
  'the tool after a paragraph in the file': [50, ({ output }) => output.toolOffset > 0],
  'MDX escapes braces': [20, ({ output }) => output.mdx.includes('\\{')],
  'MDX escapes less-than': [20, ({ output }) => output.mdx.includes('\\<')],
  'MDX leaves code alone': [10, ({ output }) => output.mdx.includes('```') && output.mdx !== output.md],
  'a cover in the front matter': [20, ({ output }) => output.md.includes('\ncover_credit: ')],
  'an updated date in the front matter': [20, ({ output }) => output.md.includes('\nupdated: ')],
  'no canonical address': [20, ({ output }) => !output.md.includes('\ncanonical_url: ')],
  'line breaks of another kind': [20, ({ input }) => /\r/.test(input[0].markdown)],
  'space at the start that trim removes': [10, ({ input }) => /^[\ufeff\u00a0\u3000\n]/.test(input[0].markdown)],
};

export const specRules = {
  'the tool after the opening paragraph': [100, ({ output }) => !startsWithTool(output.playerTool)],
  'the tool first': [100, ({ output }) => startsWithTool(output.playerTool)],
  'a link marked nofollow': [5, ({ output }) => output.playerTool.includes('rel="nofollow"')],
};

export const specFileRules = {
  'the tool after a paragraph in the file': [100, ({ output }) => output.toolOffset > 0],
  'MDX changed the text': [50, ({ output }) => output.mdx !== output.md],
};

// Counts each rule over the cases and stops when one shows too little.
export function covered(file, cases, rules) {
  const counts = {};
  for (const [label, [floor, shows]] of Object.entries(rules)) {
    const count = cases.filter(shows).length;
    if (count < floor) throw new Error(file + ': "' + label + '" shows in ' + count + ' cases, fewer than ' + floor + '.');
    counts[label] = count;
  }
  return counts;
}
