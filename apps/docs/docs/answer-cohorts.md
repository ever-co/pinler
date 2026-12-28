---
title: Compare answer windows
description: Compare the same prompt across two periods and trace mention and citation changes to individual runs.
---

Open a project and choose **Answer comparisons**. This view answers a question such as “Did our site receive more citations for this buyer question after the documentation update?”

## Choose two windows

Set the baseline and current dates, then choose **Compare windows**. Each period includes its start and end dates in UTC and can span up to 365 days. The baseline must end before the current period starts. By default, Pinler compares the two most recent complete seven-day periods.

A capture with a recorded observation time belongs to the window in which the answer was observed. Otherwise Pinler uses the run time. This matters when you import an older observation today. You can bookmark the URL after choosing your dates.

## Read a prompt group

The first section counts all samples, returned answers and checks that received no answer in each window. Read the prompt groups below it to compare like with like.

Each row of results represents a prompt with its research settings. Inspect the engine, model, collection method, market, language and provider. The grouping also preserves the run's research series, including selectors such as the brand being measured. A change of model or method can produce two separate groups for the same question.

| Group label | How to interpret it |
| --- | --- |
| Comparable | Pinler observed the same prompt and recorded settings in both windows. |
| Baseline only or Current only | Only one window contains samples for this group. |
| Incomplete settings | A setting needed to match the captures is missing. Check the evidence for the original record. |

For DataForSEO model answers, Exa Answer, You.com Research and Grok Web Search, the collectors send the question without the project market or language. The run preserves those settings as project context. These captures still count toward answer, mention and citation totals. Their locale stays unknown in comparisons, including older runs that copied the project settings into the answer details.

## Interpret a change

**Brand mentioned** and **Site cited** each show positive observations divided by answers for which that signal is known. For example, a citation change from 1 / 4 to 2 / 4 is **+25 percentage points**. An explicitly empty source list counts as a known zero. If the collector did not report its source list, the citation signal is unknown. A check that received no answer appears separately in the sample counts.

Pinler shows a dash for change when the groups cannot be compared or a window has no known observations for that signal. Differences describe the observed samples. A small group can move by many percentage points after a single new answer.

## Check the underlying runs

Expand **Run evidence** beneath a prompt group. Open a baseline or current link to inspect the recorded answer, citations and provider details. Each page links up to five samples per window, newest first. Choose **Older evidence** to continue through that group's samples. The displayed counts cover the full window.

To collect another sample, return to [answer visibility](./answer-visibility.md) and reproduce the same prompt and settings. Repeated imports of the same capture count once. When a supplier reuses the same search receipt, the overview, cohort comparison and reports count the original answer once. Independent checks can produce identical wording. They remain separate observations. The overview counts citations from answers inside the selected measurement window.

To reopen the same date windows, [save the comparison](./saved-views.md) in the project.
