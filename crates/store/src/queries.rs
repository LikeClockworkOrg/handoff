use crate::models::*;
use crate::{Result, Store, StoreError};
use rusqlite::{params, OptionalExtension, Row};

fn task_from_row(r: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        name: r.get(1)?,
        created_at: r.get(2)?,
        notes: r.get(3)?,
    })
}

fn run_from_row(r: &Row) -> rusqlite::Result<Run> {
    let status: String = r.get(5)?;
    let prereq: Option<String> = r.get(8)?;
    Ok(Run {
        id: r.get(0)?,
        task_id: r.get(1)?,
        started_at: r.get(2)?,
        ended_at: r.get(3)?,
        paused_ms: r.get(4)?,
        status: RunStatus::parse(&status).unwrap_or(RunStatus::Recording),
        notes: r.get(6)?,
        summary: r.get(7)?,
        prerequisites: prereq
            .and_then(|p| serde_json::from_str(&p).ok())
            .unwrap_or_default(),
    })
}

fn frame_from_row(r: &Row) -> rusqlite::Result<Frame> {
    let trigger: String = r.get(9)?;
    Ok(Frame {
        id: r.get(0)?,
        run_id: r.get(1)?,
        ts: r.get(2)?,
        path: r.get(3)?,
        phash: r.get(4)?,
        app: r.get(5)?,
        window_title: r.get(6)?,
        w: r.get(7)?,
        h: r.get(8)?,
        trigger: FrameTrigger::parse(&trigger).unwrap_or(FrameTrigger::Heartbeat),
        ocr_text: r.get(10)?,
        redacted: r.get::<_, i64>(11)? != 0,
        deleted: r.get::<_, i64>(12)? != 0,
        mon_x: r.get(13)?,
        mon_y: r.get(14)?,
        mon_w: r.get(15)?,
        mon_h: r.get(16)?,
    })
}

fn event_from_row(r: &Row) -> rusqlite::Result<Event> {
    Ok(Event {
        id: r.get(0)?,
        run_id: r.get(1)?,
        ts: r.get(2)?,
        kind: r.get(3)?,
        x: r.get(4)?,
        y: r.get(5)?,
        button: r.get(6)?,
        keys: r.get(7)?,
        app: r.get(8)?,
        window_title: r.get(9)?,
        payload: r.get(10)?,
    })
}

fn step_from_row(r: &Row) -> rusqlite::Result<Step> {
    Ok(Step {
        id: r.get(0)?,
        run_id: r.get(1)?,
        idx: r.get(2)?,
        started_at: r.get(3)?,
        ended_at: r.get(4)?,
        app: r.get(5)?,
        title: r.get(6)?,
        description: r.get(7)?,
        frame_id: r.get(8)?,
        confidence: r.get(9)?,
        user_edited: r.get::<_, i64>(10)? != 0,
    })
}

const RUN_COLS: &str = "id, task_id, started_at, ended_at, paused_ms, status, notes, summary, prerequisites";
const FRAME_COLS: &str = "id, run_id, ts, path, phash, app, window_title, w, h, trigger, ocr_text, \
                          redacted, deleted, mon_x, mon_y, mon_w, mon_h";
const EVENT_COLS: &str = "id, run_id, ts, kind, x, y, button, keys, app, window_title, payload";
const STEP_COLS: &str = "id, run_id, idx, started_at, ended_at, app, title, description, frame_id, confidence, user_edited";

/// Sum of a set of possibly overlapping closed intervals, with overlaps counted once.
pub fn merged_interval_ms(intervals: &mut Vec<(i64, i64)>) -> i64 {
    intervals.sort_unstable();
    let mut total = 0;
    let mut cur: Option<(i64, i64)> = None;
    for &(s, e) in intervals.iter() {
        if e <= s {
            continue;
        }
        match cur {
            Some((cs, ce)) if s <= ce => cur = Some((cs, ce.max(e))),
            Some((cs, ce)) => {
                total += ce - cs;
                cur = Some((s, e));
            }
            None => cur = Some((s, e)),
        }
    }
    if let Some((cs, ce)) = cur {
        total += ce - cs;
    }
    total
}

impl Store {
    // ---- tasks ----

    pub fn get_or_create_task(&self, name: &str, now: i64) -> Result<Task> {
        let name = name.trim();
        if let Some(t) = self
            .conn
            .query_row(
                "SELECT id, name, created_at, notes FROM task WHERE name = ?1",
                [name],
                task_from_row,
            )
            .optional()?
        {
            return Ok(t);
        }
        self.conn.execute(
            "INSERT INTO task (name, created_at) VALUES (?1, ?2)",
            params![name, now],
        )?;
        self.task(self.conn.last_insert_rowid())
    }

    pub fn task(&self, id: i64) -> Result<Task> {
        self.conn
            .query_row(
                "SELECT id, name, created_at, notes FROM task WHERE id = ?1",
                [id],
                task_from_row,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("task {id}")))
    }

    pub fn list_tasks(&self) -> Result<Vec<Task>> {
        let mut st = self
            .conn
            .prepare("SELECT id, name, created_at, notes FROM task ORDER BY name COLLATE NOCASE")?;
        let rows = st.query_map([], task_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn rename_task(&self, id: i64, name: &str) -> Result<()> {
        self.conn
            .execute("UPDATE task SET name = ?2 WHERE id = ?1", params![id, name.trim()])?;
        Ok(())
    }

    pub fn delete_task(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM task WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---- runs ----

    pub fn start_run(&self, task_id: i64, now: i64) -> Result<Run> {
        self.conn.execute(
            "INSERT INTO run (task_id, started_at) VALUES (?1, ?2)",
            params![task_id, now],
        )?;
        self.run(self.conn.last_insert_rowid())
    }

    pub fn run(&self, id: i64) -> Result<Run> {
        self.conn
            .query_row(
                &format!("SELECT {RUN_COLS} FROM run WHERE id = ?1"),
                [id],
                run_from_row,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("run {id}")))
    }

    pub fn runs_for_task(&self, task_id: i64) -> Result<Vec<Run>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {RUN_COLS} FROM run WHERE task_id = ?1 ORDER BY started_at DESC"
        ))?;
        let rows = st.query_map([task_id], run_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Any run still in `recording` status (there should be at most one).
    pub fn open_run(&self) -> Result<Option<Run>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {RUN_COLS} FROM run WHERE status = 'recording' ORDER BY started_at DESC LIMIT 1"),
                [],
                run_from_row,
            )
            .optional()?)
    }

    /// Close a run: closes any open pause at `now`, recomputes `paused_ms` from the merged
    /// pause intervals, stamps `ended_at` and moves the run to `review`.
    pub fn end_run(&mut self, run_id: i64, now: i64) -> Result<Run> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE pause SET ended_at = ?2 WHERE run_id = ?1 AND ended_at IS NULL",
            params![run_id, now],
        )?;
        let mut intervals: Vec<(i64, i64)> = {
            let mut st =
                tx.prepare("SELECT started_at, ended_at FROM pause WHERE run_id = ?1")?;
            let rows = st.query_map([run_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let paused = merged_interval_ms(&mut intervals);
        tx.execute(
            "UPDATE run SET ended_at = ?2, paused_ms = ?3, status = 'review' WHERE id = ?1",
            params![run_id, now, paused],
        )?;
        tx.commit()?;
        self.run(run_id)
    }

    pub fn set_run_status(&self, run_id: i64, status: RunStatus) -> Result<()> {
        self.conn.execute(
            "UPDATE run SET status = ?2 WHERE id = ?1",
            params![run_id, status.as_str()],
        )?;
        Ok(())
    }

    pub fn set_run_summary(
        &self,
        run_id: i64,
        summary: Option<&str>,
        prerequisites: &[String],
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE run SET summary = ?2, prerequisites = ?3 WHERE id = ?1",
            params![run_id, summary, serde_json::to_string(prerequisites).unwrap_or_default()],
        )?;
        Ok(())
    }

    pub fn delete_run(&self, run_id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM run WHERE id = ?1", [run_id])?;
        Ok(())
    }

    /// Active durations (ms) of all finalised runs of a task, newest first.
    pub fn final_durations(&self, task_id: i64) -> Result<Vec<i64>> {
        let mut st = self.conn.prepare(
            "SELECT MAX(ended_at - started_at - paused_ms, 0) FROM run \
             WHERE task_id = ?1 AND status = 'final' AND ended_at IS NOT NULL \
             ORDER BY started_at DESC",
        )?;
        let rows = st.query_map([task_id], |r| r.get::<_, i64>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- pauses ----

    pub fn start_pause(&self, run_id: i64, now: i64, reason: &str) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO pause (run_id, started_at, reason) VALUES (?1, ?2, ?3)",
            params![run_id, now, reason],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn end_pause(&self, pause_id: i64, now: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE pause SET ended_at = ?2 WHERE id = ?1 AND ended_at IS NULL",
            params![pause_id, now],
        )?;
        Ok(())
    }

    /// Add an already-closed pause (for example an idle gap the user marked) and recompute the
    /// run's `paused_ms`. Only meaningful for ended runs.
    pub fn add_closed_pause(&mut self, run_id: i64, start: i64, end: i64, reason: &str) -> Result<Run> {
        if end <= start {
            return self.run(run_id);
        }
        self.conn.execute(
            "INSERT INTO pause (run_id, started_at, ended_at, reason) VALUES (?1, ?2, ?3, ?4)",
            params![run_id, start, end, reason],
        )?;
        self.recompute_paused(run_id)
    }

    pub fn remove_pause(&mut self, run_id: i64, pause_id: i64) -> Result<Run> {
        self.conn.execute(
            "DELETE FROM pause WHERE id = ?1 AND run_id = ?2",
            params![pause_id, run_id],
        )?;
        self.recompute_paused(run_id)
    }

    /// Recompute `paused_ms` from the merged pause intervals of an ended run.
    pub fn recompute_paused(&mut self, run_id: i64) -> Result<Run> {
        let mut intervals: Vec<(i64, i64)> = {
            let mut st = self.conn.prepare(
                "SELECT started_at, ended_at FROM pause WHERE run_id = ?1 AND ended_at IS NOT NULL",
            )?;
            let rows = st.query_map([run_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let paused = merged_interval_ms(&mut intervals);
        self.conn.execute(
            "UPDATE run SET paused_ms = ?2 WHERE id = ?1 AND ended_at IS NOT NULL",
            params![run_id, paused],
        )?;
        self.run(run_id)
    }

    pub fn pauses(&self, run_id: i64) -> Result<Vec<Pause>> {
        let mut st = self.conn.prepare(
            "SELECT id, run_id, started_at, ended_at, reason FROM pause WHERE run_id = ?1 ORDER BY started_at",
        )?;
        let rows = st.query_map([run_id], |r| {
            Ok(Pause {
                id: r.get(0)?,
                run_id: r.get(1)?,
                started_at: r.get(2)?,
                ended_at: r.get(3)?,
                reason: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- frames ----

    pub fn insert_frame(&self, f: &NewFrame) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO frame (run_id, ts, path, phash, app, window_title, w, h, trigger, \
             mon_x, mon_y, mon_w, mon_h) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                f.run_id,
                f.ts,
                f.path,
                f.phash,
                f.app,
                f.window_title,
                f.w,
                f.h,
                f.trigger.as_str(),
                f.mon_x,
                f.mon_y,
                f.mon_w,
                f.mon_h
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Kept (not deleted) frames of a run in time order.
    pub fn frames(&self, run_id: i64) -> Result<Vec<Frame>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {FRAME_COLS} FROM frame WHERE run_id = ?1 AND deleted = 0 ORDER BY ts"
        ))?;
        let rows = st.query_map([run_id], frame_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn frame(&self, frame_id: i64) -> Result<Frame> {
        self.conn
            .query_row(
                &format!("SELECT {FRAME_COLS} FROM frame WHERE id = ?1"),
                [frame_id],
                frame_from_row,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("frame {frame_id}")))
    }

    pub fn frame_count(&self, run_id: i64) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM frame WHERE run_id = ?1 AND deleted = 0",
            [run_id],
            |r| r.get(0),
        )?)
    }

    pub fn set_frame_ocr(&self, frame_id: i64, text: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE frame SET ocr_text = ?2 WHERE id = ?1",
            params![frame_id, text],
        )?;
        Ok(())
    }

    /// Mark a frame as edited (blurred) and drop its OCR text, which may hold what was hidden.
    pub fn set_frame_redacted(&self, frame_id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE frame SET redacted = 1, ocr_text = NULL WHERE id = ?1",
            [frame_id],
        )?;
        Ok(())
    }

    /// Soft-delete a single frame. Returns its relative path so the caller can remove the file.
    pub fn delete_frame(&self, frame_id: i64) -> Result<Option<String>> {
        let path: Option<String> = self
            .conn
            .query_row("SELECT path FROM frame WHERE id = ?1", [frame_id], |r| r.get(0))
            .optional()?;
        self.conn
            .execute("UPDATE frame SET deleted = 1 WHERE id = ?1", [frame_id])?;
        Ok(path)
    }

    /// Soft-delete every frame and event of `app` in a run. Returns the frame paths to remove.
    pub fn purge_app(&mut self, run_id: i64, app: &str) -> Result<Vec<String>> {
        let tx = self.conn.transaction()?;
        let paths: Vec<String> = {
            let mut st = tx.prepare(
                "SELECT path FROM frame WHERE run_id = ?1 AND app = ?2 COLLATE NOCASE AND deleted = 0",
            )?;
            let rows = st.query_map(params![run_id, app], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        tx.execute(
            "UPDATE frame SET deleted = 1, ocr_text = NULL WHERE run_id = ?1 AND app = ?2 COLLATE NOCASE",
            params![run_id, app],
        )?;
        tx.execute(
            "DELETE FROM event WHERE run_id = ?1 AND app = ?2 COLLATE NOCASE",
            params![run_id, app],
        )?;
        tx.commit()?;
        Ok(paths)
    }

    pub fn apps_in_run(&self, run_id: i64) -> Result<Vec<AppUsage>> {
        let mut st = self.conn.prepare(
            "SELECT app, COUNT(*) FROM frame WHERE run_id = ?1 AND deleted = 0 \
             GROUP BY app ORDER BY COUNT(*) DESC",
        )?;
        let rows = st.query_map([run_id], |r| {
            Ok(AppUsage {
                app: r.get(0)?,
                frames: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- events ----

    pub fn insert_event(&self, e: &NewEvent) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO event (run_id, ts, kind, x, y, button, keys, app, window_title, payload) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                e.run_id,
                e.ts,
                e.kind,
                e.x,
                e.y,
                e.button,
                e.keys,
                e.app,
                e.window_title,
                e.payload
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn events(&self, run_id: i64) -> Result<Vec<Event>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {EVENT_COLS} FROM event WHERE run_id = ?1 ORDER BY ts"
        ))?;
        let rows = st.query_map([run_id], event_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- exclusions ----

    pub fn list_exclusions(&self) -> Result<Vec<Exclusion>> {
        let mut st = self
            .conn
            .prepare("SELECT id, scope, kind, pattern, mode FROM exclusion ORDER BY id")?;
        let rows = st.query_map([], |r| {
            let kind: String = r.get(2)?;
            let mode: String = r.get(4)?;
            Ok(Exclusion {
                id: r.get(0)?,
                scope: r.get(1)?,
                kind: ExclusionKind::parse(&kind).unwrap_or(ExclusionKind::App),
                pattern: r.get(3)?,
                mode: ExclusionMode::parse(&mode).unwrap_or(ExclusionMode::Pause),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_exclusion(
        &self,
        scope: &str,
        kind: ExclusionKind,
        pattern: &str,
        mode: ExclusionMode,
    ) -> Result<Exclusion> {
        self.conn.execute(
            "INSERT INTO exclusion (scope, kind, pattern, mode) VALUES (?1, ?2, ?3, ?4)",
            params![scope, kind.as_str(), pattern.trim(), mode.as_str()],
        )?;
        Ok(Exclusion {
            id: self.conn.last_insert_rowid(),
            scope: scope.to_string(),
            kind,
            pattern: pattern.trim().to_string(),
            mode,
        })
    }

    pub fn remove_exclusion(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM exclusion WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---- steps ----

    pub fn replace_steps(&mut self, run_id: i64, steps: &[NewStep]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM step WHERE run_id = ?1 AND user_edited = 0",
            [run_id],
        )?;
        for s in steps {
            tx.execute(
                "INSERT INTO step (run_id, idx, started_at, ended_at, app, title, description, frame_id, confidence) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    run_id,
                    s.idx,
                    s.started_at,
                    s.ended_at,
                    s.app,
                    s.title,
                    s.description,
                    s.frame_id,
                    s.confidence
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn steps(&self, run_id: i64) -> Result<Vec<Step>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {STEP_COLS} FROM step WHERE run_id = ?1 ORDER BY idx"
        ))?;
        let rows = st.query_map([run_id], step_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn update_step_text(&self, step_id: i64, title: &str, description: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE step SET title = ?2, description = ?3, user_edited = 1 WHERE id = ?1",
            params![step_id, title, description],
        )?;
        Ok(())
    }

    // ---- settings ----

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO setting (key, value) VALUES (?1, ?2) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        (dir, store)
    }

    fn frame(run_id: i64, ts: i64, app: &str, path: &str) -> NewFrame {
        NewFrame {
            run_id,
            ts,
            path: path.into(),
            phash: "abc".into(),
            app: app.into(),
            window_title: "t".into(),
            w: 10,
            h: 10,
            trigger: FrameTrigger::Click,
            mon_x: 0,
            mon_y: 0,
            mon_w: 100,
            mon_h: 100,
        }
    }

    #[test]
    fn migrates_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        {
            let s = Store::open(dir.path()).unwrap();
            assert_eq!(s.schema_version().unwrap(), 2);
        }
        let s = Store::open(dir.path()).unwrap();
        assert_eq!(s.schema_version().unwrap(), 2);
    }

    #[test]
    fn task_is_reused_case_insensitively() {
        let (_d, s) = store();
        let a = s.get_or_create_task("Monthly invoices", 1).unwrap();
        let b = s.get_or_create_task("monthly invoices ", 2).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(s.list_tasks().unwrap().len(), 1);
    }

    #[test]
    fn run_lifecycle_merges_overlapping_pauses() {
        let (_d, mut s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 1_000).unwrap();
        assert_eq!(run.status, RunStatus::Recording);
        assert!(s.open_run().unwrap().is_some());

        // user pause 2000-5000 overlapping an exclusion pause 4000-7000 and one left open at 9000
        let p1 = s.start_pause(run.id, 2_000, "user").unwrap();
        let p2 = s.start_pause(run.id, 4_000, "exclusion:Mail").unwrap();
        s.end_pause(p1, 5_000).unwrap();
        s.end_pause(p2, 7_000).unwrap();
        s.start_pause(run.id, 9_000, "user").unwrap();

        let run = s.end_run(run.id, 10_000).unwrap();
        assert_eq!(run.status, RunStatus::Review);
        assert_eq!(run.paused_ms, 5_000 + 1_000);
        assert_eq!(run.active_ms(), Some(9_000 - 6_000));
        assert!(s.open_run().unwrap().is_none());
        assert!(s.pauses(run.id).unwrap().iter().all(|p| p.ended_at.is_some()));

        assert!(s.final_durations(t.id).unwrap().is_empty());
        s.set_run_status(run.id, RunStatus::Final).unwrap();
        assert_eq!(s.final_durations(t.id).unwrap(), vec![3_000]);
    }

    #[test]
    fn marked_idle_gap_recomputes_paused_ms() {
        let (_d, mut s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        let run = s.end_run(run.id, 60_000).unwrap();
        assert_eq!(run.paused_ms, 0);
        let run = s.add_closed_pause(run.id, 10_000, 20_000, "idle").unwrap();
        assert_eq!(run.paused_ms, 10_000);
        let run = s.add_closed_pause(run.id, 15_000, 30_000, "idle").unwrap();
        assert_eq!(run.paused_ms, 20_000, "overlap counted once");
        let run = s.add_closed_pause(run.id, 50_000, 40_000, "idle").unwrap();
        assert_eq!(run.paused_ms, 20_000, "inverted range ignored");
        let p = s.pauses(run.id).unwrap();
        let run = s.remove_pause(run.id, p[0].id).unwrap();
        assert_eq!(run.paused_ms, 15_000);
        assert!(s.frame(999).is_err());
    }

    #[test]
    fn merged_intervals() {
        assert_eq!(merged_interval_ms(&mut vec![]), 0);
        assert_eq!(merged_interval_ms(&mut vec![(0, 10), (5, 15), (20, 25)]), 20);
        assert_eq!(merged_interval_ms(&mut vec![(10, 5)]), 0);
    }

    #[test]
    fn purge_app_soft_deletes_frames_and_removes_events() {
        let (_d, mut s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        s.insert_frame(&frame(run.id, 1, "Mail", "0001.webp")).unwrap();
        s.insert_frame(&frame(run.id, 2, "Safari", "0002.webp")).unwrap();
        s.insert_frame(&frame(run.id, 3, "mail", "0003.webp")).unwrap();
        for (ts, app) in [(1, "Mail"), (2, "Safari")] {
            s.insert_event(&NewEvent {
                run_id: run.id,
                ts,
                kind: "click".into(),
                x: Some(1),
                y: Some(1),
                button: Some("left".into()),
                keys: None,
                app: app.into(),
                window_title: String::new(),
                payload: None,
            })
            .unwrap();
        }
        let apps = s.apps_in_run(run.id).unwrap();
        assert_eq!(apps.len(), 3);

        let mut removed = s.purge_app(run.id, "MAIL").unwrap();
        removed.sort();
        assert_eq!(removed, vec!["0001.webp", "0003.webp"]);
        let kept = s.frames(run.id).unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].app, "Safari");
        assert_eq!(s.events(run.id).unwrap().len(), 1);
        assert_eq!(s.frame_count(run.id).unwrap(), 1);
    }

    #[test]
    fn exclusions_and_settings_round_trip() {
        let (_d, s) = store();
        let e = s
            .add_exclusion("global", ExclusionKind::App, " Mail ", ExclusionMode::Pause)
            .unwrap();
        assert_eq!(e.pattern, "Mail");
        let r = s
            .add_exclusion("global", ExclusionKind::TitleRegex, "(?i)payslip", ExclusionMode::Pause)
            .unwrap();
        assert_eq!(s.list_exclusions().unwrap().len(), 2);
        s.remove_exclusion(r.id).unwrap();
        let left = s.list_exclusions().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].kind, ExclusionKind::App);

        assert_eq!(s.setting("model").unwrap(), None);
        s.set_setting("model", "qwen3:4b").unwrap();
        s.set_setting("model", "qwen3:8b").unwrap();
        assert_eq!(s.setting("model").unwrap().as_deref(), Some("qwen3:8b"));
    }

    #[test]
    fn run_summary_and_frame_geometry() {
        let (_d, s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        assert!(run.summary.is_none());
        s.set_run_summary(run.id, Some("Pay the invoices"), &["VPN".into()]).unwrap();
        let run = s.run(run.id).unwrap();
        assert_eq!(run.summary.as_deref(), Some("Pay the invoices"));
        assert_eq!(run.prerequisites, vec!["VPN".to_string()]);

        let id = s.insert_frame(&frame(run.id, 1, "Safari", "0001.webp")).unwrap();
        let f = s.frame(id).unwrap();
        assert_eq!((f.mon_w, f.mon_h), (100, 100));
        assert_eq!(f.to_image_point(50, 25), Some((5, 3)));
        assert_eq!(f.to_image_point(-1, 0), None);
        s.set_frame_ocr(id, "secret").unwrap();
        s.set_frame_redacted(id).unwrap();
        let f = s.frame(id).unwrap();
        assert!(f.redacted);
        assert!(f.ocr_text.is_none());
    }

    #[test]
    fn steps_keep_user_edits_on_replace() {
        let (_d, mut s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        let step = |idx: i64, title: &str| NewStep {
            idx,
            started_at: idx * 10,
            ended_at: idx * 10 + 5,
            app: "Safari".into(),
            title: title.into(),
            description: String::new(),
            frame_id: None,
            confidence: Some(0.5),
        };
        s.replace_steps(run.id, &[step(0, "Open portal"), step(1, "Log in")])
            .unwrap();
        let steps = s.steps(run.id).unwrap();
        s.update_step_text(steps[1].id, "Sign in with SSO", "Use the staff account")
            .unwrap();
        s.replace_steps(run.id, &[step(0, "Open the portal")]).unwrap();
        let steps = s.steps(run.id).unwrap();
        assert_eq!(steps.len(), 2);
        assert!(steps.iter().any(|st| st.user_edited && st.title == "Sign in with SSO"));
        assert!(steps.iter().any(|st| !st.user_edited && st.title == "Open the portal"));
    }
}
