<script lang="ts">
  import { onMount } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { api, humanize, when, clock, errorText, type RunDetail, type FrameView } from "../lib/api";
  import { go } from "../lib/nav.svelte";
  import Steps from "../lib/Steps.svelte";

  let { runId }: { runId: number } = $props();

  let detail = $state<RunDetail | null>(null);
  let selected = $state<FrameView | null>(null);
  let confirmApp = $state<string | null>(null);
  let confirmDelete = $state(false);
  let error = $state("");

  async function load() {
    try {
      detail = await api.runDetail(runId);
      if (!selected || !detail.frames.some((f) => f.id === selected?.id)) {
        selected = detail.frames[0] ?? null;
      }
    } catch (e) {
      error = errorText(e);
    }
  }

  async function apply(p: Promise<RunDetail>) {
    error = "";
    try {
      detail = await p;
      if (!selected || !detail.frames.some((f) => f.id === selected?.id)) {
        selected = detail.frames[0] ?? null;
      }
    } catch (e) {
      error = errorText(e);
    }
  }

  function purge(app: string) {
    if (confirmApp !== app) {
      confirmApp = app;
      return;
    }
    confirmApp = null;
    apply(api.purgeApp(runId, app));
  }

  function deleteFrame(frameId: number) {
    apply(api.deleteFrame(runId, frameId));
  }

  async function finish() {
    try {
      await api.finalizeRun(runId);
      await load();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function discard() {
    if (!confirmDelete) {
      confirmDelete = true;
      return;
    }
    try {
      await api.deleteRun(runId);
      go("library");
    } catch (e) {
      error = errorText(e);
    }
  }

  function offset(ts: number): string {
    return detail ? clock(ts - detail.run.started_at) : "";
  }

  onMount(load);
</script>

{#if detail}
  <div class="panel">
    <p class="muted">Review · {when(detail.run.started_at)}</p>
    <h1>{detail.task.name}</h1>
    <div class="elapsed">{humanize(detail.active_ms)}</div>
    <p class="muted">
      {detail.frames.length} screenshots, {detail.events} clicks and keys{detail.run.paused_ms > 0
        ? `, ${humanize(detail.run.paused_ms)} paused`
        : ""}
    </p>
    <p>
      Check what was captured. Remove anything that should not be in the guide, then press Finish
      so this run counts toward how long the task usually takes.
    </p>
  </div>

  <div class="panel">
    <h2>Apps in this recording</h2>
    <ul class="plain">
      {#each detail.apps as a}
        <li>
          <span>{a.app || "(unknown app)"} <span class="muted">· {a.frames} screenshots</span></span>
          <button class="small danger" onclick={() => purge(a.app)}>
            {confirmApp === a.app ? "Really remove all?" : "Remove all"}
          </button>
        </li>
      {/each}
      {#if detail.apps.length === 0}
        <li class="muted">No screenshots left.</li>
      {/if}
    </ul>
  </div>

  {#if detail.idle_gaps.length > 0 || detail.pauses.length > 0}
    <div class="panel">
      <h2>Breaks</h2>
      {#each detail.idle_gaps as g}
        <li class="gap">
          <span>
            Nothing happened for {humanize(g.end - g.start)} from {offset(g.start)}.
            Was that a break?
          </span>
          <button class="small" onclick={() => apply(api.markPause(runId, g.start, g.end))}>
            Yes, don't count it
          </button>
        </li>
      {/each}
      {#each detail.pauses as p}
        {#if p.ended_at}
          <li class="gap">
            <span class="muted">
              Paused {humanize(p.ended_at - p.started_at)} at {offset(p.started_at)}
              ({p.reason.replace("exclusion:", "excluded: ")})
            </span>
            {#if p.reason === "idle"}
              <button class="small" onclick={() => apply(api.removePause(runId, p.id))}>Undo</button>
            {/if}
          </li>
        {/if}
      {/each}
    </div>
  {/if}

  {#if selected}
    <div class="panel">
      <h2>Screenshots</h2>
      <img class="preview" src={convertFileSrc(selected.abs_path)} alt="screenshot" />
      <div class="stat-row">
        <span>{offset(selected.ts)} · {selected.app}{selected.window_title ? ` · ${selected.window_title}` : ""}</span>
        <button class="small danger" onclick={() => deleteFrame(selected!.id)}>Delete</button>
      </div>
      <div class="strip">
        {#each detail.frames as f}
          <button
            class="thumb"
            class:current={f.id === selected.id}
            onclick={() => (selected = f)}
            title="{offset(f.ts)} {f.app}"
          >
            <img src={convertFileSrc(f.abs_path)} alt="" loading="lazy" />
          </button>
        {/each}
      </div>
    </div>
  {/if}

  <div class="row">
    <button class="secondary danger" onclick={discard}>
      {confirmDelete ? "Really delete?" : "Delete recording"}
    </button>
    <button class="big" onclick={finish} disabled={detail.run.status === "final"}>
      {detail.run.status === "final" ? "Finished" : "Finish"}
    </button>
  </div>

  <Steps {runId} frames={detail.frames} finished={detail.run.status === "final"} />
{:else}
  <p class="muted">Loading…</p>
{/if}

{#if error}
  <p class="error">{error}</p>
{/if}

<style>
  .preview {
    width: 100%;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: #000;
  }
  .strip {
    display: flex;
    gap: 6px;
    overflow-x: auto;
    padding: 8px 0 4px;
  }
  .thumb {
    flex: 0 0 auto;
    width: 96px;
    height: 60px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 6px;
    background: var(--bg);
    cursor: pointer;
    overflow: hidden;
  }
  .thumb.current {
    border-color: var(--accent);
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .gap {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    padding: 8px 0;
    border-top: 1px solid var(--line);
    list-style: none;
  }
</style>
