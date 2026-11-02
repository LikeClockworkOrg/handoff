<script lang="ts">
  import { onMount } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import {
    api,
    humanize,
    when,
    clock,
    errorText,
    type RunDetail,
    type FrameView,
    type GuideCheck,
    type Step,
    type ExportResult,
    included,
  } from "../lib/api";
  import { go, openProcedure } from "../lib/nav.svelte";
  import Steps from "../lib/Steps.svelte";
  import { chooseExportFolder } from "../lib/folders";
  import ConfirmButton from "../lib/ConfirmButton.svelte";
  import StorageNotice from "../lib/StorageNotice.svelte";
  import VideoOverview from "../lib/VideoOverview.svelte";

  let { runId }: { runId: number } = $props();

  // Review runs in order: check what was captured, write the guide, export it.
  type Stage = "check" | "guide" | "export";
  const stages: { id: Stage; label: string }[] = [
    { id: "check", label: "1 Check" },
    { id: "guide", label: "2 Guide" },
    { id: "export", label: "3 Export" },
  ];
  let stage = $state<Stage>("check");

  let detail = $state<RunDetail | null>(null);
  let selected = $state<FrameView | null>(null);
  const maskCount = $derived(detail?.frames.reduce((n, f) => n + f.masks.filter((m) => m.active).length, 0) ?? 0);
  const blurredIn = (f: FrameView) => f.masks.filter((m) => m.active).length;
  let error = $state("");
  let missing = $state(new Set<number>());

  // Hide an area: drag a rectangle, then apply or cancel it.
  let hiding = $state(false);
  let drag = $state<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  let pending = $state(false);
  let previewEl = $state<HTMLImageElement | null>(null);
  let bust = $state(0);

  // Guide and export.
  let steps = $state<Step[]>([]);
  let writing = $state(false);
  let stepsRef = $state<{ write: () => Promise<void> } | null>(null);
  let countRun = $state(true);
  let exporting = $state(false);
  let exported = $state<ExportResult | null>(null);
  // Each export gets a fresh video panel (the folder name stays the same when exporting again).
  let exports = $state(0);
  // Make the video overview with every export (Settings remembers it).
  let videoOn = $state(false);

  function setVideo(on: boolean) {
    videoOn = on;
    api.setSetting("video_overview", String(on)).catch((e) => (error = errorText(e)));
  }
  let typedOn = $state(false);

  const counted = $derived(detail?.run.status === "final");

  // A recording made while following a guide: what it found about the guide.
  let check = $state<GuideCheck | null>(null);
  let checkSaved = $state<string | null>(null);

  async function loadCheck() {
    try {
      check = await api.guideCheck(runId);
    } catch {
      check = null; // not written yet: the panel says so below
    }
  }

  async function saveCheck() {
    error = "";
    try {
      const dest = await open({ directory: true, multiple: false, title: "Where should the report for the guide's author go?" });
      if (!dest) return;
      checkSaved = await api.saveGuideCheck(runId, dest as string);
    } catch (e) {
      error = errorText(e);
    }
  }

  // The guide may have been written since Review opened: check again on reaching Export.
  $effect(() => {
    if (stage === "export") loadCheck();
  });

  // The runs the task's procedure was built from, when it has one.
  let procedureRuns = $state<number[] | null>(null);

  async function load() {
    try {
      detail = await api.runDetail(runId);
      keepSelection();
      [steps, typedOn] = await Promise.all([
        api.listSteps(runId),
        api.getSettings().then((s) => s.capture_typed_text),
      ]);
      await loadCheck();
      const p = (await api.getProcedure(detail.task.id)).procedure;
      procedureRuns = p ? [...p.runs, ...p.excluded] : null;
    } catch (e) {
      error = errorText(e);
    }
  }

  function keepSelection() {
    if (detail && (!selected || !detail.frames.some((f) => f.id === selected?.id))) {
      selected = detail.frames[0] ?? null;
    }
  }

  async function apply(p: Promise<RunDetail>) {
    error = "";
    try {
      detail = await p;
      keepSelection();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function discard() {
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

  function plural(n: number, one: string, many = `${one}s`) {
    return `${n} ${n === 1 ? one : many}`;
  }

  // ---- hide an area ----

  function pos(e: PointerEvent) {
    const r = previewEl!.getBoundingClientRect();
    return {
      x: Math.min(Math.max(e.clientX - r.left, 0), r.width),
      y: Math.min(Math.max(e.clientY - r.top, 0), r.height),
    };
  }

  function dragStart(e: PointerEvent) {
    if (!hiding || !previewEl || pending) return;
    const p = pos(e);
    drag = { x0: p.x, y0: p.y, x1: p.x, y1: p.y };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    e.preventDefault();
  }

  function dragMove(e: PointerEvent) {
    if (!drag || pending) return;
    const p = pos(e);
    drag = { ...drag, x1: p.x, y1: p.y };
  }

  function dragEnd() {
    if (!drag || pending) return;
    const tiny = Math.abs(drag.x1 - drag.x0) < 4 || Math.abs(drag.y1 - drag.y0) < 4;
    if (tiny) drag = null;
    else pending = true;
  }

  function cancelHide() {
    drag = null;
    pending = false;
    hiding = false;
  }

  async function applyHide() {
    if (!drag || !previewEl || !selected) return;
    const r = previewEl.getBoundingClientRect();
    const sx = selected.w / r.width;
    const sy = selected.h / r.height;
    const box = drag;
    const fid = selected.id;
    cancelHide();
    await apply(
      api.blurFrameRegion(
        runId,
        fid,
        Math.round(Math.min(box.x0, box.x1) * sx),
        Math.round(Math.min(box.y0, box.y1) * sy),
        Math.round(Math.abs(box.x1 - box.x0) * sx),
        Math.round(Math.abs(box.y1 - box.y0) * sy),
      ),
    );
    bust = Date.now(); // reload the changed file
  }

  function src(path: string): string {
    const u = convertFileSrc(path);
    return bust ? `${u}?v=${bust}` : u;
  }

  // The next screenshot after the one shown that has an area blurred, wrapping round.
  function nextBlurred() {
    if (!detail || !selected) return;
    const i = detail.frames.findIndex((f) => f.id === selected!.id);
    const order = [...detail.frames.slice(i + 1), ...detail.frames.slice(0, i + 1)];
    const next = order.find((f) => f.masks.length > 0);
    if (next) {
      selected = next;
      document.getElementById(`thumb-${next.id}`)?.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
  }

  function stripKeys(e: KeyboardEvent) {
    if (!detail || !selected || (e.key !== "ArrowRight" && e.key !== "ArrowLeft")) return;
    const i = detail.frames.findIndex((f) => f.id === selected!.id);
    const next = detail.frames[i + (e.key === "ArrowRight" ? 1 : -1)];
    if (next) {
      selected = next;
      e.preventDefault();
      document.getElementById(`thumb-${next.id}`)?.focus();
    }
  }

  // ---- export ----

  async function doExport() {
    error = "";
    exporting = true;
    try {
      const dest = await chooseExportFolder("Where should the guide go?");
      if (!dest) return;
      exported = await api.exportRun(runId, dest as string, typedOn);
      exports += 1;
      if (countRun && !counted) await api.finalizeRun(runId);
      detail = await api.runDetail(runId);
    } catch (e) {
      error = errorText(e);
    } finally {
      exporting = false;
    }
  }

  async function countOnly() {
    error = "";
    try {
      await api.finalizeRun(runId);
      detail = await api.runDetail(runId);
    } catch (e) {
      error = errorText(e);
    }
  }

  async function reveal() {
    if (!exported) return;
    try {
      await revealItemInDir(exported.html_path);
    } catch (e) {
      error = errorText(e);
    }
  }

  onMount(load);
  onMount(() => {
    api.getSettings().then((s) => (videoOn = s.video_overview)).catch(() => {});
  });
</script>

<StorageNotice />

{#if detail}
  <header class="review-head">
    <h1>{detail.task.name}</h1>
    <p class="muted">
      {when(detail.run.started_at)} · {humanize(detail.active_ms)} active · {plural(detail.frames.length, "screenshot")}{detail
        .run.paused_ms > 0
        ? ` · ${humanize(detail.run.paused_ms)} paused`
        : ""}
    </p>
    <p class="usually">
      {#if detail.usually}
        This task {detail.usually}{counted ? "" : ", not counting this run yet"}.
      {:else}
        {counted ? "This is the first counted run of this task." : "Not counted yet: count it on the Export step."}
      {/if}
    </p>
  </header>

  <div class="tabs stages" role="tablist" aria-label="Review steps">
    {#each stages as s}
      <button role="tab" aria-selected={stage === s.id} class:active={stage === s.id} onclick={() => (stage = s.id)}>
        {s.label}
      </button>
    {/each}
  </div>

  {#if stage === "check"}
    <p class="lead">Check what was captured. Anything you remove here stays out of the guide.</p>

    <div class="panel">
      <h2>Apps</h2>
      <ul class="plain">
        {#each detail.apps as a (a.app)}
          <li>
            <span>
              {a.app || "Unknown app"}
              <span class="muted">· {plural(a.frames, "screenshot")}, {plural(a.events, "click or key", "clicks and keys")}</span>
            </span>
            <ConfirmButton label="Remove all" confirm="Remove everything from {a.app}" onconfirm={() => apply(api.purgeApp(runId, a.app))} />
          </li>
        {:else}
          <li class="muted">Nothing left in this recording.</li>
        {/each}
      </ul>
    </div>

    {#if detail.titles.length > 0}
      <div class="panel">
        <h2>Window titles</h2>
        <p class="muted">These appear in the guide. Leave out any that name a person, a customer or a file that should stay private.</p>
        <ul class="plain">
          {#each detail.titles as t (t.title)}
            <li>
              <span>{t.title} <span class="muted">· {t.app}</span></span>
              <ConfirmButton label="Leave out" confirm="Leave this title out" onconfirm={() => apply(api.clearTitle(runId, t.title))} />
            </li>
          {/each}
        </ul>
      </div>
    {/if}

    {#if detail.idle_gaps.length > 0 || detail.pauses.some((p) => p.ended_at)}
      <div class="panel">
        <h2>Breaks</h2>
        <ul class="plain">
          {#each detail.idle_gaps as g}
            <li>
              <span>Nothing happened for {humanize(g.end - g.start)} from {offset(g.start)}. Was that a break?</span>
              <button class="small" onclick={() => apply(api.markPause(runId, g.start, g.end))}>Yes, don't count it</button>
            </li>
          {/each}
          {#each detail.pauses as p}
            {#if p.ended_at}
              <li>
                <span class="muted">
                  Paused {humanize(p.ended_at - p.started_at)} at {offset(p.started_at)}
                  ({p.reason === "user" ? "you paused" : p.reason === "idle" ? "marked as a break" : p.reason.replace("exclusion:", "") + " was in front"})
                </span>
                {#if p.reason === "idle"}
                  <button class="small" onclick={() => apply(api.removePause(runId, p.id))}>Count it again</button>
                {/if}
              </li>
            {/if}
          {/each}
        </ul>
      </div>
    {/if}

    {#if selected}
      <div class="panel">
        <h2>Screenshots</h2>
        {#if maskCount > 0}
          <div class="blur-note">
            <p class="muted">
              {maskCount} {maskCount === 1 ? "area holds" : "areas hold"} a personal detail, such as an
              email address or card number, and {maskCount === 1 ? "is" : "are"} blurred in the guide.
              Screenshots with one are marked in the strip.
            </p>
            <button class="small" onclick={nextBlurred}>Next blurred screenshot</button>
          </div>
        {/if}
        {#if missing.has(selected.id)}
          <div class="placeholder">Screenshot not found. Is the drive with your recordings connected?</div>
        {:else}
          <div
            class="preview-wrap"
            class:hiding
            onpointerdown={dragStart}
            onpointermove={dragMove}
            onpointerup={dragEnd}
            onpointercancel={cancelHide}
            role="presentation"
          >
            <img
              class="preview"
              bind:this={previewEl}
              src={src(selected.abs_path)}
              alt="Screenshot at {offset(selected.ts)} in {selected.app || 'an unknown app'}"
              draggable="false"
              onerror={() => (missing = new Set(missing).add(selected!.id))}
            />
            {#each selected.masks as m (m.id)}
              <div
                class="mask"
                class:shown={!m.active}
                title={m.active ? `Blurred in the guide: ${m.what}` : `Shown in the guide: ${m.what}`}
                style="left:{(m.x / selected.w) * 100}%; top:{(m.y / selected.h) * 100}%; width:{(m.w / selected.w) * 100}%; height:{(m.h / selected.h) * 100}%"
              ></div>
            {/each}
            {#if drag}
              <div
                class="marquee"
                style="left:{Math.min(drag.x0, drag.x1)}px; top:{Math.min(drag.y0, drag.y1)}px; width:{Math.abs(drag.x1 - drag.x0)}px; height:{Math.abs(drag.y1 - drag.y0)}px"
              ></div>
            {/if}
          </div>
        {/if}
        <div class="stat-row">
          <span class="muted">{offset(selected.ts)} · {selected.app}{selected.window_title && selected.window_title !== selected.app ? ` · ${selected.window_title}` : ""}{selected.redacted ? " · edited" : ""}</span>
          <span class="tools">
            {#if pending}
              <button class="small" onclick={cancelHide}>Cancel</button>
              <button class="small primary" onclick={applyHide}>Hide this area</button>
            {:else}
              <button class="small" aria-pressed={hiding} onclick={() => (hiding ? cancelHide() : (hiding = true))}>
                {hiding ? "Drag over the area…" : "Hide an area"}
              </button>
              <ConfirmButton label="Delete" confirm="Delete this screenshot" onconfirm={() => apply(api.deleteFrame(runId, selected!.id))} />
            {/if}
          </span>
        </div>
        {#if selected.masks.length > 0}
          <ul class="plain masks">
            {#each selected.masks as m (m.id)}
              <li>
                <span>{m.active ? "Blurred" : "Shown"}: {m.what}</span>
                <button class="small" onclick={() => apply(api.setMaskActive(runId, m.id, !m.active))}>
                  {m.active ? "Show" : "Blur again"}
                </button>
              </li>
            {/each}
          </ul>
        {/if}
        <div class="strip" role="listbox" aria-label="Screenshots" tabindex="-1" onkeydown={stripKeys}>
          {#each detail.frames as f (f.id)}
            <button
              id="thumb-{f.id}"
              class="thumb"
              role="option"
              aria-selected={f.id === selected.id}
              aria-label="Screenshot at {offset(f.ts)}, {f.app}{blurredIn(f) ? `, ${blurredIn(f)} blurred` : ''}"
              tabindex={f.id === selected.id ? 0 : -1}
              class:current={f.id === selected.id}
              onclick={() => (selected = f)}
            >
              {#if missing.has(f.id)}
                <span class="muted">?</span>
              {:else}
                <img src={src(f.abs_path)} alt="" loading="lazy" onerror={() => (missing = new Set(missing).add(f.id))} />
              {/if}
              {#if blurredIn(f)}
                <span class="blur-mark" aria-hidden="true"></span>
              {/if}
            </button>
          {/each}
        </div>
      </div>
    {/if}
  {:else if stage === "guide"}
    <Steps bind:this={stepsRef} bind:steps bind:working={writing} {runId} frames={detail.frames} />
  {:else}
    <div class="panel">
      <h2>Export</h2>
      <p>
        Writes a folder with <strong>guide.html</strong> to open in any browser or attach to an
        email, the same guide as <strong>guide.pdf</strong> to print or send,
        <strong>guide.docx</strong> to import into Confluence, SharePoint or Google Docs,
        <code>guide-for-notion.zip</code> for Notion's import and <code>guide.md</code>, the
        screenshots with each click marked in red, and <code>playbook.json</code> with the same
        steps for an AI assistant.
      </p>
      {#if steps.filter(included).length === 0}
        <p class="muted">The guide has no steps yet. Write it on the Guide step first.</p>
      {/if}
      {#if counted}
        <p class="muted">This run counts toward how long the task usually takes.</p>
      {:else}
        <label class="switch">
          <input type="checkbox" bind:checked={countRun} />
          Count this run toward how long the task usually takes
        </label>
      {/if}
      <label class="switch">
        <input type="checkbox" checked={videoOn} onchange={(e) => setVideo((e.currentTarget as HTMLInputElement).checked)} />
        Also make a video overview, about a minute long
      </label>
      {#if exported}
        <div class="done" role="status">
          <p><strong>Guide saved.</strong> {plural(exported.images, "screenshot")} in <code class="path">{exported.dir}</code></p>
          <span class="done-actions">
            <button class="secondary" onclick={() => api.followGuide(exported!.dir)}>Follow this guide</button>
            <button class="secondary" onclick={reveal}>Show in Finder</button>
          </span>
        </div>
        {#key exports}
          <VideoOverview dir={exported.dir} auto={videoOn} />
        {/key}
      {/if}
    </div>
    {#if check}
      <div class="panel">
        <h2>Checking the guide</h2>
        {#if check.guide_missing}
          <p class="muted">This recording followed “{check.guide_title}”, whose folder is not there any more ({check.guide_dir}).</p>
        {:else if check.findings.length === 0}
          <p>Every step of “{check.guide_title}” was done, in about the time it says, and nothing else. Nothing to change.</p>
        {:else}
          <p class="muted">What happened when “{check.guide_title}” was followed, for the person who wrote it:</p>
          <ul class="plain findings">
            {#each check.findings as f, k (k)}
              <li>
                <span>
                  <strong>{f.kind === "not_found" ? "Not done" : f.kind === "slow" ? "Slow" : "Added"}:</strong>
                  {f.step ? `step ${f.step}, ` : ""}{f.title}. <span class="muted">{f.detail}</span>
                </span>
              </li>
            {/each}
          </ul>
        {/if}
        {#if !check.guide_missing}
          <div class="done-actions">
            <button class="secondary" onclick={saveCheck}>Save the report…</button>
            {#if checkSaved}<button class="secondary" onclick={() => revealItemInDir(checkSaved!)}>Show in Finder</button>{/if}
          </div>
        {/if}
      </div>
    {/if}
    {#if procedureRuns !== null && !procedureRuns.includes(runId) && steps.filter(included).length > 0 && !check}
      <div class="panel">
        <h2>Procedure</h2>
        <p class="muted">
          This task has a procedure from {procedureRuns.length} other recordings. Add this one to see
          what it did differently: a step left out, a new step, another way of doing a part.
        </p>
        <button class="secondary" onclick={() => openProcedure(detail!.task.id, true)}>Compare with the procedure</button>
      </div>
    {/if}
  {/if}

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  <div class="action-bar">
    {#if stage === "check"}
      <ConfirmButton size="secondary" label="Delete recording" confirm="Delete the whole recording" onconfirm={discard} />
      <span class="spacer"></span>
      <button class="big" onclick={() => (stage = "guide")}>Next: guide</button>
    {:else if stage === "guide"}
      <button class="secondary" onclick={() => (stage = "check")}>Back</button>
      <span class="spacer"></span>
      {#if steps.length === 0}
        <button class="big" onclick={() => stepsRef?.write()} disabled={writing}>{writing ? "Writing…" : "Write the guide"}</button>
      {:else}
        <button class="big" onclick={() => (stage = "export")} disabled={writing}>Next: export</button>
      {/if}
    {:else}
      <button class="secondary" onclick={() => (stage = "guide")}>Back</button>
      {#if !counted && !exported}
        <button class="secondary" onclick={countOnly}>Count without exporting</button>
      {/if}
      <span class="spacer"></span>
      <button class="big" onclick={doExport} disabled={exporting || steps.filter(included).length === 0}>
        {exporting ? "Exporting…" : exported ? "Export again…" : "Export guide…"}
      </button>
    {/if}
  </div>
{:else if error}
  <p class="error" role="alert">{error}</p>
{:else}
  <p class="muted">Loading…</p>
{/if}

<style>
  .done-actions {
    display: flex;
    gap: 6px;
    flex: none;
  }
  .review-head {
    margin-bottom: 12px;
  }
  .review-head p {
    margin: 0;
  }
  .usually {
    margin-top: 4px !important;
    font-weight: 600;
  }
  .stages {
    margin: 0 0 14px;
  }
  .lead {
    color: var(--muted);
  }
  .preview-wrap {
    position: relative;
    line-height: 0;
    touch-action: none;
  }
  .mask {
    position: absolute;
    background: color-mix(in srgb, var(--text) 55%, transparent);
    backdrop-filter: blur(6px);
    border-radius: 3px;
    pointer-events: none;
  }
  .mask.shown {
    background: none;
    backdrop-filter: none;
    outline: 2px dashed var(--accent);
  }
  .masks li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }
  .preview-wrap.hiding {
    cursor: crosshair;
  }
  .preview,
  .placeholder {
    width: 100%;
    border-radius: 8px;
    background: color-mix(in srgb, var(--text) 6%, transparent);
    user-select: none;
  }
  .placeholder {
    display: grid;
    place-items: center;
    aspect-ratio: 16 / 10;
    padding: 16px;
    text-align: center;
    color: var(--muted);
  }
  .marquee {
    position: absolute;
    border: 2px solid var(--accent);
    background: color-mix(in srgb, var(--accent) 22%, transparent);
    pointer-events: none;
  }
  .tools {
    display: flex;
    gap: 6px;
    flex: none;
  }
  .strip {
    display: flex;
    gap: 6px;
    overflow-x: auto;
    padding: 8px 2px 4px;
  }
  .thumb {
    flex: 0 0 auto;
    width: 88px;
    height: 55px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 6px;
    background: color-mix(in srgb, var(--text) 6%, transparent);
    overflow: hidden;
    display: grid;
    place-items: center;
  }
  .thumb.current {
    border-color: var(--accent);
  }
  .thumb {
    position: relative;
  }
  /* A screenshot with an area blurred in the guide. */
  .blur-mark {
    position: absolute;
    right: 4px;
    bottom: 4px;
    width: 14px;
    height: 8px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--text) 55%, transparent);
    box-shadow: 0 0 0 1.5px var(--bg);
  }
  .blur-note {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }
  .blur-note p {
    margin: 0;
  }
  .blur-note button {
    flex: 0 0 auto;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .done {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 10px;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--ok-bg);
    color: var(--ok-text);
  }
  .done p {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
