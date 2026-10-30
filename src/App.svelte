<script lang="ts">
  import Record from "./routes/Record.svelte";
  import Library from "./routes/Library.svelte";
  import Review from "./routes/Review.svelte";
  import Settings from "./routes/Settings.svelte";
  import Report from "./routes/Report.svelte";
  import ProcedureView from "./routes/Procedure.svelte";
  import { onMount } from "svelte";
  import { api, onOpenTab, onOpenReview } from "./lib/api";
  import { nav, openReview, type Tab } from "./lib/nav.svelte";

  // Follow the system accent colour, so buttons match the native checkboxes and focus rings.
  async function accent() {
    try {
      const hex = await api.systemAccent();
      if (hex) document.documentElement.style.setProperty("--accent", hex);
    } catch {
      // keep the stylesheet's accent
    }
  }
  onMount(accent);

  // The menu bar's New task…, Settings… and Stop and review.
  onMount(() => {
    const a = onOpenTab((tab) => {
      nav.tab = tab;
      if (tab === "record") setTimeout(() => document.getElementById("task")?.focus(), 60);
    });
    const b = onOpenReview((runId) => openReview(runId));
    return () => {
      a.then((u) => u());
      b.then((u) => u());
    };
  });

  const tabs: { id: Tab; label: string }[] = [
    { id: "record", label: "Record" },
    { id: "library", label: "Library" },
    { id: "settings", label: "Settings" },
  ];

  // Arrow keys move between tabs, as in any tab list.
  function keys(e: KeyboardEvent) {
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
    const ids = tabs.map((t) => t.id);
    const i = Math.max(0, ids.indexOf(nav.tab));
    const next = ids[(i + (e.key === "ArrowRight" ? 1 : ids.length - 1)) % ids.length];
    nav.tab = next;
    (document.getElementById(`tab-${next}`) as HTMLElement | null)?.focus();
  }
</script>

<svelte:window onfocus={accent} />

<div class="tabs" role="tablist" aria-label="Sections" tabindex="-1" onkeydown={keys}>
  {#each tabs as t}
    <button
      id="tab-{t.id}"
      role="tab"
      aria-selected={nav.tab === t.id}
      tabindex={nav.tab === t.id ? 0 : -1}
      class:active={nav.tab === t.id}
      onclick={() => (nav.tab = t.id)}>{t.label}</button
    >
  {/each}
  {#if nav.tab === "review"}
    <button role="tab" aria-selected="true" class="active" onclick={() => (nav.tab = "library")}
      >Review <span class="close" aria-label="Close review">×</span></button
    >
  {:else if nav.tab === "report"}
    <button role="tab" aria-selected="true" class="active" onclick={() => (nav.tab = "settings")}
      >Report <span class="close" aria-label="Close report">×</span></button
    >
  {:else if nav.tab === "procedure"}
    <button role="tab" aria-selected="true" class="active" onclick={() => (nav.tab = "library")}
      >Procedure <span class="close" aria-label="Close procedure">×</span></button
    >
  {/if}
</div>

<main>
  {#if nav.tab === "record"}
    <Record />
  {:else if nav.tab === "library"}
    <Library />
  {:else if nav.tab === "review" && nav.reviewRunId !== null}
    <Review runId={nav.reviewRunId} />
  {:else if nav.tab === "report"}
    <Report />
  {:else if nav.tab === "procedure" && nav.procedureTaskId !== null}
    <ProcedureView taskId={nav.procedureTaskId} />
  {:else}
    <Settings />
  {/if}
</main>
