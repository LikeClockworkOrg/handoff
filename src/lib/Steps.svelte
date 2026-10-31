<script lang="ts">
  import { onMount } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import {
    api,
    onProgress,
    humanize,
    errorText,
    type Step,
    type FrameView,
    type OllamaStatus,
    type OcrStatus,
    type Progress,
    type Note,
    included,
    notesFor,
    modelLabel,
  } from "./api";
  import { nav } from "./nav.svelte";
  import NoteComposer from "./NoteComposer.svelte";
  import ConfirmButton from "./ConfirmButton.svelte";
  import StepEditor from "./StepEditor.svelte";

  // The Guide stage of Review: what the guide will be written with, the writing itself, and the
  // steps to correct. The parent's action bar starts the writing through `write()`.
  let {
    runId,
    frames,
    steps = $bindable([]),
    working = $bindable(false),
  }: { runId: number; frames: FrameView[]; steps?: Step[]; working?: boolean } = $props();

  let ollama = $state<OllamaStatus | null>(null);
  let ocr = $state<OcrStatus | null>(null);
  let progress = $state<Progress | null>(null);
  let downloading = $state(false);
  let error = $state("");
  let missing = $state(new Set<number>());
  let notes = $state<Note[]>([]);
  // Adding context: to one step (its id), or to the selected steps ("selected").
  let composing = $state<number | "selected" | null>(null);
  let selected = $state(new Set<number>());
  // The step whose order and screenshot are being edited.
  let editing = $state<number | null>(null);

  const kept = $derived(steps.filter(included));
  const detours = $derived(steps.filter((s) => !included(s)));

  async function keep(stepId: number, value: boolean | null) {
    try {
      steps = await api.setStepKeep(runId, stepId, value);
    } catch (e) {
      error = errorText(e);
    }
  }

  function toggleSelected(id: number) {
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selected = next;
  }

  async function saveNote(target: number | "selected", text: string, source: "typed" | "voice") {
    const chosen = target === "selected" ? steps.filter((s) => selected.has(s.id)) : steps.filter((s) => s.id === target);
    if (chosen.length === 0) return;
    const start = Math.min(...chosen.map((s) => s.started_at));
    const end = Math.max(...chosen.map((s) => s.ended_at));
    notes = await api.addNote(runId, start, end, text, source);
    composing = null;
    selected = new Set();
  }

  async function removeNote(id: number) {
    try {
      notes = await api.deleteNote(runId, id);
    } catch (e) {
      error = errorText(e);
    }
  }

  const frameById = $derived(new Map(frames.map((f) => [f.id, f])));

  async function load() {
    try {
      [steps, ollama, ocr, notes] = await Promise.all([
        api.listSteps(runId),
        api.ollamaStatus(),
        api.ocrStatus(),
        api.listNotes(runId),
      ]);
    } catch (e) {
      error = errorText(e);
    }
  }

  onMount(() => {
    load();
    const unlisten = onProgress((p) => {
      if (p.run_id === runId) progress = p;
    });
    return () => unlisten.then((u) => u());
  });

  export async function write() {
    error = "";
    working = true;
    progress = null;
    try {
      steps = await api.analyzeRun(runId);
    } catch (e) {
      error = errorText(e);
    } finally {
      working = false;
      progress = null;
    }
  }

  async function downloadOcr() {
    error = "";
    downloading = true;
    try {
      ocr = await api.downloadOcrModels();
    } catch (e) {
      error = errorText(e);
    } finally {
      downloading = false;
    }
  }

  async function save(step: Step, title: string, description: string) {
    if (title.trim() === step.title && description.trim() === step.description) return;
    try {
      steps = await api.updateStep(runId, step.id, title, description);
    } catch (e) {
      error = errorText(e);
    }
  }

  /** Grow a text box to fit its text, so nothing is cut off or scrolls inside it. */
  function autosize(el: HTMLTextAreaElement) {
    const fit = () => {
      el.style.height = "auto";
      el.style.height = `${el.scrollHeight}px`;
    };
    fit();
    el.addEventListener("input", fit);
    return { destroy: () => el.removeEventListener("input", fit) };
  }

  const fraction = $derived(progress && progress.total > 0 ? progress.done / progress.total : 0);
</script>

<div class="panel">
  <h2>Written with</h2>
  <ul class="plain">
    <li>
      {#if ocr?.ready}
        <span>Text recognition: reads the words on each screenshot</span>
        <span class="chip small">Ready</span>
      {:else}
        <span>
          Text recognition is not installed.
          <span class="muted">With it, steps can name the buttons and fields you used.</span>
        </span>
        <button class="small" onclick={downloadOcr} disabled={downloading}>
          {downloading ? "Downloading…" : "Install (30 MB)"}
        </button>
      {/if}
    </li>
    <li>
      {#if ollama?.selected}
        <span>Local model: {modelLabel(ollama.selected)}</span>
        <button class="small" onclick={() => (nav.tab = "settings")}>Change</button>
      {:else if ollama?.reachable}
        <span class="muted">No local model yet, so steps get plain names you can edit.</span>
        <button class="small" onclick={() => (nav.tab = "settings")}>Get one</button>
      {:else}
        <span class="muted">Ollama is not running, so steps get plain names you can edit.</span>
      {/if}
    </li>
  </ul>
  {#if working}
    <div
      class="progress"
      role="progressbar"
      aria-label="Writing the guide"
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={Math.round(fraction * 100)}
    >
      <div class="bar" style="transform: scaleX({fraction})"></div>
    </div>
    <p class="muted" aria-live="polite">{progress?.message ?? "Starting"}</p>
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
</div>

{#if steps.length > 0}
  <div class="panel">
    <div class="head">
      <h2>Steps</h2>
      <button class="small" onclick={write} disabled={working}>Write again</button>
    </div>
    <p class="muted">
      Correct anything the model got wrong, and add the why: rules, checks and what to do when
      it goes wrong. Notes are used the next time you press Write again. Your edits are kept.
    </p>
    {#if selected.size > 0}
      <div class="selection">
        <span>{selected.size} step{selected.size === 1 ? "" : "s"} selected</span>
        <span class="spacer"></span>
        <button class="small" onclick={() => (selected = new Set())}>Clear</button>
        <button class="small primary" onclick={() => (composing = "selected")}>Add context to them…</button>
      </div>
      {#if composing === "selected"}
        <NoteComposer
          label="Context for the selected steps"
          onsave={(t, src) => saveNote("selected", t, src)}
          oncancel={() => (composing = null)}
        />
      {/if}
    {/if}
    <ol class="steps">
      {#each kept as s, i (s.id)}
        {@const f = s.frame_id !== null ? frameById.get(s.frame_id) : undefined}
        <li>
          <span class="num">
            <input
              type="checkbox"
              aria-label="Select step {i + 1}"
              checked={selected.has(s.id)}
              onchange={() => toggleSelected(s.id)}
            />
            <span aria-hidden="true">{i + 1}</span>
          </span>
          <div class="thumb">
            {#if f && !missing.has(f.id)}
              <img
                src={convertFileSrc(f.abs_path)}
                alt="Screenshot for step {i + 1}"
                loading="lazy"
                onerror={() => (missing = new Set(missing).add(f.id))}
              />
            {:else}
              <span class="muted">{f ? "Screenshot missing" : "No screenshot"}</span>
            {/if}
          </div>
          <div class="text">
            <label class="visually-hidden" for="step-title-{s.id}">Step {i + 1} title</label>
            <textarea
              id="step-title-{s.id}"
              class="title"
              rows="1"
              use:autosize
              value={s.title}
              onchange={(e) => save(s, (e.target as HTMLTextAreaElement).value, s.description)}
            ></textarea>
            <label class="visually-hidden" for="step-desc-{s.id}">Step {i + 1} description</label>
            <textarea
              id="step-desc-{s.id}"
              rows="2"
              use:autosize
              value={s.description}
              onchange={(e) => save(s, s.title, (e.target as HTMLTextAreaElement).value)}
            ></textarea>
            {#each notesFor(notes, s) as n (n.id)}
              <div class="note">
                <span><strong>Why:</strong> {n.text}{n.source === "voice" ? " (spoken)" : ""}</span>
                <ConfirmButton label="Remove" confirm="Remove this note" onconfirm={() => removeNote(n.id)} />
              </div>
            {/each}
            {#if composing === s.id}
              <NoteComposer label="Context for step {i + 1}" onsave={(t, src) => saveNote(s.id, t, src)} oncancel={() => (composing = null)} />
            {/if}
            <div class="meta">
              <span class="muted">{humanize(s.ended_at - s.started_at)}{s.app ? ` · ${s.app}` : ""}{s.user_edited ? " · edited" : ""}</span>
              <span class="spacer"></span>
              {#if composing !== s.id}
                <button class="link" onclick={() => (composing = s.id)}>Add context</button>
              {/if}
              <button class="link" aria-expanded={editing === s.id} onclick={() => (editing = editing === s.id ? null : s.id)}>
                {editing === s.id ? "Done" : "Edit"}
              </button>
              <button class="link muted-link" onclick={() => keep(s.id, false)}>Leave out</button>
            </div>
            {#if editing === s.id}
              <StepEditor
                {runId}
                step={s}
                {frames}
                prev={kept[i - 1] ?? null}
                next={kept[i + 1] ?? null}
                onchange={(next) => (steps = next)}
              />
            {/if}
          </div>
        </li>
      {/each}
    </ol>
    {#if detours.length > 0}
      <details class="detours">
        <summary>Looks like a detour ({detours.length}), left out of the guide</summary>
        <p class="muted">
          These look unrelated to the task: reading the news, a quick sum, another app. Include
          any that belong in the guide.
        </p>
        <ul class="plain">
          {#each detours as d (d.id)}
            <li>
              <span>{d.title} <span class="muted">· {d.app} · {humanize(d.ended_at - d.started_at)}</span></span>
              <button class="small" onclick={() => keep(d.id, true)}>Include</button>
            </li>
          {/each}
        </ul>
      </details>
    {/if}
  </div>
{/if}

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 4px;
  }
  .head h2 {
    margin: 0;
  }
  .progress {
    height: 4px;
    margin-top: 10px;
    background: var(--line);
    border-radius: 2px;
    overflow: hidden;
  }
  .bar {
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform 300ms linear;
  }
  ol.steps {
    list-style: none;
    padding: 0;
    margin: 0;
  }
  ol.steps li {
    display: grid;
    grid-template-columns: 22px 112px minmax(0, 1fr);
    gap: 10px;
    padding: 12px 0;
    border-top: 1px solid var(--line);
  }
  .num {
    font-weight: 600;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    padding-top: 4px;
  }
  .thumb {
    width: 112px;
    height: 70px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--text) 6%, transparent);
    display: grid;
    place-items: center;
    overflow: hidden;
    font-size: 11px;
    text-align: center;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .text textarea {
    display: block;
    width: 100%;
    font: inherit;
    color: var(--text);
    background: transparent;
    border: 1px solid transparent;
    border-radius: 6px;
    padding: 3px 6px;
    resize: none;
    overflow: hidden;
  }
  .text textarea.title {
    font-weight: 600;
  }
  .text textarea:hover {
    border-color: var(--line);
  }
  .text textarea:focus {
    background: var(--control);
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 12px;
    font-size: 12px;
    padding: 2px 7px 0;
  }
  .spacer {
    flex: 1;
  }
  .muted-link {
    color: var(--muted) !important;
  }
  .meta .link {
    white-space: nowrap;
  }
  .num {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }
  .note {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
    margin: 4px 6px;
    padding: 6px 10px;
    background: color-mix(in srgb, var(--accent) 9%, transparent);
    border-radius: 6px;
    font-size: 13px;
  }
  .selection {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 8px 0;
    padding: 6px 10px;
    border-radius: 8px;
    background: var(--accent-soft);
  }
  .detours {
    margin-top: 12px;
    border-top: 1px solid var(--line);
    padding-top: 10px;
  }
  .detours summary {
    color: var(--muted);
    cursor: default;
  }
</style>
