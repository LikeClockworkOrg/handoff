-- One procedure per task, built from its runs (docs/plan-procedures.md). The procedure is
-- recomputed from the runs and their notes whenever asked for; this keeps the last one, written
-- by the model, so it opens instantly. JSON of handoff_analyze::procedure::Procedure.
CREATE TABLE procedure (
    task_id  INTEGER PRIMARY KEY REFERENCES task(id) ON DELETE CASCADE,
    built_at INTEGER NOT NULL,
    json     TEXT NOT NULL
);

-- Questions about a procedure the person chose to skip, so they are not asked again.
CREATE TABLE question_skip (
    task_id INTEGER NOT NULL REFERENCES task(id) ON DELETE CASCADE,
    key     TEXT NOT NULL,
    PRIMARY KEY (task_id, key)
);
