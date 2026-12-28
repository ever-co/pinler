# Which country allows a first letter

`crates/modules/delivery/data/countries.yaml` says in which country a letter may go to somebody who did not ask for it. This
page is for the person who reads the law of a country and signs its row. It is a reading for the product and no legal advice.

A tool has read the first sources, and no person has. Until a row has a name in `read_by`, it counts as `consent`: in that
country Pinler writes only to people who said yes.

## How to sign a row

1. Read the text at `source`, and what is named for the country below. Read the text itself and no summary of it.
2. Answer the questions of the country in a sentence each, with the paragraph where it stands.
3. Change `letter`, `must_say` and `note` when the text says something else. When you are not sure, leave `consent`.
4. Write the day into `read_on` and your name into `read_by`, and send the change as a pull request with your answers.

After 12 months the check of the data files names the row, and somebody reads the source again. The row goes on counting
until then.

## What to ask for every country

- May a first e-mail with an offer go to a company without a yes? To a person at their job? To a private person?
- Does it depend on where the address comes from, or on whether the offer has to do with the person's job?
- What does the letter have to say: who writes, a postal address, where the address was found, that it is advertising?
- How does somebody say no, how long does that have to work, and how fast does it count?
- Who counts as a person there? In some countries a firm of one owner does.

## United States · `US`

- Read: [guide of the Federal Trade Commission](https://www.ftc.gov/business-guidance/resources/can-spam-act-compliance-guide-business),
  the seven rules and the questions below them.
- Found by the tool: a yes beforehand is not asked for, and mail to businesses is no exception from the rules. Each message
  says that it is advertising, has a postal address and a way out. The way out works for 30 days, and a no counts within 10
  business days.
- Look closely at: how a letter to one person has to say that it is advertising, and laws of single states.

## United Kingdom · `GB`

- Read: [regulation 22](https://www.legislation.gov.uk/uksi/2003/2426/regulation/22) and
  [regulation 23](https://www.legislation.gov.uk/uksi/2003/2426/regulation/23) of the Privacy and Electronic Communications
  Regulations 2003, with what they say today.
- Found by the tool: regulation 22 is about individual subscribers. Paragraph 2 asks for a yes, paragraph 3 leaves customers
  out who were asked about similar products.
- Look closely at: which firms count as individual subscribers, and what data protection asks for when the address holds the
  name of a person.

## Germany · `DE`

- Read: [section 7 of the act against unfair competition](https://www.gesetze-im-internet.de/englisch_uwg/englisch_uwg.html),
  subsections 2 and 3. The German text counts.
- Found by the tool: advertising by e-mail needs an express yes beforehand, from businesses too. Subsection 3 leaves
  customers out under four conditions.
- Look closely at: nothing opens the row here. A signature says that the row is right.

## France · `FR`

- Read: [the page of the data protection authority on advertising by e-mail](https://www.cnil.fr/fr/la-prospection-commerciale-par-courrier-electronique-sms-mms-et-automate-dappel)
  and the law that it names.
- Found by the tool: people at their job may get a first letter when it has to do with their job, when they were told where
  their address is used, and when each message lets them say no. Addresses such as `contact@` belong to a company.
- Look closely at: how somebody is told when their address comes from a public page. The row stays `consent` until a person
  has answered this.

## Canada · `CA`

- Read: [the guidance of the regulator on implied consent](https://crtc.gc.ca/eng/com500/guide.htm). The page refuses tools,
  so nothing of it was read.
- Look closely at: when a published address counts as a yes, for how long, and what each message has to hold.
