ALTER TABLE run ADD COLUMN summary TEXT;
ALTER TABLE run ADD COLUMN prerequisites TEXT;

-- Monitor rectangle (in the OS's global coordinate space) the frame was captured from, so
-- click positions can be mapped onto the image.
ALTER TABLE frame ADD COLUMN mon_x INTEGER NOT NULL DEFAULT 0;
ALTER TABLE frame ADD COLUMN mon_y INTEGER NOT NULL DEFAULT 0;
ALTER TABLE frame ADD COLUMN mon_w INTEGER NOT NULL DEFAULT 0;
ALTER TABLE frame ADD COLUMN mon_h INTEGER NOT NULL DEFAULT 0;
