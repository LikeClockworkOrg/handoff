-- What the person drew on a step's screenshot: a crop and boxes or arrows, in the frame's pixel
-- coordinates, drawn at export so the recording itself is never changed. JSON of
-- handoff_store::Markup; NULL when nothing was drawn.
ALTER TABLE step ADD COLUMN markup TEXT;
