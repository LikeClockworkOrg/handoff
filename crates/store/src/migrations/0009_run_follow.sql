-- A recording made while following an exported guide, to check the guide against: the guide's
-- folder and title. One row per such run.
CREATE TABLE run_follow (
    run_id      INTEGER PRIMARY KEY REFERENCES run(id) ON DELETE CASCADE,
    guide_dir   TEXT NOT NULL,
    guide_title TEXT NOT NULL
);
