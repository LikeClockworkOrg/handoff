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
        detour: r.get::<_, i64>(11)? != 0,
        keep: r.get::<_, Option<i64>>(12)?.map(|k| k != 0),
        markup: r.get::<_, Option<String>>(13)?.and_then(|j| serde_json::from_str(&j).ok()),
    })
}

fn note_from_row(r: &Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: r.get(0)?,
        run_id: r.get(1)?,
        created_at: r.get(2)?,
        start_ts: r.get(3)?,
        end_ts: r.get(4)?,
        text: r.get(5)?,
        source: r.get(6)?,
    })
}

const NOTE_COLS: &str = "id, run_id, created_at, start_ts, end_ts, text, source";

const RUN_COLS: &str = "id, task_id, started_at, ended_at, paused_ms, status, notes, summary, prerequisites";
const FRAME_COLS: &str = "id, run_id, ts, path, phash, app, window_title, w, h, trigger, ocr_text, \
                          redacted, deleted, mon_x, mon_y, mon_w, mon_h";
const EVENT_COLS: &str = "id, run_id, ts, kind, x, y, button, keys, app, window_title, payload";
const STEP_COLS: &str = "id, run_id, idx, started_at, ended_at, app, title, description, frame_id, \
                         confidence, user_edited, detour, keep, markup";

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

    /// Every app with anything captured in the run: kept frames or input events. An app with
    /// clicks but no screenshot still ends up in the guide, so it is listed too.
    pub fn apps_in_run(&self, run_id: i64) -> Result<Vec<AppUsage>> {
        let mut st = self.conn.prepare(
            "SELECT app, SUM(f), SUM(e) FROM ( \
               SELECT app, 1 AS f, 0 AS e FROM frame WHERE run_id = ?1 AND deleted = 0 \
               UNION ALL \
               SELECT app, 0, 1 FROM event WHERE run_id = ?1 \
                 AND kind IN ('click', 'shortcut', 'keycount', 'typed') \
             ) WHERE app <> '' GROUP BY app COLLATE NOCASE ORDER BY SUM(f) DESC, SUM(e) DESC",
        )?;
        let rows = st.query_map([run_id], |r| {
            Ok(AppUsage {
                app: r.get(0)?,
                frames: r.get(1)?,
                events: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Number of recordings of any task, in any state.
    pub fn run_count(&self) -> Result<i64> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM run", [], |r| r.get(0))?)
    }

    /// Write a consistent copy of the database, including anything still in the WAL, to
    /// `<dest_dir>/handoff.db`. Fails if that file exists.
    pub fn copy_database_to(&self, dest_dir: &std::path::Path) -> Result<()> {
        std::fs::create_dir_all(dest_dir)?;
        let dest = dest_dir.join("handoff.db");
        self.conn
            .execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()])?;
        Ok(())
    }

    /// Apps seen in any recording, most recently seen first. Frames removed in review count
    /// too: an app someone purged is a likely candidate for an exclusion.
    pub fn recent_apps(&self, limit: usize) -> Result<Vec<String>> {
        let mut st = self.conn.prepare(
            "SELECT app FROM frame WHERE app <> '' GROUP BY app COLLATE NOCASE \
             ORDER BY MAX(ts) DESC LIMIT ?1",
        )?;
        let rows = st.query_map([limit as i64], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Window titles captured in the run, most used first.
    pub fn titles_in_run(&self, run_id: i64) -> Result<Vec<TitleUsage>> {
        let mut st = self.conn.prepare(
            "SELECT window_title, MIN(app), COUNT(*) FROM ( \
               SELECT window_title, app FROM frame WHERE run_id = ?1 AND deleted = 0 \
               UNION ALL \
               SELECT window_title, app FROM event WHERE run_id = ?1 \
             ) WHERE window_title <> '' GROUP BY window_title ORDER BY COUNT(*) DESC",
        )?;
        let rows = st.query_map([run_id], |r| {
            Ok(TitleUsage {
                title: r.get(0)?,
                app: r.get(1)?,
                count: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Blank one window title everywhere in a run, so it reaches neither the guide nor the
    /// playbook. Returns how many frames and events changed.
    pub fn clear_title(&mut self, run_id: i64, title: &str) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut n = tx.execute(
            "UPDATE frame SET window_title = '' WHERE run_id = ?1 AND window_title = ?2",
            params![run_id, title],
        )?;
        n += tx.execute(
            "UPDATE event SET window_title = '' WHERE run_id = ?1 AND window_title = ?2",
            params![run_id, title],
        )?;
        tx.commit()?;
        Ok(n)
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

    // ---- brands ----

    pub fn brands(&self) -> Result<Vec<BrandRow>> {
        let mut st = self.conn.prepare("SELECT id, name, settings, updated_at FROM brand ORDER BY name COLLATE NOCASE, id")?;
        let rows = st.query_map([], |r| Ok(BrandRow { id: r.get(0)?, name: r.get(1)?, settings: r.get(2)?, updated_at: r.get(3)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn brand(&self, id: i64) -> Result<Option<BrandRow>> {
        Ok(self
            .conn
            .query_row("SELECT id, name, settings, updated_at FROM brand WHERE id = ?1", [id], |r| {
                Ok(BrandRow { id: r.get(0)?, name: r.get(1)?, settings: r.get(2)?, updated_at: r.get(3)? })
            })
            .optional()?)
    }

    pub fn add_brand(&self, name: &str, settings: &str) -> Result<i64> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        self.conn.execute(
            "INSERT INTO brand (name, settings, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
            params![name.trim(), settings, now],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn update_brand(&self, id: i64, name: &str, settings: &str) -> Result<()> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        self.conn.execute("UPDATE brand SET name = ?2, settings = ?3, updated_at = ?4 WHERE id = ?1", params![id, name.trim(), settings, now])?;
        Ok(())
    }

    pub fn delete_brand(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM brand WHERE id = ?1", [id])?;
        if self.setting("brand")?.as_deref() == Some(id.to_string().as_str()) {
            self.set_setting("brand", "")?;
        }
        Ok(())
    }

    // ---- steps ----

    /// Write a run's steps afresh, keeping the ones the person edited: a new step that mostly
    /// covers the time of an edited one is dropped (the edited one stands for it), and the rest
    /// go in time order around the edited steps, which keep their order.
    pub fn replace_steps(&mut self, run_id: i64, steps: &[NewStep]) -> Result<()> {
        let edited: Vec<Step> = self.steps(run_id)?.into_iter().filter(|s| s.user_edited).collect();
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM step WHERE run_id = ?1 AND user_edited = 0", [run_id])?;
        let fresh: Vec<&NewStep> = steps
            .iter()
            .filter(|n| {
                let len = (n.ended_at - n.started_at).max(1);
                !edited.iter().any(|e| (n.ended_at.min(e.ended_at) - n.started_at.max(e.started_at)) * 2 > len)
            })
            .collect();
        // Each new step goes after the last edited step that started before it.
        enum Slot<'a> {
            Edited(&'a Step),
            New(&'a NewStep),
        }
        let started = |o: &Slot| match o {
            Slot::Edited(e) => e.started_at,
            Slot::New(n) => n.started_at,
        };
        let mut order: Vec<Slot> = edited.iter().map(Slot::Edited).collect();
        for n in fresh {
            let at = order.iter().rposition(|o| started(o) <= n.started_at).map(|p| p + 1).unwrap_or(0);
            order.insert(at, Slot::New(n));
        }
        for (idx, o) in order.iter().enumerate() {
            match o {
                Slot::Edited(e) => {
                    tx.execute("UPDATE step SET idx = ?2 WHERE id = ?1", params![e.id, idx as i64])?;
                }
                Slot::New(s) => {
                    tx.execute(
                        "INSERT INTO step (run_id, idx, started_at, ended_at, app, title, description, frame_id, confidence, detour) \
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                        params![
                            run_id,
                            idx as i64,
                            s.started_at,
                            s.ended_at,
                            s.app,
                            s.title,
                            s.description,
                            s.frame_id,
                            s.confidence,
                            s.detour as i64
                        ],
                    )?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Swap two steps' places in the guide. Both count as edited, so writing again keeps the order.
    pub fn swap_steps(&mut self, a: i64, b: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        let idx = |id: i64| tx.query_row("SELECT idx FROM step WHERE id = ?1", [id], |r| r.get::<_, i64>(0));
        let (ia, ib) = (idx(a)?, idx(b)?);
        tx.execute("UPDATE step SET idx = ?2, user_edited = 1 WHERE id = ?1", params![a, ib])?;
        tx.execute("UPDATE step SET idx = ?2, user_edited = 1 WHERE id = ?1", params![b, ia])?;
        tx.commit()?;
        Ok(())
    }

    /// Fold step `gone` into step `keep`: one step over both times, `keep`'s title and
    /// screenshot, both descriptions.
    pub fn merge_steps(&mut self, keep: i64, gone: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        let get = |id: i64| tx.query_row(&format!("SELECT {STEP_COLS} FROM step WHERE id = ?1"), [id], step_from_row);
        let (k, g) = (get(keep)?, get(gone)?);
        let description = [k.description.trim(), g.description.trim()]
            .into_iter()
            .filter(|d| !d.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        tx.execute(
            "UPDATE step SET started_at = ?2, ended_at = ?3, description = ?4, user_edited = 1 WHERE id = ?1",
            params![keep, k.started_at.min(g.started_at), k.ended_at.max(g.ended_at), description],
        )?;
        tx.execute("DELETE FROM step WHERE id = ?1", [gone])?;
        tx.commit()?;
        Ok(())
    }

    /// Split a step at `at` (a time inside it): the second part starts there, shows `frame_id`
    /// and comes right after the first. Returns the new step's id.
    pub fn split_step(&mut self, step_id: i64, at: i64, frame_id: Option<i64>) -> Result<i64> {
        let tx = self.conn.transaction()?;
        let s = tx.query_row(&format!("SELECT {STEP_COLS} FROM step WHERE id = ?1"), [step_id], step_from_row)?;
        if at <= s.started_at || at >= s.ended_at {
            return Err(StoreError::Invalid("A step can only be split at a screenshot inside it.".into()));
        }
        tx.execute("UPDATE step SET idx = idx + 1 WHERE run_id = ?1 AND idx > ?2", params![s.run_id, s.idx])?;
        tx.execute("UPDATE step SET ended_at = ?2, user_edited = 1 WHERE id = ?1", params![step_id, at])?;
        tx.execute(
            "INSERT INTO step (run_id, idx, started_at, ended_at, app, title, description, frame_id, confidence, detour, keep, user_edited) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '', ?7, NULL, ?8, ?9, 1)",
            params![
                s.run_id,
                s.idx + 1,
                at,
                s.ended_at,
                s.app,
                format!("{} (continued)", s.title),
                frame_id,
                s.detour as i64,
                s.keep.map(|k| k as i64)
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(id)
    }

    /// Show another screenshot for the step; what was drawn on the old one goes with it.
    pub fn set_step_frame(&self, step_id: i64, frame_id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE step SET frame_id = ?2, markup = NULL, user_edited = 1 WHERE id = ?1",
            params![step_id, frame_id],
        )?;
        Ok(())
    }

    pub fn set_step_markup(&self, step_id: i64, markup: Option<&Markup>) -> Result<()> {
        let json = markup.filter(|m| m.crop.is_some() || !m.shapes.is_empty()).map(serde_json::to_string).transpose()?;
        self.conn.execute(
            "UPDATE step SET markup = ?2, user_edited = 1 WHERE id = ?1",
            params![step_id, json],
        )?;
        Ok(())
    }

    pub fn steps(&self, run_id: i64) -> Result<Vec<Step>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {STEP_COLS} FROM step WHERE run_id = ?1 ORDER BY idx"
        ))?;
        let rows = st.query_map([run_id], step_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Put a step in the guide (`Some(true)`), leave it out (`Some(false)`) or go back to what
    /// analysis suggested (`None`).
    pub fn set_step_keep(&self, step_id: i64, keep: Option<bool>) -> Result<()> {
        self.conn.execute(
            "UPDATE step SET keep = ?2 WHERE id = ?1",
            params![step_id, keep.map(|k| k as i64)],
        )?;
        Ok(())
    }

    // ---- notes ----

    pub fn add_note(&self, run_id: i64, created_at: i64, start_ts: i64, end_ts: i64, text: &str, source: &str) -> Result<Note> {
        let (start_ts, end_ts) = (start_ts.min(end_ts), start_ts.max(end_ts));
        self.conn.execute(
            "INSERT INTO note (run_id, created_at, start_ts, end_ts, text, source) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![run_id, created_at, start_ts, end_ts, text.trim(), source],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(self.conn.query_row(
            &format!("SELECT {NOTE_COLS} FROM note WHERE id = ?1"),
            [id],
            note_from_row,
        )?)
    }

    /// Save the areas to blur on a frame: (x, y, w, h, what).
    pub fn add_frame_masks(&self, frame_id: i64, masks: &[(i32, i32, u32, u32, &str)]) -> Result<()> {
        for (x, y, w, h, what) in masks {
            self.conn.execute(
                "INSERT INTO frame_mask (frame_id, x, y, w, h, what) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![frame_id, x, y, w, h, what],
            )?;
        }
        Ok(())
    }

    /// Every blurred area of a run's frames.
    pub fn frame_masks(&self, run_id: i64) -> Result<Vec<crate::FrameMask>> {
        let mut st = self.conn.prepare(
            "SELECT m.id, m.frame_id, m.x, m.y, m.w, m.h, m.what, m.active FROM frame_mask m
             JOIN frame f ON f.id = m.frame_id WHERE f.run_id = ?1 ORDER BY m.frame_id, m.id",
        )?;
        let rows = st.query_map([run_id], |r| {
            Ok(crate::FrameMask {
                id: r.get(0)?,
                frame_id: r.get(1)?,
                x: r.get(2)?,
                y: r.get(3)?,
                w: r.get(4)?,
                h: r.get(5)?,
                what: r.get(6)?,
                active: r.get::<_, i64>(7)? != 0,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn set_frame_mask_active(&self, mask_id: i64, active: bool) -> Result<()> {
        self.conn.execute("UPDATE frame_mask SET active = ?2 WHERE id = ?1", params![mask_id, active as i64])?;
        Ok(())
    }

    /// The procedure last built for a task, as JSON, and when.
    pub fn procedure(&self, task_id: i64) -> Result<Option<(i64, String)>> {
        Ok(self
            .conn
            .query_row("SELECT built_at, json FROM procedure WHERE task_id = ?1", [task_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }

    pub fn save_procedure(&self, task_id: i64, built_at: i64, json: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO procedure (task_id, built_at, json) VALUES (?1, ?2, ?3)
             ON CONFLICT(task_id) DO UPDATE SET built_at = excluded.built_at, json = excluded.json",
            rusqlite::params![task_id, built_at, json],
        )?;
        Ok(())
    }

    /// Search task names, steps, notes and screen text for every word of `query` (any case).
    /// At most `limit` hits of each kind, the most recent runs first.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let words: Vec<String> = query
            .split_whitespace()
            .map(|w| w.to_lowercase())
            .filter(|w| w.chars().count() >= 2)
            .take(6)
            .collect();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        // Each word must be in the field: `lower(field) LIKE ?` once per word, escaped.
        let like = |field: &str| words.iter().map(|_| format!("lower({field}) LIKE ? ESCAPE '\\'")).collect::<Vec<_>>().join(" AND ");
        let params: Vec<String> = words
            .iter()
            .map(|w| format!("%{}%", w.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")))
            .collect();
        let mut out = Vec::new();
        let mut run = |sql: String, kind: &'static str| -> Result<()> {
            let mut st = self.conn.prepare(&sql)?;
            let rows = st.query_map(rusqlite::params_from_iter(params.iter()), |r| {
                Ok(SearchHit {
                    task_id: r.get(0)?,
                    task_name: r.get(1)?,
                    run_id: r.get(2)?,
                    run_started_at: r.get(3)?,
                    kind,
                    step_idx: r.get(4)?,
                    text: r.get(5)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
            Ok(())
        };
        run(
            format!("SELECT t.id, t.name, NULL, NULL, NULL, t.name FROM task t WHERE {} ORDER BY t.name LIMIT {limit}", like("t.name")),
            "task",
        )?;
        run(
            format!(
                "SELECT t.id, t.name, r.id, r.started_at, s.idx, s.title || '. ' || s.description FROM step s \
                 JOIN run r ON r.id = s.run_id JOIN task t ON t.id = r.task_id \
                 WHERE {} ORDER BY r.started_at DESC, s.idx LIMIT {limit}",
                like("s.title || ' ' || s.description")
            ),
            "step",
        )?;
        run(
            format!(
                "SELECT t.id, t.name, r.id, r.started_at, NULL, n.text FROM note n \
                 JOIN run r ON r.id = n.run_id JOIN task t ON t.id = r.task_id \
                 WHERE {} ORDER BY r.started_at DESC LIMIT {limit}",
                like("n.text")
            ),
            "note",
        )?;
        // Screen text: one hit per run, its first matching screenshot.
        run(
            format!(
                "SELECT t.id, t.name, r.id, r.started_at, NULL, f.ocr_text FROM frame f \
                 JOIN run r ON r.id = f.run_id JOIN task t ON t.id = r.task_id \
                 WHERE f.deleted = 0 AND f.ocr_text IS NOT NULL AND {} \
                 GROUP BY r.id HAVING f.ts = MIN(f.ts) ORDER BY r.started_at DESC LIMIT {limit}",
                like("f.ocr_text")
            ),
            "screen",
        )?;
        Ok(out)
    }

    /// Mark a run as made while following the guide in `guide_dir`.
    pub fn set_run_follow(&self, run_id: i64, guide_dir: &str, guide_title: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO run_follow (run_id, guide_dir, guide_title) VALUES (?1, ?2, ?3)",
            params![run_id, guide_dir, guide_title],
        )?;
        Ok(())
    }

    /// The guide a run was made following, as (folder, title).
    pub fn run_follow(&self, run_id: i64) -> Result<Option<(String, String)>> {
        Ok(self
            .conn
            .query_row("SELECT guide_dir, guide_title FROM run_follow WHERE run_id = ?1", [run_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }

    /// Keep a built procedure as a version; the twenty most recent per task are kept.
    pub fn add_procedure_version(&self, task_id: i64, built_at: i64, json: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO procedure_version (task_id, built_at, json) VALUES (?1, ?2, ?3)",
            params![task_id, built_at, json],
        )?;
        self.conn.execute(
            "DELETE FROM procedure_version WHERE task_id = ?1 AND id NOT IN \
             (SELECT id FROM procedure_version WHERE task_id = ?1 ORDER BY built_at DESC, id DESC LIMIT 20)",
            [task_id],
        )?;
        Ok(())
    }

    /// The task's procedure versions as (id, built_at, JSON), newest first.
    pub fn procedure_versions(&self, task_id: i64) -> Result<Vec<(i64, i64, String)>> {
        let mut st = self
            .conn
            .prepare("SELECT id, built_at, json FROM procedure_version WHERE task_id = ?1 ORDER BY built_at DESC, id DESC")?;
        let rows = st.query_map([task_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Keep a correction of the task's procedure (JSON); returns its id.
    pub fn add_procedure_fix(&self, task_id: i64, created_at: i64, json: &str) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO procedure_fix (task_id, created_at, json) VALUES (?1, ?2, ?3)",
            rusqlite::params![task_id, created_at, json],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// The task's procedure corrections as (id, JSON), in the order they were made.
    pub fn procedure_fixes(&self, task_id: i64) -> Result<Vec<(i64, String)>> {
        let mut st = self.conn.prepare("SELECT id, json FROM procedure_fix WHERE task_id = ?1 ORDER BY id")?;
        let rows = st.query_map([task_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_procedure_fix(&self, task_id: i64, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM procedure_fix WHERE task_id = ?1 AND id = ?2", [task_id, id])?;
        Ok(())
    }

    pub fn skip_question(&self, task_id: i64, key: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO question_skip (task_id, key) VALUES (?1, ?2)",
            rusqlite::params![task_id, key],
        )?;
        Ok(())
    }

    pub fn skipped_questions(&self, task_id: i64) -> Result<Vec<String>> {
        let mut st = self.conn.prepare("SELECT key FROM question_skip WHERE task_id = ?1")?;
        let rows = st.query_map([task_id], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn notes(&self, run_id: i64) -> Result<Vec<Note>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {NOTE_COLS} FROM note WHERE run_id = ?1 ORDER BY start_ts, id"
        ))?;
        let rows = st.query_map([run_id], note_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn update_note(&self, note_id: i64, text: &str) -> Result<()> {
        self.conn.execute("UPDATE note SET text = ?2 WHERE id = ?1", params![note_id, text.trim()])?;
        Ok(())
    }

    pub fn delete_note(&self, note_id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM note WHERE id = ?1", [note_id])?;
        Ok(())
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
            assert_eq!(s.schema_version().unwrap(), 11);
        }
        let s = Store::open(dir.path()).unwrap();
        assert_eq!(s.schema_version().unwrap(), 11);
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

    fn click(run_id: i64, ts: i64, app: &str, title: &str) -> NewEvent {
        NewEvent {
            run_id,
            ts,
            kind: "click".into(),
            x: Some(1),
            y: Some(1),
            button: Some("left".into()),
            keys: None,
            app: app.into(),
            window_title: title.into(),
            payload: None,
        }
    }

    #[test]
    fn apps_with_only_input_are_listed() {
        let (_d, s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        s.insert_frame(&frame(run.id, 1, "Safari", "0001.webp")).unwrap();
        s.insert_event(&click(run.id, 2, "Safari", "Portal")).unwrap();
        s.insert_event(&click(run.id, 3, "TextEdit", "notes.txt")).unwrap();
        let apps = s.apps_in_run(run.id).unwrap();
        assert_eq!(apps.len(), 2);
        assert_eq!((apps[0].app.as_str(), apps[0].frames, apps[0].events), ("Safari", 1, 1));
        assert_eq!((apps[1].app.as_str(), apps[1].frames, apps[1].events), ("TextEdit", 0, 1));
    }

    #[test]
    fn titles_are_listed_and_can_be_cleared() {
        let (_d, mut s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        let mut f = frame(run.id, 1, "TextEdit", "0001.webp");
        f.window_title = "payroll-jane.txt".into();
        s.insert_frame(&f).unwrap();
        s.insert_event(&click(run.id, 2, "TextEdit", "payroll-jane.txt")).unwrap();
        s.insert_event(&click(run.id, 3, "Safari", "Portal")).unwrap();
        let titles = s.titles_in_run(run.id).unwrap();
        assert_eq!(titles[0].title, "payroll-jane.txt");
        assert_eq!(titles[0].count, 2);

        assert_eq!(s.clear_title(run.id, "payroll-jane.txt").unwrap(), 2);
        let titles = s.titles_in_run(run.id).unwrap();
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].title, "Portal");
        assert!(s.frames(run.id).unwrap()[0].window_title.is_empty());
    }

    #[test]
    fn database_copy_has_the_same_runs() {
        let (_d, s) = store();
        let t = s.get_or_create_task("Invoices", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        s.insert_frame(&frame(run.id, 1, "Safari", "0001.webp")).unwrap();
        s.start_run(t.id, 10).unwrap();
        assert_eq!(s.run_count().unwrap(), 2);

        let dest = tempfile::tempdir().unwrap();
        s.copy_database_to(dest.path()).unwrap();
        let copy = Store::open(dest.path()).unwrap();
        assert_eq!(copy.run_count().unwrap(), 2);
        assert_eq!(copy.frames(run.id).unwrap().len(), 1);
        assert!(s.copy_database_to(dest.path()).is_err(), "never overwrites");
    }

    #[test]
    fn recent_apps_are_newest_first_and_deduplicated() {
        let (_d, s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        for (ts, app) in [(1, "Mail"), (2, "Safari"), (3, "mail"), (4, ""), (5, "Finder")] {
            s.insert_frame(&frame(run.id, ts, app, &format!("{ts:04}.webp"))).unwrap();
        }
        let apps = s.recent_apps(10).unwrap();
        assert_eq!(apps.len(), 3);
        assert_eq!(apps[0], "Finder");
        assert!(apps[1].eq_ignore_ascii_case("mail"));
        assert_eq!(apps[2], "Safari");
        assert_eq!(s.recent_apps(1).unwrap(), vec!["Finder".to_string()]);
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
        assert_eq!(apps.len(), 2, "Mail and mail are one app, as purge treats them");
        assert_eq!((apps[0].frames, apps[0].events), (2, 1));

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
            detour: idx == 1,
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

    #[test]
    fn detours_are_left_out_unless_kept() {
        let (_d, mut s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        let step = |idx: i64, detour: bool| NewStep {
            idx,
            started_at: idx,
            ended_at: idx + 1,
            app: "Safari".into(),
            title: format!("Step {idx}"),
            description: String::new(),
            frame_id: None,
            confidence: None,
            detour,
        };
        s.replace_steps(run.id, &[step(0, false), step(1, true)]).unwrap();
        let steps = s.steps(run.id).unwrap();
        assert!(steps[0].included() && !steps[1].included());
        s.set_step_keep(steps[1].id, Some(true)).unwrap();
        s.set_step_keep(steps[0].id, Some(false)).unwrap();
        let steps = s.steps(run.id).unwrap();
        assert!(!steps[0].included() && steps[1].included());
        s.set_step_keep(steps[1].id, None).unwrap();
        assert!(!s.steps(run.id).unwrap()[1].included(), "back to the suggestion");
    }

    #[test]
    fn notes_round_trip_and_cover_their_span() {
        let (_d, s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        let moment = s.add_note(run.id, 1, 500, 500, " Only approve if the PO matches ", "voice").unwrap();
        assert_eq!(moment.text, "Only approve if the PO matches");
        assert!(moment.covers(400, 600) && !moment.covers(600, 700));
        let span = s.add_note(run.id, 2, 900, 100, "Monthly, before the 5th", "typed").unwrap();
        assert_eq!((span.start_ts, span.end_ts), (100, 900), "ordered");
        assert_eq!(s.notes(run.id).unwrap().len(), 2);
        s.update_note(moment.id, "Check the PO first").unwrap();
        s.delete_note(span.id).unwrap();
        let notes = s.notes(run.id).unwrap();
        assert_eq!(notes, vec![Note { text: "Check the PO first".into(), ..moment }]);
        s.delete_run(run.id).unwrap();
        assert!(s.notes(run.id).unwrap().is_empty(), "deleted with the run");
    }

    #[test]
    fn procedure_fixes_keep_their_order_and_go_with_the_task() {
        let (_d, s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let a = s.add_procedure_fix(t.id, 1, r#"{"kind":"exclude_run","run":3}"#).unwrap();
        let b = s.add_procedure_fix(t.id, 2, r#"{"kind":"merge","a":1,"b":2}"#).unwrap();
        assert_eq!(s.procedure_fixes(t.id).unwrap().iter().map(|f| f.0).collect::<Vec<_>>(), [a, b]);
        s.delete_procedure_fix(t.id, a).unwrap();
        assert_eq!(s.procedure_fixes(t.id).unwrap(), [(b, r#"{"kind":"merge","a":1,"b":2}"#.to_string())]);
    }

    fn three_steps(s: &mut Store) -> (i64, Vec<Step>) {
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        let step = |idx: i64, title: &str| NewStep {
            idx,
            started_at: idx * 10_000,
            ended_at: idx * 10_000 + 9_000,
            app: "Safari".into(),
            title: title.into(),
            description: format!("{title}."),
            frame_id: None,
            confidence: None,
            detour: false,
        };
        s.replace_steps(run.id, &[step(0, "Open"), step(1, "Approve"), step(2, "Save")]).unwrap();
        (run.id, s.steps(run.id).unwrap())
    }

    #[test]
    fn writing_again_does_not_repeat_an_edited_step() {
        let (_d, mut s) = store();
        let (run, steps) = three_steps(&mut s);
        s.update_step_text(steps[1].id, "Approve the invoice", "Check the PO first.").unwrap();
        s.swap_steps(steps[1].id, steps[2].id).unwrap(); // the person wants Save before Approve
        // The model writes the same three again.
        let again: Vec<NewStep> = steps
            .iter()
            .map(|st| NewStep {
                idx: st.idx,
                started_at: st.started_at,
                ended_at: st.ended_at,
                app: st.app.clone(),
                title: format!("{} (new)", st.title),
                description: String::new(),
                frame_id: None,
                confidence: None,
                detour: false,
            })
            .collect();
        s.replace_steps(run, &again).unwrap();
        let titles: Vec<String> = s.steps(run).unwrap().into_iter().map(|st| st.title).collect();
        assert_eq!(titles, ["Open (new)", "Save", "Approve the invoice"], "edited steps stand, in their order");
    }

    #[test]
    fn steps_merge_split_and_take_another_screenshot() {
        let (_d, mut s) = store();
        let (run, steps) = three_steps(&mut s);
        s.merge_steps(steps[0].id, steps[1].id).unwrap();
        let after = s.steps(run).unwrap();
        assert_eq!(after.len(), 2);
        assert_eq!((after[0].started_at, after[0].ended_at), (0, 19_000));
        assert_eq!(after[0].description, "Open. Approve.");
        let f7 = s.insert_frame(&frame(run, 12_000, "Safari", "0007.webp")).unwrap();
        let f9 = s.insert_frame(&frame(run, 25_000, "Safari", "0009.webp")).unwrap();
        let new = s.split_step(after[0].id, 12_000, Some(f7)).unwrap();
        let after = s.steps(run).unwrap();
        assert_eq!(after.iter().map(|st| st.title.as_str()).collect::<Vec<_>>(), ["Open", "Open (continued)", "Save"]);
        assert_eq!((after[1].id, after[1].started_at, after[1].frame_id), (new, 12_000, Some(f7)));
        assert_eq!(after[0].ended_at, 12_000);
        assert!(s.split_step(after[2].id, 5, None).is_err(), "outside the step");
        let markup = Markup {
            crop: Some(Area { x: 10, y: 20, w: 300, h: 200 }),
            shapes: vec![Shape { kind: ShapeKind::Arrow, x1: 0, y1: 0, x2: 50, y2: 60 }],
        };
        s.set_step_markup(after[2].id, Some(&markup)).unwrap();
        assert_eq!(s.steps(run).unwrap()[2].markup.as_ref(), Some(&markup));
        s.set_step_frame(after[2].id, f9).unwrap();
        let st = &s.steps(run).unwrap()[2];
        assert_eq!((st.frame_id, st.markup.is_none(), st.user_edited), (Some(f9), true, true), "drawing went with the old screenshot");
    }

    #[test]
    fn procedure_versions_keep_the_twenty_newest() {
        let (_d, s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        for i in 0..25 {
            s.add_procedure_version(t.id, i, &format!("{{\"v\":{i}}}")).unwrap();
        }
        let v = s.procedure_versions(t.id).unwrap();
        assert_eq!(v.len(), 20);
        assert_eq!((v[0].1, v[19].1), (24, 5), "newest first");
    }

    #[test]
    fn search_finds_every_word_in_tasks_steps_notes_and_screens() {
        let (_d, mut s) = store();
        let t = s.get_or_create_task("Monthly supplier invoices", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        s.replace_steps(
            run.id,
            &[NewStep {
                idx: 0,
                started_at: 0,
                ended_at: 10,
                app: "Safari".into(),
                title: "Approve the invoice".into(),
                description: "In the Supplier Portal.".into(),
                frame_id: None,
                confidence: None,
                detour: false,
            }],
        )
        .unwrap();
        s.add_note(run.id, 1, 0, 10, "Only when the PO matches 100%", "typed").unwrap();
        let f = s.insert_frame(&frame(run.id, 5, "Safari", "0001.webp")).unwrap();
        s.set_frame_ocr(f, "Remittance advice\nSupplier Portal").unwrap();
        let kinds = |q: &str| s.search(q, 10).unwrap().iter().map(|h| h.kind).collect::<Vec<_>>();
        assert_eq!(kinds("supplier PORTAL"), ["step", "screen"], "every word, any case");
        assert_eq!(kinds("supplier"), ["task", "step", "screen"]);
        assert_eq!(kinds("100%"), ["note"], "a % is a character, not a wildcard");
        assert_eq!(kinds("10%"), Vec::<&str>::new());
        assert!(s.search(" a ", 10).unwrap().is_empty(), "too short to search for");
        let hit = &s.search("approve", 10).unwrap()[0];
        assert_eq!((hit.run_id, hit.step_idx, hit.task_name.as_str()), (Some(run.id), Some(0), "Monthly supplier invoices"));
    }

    #[test]
    fn brands_are_kept_and_the_default_forgotten_when_deleted() {
        let (_d, s) = store();
        let a = s.add_brand(" Acme ", r##"{"accent":"#0a7c3e"}"##).unwrap();
        let b = s.add_brand("Beta", "{}").unwrap();
        assert_eq!(s.brands().unwrap().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), vec!["Acme", "Beta"]);
        s.update_brand(a, "Acme Ltd", r##"{"accent":"#111111"}"##).unwrap();
        assert_eq!(s.brand(a).unwrap().unwrap().settings, r##"{"accent":"#111111"}"##);
        s.set_setting("brand", &a.to_string()).unwrap();
        s.delete_brand(b).unwrap();
        assert_eq!(s.setting("brand").unwrap().as_deref(), Some(a.to_string().as_str()), "another brand's delete leaves the default");
        s.delete_brand(a).unwrap();
        assert_eq!(s.setting("brand").unwrap().as_deref(), Some(""), "deleting the default goes back to Handoff's look");
        assert!(s.brand(a).unwrap().is_none());
    }

    #[test]
    fn a_run_remembers_the_guide_it_followed() {
        let (_d, s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        assert_eq!(s.run_follow(run.id).unwrap(), None);
        s.set_run_follow(run.id, "/guides/pay", "Pay invoices").unwrap();
        assert_eq!(s.run_follow(run.id).unwrap(), Some(("/guides/pay".into(), "Pay invoices".into())));
        s.delete_run(run.id).unwrap();
        assert_eq!(s.run_follow(run.id).unwrap(), None, "goes with the run");
    }

    #[test]
    fn clip_frames_are_kept() {
        let (_d, s) = store();
        let t = s.get_or_create_task("x", 0).unwrap();
        let run = s.start_run(t.id, 0).unwrap();
        let mut f = frame(run.id, 5, "Safari", "0001.webp");
        f.trigger = FrameTrigger::Clip;
        s.insert_frame(&f).unwrap();
        assert_eq!(s.frames(run.id).unwrap()[0].trigger, FrameTrigger::Clip);
        // Other values are still refused by the constraint.
        assert!(s.conn.execute("UPDATE frame SET trigger = 'other' WHERE path = '0001.webp'", []).is_err());
    }
}
