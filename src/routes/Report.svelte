<script lang="ts">
  import { onMount } from "svelte";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api, errorText, type ReportInfo, type SentReport } from "../lib/api";

  let info = $state<ReportInfo | null>(null);
  let description = $state("");
  let includeLog = $state(true);
  let sending = $state(false);
  let sent = $state<SentReport | null>(null);
  let error = $state("");

  onMount(async () => {
    try {
      info = await api.problemReportInfo();
    } catch (e) {
      error = errorText(e);
    }
  });

  async function send() {
    if (!info) return;
    error = "";
    sending = true;
    try {
      sent = await api.sendProblemReport(description, info.details, includeLog);
    } catch (e) {
      error = errorText(e);
    } finally {
      sending = false;
    }
  }

  async function reveal() {
    if (!sent) return;
    try {
      await revealItemInDir(sent.report_path);
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<h1 class="title">Report a problem</h1>

{#if sent}
  <div class="panel" role="status">
    <h2>Your email app is open</h2>
    <p>
      The report is in a new message to <strong>{sent.email}</strong>. Check it and press Send
      there; nothing is sent until you do.
    </p>
    <p class="muted">
      A copy is saved as <code class="path">{sent.report_path}</code>. If the message did not
      open, attach that file to an email to {sent.email}.
    </p>
    <button class="secondary" onclick={reveal}>Show the report file</button>
  </div>
{:else}
  {#if info?.crashed_last_time}
    <div class="panel warn">
      <p>Handoff closed unexpectedly last time. The log below shows what it was doing.</p>
    </div>
  {/if}

  <div class="panel">
    <label for="what">What happened?</label>
    <textarea
      id="what"
      rows="5"
      placeholder="What you were doing, what you expected, and what happened instead."
      bind:value={description}
    ></textarea>
  </div>

  {#if info}
    <div class="panel">
      <h2>What will be sent</h2>
      <p class="muted">
        Sent to {info.support_email} from your own email app, after you check the message. Handoff
        sends nothing by itself.
      </p>
      <pre class="details">{info.details}</pre>
      <label class="switch">
        <input type="checkbox" bind:checked={includeLog} />
        Include the recent log
      </label>
      <p class="muted small">
        The log records what Handoff did and any errors. It has no screenshots, typed text or
        window titles, but can show folder names. Read it below before sending.
      </p>
      <details>
        <summary>Show the log ({info.log_tail.split("\n").length} lines)</summary>
        <pre class="log">{info.log_tail || "The log is empty."}</pre>
      </details>
    </div>
  {:else if !error}
    <p class="muted">Gathering details…</p>
  {/if}

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  <div class="action-bar">
    <span class="spacer"></span>
    <button class="big" onclick={send} disabled={!info || sending}>
      {sending ? "Opening your email…" : "Email report"}
    </button>
  </div>
{/if}

<style>
  .title {
    margin: 0 0 10px;
  }
  textarea {
    display: block;
    width: 100%;
    padding: 8px 10px;
    resize: vertical;
  }
  pre {
    margin: 8px 0;
    padding: 10px 12px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--text) 6%, transparent);
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  pre.log {
    max-height: 260px;
    overflow: auto;
    white-space: pre;
  }
  .small {
    font-size: 13px;
  }
  summary {
    cursor: default;
    color: var(--accent);
  }
  code.path {
    word-break: break-all;
  }
</style>
