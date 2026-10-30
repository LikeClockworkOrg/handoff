-- Context the person adds, typed or spoken: a moment during the recording, or the span of one
-- or more steps chosen afterwards. Steps are rewritten on re-analysis, so notes are anchored
-- to time, not to step rows.
CREATE TABLE note (
  id          INTEGER PRIMARY KEY,
  run_id      INTEGER NOT NULL REFERENCES run(id) ON DELETE CASCADE,
  created_at  INTEGER NOT NULL,
  start_ts    INTEGER NOT NULL,
  end_ts      INTEGER NOT NULL,
  text        TEXT    NOT NULL,
  source      TEXT    NOT NULL DEFAULT 'typed'   -- typed | voice
);
CREATE INDEX note_run ON note(run_id, start_ts);

-- Analysis marks steps that look unrelated to the task; `keep` is the person's choice
-- (NULL: follow `detour`, 1: in the guide, 0: left out).
ALTER TABLE step ADD COLUMN detour INTEGER NOT NULL DEFAULT 0;
ALTER TABLE step ADD COLUMN keep INTEGER;
