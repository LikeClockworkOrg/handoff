-- Every procedure as built, so the Procedure screen can say what changed since an earlier one
-- ("since July: the remittance comes by email"). JSON of handoff_analyze::procedure::Procedure.
CREATE TABLE procedure_version (
    id       INTEGER PRIMARY KEY,
    task_id  INTEGER NOT NULL REFERENCES task(id) ON DELETE CASCADE,
    built_at INTEGER NOT NULL,
    json     TEXT NOT NULL
);
CREATE INDEX procedure_version_task ON procedure_version(task_id, built_at);
