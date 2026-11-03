<script lang="ts">
  import { onMount } from "svelte";
  import { open, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import ConfirmButton from "./ConfirmButton.svelte";
  import { api, errorText, type Brand, type BrandPreset, type Brands } from "./api";

  // Settings → Branding (docs/plan-branding.md): saved presets of colours, fonts, a logo and a
  // few words for everything Handoff exports. The app's own window keeps Handoff's look.

  /** Handoff's own colours, shown in the wells while a brand leaves them unset. */
  const DEFAULTS = { accent: "#1d4ed8", text: "#1d1d1f", muted: "#6e6e73", marker: "#dc2626" };
  const COLOURS: { key: "accent" | "text" | "muted" | "marker"; label: string; hint: string }[] = [
    { key: "accent", label: "Accent", hint: "Headings, step numbers, the note box and the video's progress line" },
    { key: "text", label: "Text", hint: "Body text" },
    { key: "muted", label: "Secondary text", hint: "Dates, durations and other quieter text" },
    { key: "marker", label: "Click marker", hint: "The dot on screenshots where a click was; keep it bright" },
  ];

  let data = $state<Brands | null>(null);
  let error = $state("");
  // The preset being edited: `id` null for a new one.
  let editing = $state<{ id: number | null; brand: Brand; warnings: string[] } | null>(null);
  let headingLabel = $state("");
  let bodyLabel = $state("");
  let logoPreview = $state<string | null>(null);
  let saving = $state(false);
  let sampling = $state(false);

  async function load() {
    try {
      data = await api.brands();
    } catch (e) {
      error = errorText(e);
    }
  }

  const empty = (): Brand => ({
    name: "",
    accent: null,
    text: null,
    muted: null,
    marker: null,
    heading_font: null,
    body_font: null,
    logo: null,
    organisation: null,
    footer: null,
  });

  function family(spec: string | null, imported: string | null): string {
    if (!spec) return "";
    const bundled = data?.fonts.find((f) => f.id === spec);
    return bundled ? bundled.family : (imported ?? spec.split(/[\\/]/).pop() ?? spec);
  }

  async function edit(p: BrandPreset | null) {
    error = "";
    editing = p ? { id: p.id, brand: { ...p.brand }, warnings: p.warnings } : { id: null, brand: empty(), warnings: [] };
    headingLabel = p ? family(p.brand.heading_font, p.heading_family) : "";
    bodyLabel = p ? family(p.brand.body_font, p.body_family) : "";
    logoPreview = null;
    if (p?.brand.logo) logoPreview = await api.brandLogoPreview(p.brand.logo).catch(() => null);
  }

  async function save() {
    if (!editing) return;
    error = "";
    saving = true;
    try {
      const saved = await api.saveBrand(editing.id, editing.brand);
      await load();
      // A first brand becomes the default: that is why it was made.
      if (data && data.presets.length === 1 && data.default_id === null) {
        await api.setDefaultBrand(saved.id);
        await load();
      }
      if (saved.warnings.length > 0) {
        editing = { id: saved.id, brand: { ...saved.brand }, warnings: saved.warnings };
      } else {
        editing = null;
      }
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }

  let note = $state("");

  /** Save a preset as a .handoff-brand file, by default into the shared library. */
  async function share(p: BrandPreset) {
    error = "";
    note = "";
    const shared = (await api.getSettings().catch(() => null))?.shared_library;
    const dest = await saveDialog({
      title: "Save the brand file",
      defaultPath: `${shared ? shared + "/" : ""}${p.name}.handoff-brand`,
      filters: [{ name: "Handoff brand", extensions: ["handoff-brand"] }],
    });
    if (!dest) return;
    try {
      const path = await api.exportBrandFile(p.id, dest);
      note = shared && path.startsWith(shared) ? `Saved in the shared library: your team can import it from Settings.` : `Saved as ${path}.`;
      await load();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function importFile(path?: string) {
    error = "";
    note = "";
    const chosen =
      path ??
      (await open({ multiple: false, title: "Choose a brand file", filters: [{ name: "Handoff brand", extensions: ["handoff-brand"] }] }));
    if (typeof chosen !== "string") return;
    try {
      const p = await api.importBrandFile(chosen);
      note = `Imported “${p.name}”.`;
      await load();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function remove(id: number) {
    error = "";
    try {
      await api.deleteBrand(id);
      if (editing?.id === id) editing = null;
      await load();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function useByDefault(id: number | null) {
    error = "";
    try {
      await api.setDefaultBrand(id);
      await load();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function importFont(which: "heading_font" | "body_font") {
    if (!editing) return;
    error = "";
    const path = await open({
      multiple: false,
      title: "Choose a font file",
      filters: [{ name: "Fonts", extensions: ["ttf", "otf"] }],
    });
    if (typeof path !== "string") return;
    try {
      const fam = await api.checkBrandFont(path);
      editing.brand[which] = path;
      if (which === "heading_font") headingLabel = fam;
      else bodyLabel = fam;
    } catch (e) {
      error = errorText(e);
    }
  }

  function chooseFont(which: "heading_font" | "body_font", value: string) {
    if (!editing) return;
    if (value === "__import") {
      importFont(which);
      return;
    }
    editing.brand[which] = value || null;
    const label = family(value || null, null);
    if (which === "heading_font") headingLabel = label;
    else bodyLabel = label;
  }

  async function chooseLogo() {
    if (!editing) return;
    error = "";
    const path = await open({
      multiple: false,
      title: "Choose the logo",
      filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg"] }],
    });
    if (typeof path !== "string") return;
    try {
      logoPreview = await api.brandLogoPreview(path);
      editing.brand.logo = path;
    } catch (e) {
      error = errorText(e);
    }
  }

  async function sample() {
    if (!editing) return;
    error = "";
    sampling = true;
    try {
      await api.brandSamplePdf(editing.brand);
    } catch (e) {
      error = errorText(e);
    } finally {
      sampling = false;
    }
  }

  onMount(load);

  // The preview's colours: the brand's, else Handoff's.
  const look = $derived({
    accent: editing?.brand.accent ?? DEFAULTS.accent,
    text: editing?.brand.text ?? DEFAULTS.text,
    muted: editing?.brand.muted ?? DEFAULTS.muted,
    marker: editing?.brand.marker ?? DEFAULTS.marker,
  });
</script>

<div class="panel">
  <h2>Branding</h2>
  <p class="muted">
    Colours, fonts, a logo and your organisation's name for everything Handoff exports: the guides,
    procedures and handover packs (web page, PDF and Word), their videos, and the Follow window
    that shows them. Handoff's own window keeps its look.
  </p>

  {#if data}
    <ul class="plain presets" role="radiogroup" aria-label="Brand used for exports">
      <li>
        <label class="choice">
          <input type="radio" name="default-brand" checked={data.default_id === null} onchange={() => useByDefault(null)} />
          <span><strong>Handoff</strong> <span class="muted small">built in</span></span>
        </label>
      </li>
      {#each data.presets as p (p.id)}
        <li>
          <label class="choice">
            <input type="radio" name="default-brand" checked={data.default_id === p.id} onchange={() => useByDefault(p.id)} />
            <span class="swatch" style="background:{p.brand.accent ?? DEFAULTS.accent}" aria-hidden="true"></span>
            <span><strong>{p.name}</strong>{#if p.brand.organisation}<span class="muted small"> · {p.brand.organisation}</span>{/if}</span>
          </label>
          <span class="actions">
            <button class="small secondary" onclick={() => edit(p)}>Edit</button>
            <button class="small secondary" onclick={() => share(p)}>Share…</button>
            <ConfirmButton size="small" label="Delete" confirm="Delete this brand" onconfirm={() => remove(p.id)} />
          </span>
        </li>
      {/each}
    </ul>
    <p class="muted small">The ticked brand is used for exports unless another is chosen when exporting.</p>
    {#if data.shared.length > 0}
      <p class="small"><strong>In the shared library</strong></p>
      <ul class="plain presets">
        {#each data.shared as f (f.path)}
          <li>
            <span>{f.name}{#if f.imported}<span class="muted small"> · imported</span>{/if}</span>
            <button class="small secondary" onclick={() => importFile(f.path)}>{f.imported ? "Update" : "Import"}</button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if !editing}
      <div class="row-actions">
        <button class="secondary" onclick={() => edit(null)}>New brand…</button>
        <button class="secondary" onclick={() => importFile()}>Import a brand file…</button>
      </div>
    {/if}
    {#if note}<p class="ok-text small" role="status">{note}</p>{/if}
  {/if}

  {#if editing}
    <div class="editor">
      <label>
        Name
        <input type="text" bind:value={editing.brand.name} placeholder="e.g. Acme" maxlength="60" />
      </label>

      <fieldset>
        <legend>Colours</legend>
        {#each COLOURS as c (c.key)}
          <div class="colour">
            <input
              type="color"
              aria-label={c.label}
              value={editing.brand[c.key] ?? DEFAULTS[c.key]}
              oninput={(e) => (editing!.brand[c.key] = (e.currentTarget as HTMLInputElement).value)}
            />
            <span>
              {c.label}
              <span class="muted small">{c.hint}</span>
            </span>
            {#if editing.brand[c.key]}
              <button class="small secondary" onclick={() => (editing!.brand[c.key] = null)}>Handoff's</button>
            {/if}
          </div>
        {/each}
      </fieldset>

      <fieldset>
        <legend>Fonts</legend>
        {#each [{ key: "heading_font", label: "Headings", text: headingLabel }, { key: "body_font", label: "Text", text: bodyLabel }] as f (f.key)}
          {@const key = f.key as "heading_font" | "body_font"}
          <label class="font">
            <span>{f.label}</span>
            <select
              value={editing.brand[key] ?? ""}
              onchange={(e) => chooseFont(key, (e.currentTarget as HTMLSelectElement).value)}
            >
              <option value="">Handoff's</option>
              {#each data?.fonts ?? [] as b (b.id)}
                <option value={b.id}>{b.family}</option>
              {/each}
              {#if editing.brand[key] && !data?.fonts.some((b) => b.id === editing!.brand[key])}
                <option value={editing.brand[key]}>{f.text || "Imported font"}</option>
              {/if}
              <option value="__import">Import a font…</option>
            </select>
          </label>
        {/each}
        <p class="muted small">
          Imported fonts are embedded in the PDF and the web page, so check their licence allows it.
          Word files name the font; Word uses it where it is installed.
        </p>
      </fieldset>

      <fieldset>
        <legend>Logo</legend>
        <div class="logo-row">
          {#if logoPreview}<img class="logo" src={logoPreview} alt="The logo" />{/if}
          <button class="small secondary" onclick={chooseLogo}>{editing.brand.logo ? "Choose another…" : "Choose a PNG or JPEG…"}</button>
          {#if editing.brand.logo}
            <button
              class="small secondary"
              onclick={() => {
                editing!.brand.logo = null;
                logoPreview = null;
              }}>Remove</button
            >
          {/if}
        </div>
      </fieldset>

      <label>
        Organisation
        <input type="text" bind:value={editing.brand.organisation} placeholder="Shown as “Recorded 3 Nov by …”" maxlength="80" />
      </label>
      <label>
        Footer line
        <input type="text" bind:value={editing.brand.footer} placeholder="e.g. Internal use only" maxlength="120" />
      </label>

      <div class="preview" style="--b-accent:{look.accent}; --b-text:{look.text}; --b-muted:{look.muted}; --b-marker:{look.marker}" aria-label="Preview">
        {#if logoPreview}<img class="logo small-logo" src={logoPreview} alt="" />{/if}
        <p class="p-title">Pay supplier invoices</p>
        <p class="p-muted">Recorded 3 Nov {editing.brand.organisation ? `by ${editing.brand.organisation}` : "with Handoff"}: 9 steps</p>
        <p class="p-step"><span class="p-num">1.</span> Open the supplier portal <span class="p-dot" aria-hidden="true"></span></p>
        <p class="p-note"><strong>Why:</strong> the portal signs you out after 15 minutes.</p>
        <p class="p-muted p-foot">{editing.brand.footer ? `${editing.brand.footer}. ` : ""}Made with Handoff.</p>
      </div>

      {#each editing.warnings as w}<p class="warn-text small">{w}</p>{/each}

      <div class="actions end">
        <button class="secondary" onclick={sample} disabled={sampling}>{sampling ? "Making…" : "Export a sample PDF"}</button>
        <span class="spacer"></span>
        <button class="secondary" onclick={() => (editing = null)}>Cancel</button>
        <button class="secondary primary" onclick={save} disabled={saving}>{saving ? "Saving…" : "Save"}</button>
      </div>
    </div>
  {/if}

  {#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<style>
  .presets li {
    min-height: 36px;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-weight: 400;
  }
  .swatch {
    width: 12px;
    height: 12px;
    border-radius: 3px;
    flex: none;
  }
  .actions {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .actions.end {
    margin-top: 4px;
  }
  .spacer {
    flex: 1;
  }
  .small {
    font-size: 12px;
  }
  .editor {
    display: grid;
    gap: 12px;
    margin-top: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .editor label {
    display: grid;
    gap: 4px;
    margin: 0;
  }
  fieldset {
    border: none;
    padding: 0;
    margin: 0;
    display: grid;
    gap: 8px;
  }
  legend {
    font-size: 13px;
    font-weight: 500;
    margin-bottom: 4px;
  }
  .colour {
    display: grid;
    grid-template-columns: 34px 1fr auto;
    align-items: center;
    gap: 10px;
  }
  .colour > span {
    display: grid;
    font-size: 13px;
  }
  .colour input[type="color"] {
    width: 34px;
    height: 24px;
    padding: 0;
    border: 1px solid var(--control-line);
    border-radius: 6px;
    background: none;
  }
  .editor label.font {
    grid-template-columns: 80px 1fr;
    align-items: center;
    font-weight: 400;
  }
  .logo-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .logo {
    max-height: 40px;
    max-width: 160px;
    background: #fff;
    border-radius: 4px;
    padding: 2px;
  }
  /* A guide's first lines on white, as exports print them. */
  .preview {
    background: #fff;
    color: var(--b-text);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 12px 14px;
    display: grid;
    gap: 4px;
  }
  .preview p {
    margin: 0;
    font-size: 13px;
  }
  .small-logo {
    max-height: 28px;
    background: none;
    padding: 0;
    margin-bottom: 4px;
  }
  .p-title {
    font-size: 17px !important;
    font-weight: 700;
    color: var(--b-accent);
  }
  .p-muted {
    color: var(--b-muted);
  }
  .p-num {
    color: var(--b-accent);
    font-weight: 700;
  }
  .p-step {
    font-weight: 600;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .p-dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--b-marker);
    box-shadow: 0 0 0 2px #fff, 0 0 0 3px var(--b-marker);
  }
  .p-note {
    background: color-mix(in srgb, var(--b-accent) 9%, #fff);
    border-radius: 6px;
    padding: 6px 8px;
  }
  .p-foot {
    font-size: 11px !important;
    margin-top: 4px !important;
  }
</style>
