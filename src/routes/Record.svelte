<script lang="ts">
  import { onMount } from "svelte";
  import {
    api,
    onStatus,
    onRecordingFinished,
    clock,
    humanize,
    errorText,
    type RecordingInfo,
    type StatusEvent,
    type RunSummary,
    type TaskSummary,
  } from "../lib/api";
  import { openReview } from "../lib/nav.svelte";

  let taskName = $state("");
  let tasks = $state<TaskSummary[]>([]);
  let info = $state<RecordingInfo | null>(null);
  let status = $state<StatusEvent | null>(null);
  let finished = $state<RunSummary | null>(null);
  let error = $state("");
  let busy = $state(false);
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
    return () => {
      clearInterval(timer);
      unlisten.then((u) => u());
      unlistenFinished.then((u) => u());
    };
  });

  async function start() {
    error = "";
    busy = true;
    try {
      info = await api.startRecording(taskName);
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
    <p class="muted">Recording</p>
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
    <p class="muted">Finished</p>
    <h1>{finished.task_name}</h1>
    <div class="elapsed">{humanize(finished.active_ms)}</div>
    <p class="muted">
      {finished.frames} screenshots, {finished.events} clicks and keys{finished.paused_ms > 0
        ? `, ${humanize(finished.paused_ms)} paused`
        : ""}
    </p>
    <p>
      Review what was captured and remove anything private, or keep it as it is so it counts
      toward how long the task usually takes.
    </p>
  </div>
  <div class="row">
    <button class="secondary danger" onclick={discard}>Discard</button>
    <button class="secondary" onclick={review}>Review</button>
    <button class="big" onclick={keep}>Keep</button>
  </div>
{:else}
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
      placeholder="e.g. Monthly supplier invoices"
      bind:value={taskName}
      onkeydown={(e) => e.key === "Enter" && start()}
    />
    <datalist id="task-names">
      {#each tasks as t}
        <option value={t.task.name}></option>
      {/each}
    </datalist>
  </div>
  <button class="big record" onclick={start} disabled={busy || !taskName.trim()}>Record</button>
{/if}

{#if error}
  <p class="error">{error}</p>
{/if}
