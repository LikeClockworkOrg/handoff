<script lang="ts">
  import { onMount } from "svelte";
  import { api, humanize, when, errorText, type TaskSummary, type Run } from "../lib/api";
  import { openReview } from "../lib/nav.svelte";

  let tasks = $state<TaskSummary[]>([]);
  let open = $state<number | null>(null);
  let runs = $state<Run[]>([]);
  let error = $state("");

  async function load() {
    try {
      tasks = await api.listTasks();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function toggle(taskId: number) {
    if (open === taskId) {
      open = null;
      return;
    }
    open = taskId;
    try {
      runs = await api.listRuns(taskId);
    } catch (e) {
      error = errorText(e);
    }
  }

  async function finalize(runId: number) {
    try {
      await api.finalizeRun(runId);
      if (open !== null) runs = await api.listRuns(open);
      await load();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function remove(runId: number) {
    try {
      await api.deleteRun(runId);
      if (open !== null) runs = await api.listRuns(open);
      await load();
    } catch (e) {
      error = errorText(e);
    }
  }

  onMount(load);
</script>

<div class="panel">
  <h1>Library</h1>
  {#if tasks.length === 0}
    <p class="muted">No tasks recorded yet. Start one on the Record tab.</p>
  {:else}
    <ul class="plain">
      {#each tasks as t}
        <li>
          <div>
            <div class="task-name">{t.task.name}</div>
            <div class="muted">{t.summary}</div>
            {#if t.last_run_at}
              <div class="muted">last recorded {when(t.last_run_at)}</div>
            {/if}
          </div>
          <button class="small" onclick={() => toggle(t.task.id)}>
            {open === t.task.id ? "Hide runs" : `${t.runs} run${t.runs === 1 ? "" : "s"}`}
          </button>
        </li>
        {#if open === t.task.id}
          {#each runs as r}
            <li>
              <div>
                <div>{when(r.started_at)}</div>
                <div class="muted">
                  {r.ended_at ? humanize(r.ended_at - r.started_at - r.paused_ms) : "in progress"}
                  · {r.status}
                </div>
              </div>
              <div>
                {#if r.ended_at}
                  <button class="small" onclick={() => openReview(r.id)}>Review</button>
                {/if}
                {#if r.status === "review"}
                  <button class="small" onclick={() => finalize(r.id)}>Keep</button>
                {/if}
                <button class="small danger" onclick={() => remove(r.id)}>Delete</button>
              </div>
            </li>
          {/each}
        {/if}
      {/each}
    </ul>
  {/if}
  {#if error}
    <p class="error">{error}</p>
  {/if}
</div>
