<script lang="ts">
  import { onMount } from "svelte";
  import { api, type VideoLength } from "./api";
  import { LENGTHS } from "./video";

  // The export panel's "Also make a video overview" switch and its length, both remembered in
  // Settings. `on` is bound by the panel, which makes the video after exporting.
  let { on = $bindable(false) }: { on?: boolean } = $props();
  let length = $state<VideoLength>("standard");

  onMount(() => {
    api
      .getSettings()
      .then((s) => {
        on = s.video_overview;
        length = s.video_length;
      })
      .catch(() => {});
  });
</script>

<div class="video-switch">
  <label class="switch">
    <input
      type="checkbox"
      checked={on}
      onchange={(e) => {
        on = (e.currentTarget as HTMLInputElement).checked;
        api.setSetting("video_overview", String(on)).catch(() => {});
      }}
    />
    Also make a video overview
  </label>
  {#if on}
    <select
      aria-label="Video length"
      value={length}
      onchange={(e) => {
        length = (e.currentTarget as HTMLSelectElement).value as VideoLength;
        api.setSetting("video_length", length).catch(() => {});
      }}
    >
      {#each LENGTHS as l (l.id)}
        <option value={l.id} title={l.hint}>{l.label}: {l.hint.split(":")[0].toLowerCase()}</option>
      {/each}
    </select>
  {/if}
</div>

<style>
  .video-switch {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 12px;
  }
  select {
    font-size: 12px;
    height: 24px;
  }
</style>
