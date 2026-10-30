-- Areas of a screenshot to blur in exports, found automatically: text recognition read a
-- personal detail or secret there (an email address, a card number). The image itself is kept,
-- so the person can undo one in Review (active = 0); exports pixelate the active ones.
CREATE TABLE frame_mask (
    id       INTEGER PRIMARY KEY,
    frame_id INTEGER NOT NULL REFERENCES frame(id) ON DELETE CASCADE,
    x        INTEGER NOT NULL,
    y        INTEGER NOT NULL,
    w        INTEGER NOT NULL,
    h        INTEGER NOT NULL,
    what     TEXT NOT NULL,
    active   INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX frame_mask_frame ON frame_mask(frame_id);
