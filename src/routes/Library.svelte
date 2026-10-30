<script lang="ts">
  import { onMount } from "svelte";
  import { api, humanize, when, errorText, type TaskSummary, type Run } from "../lib/api";
  import { openReview, openProcedure } from "../lib/nav.svelte";
  import ConfirmButton from "../lib/ConfirmButton.svelte";
  import StorageNotice from "../lib/StorageNotice.svelte";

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

  async function remove(runId: number) {
    error = "";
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

<StorageNotice />

<h1 class="title">Library</h1>
{#if tasks.length === 0}
  <div class="panel">
    <p class="muted">
      Nothing recorded yet. Name a task on the Record tab and press Record; each task you record
      shows up here with how long it usually takes.
    </p>
  </div>
{:else}
  <div class="panel">
    <ul class="plain">
      {#each tasks as t (t.task.id)}
        <li>
          <div>
            <div class="task-name">{t.task.name}</div>
            <div class="muted">{t.summary}</div>
          </div>
          <div class="actions">
            {#if t.runs >= 2}
              <button class="small" onclick={() => openProcedure(t.task.id)}>Procedure</button>
            {/if}
            <button
              class="small"
              aria-expanded={open === t.task.id}
              onclick={() => toggle(t.task.id)}
            >
              {open === t.task.id ? "Hide runs" : `${t.runs} run${t.runs === 1 ? "" : "s"}`}
            </button>
          </div>
        </li>
        {#if open === t.task.id}
          {#each runs as r (r.id)}
            <li class="run">
              <div>
                <div>{when(r.started_at)}</div>
                <div class="muted">
                  {r.ended_at ? humanize(r.ended_at - r.started_at - r.paused_ms) : "recording now"}
                  ·
                  {#if r.status === "final"}
                    counted
                  {:else if r.status === "review"}
                    <span class="chip small paused">not counted yet</span>
                  {:else}
                    recording
                  {/if}
                </div>
              </div>
              <div class="actions">
                {#if r.ended_at}
                  <button class="small" onclick={() => openReview(r.id)}>Review</button>
                {/if}
                <ConfirmButton label="Delete" confirm="Delete this run" onconfirm={() => remove(r.id)} />
              </div>
            </li>
          {/each}
        {/if}
      {/each}
    </ul>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
  </div>
{/if}

<style>
  .title {
    margin: 0 0 10px;
  }
  .run {
    padding-left: 14px !important;
  }
  .actions {
    display: flex;
    gap: 6px;
  }
</style>
