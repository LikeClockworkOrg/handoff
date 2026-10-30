<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "./lib/api";
  import { useSystemAccent } from "./lib/accent";
  import NoteComposer from "./lib/NoteComposer.svelte";

  // The menu bar's note window: a note about this moment of the recording, without bringing the
  // main window over the work. It is loaded hidden when a recording starts and shown when asked
  // for; saving or Escape hides it again, empty.
  let task = $state("");
  let fresh = $state(0);
  // Opened by a shortcut macOS did not deliver to Handoff: the keyboard follows only a click.
  let needsClick = $state(false);

  function ready() {
    api.recordingStatus().then((r) => (task = r?.task_name ?? ""));
    setTimeout(() => document.querySelector("textarea")?.focus(), 30);
  }

  onMount(() => {
    useSystemAccent();
    ready();
    const opened = listen<boolean>("note-opened", (e) => {
      needsClick = e.payload;
      ready();
    });
    const clicked = () => (needsClick = false);
    window.addEventListener("mousedown", clicked);
    // The box can only take the cursor once the window is key, which comes a moment after it
    // is shown: put it there whenever the window gains focus.
    const focused = getCurrentWindow().onFocusChanged(({ payload }) => {
      if (payload) document.querySelector("textarea")?.focus();
    });
    const esc = (e: KeyboardEvent) => e.key === "Escape" && hide();
    window.addEventListener("keydown", esc);
    return () => {
      opened.then((u) => u());
      window.removeEventListener("mousedown", clicked);
      focused.then((u) => u());
      window.removeEventListener("keydown", esc);
    };
  });

  function hide() {
    fresh += 1; // a new, empty composer for next time
    getCurrentWindow().hide();
    invoke("note_closed"); // back to the app the person was working in
  }

  async function save(text: string, source: "typed" | "voice") {
    await api.addNoteNow(text, source);
    hide();
  }
</script>

<main>
  {#if task}<p class="muted task">{task}</p>{/if}
  {#if needsClick}<p class="hint">Click in the box to type.</p>{/if}
  {#key fresh}
    <NoteComposer
      label="Note about what you are doing now"
      hint="Why you do it, what you check, or what to do when it goes wrong."
      onsave={save}
      oncancel={hide}
    />
  {/key}
</main>

<style>
  main {
    padding: 14px 16px;
  }
  .task {
    margin: 0 0 8px;
    font-size: 12px;
  }
  .hint {
    margin: 0 0 8px;
    font-weight: 600;
  }
</style>
