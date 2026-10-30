<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { api, errorText, type Step, type FrameView, type Markup, type Shape } from "./api";

  // Editing one step of the guide: its place, and its screenshot (which one, a crop, boxes and
  // arrows). What is drawn is kept as data and drawn at export; the recording is not changed.
  let {
    runId,
    step,
    frames,
    prev,
    next,
    onchange,
  }: {
    runId: number;
    step: Step;
    /** The run's screenshots; the step's own are picked from them. */
    frames: FrameView[];
    /** The steps before and after it in the guide, if any. */
    prev: Step | null;
    next: Step | null;
    onchange: (steps: Step[]) => void;
  } = $props();

  type Tool = "box" | "arrow" | "crop";
  let tool = $state<Tool>("box");
  let error = $state("");
  let busy = $state(false);
  let drag = $state<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  let previewEl = $state<HTMLImageElement | null>(null);

  const own = $derived(frames.filter((f) => !f.deleted && f.ts >= step.started_at && f.ts <= step.ended_at));
  const shown = $derived(frames.find((f) => f.id === step.frame_id) ?? null);
  const markup = $derived<Markup>(step.markup ?? { crop: null, shapes: [] });

  async function run(p: Promise<Step[]>) {
    error = "";
    busy = true;
    try {
      onchange(await p);
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  // Pointer position as the frame's pixels.
  function toImage(e: PointerEvent): { x: number; y: number } | null {
    if (!previewEl || !shown) return null;
    const r = previewEl.getBoundingClientRect();
    const x = Math.round(((e.clientX - r.left) / r.width) * shown.w);
    const y = Math.round(((e.clientY - r.top) / r.height) * shown.h);
    return { x: Math.max(0, Math.min(shown.w, x)), y: Math.max(0, Math.min(shown.h, y)) };
  }

  function down(e: PointerEvent) {
    const p = toImage(e);
    if (!p || busy) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { x0: p.x, y0: p.y, x1: p.x, y1: p.y };
  }

  function move(e: PointerEvent) {
    const p = toImage(e);
    if (drag && p) drag = { ...drag, x1: p.x, y1: p.y };
  }

  function up() {
    if (!drag) return;
    const d = drag;
    drag = null;
    // A click, not a drag: nothing to draw.
    if (Math.abs(d.x1 - d.x0) < 8 && Math.abs(d.y1 - d.y0) < 8) return;
    const next: Markup = { crop: markup.crop, shapes: [...markup.shapes] };
    if (tool === "crop") {
      next.crop = {
        x: Math.min(d.x0, d.x1),
        y: Math.min(d.y0, d.y1),
        w: Math.abs(d.x1 - d.x0),
        h: Math.abs(d.y1 - d.y0),
      };
    } else {
      next.shapes.push({ kind: tool, x1: d.x0, y1: d.y0, x2: d.x1, y2: d.y1 });
    }
    run(api.setStepMarkup(runId, step.id, next));
  }

  function undoLast() {
    const next: Markup = { crop: markup.crop, shapes: markup.shapes.slice(0, -1) };
    run(api.setStepMarkup(runId, step.id, next));
  }

  // Arrowhead points for an arrow ending at x2, y2, sized to the image.
  function head(s: Shape, w: number): string {
    const dx = s.x2 - s.x1;
    const dy = s.y2 - s.y1;
    const len = Math.max(1, Math.hypot(dx, dy));
    const [ux, uy] = [dx / len, dy / len];
    const size = Math.max(3, Math.min(6, Math.round(w / 300))) * 5;
    const [bx, by] = [s.x2 - ux * size, s.y2 - uy * size];
    const [sx, sy] = [-uy * size * 0.55, ux * size * 0.55];
    return `${s.x2},${s.y2} ${bx + sx},${by + sy} ${bx - sx},${by - sy}`;
  }

</script>

<div class="editor">
  <div class="row">
    <button class="small" disabled={busy || !prev} onclick={() => prev && run(api.swapSteps(runId, step.id, prev.id))}>Move up</button>
    <button class="small" disabled={busy || !next} onclick={() => next && run(api.swapSteps(runId, step.id, next.id))}>Move down</button>
    <button class="small" disabled={busy || !next} onclick={() => next && run(api.mergeSteps(runId, step.id, next.id))}>
      Merge with the next step
    </button>
  </div>

  {#if own.length > 1}
    <p class="label">Screenshots in this step</p>
    <ul class="frames" aria-label="Screenshots in this step">
      {#each own as f, k (f.id)}
        <li>
          <img src={convertFileSrc(f.abs_path)} alt="Screenshot {k + 1} of the step" class:current={f.id === step.frame_id} loading="lazy" />
          <span class="frame-actions">
            {#if f.id === step.frame_id}
              <span class="muted small-text">In the guide</span>
            {:else}
              <button class="small" disabled={busy} onclick={() => run(api.setStepFrame(runId, step.id, f.id))}>Show this</button>
            {/if}
            {#if f.ts > step.started_at}
              <button class="small" disabled={busy} onclick={() => run(api.splitStep(runId, step.id, f.id))}>Split here</button>
            {/if}
          </span>
        </li>
      {/each}
    </ul>
  {/if}

  {#if shown}
    <div class="tools">
      <div class="tabs" role="radiogroup" aria-label="Drawing tool">
        {#each [["box", "Box"], ["arrow", "Arrow"], ["crop", "Crop"]] as [t, label] (t)}
          <button role="radio" aria-checked={tool === t} class:active={tool === t} onclick={() => (tool = t as Tool)}>{label}</button>
        {/each}
      </div>
      <span class="spacer"></span>
      <button class="small" disabled={busy || markup.shapes.length === 0} onclick={undoLast}>Remove last</button>
      <button class="small" disabled={busy || (!markup.crop && markup.shapes.length === 0)} onclick={() => run(api.setStepMarkup(runId, step.id, null))}>
        Clear
      </button>
    </div>
    <p class="muted small-text">
      Drag on the picture to {tool === "crop" ? "keep only that part of it" : tool === "box" ? "draw a box around something" : "point at something; the arrow points where you let go"}.
    </p>
    <div
      class="canvas"
      role="presentation"
      onpointerdown={down}
      onpointermove={move}
      onpointerup={up}
      onpointercancel={() => (drag = null)}
    >
      <img bind:this={previewEl} src={convertFileSrc(shown.abs_path)} alt="The step's screenshot" draggable="false" />
      <svg viewBox="0 0 {shown.w} {shown.h}" preserveAspectRatio="none" aria-hidden="true">
        {#if markup.crop}
          {@const c = markup.crop}
          <path class="outside" fill-rule="evenodd" d="M0 0H{shown.w}V{shown.h}H0Z M{c.x} {c.y}h{c.w}v{c.h}h-{c.w}Z" />
          <rect class="crop" x={c.x} y={c.y} width={c.w} height={c.h} />
        {/if}
        {#each markup.shapes as s, k (k)}
          {#if s.kind === "box"}
            <rect class="shape" x={Math.min(s.x1, s.x2)} y={Math.min(s.y1, s.y2)} width={Math.abs(s.x2 - s.x1)} height={Math.abs(s.y2 - s.y1)} />
          {:else}
            <line class="shape" x1={s.x1} y1={s.y1} x2={s.x2} y2={s.y2} />
            <polygon class="head" points={head(s, shown.w)} />
          {/if}
        {/each}
        {#if drag}
          {#if tool === "arrow"}
            <line class="shape" x1={drag.x0} y1={drag.y0} x2={drag.x1} y2={drag.y1} />
          {:else}
            <rect
              class={tool === "crop" ? "crop" : "shape"}
              x={Math.min(drag.x0, drag.x1)}
              y={Math.min(drag.y0, drag.y1)}
              width={Math.abs(drag.x1 - drag.x0)}
              height={Math.abs(drag.y1 - drag.y0)}
            />
          {/if}
        {/if}
      </svg>
    </div>
  {:else}
    <p class="muted">This step has no screenshot to draw on.</p>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<style>
  .editor {
    display: grid;
    gap: 8px;
    margin: 6px 6px 2px;
    padding: 10px 12px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--text) 4%, transparent);
  }
  .editor p {
    margin: 0;
  }
  .row,
  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .row button,
  .tools button.small {
    flex: none;
    width: auto;
  }
  .tools .tabs {
    margin: 0;
  }
  .tools .tabs button {
    min-width: 0;
  }
  .spacer {
    flex: 1;
  }
  .label {
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }
  .frames {
    display: flex;
    gap: 10px;
    overflow-x: auto;
    list-style: none;
    margin: 0;
    padding: 0 0 4px;
  }
  .frames li {
    display: grid;
    gap: 4px;
    flex: 0 0 auto;
    width: 112px;
  }
  .frames img {
    width: 112px;
    height: 70px;
    object-fit: cover;
    border-radius: 5px;
    border: 2px solid transparent;
  }
  .frames img.current {
    border-color: var(--accent);
  }
  .frame-actions {
    display: grid;
    gap: 4px;
    justify-items: stretch;
    text-align: center;
  }
  .small-text {
    font-size: 12px;
  }
  .canvas {
    position: relative;
    cursor: crosshair;
    touch-action: none;
    user-select: none;
  }
  .canvas img {
    display: block;
    width: 100%;
    border-radius: 6px;
    border: 1px solid var(--line);
  }
  .canvas svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }
  .shape {
    fill: none;
    stroke: rgb(220, 38, 38);
    stroke-width: 2.5;
    vector-effect: non-scaling-stroke;
  }
  .head {
    fill: rgb(220, 38, 38);
  }
  .crop {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-dasharray: 8 6;
    vector-effect: non-scaling-stroke;
  }
  .outside {
    fill: rgba(0, 0, 0, 0.45);
  }
</style>
