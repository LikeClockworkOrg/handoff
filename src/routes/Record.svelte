<script lang="ts">
  import { onMount } from "svelte";
  import {
    api,
    onStatus,
    onRecordingFinished,
    onRecordingStarted,
    onNoteAdded,
    onTrayError,
    clock,
    humanize,
    errorText,
    type RecordingInfo,
    type StatusEvent,
    type RunSummary,
    type TaskSummary,
  } from "../lib/api";
  import { nav } from "../lib/nav.svelte";
  import ConfirmButton from "../lib/ConfirmButton.svelte";
  import StorageNotice from "../lib/StorageNotice.svelte";
  import NoteComposer from "../lib/NoteComposer.svelte";
  import { openReview } from "../lib/nav.svelte";

  let taskName = $state("");
  let tasks = $state<TaskSummary[]>([]);
  let info = $state<RecordingInfo | null>(null);
  let status = $state<StatusEvent | null>(null);
  let finished = $state<RunSummary | null>(null);
  let error = $state("");
  let busy = $state(false);
  let storageMissing = $state<string | null>(null);
  let crashed = $state(false);
  let noting = $state(false);
  let notesSaved = $state(0);

  // The count follows `note-added`, which also covers notes from the menu bar's note window.
  async function saveNote(text: string, source: "typed" | "voice") {
    await api.addNoteNow(text, source);
    noting = false;
  }
  // What the next recording will keep, shown beside the Record button.
  let privacy = $state<{ typed: boolean; excluded: number } | null>(null);

  const known = $derived(
    tasks.find((t) => t.task.name.toLowerCase() === taskName.trim().toLowerCase()) ?? null,
  );
  let now = $state(Date.now());
  let statusAt = $state(Date.now());

  const recordingNow = $derived(status?.state === "recording");
  const paused = $derived(status?.state === "paused_by_user" || status?.state === "paused_by_exclusion");
  const elapsed = $derived(
    status ? status.elapsed_active_ms + (recordingNow ? now - statusAt : 0) : 0,
  );

  async function refreshTasks() {
    try {
      tasks = await api.listTasks();
    } catch (e) {
      error = errorText(e);
    }
  }

  onMount(() => {
    refreshTasks();
    api.storageLocation().then((l) => (storageMissing = l.unavailable));
    api.problemReportInfo().then((r) => (crashed = r.crashed_last_time)).catch(() => {});
    Promise.all([api.getSettings(), api.listExclusions()]).then(([s, x]) => {
      privacy = { typed: s.capture_typed_text, excluded: x.length };
    });
    api.recordingStatus().then((r) => {
      if (r) {
        info = r;
        status = r.status;
        statusAt = Date.now();
      }
    });
    const timer = setInterval(() => (now = Date.now()), 500);
    const unlisten = onStatus((s) => {
      status = s;
      statusAt = Date.now();
    });
    const unlistenFinished = onRecordingFinished((summary) => {
      finished = summary;
      info = null;
      status = null;
      refreshTasks();
    });
    // Started from the menu bar: show the recording as if Record had been pressed here.
    const unlistenStarted = onRecordingStarted((r) => {
      info = r;
      status = r.status;
      statusAt = Date.now();
      finished = null;
      notesSaved = 0;
      noting = false;
      taskName = r.task_name;
    });
    const unlistenNote = onNoteAdded(() => (notesSaved += 1));
    const unlistenTray = onTrayError((m) => (error = m));

    return () => {
      clearInterval(timer);
      unlisten.then((u) => u());
      unlistenFinished.then((u) => u());
      unlistenStarted.then((u) => u());
      unlistenNote.then((u) => u());
      unlistenTray.then((u) => u());
    };
  });

  async function start() {
    error = "";
    busy = true;
    try {
      info = await api.startRecording(taskName);
      notesSaved = 0;
      noting = false;
      status = info.status;
      statusAt = Date.now();
      finished = null;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function togglePause() {
    error = "";
    try {
      if (status?.state === "paused_by_user") await api.resumeRecording();
      else await api.pauseRecording();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function stop() {
    error = "";
    busy = true;
    try {
      finished = await api.stopRecording();
      info = null;
      status = null;
      await refreshTasks();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function keep() {
    if (!finished) return;
    try {
      await api.finalizeRun(finished.run_id);
      finished = null;
      await refreshTasks();
    } catch (e) {
      error = errorText(e);
    }
  }

  function review() {
    if (!finished) return;
    const id = finished.run_id;
    finished = null;
    openReview(id);
  }

  async function discard() {
    if (!finished) return;
    try {
      await api.deleteRun(finished.run_id);
      finished = null;
      await refreshTasks();
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

{#if info && status}
  <div class="panel">
    <h1>{info.task_name}</h1>
    {#if status.state === "paused_by_exclusion"}
      <span class="chip paused">Paused: {status.excluded_by} is excluded</span>
    {:else if status.state === "paused_by_user"}
      <span class="chip paused">Paused</span>
    {:else}
      <span class="chip recording">Recording</span>
    {/if}
    <div class="elapsed">{clock(elapsed)}</div>
    <p class="muted">active time, pauses not counted</p>

    <div class="stat-row">
      <span>In front</span>
      <span>
        {#if !status.window_tracking}
          <span class="muted">unknown on this desktop</span>
        {:else}
          {status.app || "…"}{status.title ? ` · ${status.title}` : ""}
        {/if}
      </span>
    </div>
    <div class="stat-row"><span>Screenshots</span><span>{status.frames}</span></div>
    <div class="stat-row"><span>Clicks and keys</span><span>{status.events}</span></div>
    <div class="stat-row">
      <span>Notes</span>
      <span>{notesSaved}</span>
    </div>
    {#if noting}
      <NoteComposer
        label="Note about what you are doing now"
        hint="Say or type why, what you check, or what you do when it goes wrong. It is attached to this moment of the recording."
        onsave={saveNote}
        oncancel={() => (noting = false)}
      />
    {:else}
      <button class="secondary note-button" onclick={() => (noting = true)}>Add a note…</button>
    {/if}
  </div>

  <div class="row">
    <button class="secondary" onclick={togglePause} disabled={busy || status.state === "paused_by_exclusion"}>
      {status.state === "paused_by_user" ? "Resume" : "Pause"}
    </button>
    <button class="big" onclick={stop} disabled={busy}>Stop</button>
  </div>
  <p class="muted" style="text-align:center; margin-top:10px">
    You can close this window; the tray icon keeps recording. Stop from anywhere with
    {navigator.platform.startsWith("Mac") ? "⌘⇧R" : "Ctrl+Shift+R"}.
  </p>
{:else if finished}
  <div class="panel">
    <h1>{finished.task_name}</h1>
    <div class="elapsed">{humanize(finished.active_ms)}</div>
    <p class="muted">
      {finished.frames} screenshot{finished.frames === 1 ? "" : "s"}, {finished.events} clicks and
      keys{finished.paused_ms > 0 ? `, ${humanize(finished.paused_ms)} paused` : ""}
    </p>
    <p>
      Check what was captured and remove anything private before it goes into a guide. Once
      counted, this run feeds how long the task usually takes.
    </p>
  </div>
  <div class="row">
    <ConfirmButton size="secondary" label="Discard" confirm="Delete this recording" onconfirm={discard} />
    <button class="secondary" onclick={keep}>Count without reviewing</button>
  </div>
  <button class="big" style="margin-top: 10px" onclick={review}>Review</button>
{:else}
  <StorageNotice />
  {#if crashed}
    <div class="panel warn" role="alert">
      <p>Handoff closed unexpectedly last time. Sending a report helps fix it.</p>
      <div class="row crash-actions">
        <button class="secondary" onclick={() => { api.dismissCrashNotice(); crashed = false; }}>Not now</button>
        <button class="secondary" onclick={() => (nav.tab = "report")}>Report the problem…</button>
      </div>
    </div>
  {/if}
  <div class="panel">
    <h1>What are you about to do?</h1>
    <p class="muted">
      Name the task, press Record, do the work as usual, then Stop. Repeat the same name next
      time and Handoff works out how long it usually takes.
    </p>
    <label for="task">Task</label>
    <input
      id="task"
      type="text"
      list="task-names"
      autocapitalize="off"
      spellcheck="false"
      autocorrect="off"
      placeholder="e.g. Monthly supplier invoices"
      bind:value={taskName}
      onkeydown={(e) => e.key === "Enter" && start()}
    />
    <datalist id="task-names">
      {#each tasks as t}
        <option value={t.task.name}></option>
      {/each}
    </datalist>
    {#if known}
      <p class="muted hint">Recorded before: {known.summary}.</p>
    {/if}
  </div>
  <button class="big record" onclick={start} disabled={busy || !taskName.trim() || storageMissing !== null}>Record</button>
  <p class="muted hint centred">
    {#if !taskName.trim()}
      Name the task to start.
    {:else if privacy}
      {privacy.typed ? "Typing is recorded" : "Typing is not recorded"} ·
      {privacy.excluded === 0 ? "no apps excluded" : `${privacy.excluded} excluded`} ·
      <button class="link" onclick={() => (nav.tab = "settings")}>Change</button>
    {/if}
  </p>
{/if}

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}

<style>
  .hint {
    margin: 8px 0 0;
    font-size: 13px;
  }
  .centred {
    text-align: center;
  }
  .crash-actions {
    margin-top: 8px;
  }
  .note-button {
    width: 100%;
    margin-top: 8px;
  }
</style>
