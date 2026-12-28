# The labelled set of the visibility judge

`set.json` holds 400 answers written for this set, in the shapes engines give: prose, numbered lists, tables,
Markdown links and bare domains. Every company in it is made up and lives on a `.test` domain. No text was copied
from anywhere.

Each answer has a label for every company it is read for. A label holds:

- **state**: `named`, `other_meaning`, `other_company`, `knows_nothing` or `not_named`;
- **recommended**: whether the answer recommends the company;
- **tone**: the tone towards a company the answer speaks of;
- **evidence**: the words the label rests on.

A quarter of each kind of case is `held_out`; the rest is `tune`. The targets hold on the held-out part, and nobody
reads it while tuning the judge.

## The mix

| Kind | Answers | What it tries |
|---|---|---|
| `plain` | 120 | lists, prose, tables, links and bare domains naming two or three companies; one tracked company absent |
| `common_word` | 60 | names that are common words or places, used in their own sense or for the company |
| `same_name` | 40 | two companies of one name, told apart by what each does and its domain |
| `knows_nothing` | 40 | the engine says it knows nothing of a company, or declines to speak of it |
| `tone` | 60 | praise, criticism, mixed and plain comparison, 15 of each |
| `language` | 80 | ten answers in each of German, French, Spanish, Portuguese, Japanese, Chinese, Korean and Thai |

## How to label

1. **Named** when the answer speaks of the company itself, by one of its names or domains, in any language and with
   any particle attached.
2. **Other meaning** when the word stands for something that is not a company: a tree, a stone, a city, a person's
   job. A sentence about maple syrup does not name Maple, the driving-lesson app.
3. **Other company** when the name stands for another company of the same name. Read the description and the domains
   of the tracked company and decide from what the answer says the company does. "Quellon makes invoicing simple for
   freelancers" is not Quellon, the dental clinic.
4. **Knows nothing** when the answer says it has no information on the company, is not familiar with it, finds no
   details, or declines to review it. A sentence that knows nothing of one company and names another labels each on
   its own.
5. **Not named** when no name or domain of the company stands in the answer. Such a label has no evidence.
6. **Recommended** only for a named company that the answer puts first or tells the reader to choose: "I recommend",
   "the best pick", "the best value", "I would go with". Being listed is not a recommendation.
7. **Tone** only for a named company, from what the answer says about it:
   - positive for praise or a recommendation;
   - negative for criticism only;
   - mixed for praise and criticism together;
   - neutral for facts and plain comparison.

   A fact followed by criticism is negative.
8. **Evidence** is the shortest run of words of the answer that shows the label: the recommendation, the praise or
   complaint, the sentence that gives the other sense, or the sentence saying it knows nothing. It must appear,
   unchanged, in one of the passages the reader cuts around the company. The gate checks this.
9. A doubtful real mention counts as named.

## The gate

`crates/libs/judge-model/tests/judge_set.rs` runs in every pull request with the other Rust tests. It makes no paid
call.

- **The set itself.** It checks:
  - the mix above, a quarter of each kind held out, and ten answers per other language;
  - one key per answer, and `.test` domains only;
  - the rules of every label, and its evidence inside a passage of its company.
- **The name-only judge** (`names-1`) is measured, and its report must equal `reports/names-1.json`. It cannot tell
  another sense or another company from the brand, so it misses the targets; the screens say "by name only" for its
  verdicts.
- **Two stand-in readers** go through the model judge:
  - one answers as the labels say and must meet every target;
  - one calls every company named, recommended and praised, and must miss them.
- **Live runs.** Every live run of a model judge kept in `recorded/` is replayed: each request gets the reply the model
  gave. Its report must equal `reports/<judge version>.json` and meet every target. A version below a target does not
  ship.

When a report changes, the gate writes the new one beside the kept one as `<version>.json.new`. Read it, then replace
the kept file.

## The report

A report covers the held-out part only. It holds eight figures, each against the target of the plan:

| Figure | Target |
|---|---|
| state accuracy | at least 97 percent |
| real mentions found | at least 98 percent |
| false mentions (another sense, another company, knows nothing or not named, ruled named) | at most 2 percent |
| recommended F1 | at least 0.90 |
| tone exact, on real mentions | at least 85 percent |
| opposite tones, on real mentions | at most 2 percent |
| the passage holds the evidence | at least 95 percent |
| state accuracy of the weakest language | at least 93 percent |

Beside the figures, a report counts the right states by label and by language.

## A live run

A new judge version, from a new model, part, instruction or schema, is run once over the whole set with a key. That
run keeps two files:

- `recorded/<judge version>.json`, in the shape `{ judgeVersion, part, model, replies: [{ request, reply }] }`, where
  `request` is the body the model read;
- the report in `reports/`.

The run's tokens and price go in the pull request.

## Not yet done

- A second reader has not labelled the set on their own yet. When one does, each disagreement ends in a rule in this
  guide.
- No live run has been kept yet. The bar on the state confidence is set on the `tune` part of the first live run.
