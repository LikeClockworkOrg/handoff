use crate::{Result, Store};

const MIGRATIONS: &[&str] = &[
    include_str!("migrations/0001_init.sql"),
    include_str!("migrations/0002_steps_and_monitors.sql"),
    include_str!("migrations/0003_notes_and_detours.sql"),
    include_str!("migrations/0004_procedures.sql"),
    include_str!("migrations/0005_frame_masks.sql"),
    include_str!("migrations/0006_procedure_fixes.sql"),
    include_str!("migrations/0007_step_markup.sql"),
    include_str!("migrations/0008_procedure_versions.sql"),
    include_str!("migrations/0009_run_follow.sql"),
    include_str!("migrations/0010_clip_frames.sql"),
    include_str!("migrations/0011_brands.sql"),
];

/// Migration 10: allow the frame trigger 'clip'. Widening a CHECK constraint breaks no row, so
/// the stored schema is edited in place, as SQLite documents for such changes
/// (https://sqlite.org/lang_altertable.html#otheralter), and the schema version bumped.
fn allow_clip_frames(tx: &rusqlite::Transaction) -> Result<()> {
    let version: i64 = tx.query_row("PRAGMA schema_version", [], |r| r.get(0))?;
    tx.execute_batch("PRAGMA writable_schema = ON")?;
    tx.execute(
        "UPDATE sqlite_master SET sql = replace(sql, \
         'trigger IN (''click'', ''window'', ''heartbeat'')', 'trigger IN (''click'', ''window'', ''heartbeat'', ''clip'')') \
         WHERE type = 'table' AND name = 'frame'",
        [],
    )?;
    tx.pragma_update(None, "schema_version", version + 1)?;
    tx.execute_batch("PRAGMA writable_schema = OFF")?;
    let sql: String = tx.query_row("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'frame'", [], |r| r.get(0))?;
    if !sql.contains("'clip'") {
        return Err(crate::StoreError::Invalid("could not allow clip frames in the frame table".into()));
    }
    Ok(())
}

impl Store {
    pub(crate) fn migrate(&mut self) -> Result<()> {
        let version: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?;
        // Migration 10 edits the stored schema: keep a copy of an existing database first.
        if (1..10).contains(&version) {
            let copy = self.data_dir.join(format!("handoff-before-migration-10-v{version}.db"));
            if !copy.exists() {
                self.conn.execute("VACUUM INTO ?1", [copy.display().to_string()])?;
                tracing::info!(copy = %copy.display(), "database copied before migration 10");
            }
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            if i + 1 == 10 {
                allow_clip_frames(&tx)?;
            }
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
            if i + 1 == 10 {
                let ok: String = self.conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
                if ok != "ok" {
                    return Err(crate::StoreError::Invalid(format!("database check after migration 10: {ok}")));
                }
            }
            tracing::info!(version = i + 1, "applied migration");
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }
}
