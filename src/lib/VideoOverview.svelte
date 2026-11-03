<script lang="ts">
  import { onMount, tick } from "svelte";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api, errorText, onVideoProgress, type CaptionRow, type VideoProgress } from "./api";

  // The video overview of an exported guide (docs/plan-video.md): make it, play it, and edit its
  // captions. `auto` makes it as soon as the guide is exported, when the Export switch is on.
  let { dir, auto = false }: { dir: string; auto?: boolean } = $props();

  let path = $state<string | null>(null);
  let making = $state(false);
  let progress = $state<VideoProgress | null>(null);
  let model = $state<string | null>(null);
  let fromModel = $state(0);
  let error = $state("");
  let editing = $state<CaptionRow[] | null>(null);
  let captionCount = $state(0);
  let box: HTMLDivElement;

  async function make() {
    error = "";
    making = true;
    progress = null;
    try {
      const o = await api.makeOverview(dir);
      captionCount = o.captions.length;
      path = o.path;
      model = o.model;
      fromModel = o.from_model;
    } catch (e) {
      error = errorText(e);
    } finally {
      making = false;
    }
  }

  async function edit() {
    error = "";
    try {
      editing = await api.overviewCaptions(dir);
      // Start on the first caption, in the middle of the window: at the bottom it would sit
      // behind the Review screen's action bar.
      await tick();
      const first = box.querySelector("input");
      first?.scrollIntoView({ block: "center" });
      first?.focus();
      first?.select();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function remake() {
    if (!editing) return;
    error = "";
    making = true;
    progress = null;
    try {
      const o = await api.remakeOverview(
        dir,
        editing.map((r) => r.caption),
      );
      path = o.path;
      model = null;
      editing = null;
    } catch (e) {
      error = errorText(e);
    } finally {
      making = false;
    }
  }

  onMount(() => {
    const off = onVideoProgress((p) => {
      if (p.dir === dir || dir.startsWith(p.dir) || p.dir.startsWith(dir)) progress = p;
    });
    // Just exported with the switch on: make it (again, if an earlier export had one).
    if (auto) make();
    else api.overviewOf(dir).then((p) => (path = p));
    return () => {
      off.then((u) => u());
    };
  });

  const status = $derived(
    !progress || progress.phase === "captions"
      ? "Writing the captions…"
      : `Making the video: step ${progress.step} of ${progress.steps}`,
  );
</script>

<div class="video" bind:this={box}>
  {#if making}
    <p class="small" role="status">{status}</p>
    <progress max={progress?.steps || 1} value={progress?.phase === "video" ? progress.step : undefined}></progress>
  {:else if editing}
    <p class="small muted">Up to seven words each. Leave one empty to use the step's title.</p>
    <ol class="captions">
      {#each editing as row, k (k)}
        <li>
          <label>
            <span class="muted small">{row.title}</span>
            <input type="text" bind:value={row.caption} maxlength="80" autocomplete="off" spellcheck="true" />
          </label>
        </li>
      {/each}
    </ol>
    <div class="actions">
      <button class="secondary" onclick={() => (editing = null)}>Cancel</button>
      <button class="secondary primary" onclick={remake}>Make again</button>
    </div>
  {:else if path}
    <div class="row">
      <p class="small">
        <strong>Video saved</strong> as <code>overview.mp4</code>, and shown at the top of guide.html.
        {#if model}
          <span class="muted">
            {fromModel >= captionCount ? `Captions by ${model}.` : `Captions by ${model} for ${fromModel} of ${captionCount} steps; the others are the step titles.`}
          </span>
        {/if}
      </p>
      <span class="actions">
        <button class="secondary small" onclick={() => api.playOverview(dir)}>Play</button>
        <button class="secondary small" onclick={edit}>Edit captions</button>
        <button class="secondary small" onclick={() => revealItemInDir(path!)}>Show in Finder</button>
      </span>
    </div>
  {:else}
    <div class="row">
      <p class="small muted">A video of about a minute that walks through the steps, made from the exported screenshots.</p>
      <button class="secondary small" onclick={make}>Make a video overview</button>
    </div>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<style>
  .video {
    display: grid;
    gap: 8px;
    margin-top: 10px;
  }
  .video p {
    margin: 0;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .row p {
    min-width: 0;
  }
  .row > button {
    flex: none;
  }
  .actions {
    display: flex;
    gap: 6px;
    flex: none;
    justify-content: flex-end;
  }
  progress {
    width: 100%;
  }
  .captions {
    margin: 0;
    padding-left: 22px;
    display: grid;
    gap: 8px;
  }
  /* The panel can sit inside a list (the shared library's): its row style must not reach
     these items, or the fields shrink to their text. */
  .captions li {
    display: block;
    min-height: 0;
    padding: 0;
    border: none;
  }
  .captions label {
    display: grid;
    gap: 2px;
    margin: 0;
    font-weight: 400;
  }
  .captions input {
    width: 100%;
    font-weight: 400;
  }
  .small {
    font-size: 12px;
  }
  @media (max-width: 480px) {
    .row {
      flex-direction: column;
      align-items: stretch;
    }
  }
</style>
