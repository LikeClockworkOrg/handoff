<script lang="ts">
  import { onDestroy } from "svelte";
  import { api, errorText } from "./api";

  // Type a note or speak it: speech is transcribed on this computer into the box, where it can
  // be checked and corrected before it is saved. Nothing is kept until Save.
  let {
    label = "Note",
    hint = "",
    onsave,
    oncancel,
  }: {
    label?: string;
    hint?: string;
    onsave: (text: string, source: "typed" | "voice") => Promise<void> | void;
    oncancel?: () => void;
  } = $props();

  let text = $state("");
  let spoken = $state(false);
  let listening = $state(false);
  let transcribing = $state(false);
  let saving = $state(false);
  let error = $state("");
  const id = `note-${Math.random().toString(36).slice(2, 8)}`;

  async function toggleVoice() {
    error = "";
    if (!listening) {
      try {
        await api.startVoice();
        listening = true;
      } catch (e) {
        error = errorText(e);
      }
      return;
    }
    listening = false;
    transcribing = true;
    try {
      const heard = await api.stopVoice();
      text = text.trim() ? `${text.trim()} ${heard}` : heard;
      spoken = true;
    } catch (e) {
      error = errorText(e);
    } finally {
      transcribing = false;
    }
  }

  async function save() {
    if (!text.trim()) return;
    saving = true;
    error = "";
    try {
      await onsave(text.trim(), spoken ? "voice" : "typed");
      text = "";
      spoken = false;
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }

  function cancel() {
    if (listening) api.cancelVoice().catch(() => {});
    listening = false;
    oncancel?.();
  }

  onDestroy(() => {
    if (listening) api.cancelVoice().catch(() => {});
  });
</script>

<div class="composer">
  <label for={id}>{label}</label>
  {#if hint}<p class="muted hint">{hint}</p>{/if}
  <textarea
    {id}
    rows="3"
    bind:value={text}
    placeholder="Why this step, what to check, what to do when it goes wrong…"
    disabled={listening || transcribing}
    onkeydown={(e) => (e.metaKey || e.ctrlKey) && e.key === "Enter" && (e.preventDefault(), save())}
  ></textarea>
  <div class="actions">
    <button class="small" class:listening onclick={toggleVoice} disabled={transcribing || saving} aria-pressed={listening}>
      {listening ? "■ Stop and transcribe" : transcribing ? "Transcribing…" : "● Speak"}
    </button>
    <span class="spacer"></span>
    {#if oncancel}<button class="small" onclick={cancel}>Cancel</button>{/if}
    <button class="small primary" onclick={save} disabled={!text.trim() || listening || transcribing || saving}>
      {saving ? "Saving…" : "Save note"}
    </button>
  </div>
  {#if listening}<p class="muted hint" aria-live="polite">Listening. Speak, then press Stop.</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<style>
  .composer {
    margin-top: 8px;
    padding: 10px 12px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--text) 5%, transparent);
  }
  textarea {
    display: block;
    width: 100%;
    padding: 6px 8px;
    resize: vertical;
  }
  .actions {
    display: flex;
    gap: 6px;
    align-items: center;
    margin-top: 6px;
  }
  .spacer {
    flex: 1;
  }
  .hint {
    font-size: 12px;
    margin: 4px 0;
  }
  button.listening {
    color: var(--record);
    border-color: var(--record);
  }
</style>
