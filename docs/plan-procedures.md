# Plan: one procedure from many runs

Status: phase 1 built in M4 (alignment, core, conditional and alternative steps, timing, the
Procedure screen, questions about conditions and alternatives, export). Of phase 2, corrections
are built (merge, move, leave a run out, undo, kept across rebuilds); questions about waits and
unclear steps and phase 3 are to come.

## The idea

Today each recording (run) becomes its own guide. But a task is rarely done the same way twice:
one month an invoice needs a second approver, another month the portal is down and the
remittance comes by email, sometimes a step is skipped because nothing changed. A guide written
from one run teaches one path and hides the others.

Recording the same task several times under the same name (which already gives "usually takes
14 min, 5 runs") should build up **one procedure**: the steps every run shares, the steps only
some runs have and *when* they happen, the alternatives where runs go different ways, and how
long each part takes. The person taking over gets the whole task, not one afternoon of it, and
an agent gets a playbook with its branches.

## What the procedure shows

```
Monthly supplier invoices                    usually 14 min (9 to 22), 5 runs
 1. Open the Supplier Portal invoices        5 of 5 runs · 1 min
 2. Approve each invoice                     5 of 5 runs · 3 min
    ├ Ask Finance for a second approval      2 of 5 runs · when? "invoices over £500"  (from a note)
 3. Download the remittance                  4 of 5 runs · 1 min
    └ or: Save the remittance from email     1 of 5 runs · "portal was down" (asked)
 4. Record it in the ledger, Cmd+S           5 of 5 runs · 2 min
    Sometimes left out: checking the bank feed (2 of 5 runs, after step 4)
```

- **Core steps**: in (nearly) every run.
- **Conditional steps**: in some runs, with the condition that makes the difference, taken from
  notes or asked for ("ask why", below), never invented.
- **Alternatives**: at the same point, different runs did different things (portal or email).
- **Order**: the usual order; where runs disagree, the procedure says the order did not matter or
  asks.
- **Per-step timing** over the runs that had the step, so "usually takes" breaks down.

## How it is built

### 1. Comparable steps

Each run is already split into steps (`step` rows: app, window title, clicks, shortcuts, screen
text, the model's title and description, notes). For each step compute a **signature** that is
stable between runs and blind to what changes every time:

- the app, and the window title with numbers, dates, amounts and ids replaced by placeholders
  ("Invoice 1042 – Supplier Portal" → "Invoice # – Supplier Portal");
- the controls clicked (from the accessibility targets: `button "Approve invoice #"`) and the
  shortcuts;
- the most distinctive words of the screen text and the model's title.

Two steps are compared with a weighted similarity (app must match; title tokens, click targets
and text words by overlap). No embeddings, no network: it stays local and explainable ("matched
because both click Approve invoice in Supplier Portal").

### 2. Aligning runs

Runs are sequences of steps, so this is sequence alignment: align each run against the procedure
built so far (Needleman–Wunsch with the step similarity as score and a gap cost), starting from
the run that is most like the others. Each column of the alignment becomes a **procedure step**
with the runs that have it. Columns that occur in every run are core, the others conditional; two
or more columns that fill the same gap in different runs are alternatives. Detours (already left
out per run) stay out.

The person can correct it: merge two procedure steps, split one, move a run's step to another
column, or mark a run as unusual so it does not shape the procedure (it still counts for timing).
Corrections are stored and survive recomputing.

### 3. Writing it

For each procedure step the local model gets the matched run steps (titles, descriptions, click
targets, screen text, notes) and writes one instruction that covers them, with the variable parts
named ("the invoice number", not "1042"). For conditional steps and alternatives it gets the
differences between the runs that have the step and those that do not (notes, window titles,
screen text near the decision) and may only propose a condition that is in that material; anything
else becomes a question. The same grounding check as today rejects names and numbers that are not
in the recording.

### 4. Asking why

After a recording, and when a procedure changes, Handoff asks a few short questions in Review,
each answerable by typing or speaking (answers become notes on the step, which already outrank
the screen for the model):

- **Conditions**: "In 2 of 5 runs you asked Finance for a second approval. When do you do that?"
- **Alternatives**: "Usually you download the remittance from the portal; on 14 May you saved it
  from an email. Why?"
- **Unexplained waits**: "You waited 3 minutes on the Approvals page. What were you checking?"
- **Steps without a why**: the model marks steps whose purpose it cannot tell from the screen
  (it is asked for a confidence) and the most important few get "Why is this done?".

At most five questions at a time, the most valuable first (conditions over waits over the rest);
any can be skipped, and a skipped question is not asked again for that run.

## Data model

```
procedure        id, task_id, built_at, model, summary
procedure_step   id, procedure_id, idx, kind (core | conditional | alternative), group_id,
                 title, description, condition, condition_source (note | answer | model),
                 median_ms, user_edited
procedure_match  procedure_step_id, step_id                 <- which run steps formed it
procedure_fix    id, task_id, action (merge | split | move | exclude_run), payload (JSON)
question         id, run_id, procedure_step_id?, kind, text, answer_note_id?, skipped, created_at
```

`procedure_fix` keeps the person's corrections as operations, replayed after each rebuild, so a
new run never loses them.

## Screens and export

- **Library → task → Procedure**: the procedure above, the runs it was built from (with "left
  out as unusual"), and Rebuild. Each step opens the matching run steps' screenshots side by side.
- **Review → Questions** after a recording of a task with two or more runs.
- **Export** of a task (not only of a run): `guide.html` and `guide.md` with core steps, "When …"
  boxes for conditional steps and "Either … or …" for alternatives; `playbook.json` gains
  `procedure.steps[]` with `occurs_in`, `of_runs`, `condition` and `alternatives[]`, each with the
  run steps' click targets, so an agent can follow a branch.

## Phases

1. **Phase 1 (M4)**: signatures, alignment, core/conditional/alternative, per-step timing, the
   Procedure view (read-only), task export with branches. Questions for conditions and
   alternatives.
2. **Phase 2**: corrections (merge, split, move, exclude run), questions for waits and unclear
   steps, the model's confidence.
3. **Phase 3**: procedure versions (what changed since last quarter), and checking a new run
   against the procedure ("you skipped step 3: on purpose?").

## Open questions

- How many runs before a procedure is worth showing? Proposal: from 2, labelled "from 2 runs".
- Should a step seen in 1 of 10 runs appear at all? Proposal: under "Sometimes" with its run,
  never in the main path.
- Runs recorded months apart may reflect a changed process: phase 3's versions answer that;
  until then, the most recent runs weigh more when they disagree.

# Other features worth planning

Superseded by [plan-next.md](plan-next.md), which orders what is left; kept for the record.

In order of value for the person handing over and for privacy:

1. **Automatic redaction in screenshots** (built). Vision (macOS) and ocrs give the boxes of the text they
   read; boxes holding an email address, card or account number, or a field labelled password
   are blurred in the exported images automatically, shown in Review to keep or undo. Today
   redaction covers text only and images rely on the hide-area tool.
2. **Pause on password fields.** When the focused control is a secure text field (the
   accessibility role says so on macOS and Windows), recording pauses by itself, like an excluded
   window. No screenshot of a login form with a password being typed.
3. **Handover pack** (built). Pick the tasks someone is taking over and export one pack: an index with
   each task's usual time and how often it is done (cadence from the run dates: "monthly, last
   done 3 Oct"), the apps and accounts each needs (from prerequisites), then each procedure.
4. **Check a guide by following it.** An agent (or a person) follows `playbook.json` on a test
   account while Handoff records; the run is compared with the procedure and the gaps become
   questions: the guide's own test.
5. **Windows click targets** through UI Automation, as macOS has through accessibility, so the
   Windows guide names controls rather than coordinates.
6. **Publish where people read**: export to Confluence, Notion, SharePoint or Google Docs, and a
   PDF; the single-file `guide.html` covers email today.
7. **Search and reuse**: search across all tasks and procedures ("where do I use the Supplier
   Portal?"), so a successor finds the right guide.
8. **Short clips** for a step that a still cannot show (a drag, a menu path): a few seconds of
   frames as a looping image in the guide.
