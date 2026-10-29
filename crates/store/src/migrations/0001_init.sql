CREATE TABLE task (
  id         INTEGER PRIMARY KEY,
  name       TEXT    NOT NULL UNIQUE COLLATE NOCASE,
  created_at INTEGER NOT NULL,
  notes      TEXT    NOT NULL DEFAULT ''
);

CREATE TABLE run (
  id         INTEGER PRIMARY KEY,
  task_id    INTEGER NOT NULL REFERENCES task(id) ON DELETE CASCADE,
  started_at INTEGER NOT NULL,
  ended_at   INTEGER,
  paused_ms  INTEGER NOT NULL DEFAULT 0,
  status     TEXT    NOT NULL DEFAULT 'recording'
             CHECK (status IN ('recording', 'review', 'final')),
  notes      TEXT    NOT NULL DEFAULT ''
);
CREATE INDEX run_task ON run(task_id);

CREATE TABLE pause (
  id         INTEGER PRIMARY KEY,
  run_id     INTEGER NOT NULL REFERENCES run(id) ON DELETE CASCADE,
  started_at INTEGER NOT NULL,
  ended_at   INTEGER,
  reason     TEXT    NOT NULL
);
CREATE INDEX pause_run ON pause(run_id);

CREATE TABLE frame (
  id           INTEGER PRIMARY KEY,
  run_id       INTEGER NOT NULL REFERENCES run(id) ON DELETE CASCADE,
  ts           INTEGER NOT NULL,
  path         TEXT    NOT NULL,
  phash        TEXT    NOT NULL,
  app          TEXT    NOT NULL,
  window_title TEXT    NOT NULL,
  w            INTEGER NOT NULL,
  h            INTEGER NOT NULL,
  trigger      TEXT    NOT NULL CHECK (trigger IN ('click', 'window', 'heartbeat')),
  ocr_text     TEXT,
  redacted     INTEGER NOT NULL DEFAULT 0,
  deleted      INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX frame_run_ts ON frame(run_id, ts);

CREATE TABLE event (
  id           INTEGER PRIMARY KEY,
  run_id       INTEGER NOT NULL REFERENCES run(id) ON DELETE CASCADE,
  ts           INTEGER NOT NULL,
  kind         TEXT    NOT NULL,
  x            INTEGER,
  y            INTEGER,
  button       TEXT,
  keys         TEXT,
  app          TEXT    NOT NULL DEFAULT '',
  window_title TEXT    NOT NULL DEFAULT '',
  payload      TEXT
);
CREATE INDEX event_run_ts ON event(run_id, ts);

CREATE TABLE exclusion (
  id      INTEGER PRIMARY KEY,
  scope   TEXT NOT NULL DEFAULT 'global',
  kind    TEXT NOT NULL CHECK (kind IN ('app', 'title_regex')),
  pattern TEXT NOT NULL,
  mode    TEXT NOT NULL DEFAULT 'pause' CHECK (mode IN ('pause', 'blur'))
);

CREATE TABLE step (
  id          INTEGER PRIMARY KEY,
  run_id      INTEGER NOT NULL REFERENCES run(id) ON DELETE CASCADE,
  idx         INTEGER NOT NULL,
  started_at  INTEGER NOT NULL,
  ended_at    INTEGER NOT NULL,
  app         TEXT    NOT NULL DEFAULT '',
  title       TEXT    NOT NULL,
  description TEXT    NOT NULL DEFAULT '',
  frame_id    INTEGER REFERENCES frame(id) ON DELETE SET NULL,
  confidence  REAL,
  user_edited INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX step_run ON step(run_id, idx);

CREATE TABLE setting (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
