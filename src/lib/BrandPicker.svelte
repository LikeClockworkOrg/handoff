<script lang="ts">
  import { onMount } from "svelte";
  import { api, type BrandPreset } from "./api";

  // The Brand menu under an Export button: the default preset, or another for this export.
  // Hidden until a brand has been made in Settings.
  let { value = $bindable<number | null>(null) }: { value?: number | null } = $props();
  let presets = $state<BrandPreset[]>([]);

  onMount(() => {
    api
      .brands()
      .then((b) => {
        presets = b.presets;
        value = b.default_id;
      })
      .catch(() => {});
  });
</script>

{#if presets.length > 0}
  <label class="brand-picker">
    Brand
    <select
      value={value === null ? "" : String(value)}
      onchange={(e) => {
        const v = (e.currentTarget as HTMLSelectElement).value;
        value = v === "" ? null : Number(v);
      }}
    >
      <option value="">Handoff</option>
      {#each presets as p (p.id)}
        <option value={String(p.id)}>{p.name}</option>
      {/each}
    </select>
  </label>
{/if}

<style>
  .brand-picker {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: 13px;
    font-weight: 400;
  }
  select {
    font-size: 12px;
    height: 24px;
  }
</style>
