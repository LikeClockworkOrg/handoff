<script lang="ts">
  import { onMount } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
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
    type ExportResult,
    type Settings,
  } from "./api";

  let { runId, frames, finished }: { runId: number; frames: FrameView[]; finished: boolean } = $props();

  let steps = $state<Step[]>([]);
  let ollama = $state<OllamaStatus | null>(null);
  let ocr = $state<OcrStatus | null>(null);
  let settings = $state<Settings | null>(null);
  let progress = $state<Progress | null>(null);
  let working = $state(false);
  let downloading = $state(false);
  let exported = $state<ExportResult | null>(null);
  let error = $state("");

  const frameById = $derived(new Map(frames.map((f) => [f.id, f])));

  async function load() {
    try {
      [steps, ollama, ocr, settings] = await Promise.all([
        api.listSteps(runId),
        api.ollamaStatus(),
        api.ocrStatus(),
        api.getSettings(),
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

  async function analyze() {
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

  async function doExport() {
    error = "";
    try {
      const dest = await open({ directory: true, multiple: false, title: "Where should the guide go?" });
      if (!dest) return;
      exported = await api.exportRun(runId, dest as string, settings?.capture_typed_text ?? false);
    } catch (e) {
      error = errorText(e);
    }
  }

  async function reveal() {
    if (!exported) return;
    try {
      await revealItemInDir(exported.guide_path);
    } catch (e) {
      error = errorText(e);
    }
  }

  const percent = $derived(
    progress && progress.total > 0 ? Math.round((progress.done / progress.total) * 100) : 0,
  );
</script>

<div class="panel">
  <h2>Guide</h2>

  {#if steps.length === 0}
    <p class="muted">
      Handoff splits the recording into steps and, with a local model, writes a sentence for each.
    </p>
  {/if}

  <ul class="plain readiness">
    <li>
      {#if ocr?.ready}
        <span>Text recognition ready</span>
      {:else}
        <span class="muted">Text recognition not installed (lets the guide read what was on screen)</span>
        <button class="small" onclick={downloadOcr} disabled={downloading}>
          {downloading ? "Downloading…" : "Download (30 MB)"}
        </button>
      {/if}
    </li>
    <li>
      {#if ollama?.reachable && ollama.selected}
        <span>Local model: {ollama.selected}</span>
      {:else if ollama?.reachable}
        <span class="muted">Ollama is running but has no models. Run <code>ollama pull qwen3:4b</code>.</span>
      {:else}
        <span class="muted">Ollama not running: steps get plain names you can edit.</span>
      {/if}
    </li>
  </ul>

  <button class="big" onclick={analyze} disabled={working}>
    {working ? "Working…" : steps.length === 0 ? "Write the guide" : "Write it again"}
  </button>
  {#if working && progress}
    <div class="progress"><div class="bar" style="width: {percent}%"></div></div>
    <p class="muted">{progress.message}</p>
  {/if}
</div>

{#if steps.length > 0}
  <div class="panel">
    <h2>Steps</h2>
    <p class="muted">Click a title or description to edit it. Your edits are kept if you write the guide again.</p>
    <ol class="steps">
      {#each steps as s (s.id)}
        {@const f = s.frame_id !== null ? frameById.get(s.frame_id) : undefined}
        <li>
          {#if f}
            <img src={convertFileSrc(f.abs_path)} alt="" loading="lazy" />
          {/if}
          <div class="text">
            <input
              type="text"
              value={s.title}
              onchange={(e) => save(s, (e.target as HTMLInputElement).value, s.description)}
            />
            <textarea
              rows="2"
              value={s.description}
              onchange={(e) => save(s, s.title, (e.target as HTMLTextAreaElement).value)}
            ></textarea>
            <div class="muted small-text">
              {humanize(s.ended_at - s.started_at)}{s.app ? ` · ${s.app}` : ""}{s.user_edited ? " · edited" : ""}
            </div>
          </div>
        </li>
      {/each}
    </ol>
  </div>

  <div class="panel">
    <h2>Export</h2>
    <p class="muted">
      Writes a folder with <code>guide.md</code>, the screenshots with clicks marked, and
      <code>playbook.json</code> for an AI agent.
      {#if !finished}Finish the review first so the duration counts.{/if}
    </p>
    <div class="row">
      <button class="secondary" onclick={doExport}>Export guide…</button>
      {#if exported}
        <button class="secondary" onclick={reveal}>Show in folder</button>
      {/if}
    </div>
    {#if exported}
      <p class="muted small-text">Saved to <code>{exported.dir}</code> with {exported.images} screenshots.</p>
    {/if}
  </div>
{/if}

{#if error}
  <p class="error">{error}</p>
{/if}

<style>
  .readiness li {
    font-size: 14px;
  }
  .progress {
    height: 8px;
    background: var(--line);
    border-radius: 4px;
    margin-top: 12px;
    overflow: hidden;
  }
  .bar {
    height: 100%;
    background: var(--accent);
    transition: width 0.3s;
  }
  ol.steps {
    list-style: none;
    padding: 0;
    margin: 0;
    counter-reset: step;
  }
  ol.steps li {
    display: flex;
    gap: 12px;
    padding: 12px 0;
    border-top: 1px solid var(--line);
    counter-increment: step;
  }
  ol.steps li::before {
    content: counter(step);
    font-weight: 700;
    color: var(--muted);
    min-width: 22px;
  }
  ol.steps img {
    width: 120px;
    height: 75px;
    object-fit: cover;
    border-radius: 6px;
    border: 1px solid var(--line);
    flex: 0 0 auto;
  }
  .text {
    flex: 1;
    min-width: 0;
  }
  .text input,
  .text textarea {
    width: 100%;
    font: inherit;
    color: var(--text);
    background: transparent;
    border: 1px solid transparent;
    border-radius: 6px;
    padding: 4px 6px;
  }
  .text input {
    font-weight: 600;
    font-size: 16px;
  }
  .text textarea {
    font-size: 14px;
    resize: vertical;
  }
  .text input:hover,
  .text textarea:hover {
    border-color: var(--line);
  }
  .text input:focus,
  .text textarea:focus {
    outline: none;
    border-color: var(--accent);
    background: var(--bg);
  }
  .small-text {
    font-size: 13px;
  }
</style>
