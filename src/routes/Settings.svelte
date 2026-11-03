<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { nav } from "../lib/nav.svelte";
  import ConfirmButton from "../lib/ConfirmButton.svelte";
  import BrandSettings from "../lib/BrandSettings.svelte";
  import {
    api,
    errorText,
    bytes,
    diskSize,
    type StorageLocation,
    type Exclusion,
    type Settings,
    type OllamaStatus,
    APPLE_MODEL,
    modelLabel,
    type PermissionsStatus,
    type StorageUsage,
    type AppSuggestions,
    type PullStatus,
    type VoiceStatus,
    onPullProgress,
    onWhisperProgress,
  } from "../lib/api";

  let exclusions = $state<Exclusion[]>([]);
  let settings = $state<Settings | null>(null);
  let ollama = $state<OllamaStatus | null>(null);
  let perms = $state<PermissionsStatus | null>(null);
  let storage = $state<StorageUsage | null>(null);
  let kind = $state<Exclusion["kind"]>("app");
  let pattern = $state("");
  let error = $state("");
  let suggestions = $state<AppSuggestions>({ running: [], recent: [] });
  let location = $state<StorageLocation | null>(null);
  let voice = $state<VoiceStatus | null>(null);
  let whisperDownloading = $state(false);
  let whisperProgress = $state<{ done: number; total: number | null } | null>(null);

  async function setEngine(engine: "apple" | "whisper") {
    try {
      await api.setSetting("transcriber", engine);
      voice = await api.voiceStatus();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function getWhisper() {
    error = "";
    whisperDownloading = true;
    const unlisten = await onWhisperProgress((p) => (whisperProgress = p));
    try {
      voice = await api.downloadWhisperModel();
    } catch (e) {
      error = errorText(e);
    } finally {
      unlisten();
      whisperDownloading = false;
      whisperProgress = null;
    }
  }
  // A folder picked but not yet confirmed, and the move in progress.
  let moveTo = $state<string | null>(null);
  let moving = $state(false);
  let pulling = $state<string | null>(null);
  let pull = $state<PullStatus | null>(null);
  let unlistenPull: (() => void) | null = null;

  async function download(name: string) {
    error = "";
    pulling = name;
    pull = null;
    try {
      ollama = await api.pullModel(name);
    } catch (e) {
      error = errorText(e);
    } finally {
      pulling = null;
      pull = null;
    }
  }

  onMount(async () => {
    unlistenPull = await onPullProgress((p) => {
      if (p.model === pulling) pull = p;
    });
  });
  onDestroy(() => unlistenPull?.());

  // Apps to offer as one-click exclusions: open now first, then ones seen in recordings, leaving out
  // anything already excluded.
  const excludedApps = $derived(
    new Set(exclusions.filter((e) => e.kind === "app").map((e) => e.pattern.toLowerCase())),
  );
  const openNow = $derived(suggestions.running.filter((a) => !excludedApps.has(a.toLowerCase())));
  const seenBefore = $derived(
    suggestions.recent.filter(
      (a) =>
        !excludedApps.has(a.toLowerCase()) &&
        !suggestions.running.some((r) => r.toLowerCase() === a.toLowerCase()),
    ),
  );

  async function loadSuggestions() {
    try {
      suggestions = await api.appSuggestions();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function load() {
    try {
      exclusions = await api.listExclusions();
      await loadSuggestions();
      settings = await api.getSettings();
      ollama = await api.ollamaStatus();
      perms = await api.permissionsStatus();
      // Raise macOS's one-off capture prompt here rather than mid-recording.
      if (perms.platform === "macos" && perms.screen_recording) api.primeScreenCapture().catch(() => {});
      storage = await api.storageUsage();
      location = await api.storageLocation();
      voice = await api.voiceStatus();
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
    } catch (e) {
      error = errorText(e);
    }
  }


  async function add(k: Exclusion["kind"] = kind, value: string = pattern) {
    error = "";
    try {
      await api.addExclusion(k, value);
      if (value === pattern) pattern = "";
      exclusions = await api.listExclusions();
    } catch (e) {
      error = errorText(e);
    }
  }

  const allGranted = $derived(
    perms !== null &&
      perms.screen_recording &&
      perms.accessibility &&
      perms.input_monitoring &&
      perms.events_seen > 0,
  );

  // Suggested models first, then anything else Ollama has; each row is in use, installed or
  // available to download.
  const modelRows = $derived.by(() => {
    if (!ollama) return [];
    const rows = ollama.catalog.map((c) => ({ ...c, known: true }));
    for (const m of ollama.models) {
      if (!rows.some((r) => r.name === m)) {
        rows.push({ name: m, size_bytes: 0, note: "", installed: true, known: false });
      }
    }
    return rows;
  });


  async function remove(id: number) {
    try {
      await api.removeExclusion(id);
      exclusions = await api.listExclusions();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function chooseFolder() {
    const dir = await open({ directory: true, multiple: false, title: "Where should Handoff keep recordings?" });
    if (typeof dir === "string") moveTo = dir;
  }

  async function move() {
    if (!moveTo) return;
    error = "";
    moving = true;
    try {
      await api.moveStorage(moveTo);
      await api.restartApp();
    } catch (e) {
      error = errorText(e);
      moving = false;
    }
  }

  async function setArea(whole: boolean) {
    try {
      await api.setSetting("screenshot_area", whole ? "screen" : "window");
      settings = await api.getSettings();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function setOffline(on: boolean) {
    try {
      await api.setSetting("offline", on ? "true" : "false");
      settings = await api.getSettings();
    } catch (e) {
      error = errorText(e);
    }
  }

  // Linux: whether screenshots work on this desktop, tried on request.
  let shotTest = $state<{ ok: boolean; ms: number; width: number; height: number; error: string | null } | null>(null);
  let shotTesting = $state(false);
  const hyprland = $derived(settings?.desktop.name.toLowerCase().includes("hyprland") ?? false);
  async function testShot() {
    shotTesting = true;
    try {
      shotTest = await api.testScreenshot();
    } finally {
      shotTesting = false;
    }
  }

  async function chooseShared() {
    try {
      const dir = await open({ directory: true, multiple: false, title: "Pick the folder your team shares guides in" });
      if (!dir) return;
      await api.setSetting("shared_library", dir as string);
      settings = await api.getSettings();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function stopSharing() {
    try {
      await api.setSetting("shared_library", "");
      settings = await api.getSettings();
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

  // Handoff reads the mouse and keyboard only while recording. Opening Settings reads them for
  // 20 seconds as well, so the counts below show the hook works.
  onMount(() => {
    api.checkInput().catch(() => {});
    let n = 0;
    const timer = setInterval(async () => {
      if (++n > 11) return clearInterval(timer);
      try {
        perms = await api.permissionsStatus();
        settings = await api.getSettings();
      } catch {
        // keep the last status
      }
    }, 2000);
    return () => clearInterval(timer);
  });
</script>

<!-- Apps opened while Handoff was in the background show up when its window comes back. -->
<svelte:window onfocus={loadSuggestions} />

{#if perms && perms.platform === "macos"}
  <div class="panel">
    <div class="head">
      <h2>macOS permissions</h2>
      {#if allGranted}<span class="chip small">All granted</span>{/if}
    </div>
    {#if allGranted}
      <p class="muted">
        Screen Recording, Accessibility and Input Monitoring are on. Input hook verified:
        {perms.events_seen} events seen.
      </p>
    {:else}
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
          After granting, quit and reopen Handoff (macOS applies Screen Recording on restart), then open this tab and move the mouse.
        {/if}
      </p>
    {/if}
    {#if settings?.input.error}<p class="error">{settings.input.error}</p>{/if}
    <p class="muted">
      Handoff reads the mouse and keyboard only while recording, and for 20 seconds after this tab
      opens, to check the hook works.
    </p>
  </div>
{/if}

<div class="panel">
  <h2>Never record these</h2>
  {#if settings && !settings.desktop.window_tracking}
    <p class="warn-text">
      This desktop does not tell Handoff which window is in front, so exclusions cannot pause a
      recording here. Do not record tasks that show private windows. Exclusions work on X11 and,
      on Wayland, in KDE Plasma and Hyprland.
    </p>
  {/if}
  <p class="muted">
    While an excluded app or window is in front, recording pauses: no screenshots, no clicks, no
    keys. The paused time is not counted in the task duration.
  </p>
  <ul class="plain">
    {#each exclusions as e}
      <li>
        <span>{e.kind === "app" ? "App" : "Window title"}: <code>{e.pattern}</code></span>
        <ConfirmButton label="Remove" confirm="Stop excluding {e.pattern}" onconfirm={() => remove(e.id)} />
      </li>
    {/each}
    {#if exclusions.length === 0}
      <li class="muted">Nothing excluded yet.</li>
    {/if}
  </ul>

  <div class="segmented" role="radiogroup" aria-label="What to exclude">
    <button role="radio" aria-checked={kind === "app"} class:active={kind === "app"} onclick={() => (kind = "app")}>App</button>
    <button
      role="radio"
      aria-checked={kind === "title_regex"}
      class:active={kind === "title_regex"}
      onclick={() => (kind = "title_regex")}>Window title</button
    >
  </div>
  <div class="add-row">
    <input
      id="exclusion-pattern"
      type="text"
      autocapitalize="off"
      spellcheck="false"
      autocorrect="off"
      aria-label={kind === "app" ? "App name" : "Window title contains"}
      placeholder={kind === "app" ? "App name, e.g. Mail" : "Title contains, e.g. payslip"}
      bind:value={pattern}
      onkeydown={(e) => e.key === "Enter" && add()}
    />
    <button class="secondary" onclick={() => add()} disabled={!pattern.trim()}>Add</button>
  </div>
  {#if kind === "app"}
    {#if openNow.length > 0}
      <p class="pick-label muted">Open now</p>
      <div class="picks">
        {#each openNow as a}<button onclick={() => add("app", a)}>+ {a}</button>{/each}
      </div>
    {/if}
    {#if seenBefore.length > 0}
      <p class="pick-label muted">Seen in recordings</p>
      <div class="picks">
        {#each seenBefore as a}<button onclick={() => add("app", a)}>+ {a}</button>{/each}
      </div>
    {/if}
  {/if}
</div>

{#if settings}
  <div class="panel">
    <h2>Screenshots</h2>
    <label class="switch">
      <input
        type="checkbox"
        checked={settings.screenshot_area === "screen"}
        onchange={(e) => setArea((e.target as HTMLInputElement).checked)}
      />
      Keep the whole screen
    </label>
    <p class="muted">
      When off, each screenshot shows only the window you are working in, so your desktop, other
      apps and their file names stay out of the guide. Turn it on for tasks that use several
      windows side by side. Applies to the next recording.
    </p>
  </div>

  <div class="panel">
    <h2>Typing</h2>
    <label class="switch">
      <input
        type="checkbox"
        checked={settings.capture_typed_text}
        onchange={(e) => setTyped((e.target as HTMLInputElement).checked)}
      />
      Record what I type
    </label>
    <p class="muted">
      When off, Handoff keeps only how many keys were pressed and which shortcuts were used.
      Nothing typed into a password field is ever kept, on or off; where a desktop cannot tell a
      password field from others, typed text is not kept at all. Leave it off when the task
      involves other personal data. Applies to the next recording.
    </p>
  </div>

  <div class="panel">
    <h2>Network</h2>
    <p class="muted">
      Your recordings, notes and guides never leave this computer: the guide is written by Ollama
      running here. Handoff connects to the internet only to download a model you ask for.
    </p>
    <label class="switch">
      <input
        type="checkbox"
        checked={settings.offline}
        onchange={(e) => setOffline((e.target as HTMLInputElement).checked)}
      />
      Offline mode
    </label>
    <p class="muted">
      Downloads nothing at all, not even models. Install models first, or copy the model files
      into the models folder.
    </p>
  </div>

  <div class="panel">
    <h2>Local model</h2>
    <p class="muted">
      Writes the step descriptions, on this computer. Larger models write clearer steps but take
      longer and need more memory.
    </p>
    {#if ollama}
      {@const rec = ollama.recommended}
      {@const recInstalled = rec.model === APPLE_MODEL ? ollama.apple === "available" : ollama.models.includes(rec.model)}
      <div class="suggested">
        <div class="suggested-text">
          <span class="label">Suggested for this computer{ollama.memory_gb ? ` (${ollama.memory_gb} GB of memory)` : ""}</span>
          <strong>{modelLabel(rec.model)}</strong>
          <span class="muted">{rec.reason}</span>
        </div>
        {#if ollama.selected === rec.model}
          <span class="chip small">In use</span>
        {:else if recInstalled}
          <button class="small primary" onclick={() => chooseModel(rec.model)}>Use</button>
        {:else if ollama.reachable}
          <button class="small primary" onclick={() => download(rec.model)} disabled={pulling !== null}>
            {pulling === rec.model ? "Downloading…" : "Download"}
          </button>
        {:else}
          <span class="muted small-note">Needs Ollama</span>
        {/if}
      </div>
    {/if}
    {#if ollama && ollama.apple !== "unsupported"}
      <ul class="plain models apple">
        <li>
          <span class="model">
            <span>Apple's on-device model</span>
            <span class="muted">
              {ollama.apple === "available" ? "Built into macOS: nothing to download. Quick, with plainer wording than the larger models." : ollama.apple_note}
            </span>
          </span>
          {#if ollama.selected === APPLE_MODEL}
            <span class="chip small">In use</span>
          {:else if ollama.apple === "available"}
            <button class="small" onclick={() => chooseModel(APPLE_MODEL)}>Use</button>
          {/if}
        </li>
      </ul>
    {/if}
    {#if ollama?.reachable}
      <ul class="plain models">
        {#each modelRows as m}
          <li>
            <span class="model">
              {#if m.note}<span>{m.note}</span>{/if}
              <span class="muted"><code>{m.name}</code>{#if m.known} · {(m.size_bytes / 1e9).toFixed(1)} GB download{/if}</span>
              {#if pulling === m.name}
                <progress max={pull?.total ?? 1} value={pull?.total ? (pull.completed ?? 0) : undefined}></progress>
                <span class="muted">{pull?.status ?? "starting"}</span>
              {/if}
            </span>
            {#if ollama.selected === m.name}
              <span class="chip small">In use</span>
            {:else if m.installed}
              <button class="small" onclick={() => chooseModel(m.name)}>Use</button>
            {:else}
              <button class="small" onclick={() => download(m.name)} disabled={pulling !== null}>
                {pulling === m.name ? "Downloading…" : "Download"}
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted">
        Ollama is not running. Install it from <code>ollama.com</code> and open it; its models can
        then be downloaded here.
        {ollama?.apple === "available"
          ? "Until then, Apple's on-device model writes the guides."
          : "Without a model, guides get plain step names you can edit."}
      </p>
    {/if}
  </div>

  {#if voice}
    <div class="panel">
      <h2>Voice notes</h2>
      <p class="muted">
        Speak a note while recording or when you add context to a step. It is turned into text on
        this computer and only the text is kept.
      </p>
      {#if voice.engines.length > 1}
        <div class="segmented" role="radiogroup" aria-label="Transcription">
          <button role="radio" aria-checked={voice.engine === "apple"} class:active={voice.engine === "apple"} onclick={() => setEngine("apple")}>Apple, on this Mac</button>
          <button role="radio" aria-checked={voice.engine === "whisper"} class:active={voice.engine === "whisper"} onclick={() => setEngine("whisper")}>Whisper</button>
        </div>
      {/if}
      {#if voice.engine === "apple"}
        <p class="muted">Uses macOS speech recognition without sending anything to Apple. macOS asks once for the microphone and for speech recognition.</p>
      {:else if voice.whisper_ready}
        <p class="muted">Whisper is ready. It understands most languages; a minute of speech takes a few seconds.</p>
      {:else}
        <p class="muted">Whisper needs its model once (about 150 MB).</p>
        <button class="secondary" onclick={getWhisper} disabled={whisperDownloading}>
          {whisperDownloading ? "Downloading…" : "Download Whisper (150 MB)"}
        </button>
        {#if whisperProgress}
          <progress max={whisperProgress.total ?? 1} value={whisperProgress.total ? whisperProgress.done : undefined}></progress>
        {/if}
      {/if}
    </div>
  {/if}

  {#if settings.platform === "linux"}
    <div class="panel">
      <h2>This desktop</h2>
      <ul class="plain facts">
        <li>
          <span>Session</span>
          <span>{settings.desktop.wayland ? "Wayland" : "X11"}{settings.desktop.name ? ` · ${settings.desktop.name}` : ""}</span>
        </li>
        <li>
          <span>Window in front</span>
          <span>{settings.desktop.window_tracking ? "✓ Seen" : "✗ Not seen"}</span>
        </li>
        <li>
          <span>Password fields</span>
          <span>{settings.desktop.password_fields ? "✓ Recognised" : "✗ Not recognised"}</span>
        </li>
        <li>
          <span>Mouse and keyboard</span>
          <span>
            {#if settings.input.error}✗ No access
            {:else if settings.input.events_seen > 0}✓ {settings.input.events_seen} events
            {:else}Move the mouse…{/if}
          </span>
        </li>
        {#if settings.desktop.wayland && !hyprland}
          <li><span>Click positions</span><span>✗ Not given</span></li>
        {/if}
        <li>
          <span>Screenshots</span>
          <span>
            {#if shotTest?.ok}✓ {shotTest.width}×{shotTest.height}, {shotTest.ms} ms
            {:else if shotTest}✗ Failed
            {/if}
            <button class="small" onclick={testShot} disabled={shotTesting}>{shotTesting ? "Testing…" : "Test"}</button>
          </span>
        </li>
      </ul>
      {#if !settings.desktop.window_tracking}
        <p class="warn-text">
          Handoff cannot see which window is in front here, so exclusions cannot pause a recording
          and screenshots show the whole screen. It can on X11, and on Wayland in KDE Plasma and
          Hyprland.
        </p>
      {/if}
      {#if !settings.desktop.password_fields}
        <p class="warn-text">
          Handoff cannot tell when a password field has the focus here (the accessibility bus,
          AT-SPI, is not running), so typed text is never kept on this desktop, even with Record
          what I type on. Keys are still counted.
        </p>
      {/if}
      {#if settings.input.error}<p class="warn-text">{settings.input.error}</p>{/if}
      {#if settings.desktop.wayland && !hyprland}
        <p class="muted">
          Wayland does not tell apps where the pointer is, so clicks are recorded without a
          position and the guide's screenshots have no click markers. Hyprland does tell.
        </p>
      {/if}
      {#if settings.desktop.wayland}
        <p class="muted">
          On Wayland, keys are counted and shortcuts recorded, but typed text cannot be.
        </p>
      {/if}
      {#if shotTest && !shotTest.ok}<p class="error">{shotTest.error}</p>{/if}
      <p class="muted">
        Handoff reads the mouse and keyboard only while recording, and for 20 seconds after this tab
        opens, to check they work.
      </p>
    </div>
  {:else if settings.platform !== "macos"}
    <div class="panel">
      <h2>Input hook</h2>
      {#if settings.input.error}
        <p class="error">{settings.input.error}</p>
      {:else if settings.input.events_seen > 0}
        <p>Working: {settings.input.events_seen} events seen.</p>
      {:else}
        <p class="muted">No mouse or keyboard events seen yet. Move the mouse over any window.</p>
      {/if}
      <p class="muted">
        Handoff reads the mouse and keyboard only while recording, and for 20 seconds after this tab
        opens, to check the hook works.
      </p>
    </div>
  {/if}

  {#if settings}
    <div class="panel">
      <h2>Shared library</h2>
      <p class="muted">
        A folder your team shares, such as a synced SharePoint, OneDrive or Dropbox folder or a
        network drive. The guides, procedures and handover packs exported there show in the
        Library to open, follow and search, and exports start there. Handoff only reads and writes
        files in it; the sync tool you already use moves them.
      </p>
      {#if settings.shared_library}
        <p>Using <code class="path">{settings.shared_library}</code></p>
      {/if}
      <div class="row-actions">
        <button class="secondary" onclick={chooseShared}>{settings.shared_library ? "Choose another folder…" : "Choose the folder…"}</button>
        {#if settings.shared_library}<button class="secondary" onclick={stopSharing}>Stop using it</button>{/if}
      </div>
    </div>
  {/if}

  <BrandSettings />

  <div class="panel">
    <h2>Storage</h2>
    {#if location?.unavailable}
      <p class="warn-text">
        Recordings are kept in <code class="path">{location.unavailable}</code>, which is not
        connected. Recording is off until it is back. Connect the drive and reopen Handoff, or
        choose another location below.
      </p>
    {/if}
    {#if storage}
      <p>{storage.runs} recording{storage.runs === 1 ? "" : "s"} using {bytes(storage.bytes)}.</p>
    {/if}
    {#if location}
      <p class="muted">
        Kept in <code class="path">{location.dir}</code>
        {#if location.free_bytes !== null}({diskSize(location.free_bytes)} free){/if}
      </p>
      {#if location.env_override}
        <p class="muted">Set for this session by HANDOFF_DATA_DIR.</p>
      {:else if moveTo}
        <div class="confirm">
          <p>
            Move {storage?.runs ?? 0} recording{storage?.runs === 1 ? "" : "s"} ({bytes(storage?.bytes ?? 0)})
            to <code class="path">{moveTo === location.default_dir ? moveTo : `${moveTo.replace(/\/Handoff$/, "")}/Handoff`}</code>?
            Handoff copies them, restarts, and then removes them from the old place.
          </p>
          <div class="add-row">
            <button class="secondary" onclick={() => (moveTo = null)} disabled={moving}>Cancel</button>
            <button class="secondary primary" onclick={move} disabled={moving}>
              {moving ? "Moving…" : "Move and restart"}
            </button>
          </div>
        </div>
      {:else}
        {@const others = location.volumes.filter((v) => !location!.dir.startsWith(v.path + "/"))}
        {#if others.length > 0}
          <p class="pick-label muted">External drives</p>
          <div class="picks">
            {#each others as v}
              <button onclick={() => (moveTo = v.path)}>{v.name} · {diskSize(v.free_bytes)} free</button>
            {/each}
          </div>
        {/if}
        <div class="picks">
          <button onclick={chooseFolder}>Choose folder…</button>
          {#if !location.is_default}
            <button onclick={() => (moveTo = location!.default_dir)}>
              {settings.platform === "macos" ? "Back to this Mac" : "Back to the default folder"}
            </button>
          {/if}
        </div>
      {/if}
    {/if}
    <p class="muted note">Exports are copies, so moving or deleting recordings never touches an exported guide.</p>
  </div>
{/if}

<div class="panel">
  <h2>Problems</h2>
  <p class="muted">
    If something goes wrong, send a report with what happened and the recent log. You see
    everything before it is sent from your own email app.
  </p>
  <button class="secondary" onclick={() => (nav.tab = "report")}>Report a problem…</button>
</div>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}

<style>
  .row-actions {
    display: flex;
    gap: 8px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 10px;
  }

  .head h2 {
    margin: 0;
  }

  .segmented {
    display: inline-flex;
    gap: 2px;
    padding: 3px;
    margin: 12px 0 8px;
    border: 1px solid var(--line);
    border-radius: 10px;
  }

  .segmented button {
    padding: 6px 14px;
    font-size: 14px;
    border: none;
    border-radius: 7px;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }

  .segmented button.active {
    background: var(--accent-soft);
    color: var(--text);
    font-weight: 600;
  }

  .add-row {
    display: flex;
    gap: 10px;
  }

  .add-row input {
    flex: 1;
    min-width: 0;
  }

  .add-row button {
    flex: none;
    min-width: 88px;
  }

  .pick-label {
    margin: 12px 0 0;
    font-size: 13px;
  }

  .suggested {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 10px 0;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--accent-soft);
  }
  .suggested-text {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .suggested .label {
    font-size: 12px;
    color: var(--muted);
  }
  .suggested button,
  .suggested .chip,
  .small-note {
    flex: none;
  }
  .small-note {
    font-size: 12px;
  }
  .models.apple {
    margin-bottom: 4px;
  }
  .models li {
    align-items: flex-start;
  }

  /* Same width for In use, Use and Download so the column lines up. */
  .models li > :last-child {
    flex: none;
    min-width: 96px;
    text-align: center;
  }

  .model {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  progress {
    width: 100%;
    margin-top: 6px;
  }

  code.path {
    word-break: break-all;
  }

  .confirm {
    margin-top: 10px;
    padding: 12px;
    border: 1px solid var(--accent);
    border-radius: 10px;
  }

  .confirm .add-row button {
    flex: 1;
  }

  button.primary {
    background: var(--accent);
    color: var(--accent-text);
    border-color: var(--accent);
  }

  .warn-text {
    color: var(--warn-text);
  }

  .note {
    margin-top: 12px;
  }
</style>
