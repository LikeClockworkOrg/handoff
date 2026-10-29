<script lang="ts">
  import Record from "./routes/Record.svelte";
  import Library from "./routes/Library.svelte";
  import Settings from "./routes/Settings.svelte";

  type Tab = "record" | "library" | "settings";
  let tab = $state<Tab>("record");
  const tabs: { id: Tab; label: string }[] = [
    { id: "record", label: "Record" },
    { id: "library", label: "Library" },
    { id: "settings", label: "Settings" },
  ];
</script>

<nav class="tabs">
  {#each tabs as t}
    <button class:active={tab === t.id} onclick={() => (tab = t.id)}>{t.label}</button>
  {/each}
</nav>

{#if tab === "record"}
  <Record />
{:else if tab === "library"}
  <Library />
{:else}
  <Settings />
{/if}
