<script lang="ts">
  import { onMount } from "svelte";
  import {
    api,
    errorText,
    bytes,
    type Exclusion,
    type Settings,
    type OllamaStatus,
    type PermissionsStatus,
    type StorageUsage,
  } from "../lib/api";

  let exclusions = $state<Exclusion[]>([]);
  let settings = $state<Settings | null>(null);
  let ollama = $state<OllamaStatus | null>(null);
  let model = $state("");
  let perms = $state<PermissionsStatus | null>(null);
  let storage = $state<StorageUsage | null>(null);
  let kind = $state<Exclusion["kind"]>("app");
  let pattern = $state("");
  let error = $state("");

  async function load() {
    try {
      exclusions = await api.listExclusions();
      settings = await api.getSettings();
      ollama = await api.ollamaStatus();
      model = ollama.selected ?? "";
      perms = await api.permissionsStatus();
      storage = await api.storageUsage();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function request(kind: "screen_recording" | "accessibility" | "input_monitoring") {
    try {
      await api.requestPermission(kind);
      perms = await api.permissionsStatus();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function chooseModel(name: string) {
    try {
      await api.setSetting("model", name);
      ollama = await api.ollamaStatus();
      model = ollama.selected ?? "";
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

{#if perms && perms.platform === "macos"}
  <div class="panel">
    <h2>macOS permissions</h2>
    <p class="muted">Handoff needs three grants. Each button opens the system prompt or the Privacy pane.</p>
    <ul class="plain">
      <li>
        <span>{perms.screen_recording ? "✓" : "•"} Screen Recording <span class="muted">(screenshots, window titles)</span></span>
        {#if !perms.screen_recording}<button class="small" onclick={() => request("screen_recording")}>Grant</button>{/if}
      </li>
      <li>
        <span>{perms.accessibility ? "✓" : "•"} Accessibility <span class="muted">(clicks and keys)</span></span>
        {#if !perms.accessibility}<button class="small" onclick={() => request("accessibility")}>Grant</button>{/if}
      </li>
      <li>
        <span>{perms.input_monitoring ? "✓" : "•"} Input Monitoring <span class="muted">(clicks and keys)</span></span>
        {#if !perms.input_monitoring}<button class="small" onclick={() => request("input_monitoring")}>Grant</button>{/if}
      </li>
    </ul>
    <p class="muted">
      {#if perms.events_seen > 0}
        Input hook verified: {perms.events_seen} events seen.
      {:else}
        After granting, quit and reopen Handoff (macOS applies Screen Recording on restart), then move the mouse and check back here.
      {/if}
    </p>
  </div>
{/if}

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
    <h2>Local model</h2>
    {#if ollama?.reachable && ollama.models.length > 0}
      <label for="model">Model used to write step descriptions</label>
      <select id="model" bind:value={model} onchange={() => chooseModel(model)}>
        {#each ollama.models as m}
          <option value={m}>{m}</option>
        {/each}
      </select>
      <p class="muted">Small text models (4B class, for example <code>qwen3:4b</code>) are quick on a laptop.</p>
    {:else if ollama?.reachable}
      <p class="muted">Ollama is running but has no models yet. In a terminal: <code>ollama pull qwen3:4b</code></p>
    {:else}
      <p class="muted">
        Ollama is not running. Install it from <code>ollama.com</code>, then <code>ollama pull qwen3:4b</code>.
        Without it, guides get plain step names you can edit.
      </p>
    {/if}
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

  {#if storage}
    <div class="panel">
      <h2>Storage</h2>
      <p>{storage.runs} recording{storage.runs === 1 ? "" : "s"} using {bytes(storage.bytes)}.</p>
      <p class="muted">Delete individual recordings from the Library. Exports are copies, so deleting a recording never touches an exported guide.</p>
    </div>
  {/if}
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
