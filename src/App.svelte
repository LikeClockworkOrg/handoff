<script lang="ts">
  import Record from "./routes/Record.svelte";
  import Library from "./routes/Library.svelte";
  import Review from "./routes/Review.svelte";
  import Settings from "./routes/Settings.svelte";
  import Report from "./routes/Report.svelte";
  import ProcedureView from "./routes/Procedure.svelte";
  import { onMount } from "svelte";
  import { onOpenTab, onOpenReview } from "./lib/api";
  import { nav, openReview, type Tab } from "./lib/nav.svelte";
  import { useSystemAccent } from "./lib/accent";

  onMount(useSystemAccent);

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

<svelte:window onfocus={useSystemAccent} />

<!-- Pinned to the top of the window, so scrolling (or a click that scrolls a field into view)
     never takes the tabs away. -->
<header class="bar">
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
</header>

<main>
  {#if nav.tab === "record"}
    <Record />
  {:else if nav.tab === "library"}
    <Library />
  {:else if nav.tab === "review" && nav.reviewRunId !== null}
    <!-- A fresh Review for each recording: it loads its run when it opens. -->
    {#key nav.reviewRunId}
      <Review runId={nav.reviewRunId} />
    {/key}
  {:else if nav.tab === "report"}
    <Report />
  {:else if nav.tab === "procedure" && nav.procedureTaskId !== null}
    {#key nav.procedureTaskId}
      <ProcedureView taskId={nav.procedureTaskId} />
    {/key}
  {:else}
    <Settings />
  {/if}
</main>
