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
];

impl Store {
    pub(crate) fn migrate(&mut self) -> Result<()> {
        let version: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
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
