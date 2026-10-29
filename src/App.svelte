<script lang="ts">
  import Record from "./routes/Record.svelte";
  import Library from "./routes/Library.svelte";
  import Review from "./routes/Review.svelte";
  import Settings from "./routes/Settings.svelte";
  import { nav, type Tab } from "./lib/nav.svelte";

  const tabs: { id: Tab; label: string }[] = [
    { id: "record", label: "Record" },
    { id: "library", label: "Library" },
    { id: "settings", label: "Settings" },
  ];
</script>

<nav class="tabs">
  {#each tabs as t}
    <button class:active={nav.tab === t.id} onclick={() => (nav.tab = t.id)}>{t.label}</button>
  {/each}
  {#if nav.tab === "review"}
    <button class="active">Review</button>
  {/if}
</nav>

{#if nav.tab === "record"}
  <Record />
{:else if nav.tab === "library"}
  <Library />
{:else if nav.tab === "review" && nav.reviewRunId !== null}
  <Review runId={nav.reviewRunId} />
{:else}
  <Settings />
{/if}
