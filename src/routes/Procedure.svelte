<script lang="ts">
  import { onMount } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    api,
    humanize,
    errorText,
    type ProcedureView,
    type ProcQuestion,
    type ProcStep,
    type ExportResult,
  } from "../lib/api";
  import NoteComposer from "../lib/NoteComposer.svelte";

  // One procedure from every recording of the task: the steps they share, the ones only some
  // have and when, and the alternatives. Questions ask about what nobody has explained yet.
  let { taskId }: { taskId: number } = $props();

  let taskName = $state("");
  let v = $state<ProcedureView | null>(null);
  let questions = $state<ProcQuestion[]>([]);
  let answering = $state<string | null>(null);
  let answered = $state(0);
  let building = $state(false);
  let progress = $state<{ done: number; total: number } | null>(null);
  let exported = $state<ExportResult | null>(null);
  let error = $state("");

  async function load() {
    try {
      const tasks = await api.listTasks();
      taskName = tasks.find((t) => t.task.id === taskId)?.task.name ?? "";
      v = await api.getProcedure(taskId);
      questions = await api.procedureQuestions(taskId);
    } catch (e) {
      error = errorText(e);
    }
  }

  onMount(() => {
    load();
    const un = listen<{ task_id: number; done: number; total: number }>("procedure-progress", (e) => {
      if (e.payload.task_id === taskId) progress = e.payload;
    });
    return () => {
      un.then((u) => u());
    };
  });

  async function build() {
    error = "";
    building = true;
    progress = null;
    try {
      v = await api.buildProcedure(taskId);
      questions = await api.procedureQuestions(taskId);
      answered = 0;
    } catch (e) {
      error = errorText(e);
    } finally {
      building = false;
      progress = null;
    }
  }

  async function answer(q: ProcQuestion, text: string, source: "typed" | "voice") {
    await api.answerQuestion(q.run_id, q.step_id, text, source);
    await api.skipQuestion(taskId, q.key); // answered: not asked again
    answering = null;
    answered += 1;
    questions = questions.filter((x) => x.key !== q.key);
  }

  async function skip(q: ProcQuestion) {
    try {
      await api.skipQuestion(taskId, q.key);
      questions = questions.filter((x) => x.key !== q.key);
    } catch (e) {
      error = errorText(e);
    }
  }

  async function exportIt() {
    error = "";
    try {
      const dest = await open({ directory: true, multiple: false, title: "Where should the procedure go?" });
      if (!dest) return;
      exported = await api.exportProcedure(taskId, dest as string);
    } catch (e) {
      error = errorText(e);
    }
  }

  const p = $derived(v?.procedure ?? null);
  const of = $derived(p?.runs.length ?? 0);

  // Steps as they read: alone, or alternatives together.
  const blocks = $derived.by(() => {
    if (!p) return [] as { first: number; members: number[] }[];
    const out: { first: number; members: number[] }[] = [];
    p.steps.forEach((s, i) => {
      const last = out[out.length - 1];
      if (s.group !== null && last && p.steps[last.first].group === s.group) last.members.push(i);
      else out.push({ first: i, members: [i] });
    });
    return out;
  });

  function often(s: ProcStep): string {
    if (s.kind === "core") return of > 1 ? `Every run` : "";
    return `${s.runs.length} of ${of} runs`;
  }

  function thumb(i: number): string | null {
    const path = v?.thumbs[String(i)];
    return path ? convertFileSrc(path) : null;
  }
</script>

<h1 class="title">{taskName}</h1>
{#if v?.usually}<p class="muted">{v.usually.charAt(0).toUpperCase() + v.usually.slice(1)}.</p>{/if}

{#if !p}
  <div class="panel">
    <h2>One procedure from every recording</h2>
    <p class="muted">
      Each recording of a task is one way it was done. The procedure puts them together: the steps
      every run shares, the steps only some runs have and when, and the places where runs went
      different ways.
    </p>
    {#if v && v.runs_ready < 2}
      <p>
        It needs at least two recordings with a written guide; this task has {v.runs_ready}.
        {#if v.runs_unwritten > 0}
          Write the guide for the other {v.runs_unwritten} on their Review screen.
        {:else}
          Record the task again next time you do it.
        {/if}
      </p>
    {/if}
    <button class="big" onclick={build} disabled={building || !v || v.runs_ready < 2}>
      {building ? (progress ? `Writing step ${progress.done + 1} of ${progress.total}…` : "Building…") : "Build the procedure"}
    </button>
  </div>
{:else}
  <div class="panel">
    <div class="head">
      <p class="muted">
        Built from {of} recordings ({p.runs.map((r) => v?.run_dates[String(r)]).join(", ")}){p.written ? "" : ", without a local model: titles are the runs' own"}.
      </p>
      <button class="small" onclick={build} disabled={building}>
        {building ? (progress ? `Step ${progress.done + 1} of ${progress.total}…` : "Building…") : "Rebuild"}
      </button>
    </div>
    {#if v?.stale}<p class="warn-text">There are recordings it does not include yet. Rebuild to add them.</p>{/if}
    {#if answered > 0}<p class="warn-text">Rebuild to use your {answered === 1 ? "answer" : "answers"}.</p>{/if}
  </div>

  {#if questions.length > 0}
    <div class="panel">
      <h2>Questions</h2>
      <p class="muted">Answers become notes on the step, and the next build uses them for when a step is done.</p>
      <ul class="plain questions">
        {#each questions as q (q.key)}
          <li>
            <p>{q.text}</p>
            {#if answering === q.key}
              <NoteComposer label="Your answer" onsave={(t, src) => answer(q, t, src)} oncancel={() => (answering = null)} />
            {:else}
              <div class="row-actions">
                <button class="small" onclick={() => (answering = q.key)}>Answer…</button>
                <button class="small secondary" onclick={() => skip(q)}>Skip</button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    </div>
  {/if}

  <div class="panel">
    <h2>Steps</h2>
    <ol class="plain steps">
      {#each blocks as b, n (b.first)}
        <li class="step">
          <span class="num">{n + 1}</span>
          <div class="body">
            {#if b.members.length > 1}
              <div class="kind">One of these</div>
            {/if}
            {#each b.members as i (i)}
              {@const s = p.steps[i]}
              <div class="variant" class:alt={b.members.length > 1}>
                <div class="line">
                  <strong>{s.title}</strong>
                  {#if often(s)}<span class="chip small" class:paused={s.kind !== "core"}>{often(s)}</span>{/if}
                </div>
                {#if s.kind !== "core"}
                  <p class="when">{s.condition ? `When ${s.condition}` : "When? Not known yet."}</p>
                {/if}
                {#if s.description}<p class="muted">{s.description}</p>{/if}
                {#each s.notes as note}<p class="note"><strong>Why:</strong> {note}</p>{/each}
                <p class="muted small-text">{s.app} · usually about {humanize(s.median_ms)}</p>
                {#if thumb(i)}<img src={thumb(i)} alt="Screenshot of the step" loading="lazy" />{/if}
              </div>
            {/each}
          </div>
        </li>
      {/each}
    </ol>
  </div>

  <div class="panel">
    <h2>Export</h2>
    <p class="muted">
      A folder with the procedure as <code>guide.html</code>, <code>guide.pdf</code> and
      <code>guide.md</code>, a screenshot
      for each step and <code>playbook.json</code> with how often each step occurs and when.
    </p>
    <button onclick={exportIt}>Export procedure…</button>
    {#if exported}<p class="ok-text">Saved in {exported.dir}</p>{/if}
  </div>
{/if}

{#if error}<p class="error" role="alert">{error}</p>{/if}

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .questions li {
    display: block;
  }
  .row-actions {
    display: flex;
    gap: 8px;
  }
  .steps {
    padding: 0;
  }
  .step {
    display: flex;
    gap: 12px;
    align-items: flex-start;
  }
  .num {
    font-weight: 600;
    color: var(--accent);
    min-width: 1.5em;
  }
  .body {
    flex: 1;
    min-width: 0;
  }
  .kind {
    font-weight: 600;
    margin-bottom: 4px;
  }
  .variant.alt {
    background: color-mix(in srgb, var(--text) 4%, transparent);
    border-radius: 8px;
    padding: 8px 10px;
    margin-bottom: 8px;
  }
  .line {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
  }
  .when {
    margin: 4px 0;
    font-weight: 500;
  }
  .note {
    background: color-mix(in srgb, var(--accent) 9%, transparent);
    border-radius: 6px;
    padding: 6px 10px;
  }
  .small-text {
    font-size: 12px;
  }
  img {
    max-width: 100%;
    border: 1px solid var(--line);
    border-radius: 6px;
    margin-top: 6px;
  }
</style>
