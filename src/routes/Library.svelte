<script lang="ts">
  import { onMount } from "svelte";
  import { open as chooseFolder } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api, humanize, when, errorText, type TaskSummary, type Run, type PackResult, type SearchResult } from "../lib/api";
  import { openReview, openProcedure } from "../lib/nav.svelte";
  import ConfirmButton from "../lib/ConfirmButton.svelte";
  import StorageNotice from "../lib/StorageNotice.svelte";

  let tasks = $state<TaskSummary[]>([]);
  let open = $state<number | null>(null);
  let runs = $state<Run[]>([]);
  let error = $state("");

  // Follow an exported guide, procedure or pack (this computer's or someone else's).
  async function followSome() {
    error = "";
    try {
      const dir = await chooseFolder({ directory: true, multiple: false, title: "Pick the folder of an exported guide or handover pack" });
      if (dir) await api.followGuide(dir as string);
    } catch (e) {
      error = errorText(e);
    }
  }

  // Search across task names, steps, notes and screen text.
  let query = $state("");
  let results = $state<SearchResult[] | null>(null);
  let searchTimer: ReturnType<typeof setTimeout> | undefined;

  function onSearch() {
    clearTimeout(searchTimer);
    const q = query.trim();
    if (q.length < 2) {
      results = null;
      return;
    }
    searchTimer = setTimeout(async () => {
      try {
        const found = await api.search(q);
        if (query.trim() === q) results = found;
      } catch (e) {
        error = errorText(e);
      }
    }, 200);
  }

  // Results by task, in the order found.
  const byTask = $derived.by(() => {
    const groups: { id: number; name: string; hits: SearchResult[] }[] = [];
    for (const r of results ?? []) {
      let g = groups.find((x) => x.id === r.task_id);
      if (!g) groups.push((g = { id: r.task_id, name: r.task_name, hits: [] }));
      if (r.kind !== "task") g.hits.push(r);
    }
    return groups;
  });

  const where = (r: SearchResult) =>
    `${r.date ?? ""}${r.kind === "step" ? ` · step ${r.step}` : r.kind === "note" ? " · note" : " · on screen"}`;

  // The handover pack: choose the tasks someone is taking over and export them together.
  let packing = $state(false);
  let chosen = $state(new Set<number>());
  let packTitle = $state("");
  let exporting = $state(false);
  let pack = $state<PackResult | null>(null);

  function choose(id: number, on: boolean) {
    const next = new Set(chosen);
    if (on) next.add(id);
    else next.delete(id);
    chosen = next;
  }

  function stopPacking() {
    packing = false;
    chosen = new Set();
    pack = null;
  }

  async function exportPack() {
    error = "";
    try {
      const dest = await chooseFolder({ directory: true, multiple: false, title: "Where should the handover pack go?" });
      if (!dest) return;
      exporting = true;
      // In the order the Library lists them.
      const ids = tasks.map((t) => t.task.id).filter((id) => chosen.has(id));
      pack = await api.exportPack(ids, dest as string, packTitle);
    } catch (e) {
      error = errorText(e);
    } finally {
      exporting = false;
    }
  }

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

<div class="title-row">
  <h1 class="title">Library</h1>
  <span class="spacer"></span>
  <button class="small secondary" onclick={followSome}>Follow a guide…</button>
  {#if tasks.length > 0 && !packing}
    <button
      class="small secondary"
      onclick={() => {
        packing = true;
        query = "";
        results = null;
      }}>Handover pack…</button
    >
  {/if}
</div>

{#if tasks.length > 0 && !packing}
  <input
    class="search"
    type="search"
    placeholder="Search steps, notes and what was on screen"
    aria-label="Search"
    autocomplete="off"
    autocorrect="off"
    autocapitalize="off"
    spellcheck="false"
    bind:value={query}
    oninput={onSearch}
  />
{/if}

{#if results !== null && !packing}
  <div class="panel">
    {#if byTask.length === 0}
      <p class="muted">Nothing found for “{query.trim()}”.</p>
    {:else}
      {#each byTask as g (g.id)}
        <h3 class="result-task">{g.name}</h3>
        {#if g.hits.length === 0}
          <p class="muted small">The task's name matches.</p>
        {:else}
          <ul class="plain results">
            {#each g.hits as r, k (k)}
              <li>
                <button class="result" onclick={() => r.run_id !== null && openReview(r.run_id)}>
                  <span class="muted small">{where(r)}</span>
                  <span>{r.snippet}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      {/each}
    {/if}
  </div>
{:else if packing}
  <div class="panel">
    <h2>Handover pack</h2>
    <p class="muted">
      Tick the tasks someone is taking over. The pack has an overview of how long each takes, how
      often it is done and what it needs, then each task's procedure (or its guide, with one
      recording), as web pages, one PDF, one Word document and Markdown.
    </p>
    <label class="field">
      <span>Title</span>
      <input type="text" placeholder="Handover" bind:value={packTitle} maxlength="120" />
    </label>
    <div class="pack-actions">
      <button class="secondary primary" disabled={chosen.size === 0 || exporting} onclick={exportPack}>
        {exporting ? "Exporting…" : chosen.size === 0 ? "Export pack…" : `Export ${chosen.size} ${chosen.size === 1 ? "task" : "tasks"}…`}
      </button>
      <button class="secondary" onclick={stopPacking}>{pack ? "Done" : "Cancel"}</button>
    </div>
    {#if pack}
      <div class="done-row" role="status">
        <p><strong>Pack saved.</strong> {pack.tasks} {pack.tasks === 1 ? "task" : "tasks"} in <code class="path">{pack.dir}</code></p>
        <span class="done-actions">
          <button class="small" onclick={() => api.followGuide(pack!.dir)}>Follow</button>
          <button class="small" onclick={() => revealItemInDir(pack!.index_path)}>Show in Finder</button>
        </span>
      </div>
    {/if}
  </div>
{/if}
{#if tasks.length === 0}
  <div class="panel">
    <p class="muted">
      Nothing recorded yet. Name a task on the Record tab and press Record; each task you record
      shows up here with how long it usually takes.
    </p>
  </div>
{:else if results === null}
  <div class="panel">
    <ul class="plain">
      {#each tasks as t (t.task.id)}
        <li>
          {#if packing}
            <label class="pick">
              <input
                type="checkbox"
                checked={chosen.has(t.task.id)}
                onchange={(e) => choose(t.task.id, (e.currentTarget as HTMLInputElement).checked)}
              />
              <span>
                <span class="task-name">{t.task.name}</span>
                <span class="muted">{t.summary}</span>
              </span>
            </label>
          {:else}
            <div>
              <div class="task-name">{t.task.name}</div>
              <div class="muted">{t.summary}</div>
            </div>
          {/if}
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
  .search {
    display: block;
    width: 100%;
    margin: 0 0 12px;
  }
  .result-task {
    font-size: 13px;
    margin: 12px 0 2px;
  }
  .result-task:first-child {
    margin-top: 0;
  }
  .result {
    display: grid;
    gap: 2px;
    width: 100%;
    padding: 2px 0;
    text-align: left;
    background: none;
    border: none;
    color: var(--text);
    font: inherit;
    cursor: default;
  }
  .small {
    font-size: 12px;
  }
  .title-row {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .title-row .spacer {
    flex: 1;
  }
  .done-actions {
    display: flex;
    gap: 6px;
    flex: none;
  }
  .pick {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    min-width: 0;
    cursor: default;
  }
  .pick input {
    margin-top: 3px;
  }
  .pick > span {
    display: grid;
    min-width: 0;
  }
  .field {
    display: grid;
    gap: 4px;
    margin: 10px 0;
  }
  .pack-actions {
    display: flex;
    gap: 8px;
  }
  .done-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 10px;
  }
  .done-row p {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .run {
    padding-left: 14px !important;
  }
  .actions {
    display: flex;
    gap: 6px;
  }
</style>
