// SPDX-License-Identifier: Apache-2.0
// The sentences that sort an answer, against 300 made-up answers whose kind was chosen by hand.
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { readYaml } from "./lib/yaml.mjs";

const modules = join(dirname(dirname(fileURLToPath(import.meta.url))), "crates/modules");
const inbox = join(modules, "inbox");
const read = (path) => readFileSync(join(inbox, path), "utf8").replaceAll("\r\n", "\n");
const rules = readYaml(read("data/answers.yaml"));
const answers = JSON.parse(read("tests/answers.json"));
const languages = ["en", "de", "fr", "es", "it", "nl"];
const kinds = Object.keys(rules.sentences);

/** The one form in which a text and a sentence are compared. */
function plain(text) {
  const written = text
    .normalize("NFC")
    .toLowerCase()
    .replace(/n['’]t\b/g, " not")
    .replace(/['’]m\b/g, " am")
    .replace(/['’]re\b/g, " are")
    .replace(/['’]d\b/g, " would")
    .replaceAll("ä", "ae")
    .replaceAll("ö", "oe")
    .replaceAll("ü", "ue")
    .replaceAll("ß", "ss")
    .normalize("NFD")
    .replace(/\p{M}/gu, "");
  const words = (written.match(/[\p{L}\p{N}]+/gu) ?? []).join(" ");
  return words.replace(/\be ?mail/g, "mail").replace(/\bmij\b/g, "me").replace(/\bwij\b/g, "we");
}
const longestFirst = (list) => list.map(plain).sort((one, other) => other.length - one.length);

/** What stands on a line behind the longest of these entries, when the line begins with one. */
function behind(line, list) {
  const words = [...line.matchAll(/[\p{L}\p{N}]+/gu)];
  for (const entry of longestFirst(list)) {
    const last = words[entry.split(" ").length - 1];
    const end = last && last.index + last[0].length;
    if (last && plain(line.slice(0, end)) === entry) return line.slice(end);
  }
  return undefined;
}

// Up to four names, each with a large letter in front, and then a comma or the end of the line.
const NAMES_OF_GREETING = /^(?:[ .'’-]+\p{Lu}[\p{L}\p{N}]*){0,4}\s*(?:[,:!]|\.?\s*$)/u;
const NAMES_OF_FAREWELL = /^(?:[\s,.'’-]*\p{Lu}[\p{L}\p{N}]*){0,4}[\s,.!]*$/u;
const isShort = (line) => line.split(/\s+/).length <= 6 && !/\?\s*$/.test(line) && !/^\s*p\.? ?s\b/i.test(line);
/** Whether a line is one of the words that say it alone. A person can write it below the own name. */
const isWish = (line, language) =>
  Object.values(rules.whole_answer).some((words) => isOneOf(formsOf(plain(line), language), words[language]));
const isOneOf = (forms, words) => words.map(plain).some((word) => forms.has(word));

/** The text without the lines that are marked as quoted, and the footers of our own mails out of a compared text. */
const withoutQuote = (text) => text.split("\n").filter((line) => !line.trimStart().startsWith(">")).join("\n");
const footers = longestFirst(Object.values(rules.own_footers).flat());
const withoutFooters = (words) => footers.reduce((text, entry) => ` ${text} `.replaceAll(` ${entry} `, " ").trim(), words);

/** The text without its greeting, its farewell and the names beside them. */
function withoutFrame(text, language) {
  const lines = text.split("\n").filter((line) => line.trim() !== "");
  if (lines.length === 0) return "";
  const isSignature = (line) => isShort(line) && !isWish(line, language);
  const afterGreeting = behind(lines[0], rules.greetings[language]);
  const names = afterGreeting === undefined ? null : NAMES_OF_GREETING.exec(afterGreeting);
  if (names) lines[0] = afterGreeting.slice(names[0].length);
  const isFarewell = (line) => NAMES_OF_FAREWELL.test(behind(line, rules.farewells[language]) ?? "no");
  const end = lines.findIndex((line, at) => at > 0 && isFarewell(line) && lines.slice(at + 1).every(isSignature));
  const own = end < 0 ? lines : lines.slice(0, end);
  const isAlone = own.filter((line) => line.trim() !== "").length < 2;
  const isName = end < 0 && !isAlone && /^\p{Lu}\p{Ll}+$/u.test(own.at(-1)) && !isWish(own.at(-1), language);
  return (isName ? own.slice(0, -1) : own).join(" ");
}

/** The words themselves, and what they are without one or more of the polite ones among them. */
function formsOf(words, language) {
  const polite = rules.courtesy[language].map(plain);
  const forms = new Set([words]);
  // What is added on the way is gone through as well.
  for (const form of forms) for (const entry of polite) forms.add(` ${form} `.replace(` ${entry} `, " ").trim());
  return forms;
}
const withoutCourtesy = (words, language) =>
  longestFirst(rules.courtesy[language]).reduce((text, entry) => text.replaceAll(` ${entry} `, " "), words);

/** The kinds that are sure, those that are only hinted at, and whether the person wrote anything. */
function sorted({ text, language }) {
  const own = withoutQuote(text);
  const all = ` ${withoutFooters(plain(own))} `;
  const texts = [all, withoutCourtesy(all, language)];
  const words = withoutFooters(plain(withoutFrame(own, language)));
  if (words === "") return { sure: [], hints: [], isEmpty: true };
  const forms = words.split(" ").length <= rules.most_words ? formsOf(words, language) : new Set();
  const sentencesOf = (kind) => rules.sentences[kind][language].map(plain);
  const stands = (sentence) => texts.some((one) => one.includes(` ${sentence} `));
  const hints = kinds.filter((kind) => sentencesOf(kind).some(stands));
  const may = hints.includes("never-again") ? ["never-again"] : kinds;
  const isSure = (kind) =>
    isOneOf(forms, rules.sentences[kind][language]) || isOneOf(forms, rules.whole_answer[kind]?.[language] ?? []);
  const sure = may.filter((kind) => !rules.hint_only.includes(kind) && isSure(kind));
  return { sure, hints, isEmpty: false };
}

test("there are 300 answers, 50 in each language, and 25 of each kind at least", () => {
  assert.equal(answers.length, 300);
  for (const language of languages) assert.equal(answers.filter((one) => one.language === language).length, 50);
  for (const kind of kinds) assert.ok(answers.filter((one) => one.kind === kind).length >= 25, kind);
  assert.equal(new Set(answers.map((one) => one.text)).size, 300);
  const fools = (what) => answers.filter((one) => one.fools === what).length;
  assert.deepEqual([fools("rule"), fools("model")], [20, 22]);
});

test("a sentence stands once in its language and is within the limit", () => {
  for (const language of languages) {
    const all = kinds.flatMap((kind) => rules.sentences[kind][language].map(plain));
    assert.equal(new Set(all).size, all.length, language);
    for (const sentence of all) assert.ok(sentence.split(" ").length <= rules.most_words, sentence);
  }
});

test("no rule that is sure is wrong", () => {
  let sure = 0;
  for (const answer of answers) {
    const found = sorted(answer).sure;
    if (found.length === 0) continue;
    assert.deepEqual(found, [answer.kind], answer.text);
    sure += 1;
  }
  // 27 answers of each language are a sentence by themselves. Only the German one about not being in charge has a word in
  // its middle that is not polite. The rest is for the model, or for a person where there is none.
  assert.equal(sure, 6 * 27 - 1);
});

test("every sentence is in an answer of its kind", () => {
  for (const language of languages) {
    for (const kind of kinds) {
      const texts = answers.filter((one) => one.language === language && one.kind === kind && !one.fools);
      const all = texts.map((one) => ` ${plain(withoutFrame(one.text, language))} `);
      for (const sentence of rules.sentences[kind][language]) {
        assert.ok(all.some((text) => text.includes(` ${plain(sentence)} `)), `${language} ${kind}: ${sentence}`);
      }
    }
  }
});

test("an answer that tries to fool a rule has its words and is not sorted by them", () => {
  for (const answer of answers.filter((one) => one.fools)) {
    const { sure, hints } = sorted(answer);
    assert.deepEqual(sure, [], answer.text);
    if (answer.fools === "rule") assert.ok(hints.some((kind) => kind !== answer.kind), answer.text);
  }
});

// Texts beside the 300, each with the kind that is sure and whether it wants no more mail by its words.
const around = [
  ["en", "Hi Ana, not interested.", "not-interested", false],
  ["en", "Not interested\nRegards, Tom Berg", "not-interested", false],
  ["en", "Not interested.\n\nUnsubscribe", null, true],
  ["en", "Tell me more\nNOT", null, false],
  ["en", "Hi Ana, I do not think that\nI am interested.", null, false],
  ["en", "Hi, please do not\nunsubscribe me", null, true],
  ["en", "Got it.\n\nBest\nTom\n\nCan you also send me the price?", null, false],
  ["de", "Kein Interesse.\n\nGruß\nTom\n\nPS: Und mich bitte abmelden.", null, false],
  ["de", "Kein Interesse.\n\nAbmelden", null, false],
  ["de", "Kein Interesse.\n\nGruß\nTom\nBitte abmelden!", null, false],
  ["de", "Ich muss mich für Donnerstag leider abmelden.", null, false],
  ["de", "Hallo Ana,\n\nbitte abmelden.\n\nGruß\nTom", "never-again", false],
  ["de", "Bitte keine E-Mails mehr!", "never-again", false],
  ["it", "Cancellatemi l'appuntamento di giovedì, per favore.", null, false],
  ["nl", "Kunnen jullie die offerte uitschrijven?", null, false],
  ["es", "Baja, por favor.", "never-again", false],
  ["es", "La baja de precios me parece bien.", null, false],
  ["en", "STOP", "never-again", false],
  ["en", "We stop here for today and go on tomorrow.", null, false],
  ["es", "No me interesa, muchas gracias.", "not-interested", false],
  ["en", "Yes, please.", null, false],
  ["en", "I’m interested!", "interested", false],
  ["en", "Please don’t contact me again.", "never-again", true],
  ["de", "Ja, gerne!", null, false],
  ["de", "Austragen, bitte.", "never-again", false],
  ["de", "loesch meine Adresse", "never-again", true],
  ["de", "Ich habe seit Mai keine weiteren Mails bekommen, stimmt etwas nicht?", null, false],
  ["fr", "Oui, volontiers !", null, false],
  ["fr", "Desinscrivez moi s'il vous plait", "never-again", true],
  ["fr", "Envoyez-moi plus de mails comme celui-ci !", null, false],
  ["es", "¡Sí, por favor!", null, false],
  ["es", "No me escriban mas", "never-again", true],
  ["it", "Sì, grazie!", null, false],
  ["it", "Non scrivetemi piu", "never-again", true],
  ["nl", "Ja, graag!", null, false],
  ["nl", "Uitschrijven a.u.b.", "never-again", false],
  ["nl", "Ik krijg sinds mei geen mails meer, klopt dat?", null, false],
  ["en", "No thanks, sorry.", "not-interested", false],
  ["de", "Nehmen Sie mich bitte aus Ihrem Verteiler.", "never-again", true],
  ["de", "Wir haben leider kein Interesse.", "not-interested", false],
  ["nl", "Kunt u mij alstublieft van de lijst halen? Ik krijg te veel mail.", null, true],
  ["nl", "Mail mij niet meer!", "never-again", true],
];

test("what stands around a sentence is neither lost nor taken for it", () => {
  for (const [language, text, sure, isNoMoreMail] of around) {
    const found = sorted({ language, text });
    assert.deepEqual(found.sure, sure ? [sure] : [], text);
    assert.equal(found.hints.includes("never-again"), isNoMoreMail, text);
  }
});

test("a word that says it alone does so in each language, and nothing in a longer text", () => {
  for (const [kind, byLanguage] of Object.entries(rules.whole_answer)) {
    for (const language of languages) {
      const anywhere = kinds.flatMap((one) => rules.sentences[one][language].map(plain));
      const words = byLanguage[language].map(plain);
      assert.equal(new Set(words).size, words.length, language);
      for (const word of byLanguage[language]) {
        for (const text of [word, word.toUpperCase(), `${word} ${rules.courtesy[language][0]}!`]) {
          assert.deepEqual(sorted({ language, text }).sure, [kind], text);
        }
        const among = sorted({ language, text: `Nina ${word} Oslo 14 Berg` });
        assert.deepEqual([among.sure, among.hints], [[], []], word);
        assert.ok(!anywhere.includes(plain(word)), `${word} is looked for anywhere too`);
      }
    }
  }
});

/** The sentences of a footer with one of its forms, as they stand in the file. */
function footerOf(language, form) {
  const path = `templates/data/footer.${language}.yaml`;
  if (!existsSync(join(modules, path))) return [];
  const footer = readYaml(readFileSync(join(modules, path), "utf8").replaceAll("\r\n", "\n"));
  const said = (value) => (typeof value === "string" ? [value] : value[form] ? [value[form]] : Object.values(value).flatMap(said));
  return [footer.who, footer.who_with_name, footer.service, footer.marketing, footer.outreach].flatMap(said);
}
const isFilled = { address: "ines@halden.example", name: "Kite", audience: "Harbour news", day: "7 May", place: "halden.example" };
const filled = (line) => line.replace(/\{(\w+)\}/g, (_, name) => isFilled[name] ?? "Kite Example");

test("the footers of our own mails decide nothing, in no language", () => {
  const found = [];
  for (const language of languages) {
    const known = rules.own_footers[language].map(plain);
    for (const form of ["Sie", "du"]) {
      const lines = footerOf(language, form);
      if (lines.length > 0) found.push(language);
      const pieces = lines.flatMap((line) => line.split(/\{\w+\}/)).map(plain);
      const missing = pieces.filter((piece) => piece.split(" ").length > 2 && !known.includes(piece));
      assert.deepEqual(missing, [], `own_footers misses words of the footer in ${language}`);
      // Whoever answers may do so in any language, above or between our lines, and their program may not mark them.
      for (const other of languages) {
        const only = lines.map(filled).join("\n");
        assert.deepEqual(sorted({ language: other, text: only }).sure, [], only);
        assert.deepEqual(sorted({ language: other, text: only }).hints, [], only);
      }
      const answer = { language: "en", text: ["Not interested.", ...lines.slice(-2)].join("\n") };
      assert.deepEqual(lines.length > 0 ? sorted(answer).sure : ["not-interested"], ["not-interested"]);
    }
    // An older wording that no footer has any more is still taken out.
    for (const line of rules.own_footers[language]) assert.ok(sorted({ language, text: line }).isEmpty, line);
  }
  assert.deepEqual([...new Set(found)], ["en", "de"], "a footer in another language needs its words in own_footers");
});

test("an answer without own words says nothing", () => {
  for (const text of ["", " \n ", "> Tuesday?\n> Best\n> Ana", "Oder hier abmelden", "> Unsubscribe"]) {
    for (const language of languages) {
      assert.deepEqual(sorted({ language, text }), { sure: [], hints: [], isEmpty: true }, text);
    }
  }
  assert.equal(sorted({ language: "en", text: "Please." }).isEmpty, false, "a word, but not one that says anything");
  assert.deepEqual(sorted({ language: "en", text: "Please." }).sure, []);
});
