<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorText, type Exclusion, type Settings } from "../lib/api";

  let exclusions = $state<Exclusion[]>([]);
  let settings = $state<Settings | null>(null);
  let kind = $state<Exclusion["kind"]>("app");
  let pattern = $state("");
  let error = $state("");

  async function load() {
    try {
      exclusions = await api.listExclusions();
      settings = await api.getSettings();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function add() {
    error = "";
    try {
      await api.addExclusion(kind, pattern);
      pattern = "";
      exclusions = await api.listExclusions();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function remove(id: number) {
    try {
      await api.removeExclusion(id);
      exclusions = await api.listExclusions();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function setTyped(on: boolean) {
    try {
      await api.setSetting("capture_typed_text", on ? "true" : "false");
      settings = await api.getSettings();
    } catch (e) {
      error = errorText(e);
    }
  }

  onMount(load);
</script>

<div class="panel">
  <h2>Never record these</h2>
  <p class="muted">
    While an excluded app or window is in front, recording pauses: no screenshots, no clicks, no
    keys. The paused time is not counted in the task duration.
  </p>
  <ul class="plain">
    {#each exclusions as e}
      <li>
        <span>{e.kind === "app" ? "App" : "Window title"}: <code>{e.pattern}</code></span>
        <button class="small danger" onclick={() => remove(e.id)}>Remove</button>
      </li>
    {/each}
    {#if exclusions.length === 0}
      <li class="muted">Nothing excluded yet.</li>
    {/if}
  </ul>
  <div class="row" style="margin-top: 10px">
    <select bind:value={kind}>
      <option value="app">App name</option>
      <option value="title_regex">Window title contains</option>
    </select>
    <input
      type="text"
      placeholder={kind === "app" ? "e.g. Mail" : "e.g. payslip"}
      bind:value={pattern}
      onkeydown={(e) => e.key === "Enter" && add()}
    />
    <button class="secondary" onclick={add} disabled={!pattern.trim()}>Add</button>
  </div>
</div>

{#if settings}
  <div class="panel">
    <h2>Typing</h2>
    <label class="switch">
      <input
        type="checkbox"
        checked={settings.capture_typed_text}
        onchange={(e) => setTyped((e.target as HTMLInputElement).checked)}
      />
      Record what I type (off: only counts and shortcuts are kept)
    </label>
    <p class="muted">
      Leave this off when the task involves passwords or personal data. Applies to the next
      recording.
    </p>
  </div>

  <div class="panel">
    <h2>Input hook</h2>
    {#if settings.input.error}
      <p class="error">{settings.input.error}</p>
    {:else if settings.input.events_seen > 0}
      <p>Working: {settings.input.events_seen} events seen.</p>
    {:else}
      <p class="muted">
        No mouse or keyboard events seen yet. Move the mouse, then reopen this tab.
        {#if settings.platform === "macos"}
          On macOS, Handoff needs Accessibility and Input Monitoring in System Settings, Privacy
          &amp; Security.
        {/if}
      </p>
    {/if}
    <p class="muted">Data folder: <code>{settings.data_dir}</code></p>
  </div>
{/if}

{#if error}
  <p class="error">{error}</p>
{/if}

<style>
  select {
    padding: 12px;
    font-size: 15px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--bg);
    color: var(--text);
  }
</style>
