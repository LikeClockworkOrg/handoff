-- Frames may now be quick frames taken during a drag (trigger 'clip'), for a short clip. The
-- frame table's CHECK constraint is widened in migrations.rs (SQLite cannot alter a constraint;
-- the documented way for one that no existing row breaks is to edit the stored schema).
SELECT 1;
