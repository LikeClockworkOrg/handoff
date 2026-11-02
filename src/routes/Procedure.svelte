<script lang="ts">
  import { onMount } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import {
    api,
    humanize,
    errorText,
    type ProcedureView,
    type ProcQuestion,
    type ProcStep,
    type ProcFix,
    type ProcChange,
    type ExportResult,
  } from "../lib/api";
  import NoteComposer from "../lib/NoteComposer.svelte";
  import { chooseExportFolder } from "../lib/folders";
  import { nav } from "../lib/nav.svelte";
  import VideoOverview from "../lib/VideoOverview.svelte";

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
  let exports = $state(0);
  let videoOn = $state(false);
  api.getSettings().then((s) => (videoOn = s.video_overview)).catch(() => {});

  function setVideo(on: boolean) {
    videoOn = on;
    api.setSetting("video_overview", String(on)).catch((e) => (error = errorText(e)));
  }
  // What changed since an earlier version.
  let since = $state<number | null>(null);
  let changed = $state<ProcChange[] | null>(null);

  async function compare(versionId: number | null) {
    since = versionId;
    changed = null;
    if (versionId === null) return;
    try {
      changed = await api.procedureChanges(taskId, versionId);
    } catch (e) {
      error = errorText(e);
    }
  }

  const changeText: Record<ProcChange["kind"], string> = {
    added: "New",
    removed: "No longer done",
    now_sometimes: "Now only sometimes",
    now_always: "Now done every time",
    now_one_of_several: "Now one of several ways",
  };

  // The step whose corrections are open, by index into the procedure's steps.
  let correcting = $state<number | null>(null);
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
    // Opened to take in a new recording: rebuild straight away.
    if (nav.rebuildProcedure) {
      nav.rebuildProcedure = false;
      load().then(build);
    } else {
      load();
    }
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

  // A correction rebuilds the procedure; only the steps it changed are written again.
  async function fix(f: ProcFix) {
    error = "";
    building = true;
    progress = null;
    try {
      v = await api.correctProcedure(taskId, f);
      questions = await api.procedureQuestions(taskId);
      correcting = null;
    } catch (e) {
      error = errorText(e);
    } finally {
      building = false;
      progress = null;
    }
  }

  async function undo(id: number) {
    error = "";
    building = true;
    try {
      v = await api.undoCorrection(taskId, id);
      questions = await api.procedureQuestions(taskId);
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
      const dest = await chooseExportFolder("Where should the procedure go?");
      if (!dest) return;
      exported = await api.exportProcedure(taskId, dest as string);
      exports += 1;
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

  // Step index -> its number as the procedure reads (alternatives share one).
  const numberOf = $derived.by(() => {
    const n: Record<number, number> = {};
    blocks.forEach((b, k) => b.members.forEach((i) => (n[i] = k + 1)));
    return n;
  });

  const runDate = (run: number) => v?.run_dates[String(run)] ?? "another day";
  const memberTitle = (id: number) => v?.members[String(id)]?.title ?? "";
  const label = (i: number) => `${numberOf[i]}. ${p?.steps[i].title ?? ""}`;

  // Steps a run step could move to: any other step its run does not already have.
  function moveTargets(i: number, run: number): number[] {
    return p ? p.steps.map((_, j) => j).filter((j) => j !== i && !p.steps[j].runs.includes(run)) : [];
  }

  // Steps this one could be merged with: no run has both.
  function mergeTargets(i: number): number[] {
    if (!p) return [];
    const mine = new Set(p.steps[i].runs);
    return p.steps.map((_, j) => j).filter((j) => j !== i && p.steps[j].runs.every((r) => !mine.has(r)));
  }

  function onMove(step: number, e: Event) {
    const value = (e.currentTarget as HTMLSelectElement).value;
    if (value === "") return;
    fix({ kind: "move", step, to: value === "own" ? null : p!.steps[Number(value)].members[0] });
  }

  function onMerge(i: number, e: Event) {
    const value = (e.currentTarget as HTMLSelectElement).value;
    if (value === "") return;
    fix({ kind: "merge", a: p!.steps[i].members[0], b: p!.steps[Number(value)].members[0] });
  }

  const allRuns = $derived(p ? [...p.runs, ...p.excluded] : []);
  const excludeFix = (run: number) =>
    v?.fixes.find((f) => f.fix.kind === "exclude_run" && f.fix.run === run)?.id ?? null;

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
                <div class="meta">
                  <p class="muted small-text">{s.app} · usually about {humanize(s.median_ms)}</p>
                  <button
                    class="small secondary"
                    aria-expanded={correcting === i}
                    disabled={building}
                    onclick={() => (correcting = correcting === i ? null : i)}
                  >
                    {correcting === i ? "Done" : "Correct"}
                  </button>
                </div>
                {#if correcting === i}
                  <div class="correct">
                    <p class="small-text muted">
                      Put together from {s.members.length === 1 ? "one recording" : `${s.members.length} recordings`}.
                      If one of them did something else, move it.
                    </p>
                    <ul class="plain members">
                      {#each s.members as m, k (m)}
                        <li>
                          <span class="who"><strong>{runDate(s.runs[k])}</strong> {memberTitle(m)}</span>
                          <select aria-label="Move the step of {runDate(s.runs[k])}" disabled={building} onchange={(e) => onMove(m, e)}>
                            <option value="">Move to…</option>
                            {#if s.members.length > 1}<option value="own">A step of its own</option>{/if}
                            {#each moveTargets(i, s.runs[k]) as j (j)}
                              <option value={j}>{label(j)}</option>
                            {/each}
                          </select>
                        </li>
                      {/each}
                    </ul>
                    {#if mergeTargets(i).length > 0}
                      <label class="merge">
                        <span>Same step as</span>
                        <select disabled={building} onchange={(e) => onMerge(i, e)}>
                          <option value="">Choose a step…</option>
                          {#each mergeTargets(i) as j (j)}
                            <option value={j}>{label(j)}</option>
                          {/each}
                        </select>
                      </label>
                    {/if}
                  </div>
                {/if}
                {#if thumb(i)}<img src={thumb(i)} alt="Screenshot of the step" loading="lazy" />{/if}
              </div>
            {/each}
          </div>
        </li>
      {/each}
    </ol>
  </div>

  {#if v && v.versions.length > 0}
    <div class="panel">
      <h2>What changed</h2>
      <label class="since">
        <span>Since</span>
        <select onchange={(e) => compare((e.currentTarget as HTMLSelectElement).value ? Number((e.currentTarget as HTMLSelectElement).value) : null)}>
          <option value="">Choose an earlier version…</option>
          {#each v.versions as ver (ver.id)}
            <option value={ver.id} selected={since === ver.id}>{ver.label}</option>
          {/each}
        </select>
      </label>
      {#if changed !== null}
        {#if changed.length === 0}
          <p class="muted">Nothing changed in the steps since then.</p>
        {:else}
          <ul class="plain changes">
            {#each changed as c, k (k)}
              <li>
                <span><strong>{changeText[c.kind]}:</strong> {c.title}{c.how_often ? ` (${c.how_often})` : ""}</span>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
    </div>
  {/if}

  <div class="panel">
    <h2>Recordings</h2>
    <p class="muted">
      Leave out a recording that was unusual, such as a one-off fix, so it does not shape the
      procedure. Corrections stay when the procedure is rebuilt with new recordings.
    </p>
    <ul class="plain runs">
      {#each allRuns as run (run)}
        {@const fixId = excludeFix(run)}
        <li>
          <span class:out={fixId !== null}>{runDate(run)}{fixId !== null ? " · left out" : ""}</span>
          {#if fixId !== null}
            <button class="small secondary" disabled={building} onclick={() => undo(fixId)}>Include again</button>
          {:else}
            <button
              class="small secondary"
              disabled={building || p.runs.length <= 2}
              title={p.runs.length <= 2 ? "A procedure needs at least two recordings" : undefined}
              onclick={() => fix({ kind: "exclude_run", run })}
            >
              Leave out
            </button>
          {/if}
        </li>
      {/each}
    </ul>
    {#if v && v.fixes.filter((f) => f.fix.kind !== "exclude_run").length > 0}
      <h3>Your corrections</h3>
      <ul class="plain fixes">
        {#each v.fixes.filter((f) => f.fix.kind !== "exclude_run") as f (f.id)}
          <li>
            <span>{f.label}</span>
            <button class="small secondary" disabled={building} onclick={() => undo(f.id)}>Undo</button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if building}<p class="muted" role="status">{progress ? `Writing step ${progress.done + 1} of ${progress.total}…` : "Rebuilding…"}</p>{/if}
  </div>

  <div class="panel">
    <h2>Export</h2>
    <p class="muted">
      A folder with the procedure as <code>guide.html</code>, <code>guide.pdf</code>,
      <code>guide.docx</code> (for Confluence, SharePoint or Google Docs), a Notion import zip and
      <code>guide.md</code>, a screenshot for each step and <code>playbook.json</code> with how often each step occurs and when.
    </p>
    <label class="switch">
      <input type="checkbox" checked={videoOn} onchange={(e) => setVideo((e.currentTarget as HTMLInputElement).checked)} />
      Also make a video overview, about a minute long
    </label>
    <button class="secondary primary" onclick={exportIt}>Export procedure…</button>
    {#if exported}
      <div class="saved">
        <p class="ok-text">Saved in {exported.dir}</p>
        <button class="small" onclick={() => api.followGuide(exported!.dir)}>Follow</button>
      </div>
      {#key exports}
        <VideoOverview dir={exported.dir} auto={videoOn} />
      {/key}
    {/if}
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
  .meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .meta p {
    margin: 0;
  }
  .correct {
    display: grid;
    gap: 8px;
    margin-top: 6px;
    padding: 10px 12px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--text) 4%, transparent);
  }
  .correct p {
    margin: 0;
  }
  .members li,
  .runs li,
  .fixes li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .who {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .who strong {
    margin-right: 6px;
  }
  .members select,
  .merge select {
    flex: 0 0 auto;
    max-width: 55%;
  }
  .merge {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .out {
    color: var(--muted);
  }
  .saved {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .saved p {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .since {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  h3 {
    font-size: 13px;
    margin: 14px 0 6px;
  }
  img {
    max-width: 100%;
    border: 1px solid var(--line);
    border-radius: 6px;
    margin-top: 6px;
  }
</style>
