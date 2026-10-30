-- The person's corrections of a task's procedure (merge two steps, move a run's step, leave a run
-- out as unusual), kept as operations and replayed after every build so a new run never undoes
-- them. JSON of handoff_analyze::procedure::Fix.
CREATE TABLE procedure_fix (
    id         INTEGER PRIMARY KEY,
    task_id    INTEGER NOT NULL REFERENCES task(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    json       TEXT NOT NULL
);
CREATE INDEX procedure_fix_task ON procedure_fix(task_id);
