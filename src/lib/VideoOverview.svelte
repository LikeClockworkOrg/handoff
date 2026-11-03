<script lang="ts">
  import { onMount, tick } from "svelte";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import {
    api,
    errorText,
    onVideoProgress,
    type CaptionRow,
    type VideoEstimate,
    type VideoLength,
    type VideoProgress,
  } from "./api";
  import { LENGTHS, videoSecs } from "./video";

  // The video overview of an exported guide (docs/plan-video.md): choose its length, make it,
  // play it, and edit its captions. `auto` makes it as soon as the guide is exported, when the
  // Export switch is on, at the length remembered in Settings.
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

  let length = $state<VideoLength>("standard");
  let estimate = $state<VideoEstimate | null>(null);
  // Choosing a length for a video that is already made.
  let changing = $state(false);
  let made = $state<{ length: VideoLength; secs: number } | null>(null);

  function choose(l: VideoLength) {
    length = l;
    api.setSetting("video_length", l).catch(() => {});
  }

  // The estimate follows the chosen length while one is being chosen.
  $effect(() => {
    const l = length;
    if (making || (path && !changing)) return;
    api
      .overviewEstimate(dir, l)
      .then((e) => (estimate = e))
      .catch(() => (estimate = null));
  });

  async function make(at: VideoLength | null = length) {
    error = "";
    making = true;
    progress = null;
    try {
      const o = await api.makeOverview(dir, at);
      captionCount = o.captions.length;
      path = o.path;
      model = o.model;
      fromModel = o.from_model;
      made = { length: o.length, secs: o.secs };
      changing = false;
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
      made = { length: o.length, secs: o.secs };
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
    api
      .getSettings()
      .then((s) => (length = s.video_length))
      .catch(() => {});
    // Just exported with the switch on: make it (again, if an earlier export had one), at the
    // remembered length.
    if (auto) make(null);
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

  const estimateText = $derived.by(() => {
    if (!estimate) return "";
    const steps =
      estimate.shown === estimate.steps
        ? `all ${estimate.steps} steps`
        : `${estimate.shown} of ${estimate.steps} steps`;
    const out =
      estimate.left_out > 0
        ? ` (${estimate.left_out} done only sometimes ${estimate.left_out === 1 ? "is" : "are"} left out)`
        : "";
    return `About ${videoSecs(estimate.secs)}, ${steps}${out}.`;
  });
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
  {:else if path && !changing}
    <div class="row">
      <p class="small">
        <strong>Video saved</strong>{made ? `, ${videoSecs(made.secs)}` : ""}, as <code>overview.mp4</code> and at the
        top of guide.html.
        {#if model}
          <span class="muted">
            {fromModel >= captionCount
              ? `Captions by ${model}.`
              : `Captions by ${model} for ${fromModel} of ${captionCount} steps; the others are the step titles.`}
          </span>
        {/if}
      </p>
      <span class="actions wrap">
        <button class="secondary small" onclick={() => api.playOverview(dir)}>Play</button>
        <button class="secondary small" onclick={edit}>Edit captions</button>
        <button class="secondary small" onclick={() => (changing = true)}>Change length</button>
        <button class="secondary small" onclick={() => revealItemInDir(path!)}>Show in Finder</button>
      </span>
    </div>
  {:else}
    <div class="seg" role="radiogroup" aria-label="Video length">
      {#each LENGTHS as l (l.id)}
        <button
          role="radio"
          aria-checked={length === l.id}
          class:on={length === l.id}
          title={l.hint}
          onclick={() => choose(l.id)}>{l.label}</button
        >
      {/each}
    </div>
    <p class="small muted" aria-live="polite">{estimateText || " "}</p>
    <div class="actions">
      {#if changing}<button class="secondary small" onclick={() => (changing = false)}>Cancel</button>{/if}
      <button class="secondary small" onclick={() => make(length)}>{changing ? "Make again at this length" : "Make a video overview"}</button>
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
  .actions {
    display: flex;
    gap: 6px;
    flex: none;
    justify-content: flex-end;
  }
  .actions.wrap {
    flex-wrap: wrap;
    flex: 0 1 auto;
  }
  /* A segmented control, as the window's tabs. */
  .seg {
    display: flex;
    width: fit-content;
    gap: 2px;
    padding: 2px;
    background: color-mix(in srgb, var(--text) 8%, transparent);
    border-radius: 8px;
  }
  .seg button {
    min-width: 84px;
    height: 24px;
    padding: 0 12px;
    border: none;
    background: transparent;
    color: var(--text);
    border-radius: 6px;
    font: inherit;
    font-size: 12px;
    cursor: default;
  }
  .seg button.on {
    background: var(--group);
    font-weight: 600;
    box-shadow:
      0 0.5px 1px rgba(0, 0, 0, 0.15),
      0 1px 3px rgba(0, 0, 0, 0.06);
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
