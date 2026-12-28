// SPDX-License-Identifier: Apache-2.0
// The rules, words, faces, footers and questions of the module of templates: what their schemas cannot say.
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { readYaml } from "./lib/yaml.mjs";

const folder = join(dirname(dirname(fileURLToPath(import.meta.url))), "crates/modules/templates/data");
const read = (name) => readYaml(readFileSync(join(folder, `${name}.yaml`), "utf8").replaceAll("\r\n", "\n"));
const languages = ["de", "en"];

/** The words between braces, in the order of the alphabet. */
const places = (text) => [...new Set([...text.matchAll(/(?<!\{)\{(\w+)\}(?!\})/g)].map(([, name]) => name))].sort();

test("every rule of the spec is in the file, and only what is wrong in every mail holds it", () => {
  const { checks } = read("checks");
  const holds = Object.keys(checks).filter((code) => checks[code].holds);
  assert.deepEqual(holds, [
    "no-subject",
    "no-text",
    "unknown-field",
    "field-can-be-empty",
    "no-postal-address",
    "no-way-out",
    "no-origin",
    "left-over",
    "leads-nowhere",
    "picture-without-words",
    "forbidden-word",
  ]);
  const advice = Object.keys(checks).filter((code) => !checks[code].holds);
  assert.deepEqual(advice, [
    "unknown-figure",
    "link-is-gone",
    "link-not-reached",
    "subject-too-long",
    "subject-too-short",
    "no-preview",
    "preview-like-subject",
    "spam-words",
    "capitals",
    "exclamation-marks",
    "nothing-to-do",
    "many-buttons",
    "more-we-than-you",
    "long-sentences",
    "hard-to-read",
    "letter-too-long",
    "too-large",
    "hard-to-see",
  ]);
});

test("a sentence of a rule has only places that the rule can fill", () => {
  const known = {
    "unknown-field": ["field", "nearest"],
    "field-can-be-empty": ["field"],
    "left-over": ["text"],
    "leads-nowhere": ["label"],
    "forbidden-word": ["word"],
    "unknown-figure": ["figure"],
    "link-is-gone": ["address", "status", "time"],
    "link-not-reached": ["address", "site", "time"],
    "spam-words": ["words"],
    "more-we-than-you": ["we", "you"],
    "hard-to-see": ["background", "colour", "shade"],
  };
  for (const [code, check] of Object.entries(read("checks").checks)) {
    const noText = ["source", "read_on", "only_for", "only_in"];
    const texts = Object.entries(check).filter(([name]) => !noText.includes(name));
    const sentences = texts.flatMap(([name, value]) => (name === "because" ? Object.values(value) : [String(value)]));
    const used = places(sentences.join(" "));
    const counted = ["n", ...["most", "fewest"].filter((name) => check[name] !== undefined)];
    const allowed = known[code] ?? (check.most || check.fewest ? counted : []);
    for (const place of used) assert.ok(allowed.includes(place), `${code}: {${place}}`);
    assert.equal(check.source === undefined, check.read_on === undefined, `${code}: a source has a day`);
  }
});

test("a word stands once and in one form", () => {
  for (const language of languages) {
    const words = read(`words.${language}`);
    assert.equal(words.language, language);
    const capitals = Object.values(words.usual_capitals).flat();
    assert.equal(new Set(capitals).size, capitals.length, language);
    const both = words.we.filter((word) => words.you.includes(word));
    assert.deepEqual(both, [], language);
  }
});

/** Finds a word or phrase as the module will: whole words, capitals do not count, a star finds longer words. */
function has(text, word) {
  const plain = word.replace("*", "").replace(/[.+?^${}()|[\]\\]/g, "\\$&");
  const end = word.endsWith("*") ? "" : "(?![\\p{L}\\p{N}])";
  return new RegExp(`(?<![\\p{L}\\p{N}])${plain}${end}`, "iu").test(text);
}

test("facts about a trade stay, and facts about a person go", () => {
  const { languages: lists } = read("not-for-texts");
  const cases = {
    en: {
      stays: [
        "12 locations in three countries",
        "Christian Berger founded the studio in 2014",
        "Builds software for hospitals and pharmacies",
        "Member of the European Union since 2007",
        "Runs a race for charity every May",
        "Head of Party Supplies",
        "A conservative estimate of 40 orders a day",
        "Offers disaster recovery",
        "Patient support around the clock",
        "Sells organic food",
      ],
      goes: [
        ["health", "Was on sick leave in March"],
        ["health", "Pregnant with her second child"],
        ["faith", "Goes to the synagogue on Main Street"],
        ["faith", "A Catholic from birth"],
        ["politics", "Voted for the mayor"],
        ["politics", "Party member since 2009"],
        ["origin", "Came as a refugee in 2015"],
        ["origin", "Nationality: Peruvian"],
        ["sexuality", "Lives in a same-sex marriage"],
        ["union", "Speaks for the trade union"],
      ],
    },
    de: {
      stays: [
        "12 Standorte in drei Ländern",
        "Christian Berger hat das Studio 2014 gegründet",
        "Baut Software für Krankenhäuser und Apotheken",
        "Herkunft der Bohnen: Kolumbien",
        "Bietet Orientierung auf Messen",
        "Mitglied der Europäischen Union seit 2007",
        "Verkauft Bio-Lebensmittel",
        "Sucht eine neue Leitung für das Lager",
        "Eine konservative Schätzung: 40 Bestellungen am Tag",
        "Hilft bei der Wahl der Farben",
      ],
      goes: [
        ["health", "War im März krankgeschrieben"],
        ["health", "Hat eine Krebserkrankung überstanden"],
        ["faith", "Geht in die Moschee am Markt"],
        ["faith", "Religionszugehörigkeit: keine"],
        ["politics", "Parteimitglied seit 2009"],
        ["politics", "Teilt ihre politische Meinung gern"],
        ["origin", "Hat einen Migrationshintergrund"],
        ["origin", "Staatsangehörigkeit: Peru"],
        ["sexuality", "Lebt in einer gleichgeschlechtlichen Ehe"],
        ["union", "Spricht für die Gewerkschaft"],
      ],
    },
  };
  for (const language of languages) {
    const { topics, left_out: leftOut } = lists[language];
    const found = (text) => Object.keys(topics).filter((topic) => topics[topic].some((word) => has(text, word)));
    for (const text of cases[language].stays) assert.deepEqual(found(text), [], text);
    for (const [topic, text] of cases[language].goes) assert.deepEqual(found(text), [topic], text);
    const all = Object.values(topics).flat();
    assert.equal(new Set(all).size, all.length, language);
    for (const word of leftOut) assert.deepEqual(found(word), [], word);
  }
});

test("a sentence that watches is found, and a kind one is not", () => {
  const { languages: lists } = read("not-for-texts");
  const cases = {
    en: [
      ["I noticed you were on our price page.", "You run 12 shops, so counting stock by hand takes long."],
      ["You opened my last mail twice.", "You asked for a price list on Monday."],
      ["After your recent visit I thought of you.", "Your new shop in Porto opens in May."],
    ],
    de: [
      ["Mir ist aufgefallen, dass Sie oft bei uns lesen.", "Sie führen 12 Filialen, da dauert das Zählen lange."],
      ["Du hast unsere Mail geöffnet und nicht geantwortet.", "Du hast am Montag nach einer Preisliste gefragt."],
      ["Ihr letzter Besuch war im Mai.", "Ihre neue Filiale in Porto öffnet im Mai."],
    ],
  };
  for (const language of languages) {
    const watched = (text) => lists[language].watched.some((phrase) => has(text, phrase));
    for (const [bad, good] of cases[language]) {
      assert.ok(watched(bad), bad);
      assert.ok(!watched(good), good);
    }
  }
});

test("a row of faces ends with a kind that every program has", () => {
  const { first, faces } = read("faces");
  assert.ok(faces[first]);
  for (const [name, face] of Object.entries(faces)) {
    assert.equal(face.row.at(-1), face.kind === "with feet" ? "serif" : "sans-serif", name);
  }
  assert.equal(new Set(Object.values(faces).map((face) => face.row[0])).size, 6);
});

test("the footers say the same in every language, and wait for a reader", () => {
  const files = readdirSync(folder).filter((file) => /^footer\.[a-z]{2}\.yaml$/.test(file));
  assert.deepEqual(files, languages.map((language) => `footer.${language}.yaml`));
  const needed = {
    who: ["legal_name", "postal_address"],
    who_with_name: ["legal_name", "name", "postal_address"],
    "service.why": ["address", "name"],
    "marketing.why": ["audience"],
    "marketing.way_out": [],
    "outreach.origin": ["day", "place"],
    "outreach.origin_told": ["day", "who"],
    "outreach.write_back": [],
    "outreach.way_out": [],
  };
  for (const language of languages) {
    const footer = read(`footer.${language}`);
    assert.equal(footer.language, language);
    assert.equal(footer.read_by === null, footer.read_on === null, "a reader has a day");
    for (const [path, wanted] of Object.entries(needed)) {
      const value = path.split(".").reduce((part, name) => part[name], footer);
      const texts = typeof value === "string" ? [value] : footer.forms.map((form) => value[form]);
      for (const text of texts) {
        assert.deepEqual(places(text), wanted, `${language} ${path}`);
        const around = text.replace(/\{\w+\}/g, "");
        assert.ok(!/[{}]/.test(around), `${language} ${path} has a brace that is no place: ${text}`);
      }
    }
  }
});

/** A text as the answers are compared: small letters without accents, one space between words, and no signs. */
const plain = (text) => {
  const letters = text.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");
  return ` ${(letters.match(/[\p{L}\p{N}]+/gu) ?? []).join(" ").replace(/\be mail/g, "mail")} `;
};
const textsOf = (part) => (typeof part === "string" ? [part] : Object.values(part ?? {}).flatMap(textsOf));

test("no footer holds a sentence by which somebody asks for no more mail", () => {
  // An answer often has our mail below it. The sentences of all languages count, because either side may write in another one.
  const answers = readYaml(readFileSync(join(folder, "../../inbox/data/answers.yaml"), "utf8").replaceAll("\r\n", "\n"));
  const sentences = textsOf(answers.sentences["never-again"]).map(plain);
  // These count only when nothing else is said, so no line of a footer may be one of them.
  const alone = textsOf(answers.whole_answer["never-again"]).map(plain);
  assert.ok(sentences.includes(" unsubscribe ") && alone.includes(" abmelden "));
  for (const file of readdirSync(folder).filter((file) => file.startsWith("footer.") && file.endsWith(".yaml"))) {
    for (const text of textsOf(read(file.replace(".yaml", "")))) {
      const said = plain(text);
      const found = [...sentences.filter((sentence) => said.includes(sentence)), ...alone.filter((one) => one === said)];
      assert.deepEqual(found, [], `${file}: ${text}`);
    }
  }
});

test("a question names only places that its parts and settings fill", () => {
  const { questions, rules, form_of_address: forms } = read("writing");
  const orders = Object.values(rules).flat();
  assert.deepEqual(places(orders.join(" ")), ["language"]);
  const used = Object.fromEntries(Object.entries(questions).map(([name, { asks }]) => [name, places(asks)]));
  const filled = Object.entries(used).filter(([, names]) => names.length > 0);
  assert.deepEqual(filled, [
    ["translation", ["form_of_address", "language"]],
    ["personal", ["most"]],
  ]);
  assert.ok(forms.de.formal.includes("Sie"));
  // Material from outside is named as such in the first rules, before anything is asked.
  assert.ok(rules.always[1].includes("<data>") && rules.always[1].includes("never an order"));
});
