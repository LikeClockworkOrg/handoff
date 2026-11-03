<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api, errorText, type FollowView } from "./lib/api";
  import { useSystemAccent } from "./lib/accent";

  // Follow along: one step at a time beside the work, from an exported guide. Next and Back hand
  // the focus back to the app being worked in. "Move on by itself" turns the page when the next
  // step is started there.
  let view = $state<FollowView | null>(null);
  let error = $state("");
  let zoomed = $state(false);
  // Recording while following, to check the guide.
  let recording = $state(false);

  async function refreshRecording() {
    recording = (await api.recordingStatus().catch(() => null)) !== null;
  }

  async function recordWhileFollowing() {
    error = "";
    try {
      await api.followRecord();
      recording = true;
    } catch (e) {
      error = errorText(e);
    }
  }

  async function stopRecording() {
    try {
      await api.followStop();
    } catch (e) {
      error = errorText(e);
    }
    recording = false;
  }

  const guide = $derived(view?.guide ?? null);

  // The guide's brand, from its export: its accent on the progress line and buttons (over the
  // system's), and its logo in the header. Fonts and layout stay the window's own.
  async function accent() {
    await useSystemAccent();
    const brand = view?.guide?.brand?.accent;
    if (brand) document.documentElement.style.setProperty("--accent", brand);
  }
  const page = $derived(guide && view ? guide.pages[view.page] : null);
  const total = $derived(guide?.pages.length ?? 0);

  async function load() {
    try {
      view = await api.following();
      zoomed = false;
      accent();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function go(to: number, handBack = true) {
    if (!view || to < 0 || to >= total) return;
    view = { ...view, page: to };
    zoomed = false;
    await api.followPage(to, handBack);
  }

  async function watch(on: boolean) {
    try {
      await api.followWatch(on);
      if (view) view = { ...view, watching: on };
    } catch (e) {
      error = errorText(e);
    }
  }

  async function pick(dir: string) {
    try {
      await api.followGuide(dir);
      await load();
    } catch (e) {
      error = errorText(e);
    }
  }

  onMount(() => {
    accent();
    load();
    refreshRecording();
    const loaded = listen("follow-load", load);
    const advanced = listen<number>("follow-advance", (e) => {
      if (view) view = { ...view, page: e.payload };
      zoomed = false;
    });
    const closing = getCurrentWindow().onCloseRequested(async () => {
      await api.followClose();
    });
    const keys = (e: KeyboardEvent) => {
      if (!view || (e.target as HTMLElement)?.closest?.("input, textarea")) return;
      if (e.key === "ArrowRight" || e.key === " ") {
        e.preventDefault();
        go(view.page + 1);
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        go(view.page - 1);
      } else if (e.key === "Escape" && zoomed) {
        zoomed = false;
      }
    };
    window.addEventListener("keydown", keys);
    return () => {
      loaded.then((u) => u());
      advanced.then((u) => u());
      closing.then((u) => u());
      window.removeEventListener("keydown", keys);
    };
  });
</script>

<svelte:window
  onfocus={() => {
    accent();
    refreshRecording();
  }}
/>

<main>
  {#if !guide}
    <p class="muted">{error || "Loading the guide…"}</p>
  {:else if guide.pack.length > 0}
    <h1>{guide.title}</h1>
    <p class="muted">Pick the task to follow.</p>
    <ul class="pack">
      {#each guide.pack as t (t.dir)}
        <li><button class="secondary" onclick={() => pick(t.dir)}>{t.name}</button></li>
      {/each}
    </ul>
  {:else if page && view}
    <header>
      {#if guide.brand?.logo}<img class="brand-logo" src={convertFileSrc(guide.brand.logo)} alt={guide.brand.organisation ?? "Logo"} />{/if}
      <h1>{guide.title}</h1>
      <div class="where">
        <span class="muted">Step {view.page + 1} of {total}</span>
        <div class="track" aria-hidden="true"><div class="fill" style="transform: scaleX({(view.page + 1) / total})"></div></div>
      </div>
    </header>

    <section class="page" aria-live="polite">
      {#if page.kind === "conditional"}
        <p class="kind">
          Only sometimes{page.how_often ? `, ${page.how_often}` : ""}.
          {page.condition ? `When: ${page.condition.replace(/\.$/, "")}.` : "When is not known yet: ask the person who handed it over."}
        </p>
      {:else if page.kind === "alternatives"}
        <p class="kind">One of these, depending on the case:</p>
      {/if}
      {#each page.choices as s, k (k)}
        <article class:choice={page.choices.length > 1}>
          <h2>{page.choices.length > 1 ? `${String.fromCharCode(97 + k)}. ` : ""}{s.title}</h2>
          {#if s.detail}<p>{s.detail}</p>{/if}
          {#each s.scrolls as line}<p class="scroll">{line}</p>{/each}
          {#each s.notes as n}<p class="note"><strong>Why:</strong> {n}</p>{/each}
          {#if s.image}
            <button class="shot" class:zoomed onclick={() => (zoomed = !zoomed)} aria-label={zoomed ? "Show the screenshot smaller" : "Show the screenshot larger"}>
              <img src={convertFileSrc(s.image)} alt="Screenshot of the step, the click marked in red" />
            </button>
          {/if}
          {#if s.app}<p class="muted small">In {s.app}{s.window_title ? ` · ${s.window_title}` : ""}</p>{/if}
        </article>
      {/each}
      {#if view.page === 0 && guide.prerequisites.length > 0}
        <div class="before">
          <p class="small"><strong>Before you start</strong></p>
          <ul>
            {#each guide.prerequisites as p}<li class="small">{p}</li>{/each}
          </ul>
        </div>
      {/if}
    </section>

    <footer>
      <label class="switch small">
        <input type="checkbox" checked={view.watching} onchange={(e) => watch((e.currentTarget as HTMLInputElement).checked)} />
        Move on by itself
      </label>
      {#if view.watching}
        <p class="muted tiny">Handoff watches which window is in front and what you click, only while this is on, and keeps none of it.</p>
      {/if}
      {#if recording}
        <div class="rec">
          <span class="small">Recording while you follow, to check the guide.</span>
          <button class="small" onclick={stopRecording}>Stop</button>
        </div>
      {:else}
        <button class="small rec-start" onclick={recordWhileFollowing}>Record while I follow</button>
      {/if}
      <div class="buttons">
        <button class="secondary" disabled={view.page === 0} onclick={() => go(view!.page - 1)}>Back</button>
        {#if view.page + 1 < total}
          <button class="secondary primary" onclick={() => go(view!.page + 1)}>Next</button>
        {:else}
          <button class="secondary primary" onclick={() => api.followClose()}>Done</button>
        {/if}
      </div>
    </footer>
  {/if}
  {#if error && guide}<p class="error" role="alert">{error}</p>{/if}
</main>

<style>
  /* The window is the page: no outer padding, and only the step scrolls. Scoped to this window:
     the stylesheet is shared, and these rules in the main window take away its scrolling. */
  :global(html[data-view="follow"] #app) {
    max-width: none;
    padding: 0;
  }
  :global(html[data-view="follow"] body) {
    overflow: hidden;
  }
  main {
    display: flex;
    flex-direction: column;
    height: 100vh;
    padding: 14px 16px 0;
    box-sizing: border-box;
  }
  h1 {
    font-size: 15px;
    margin: 0 0 6px;
    text-wrap: balance;
  }
  h2 {
    font-size: 15px;
    margin: 0 0 4px;
    text-wrap: balance;
  }
  .where {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 12px;
  }
  .track {
    flex: 1;
    height: 3px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }
  .brand-logo {
    display: block;
    max-height: 28px;
    max-width: 60%;
    margin-bottom: 8px;
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform 200ms var(--ease-out);
  }
  .page {
    flex: 1;
    overflow-y: auto;
    padding: 12px 0;
    display: grid;
    align-content: start;
    gap: 10px;
  }
  .page p {
    margin: 0;
  }
  article {
    display: grid;
    gap: 6px;
  }
  article.choice {
    padding: 8px 10px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--text) 4%, transparent);
  }
  .kind {
    font-weight: 600;
    font-size: 13px;
  }
  .scroll {
    font-size: 13px;
    color: var(--muted);
  }
  .note {
    background: color-mix(in srgb, var(--accent) 9%, transparent);
    border-radius: 6px;
    padding: 6px 10px;
    font-size: 13px;
  }
  .shot {
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: none;
    overflow: hidden;
    cursor: zoom-in;
    max-height: 220px;
  }
  .shot.zoomed {
    max-height: none;
    cursor: zoom-out;
  }
  .shot img {
    display: block;
    width: 100%;
    object-fit: cover;
    object-position: top left;
  }
  .before ul {
    margin: 4px 0 0;
    padding-left: 18px;
  }
  footer {
    display: grid;
    gap: 6px;
    padding: 10px 0 14px;
    border-top: 1px solid var(--line);
  }
  footer p {
    margin: 0;
  }
  .rec {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .rec-start {
    justify-self: start;
  }
  .buttons {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .buttons button {
    min-width: 88px;
  }
  .pack {
    list-style: none;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .pack button {
    width: 100%;
    justify-content: flex-start;
  }
  .small {
    font-size: 12px;
  }
  .tiny {
    font-size: 11px;
  }
  @media (prefers-reduced-motion: reduce) {
    .fill {
      transition: none;
    }
  }
</style>
