# Plan: branding (M11)

Status: agreed and built 3 November 2026 (decisions below). Built as planned, except: the logo is
a PNG or JPEG (no SVG), Word gets the logo at the top of its first page rather than in a page
header, and the Brand menu on Export starts at the default brand each time rather than remembering
one per task. Bundled fonts add about 2.8 MB. `scripts/mac-e2e-brand.sh` checks it end to end.

A **brand** is a saved set of colours, fonts, a logo and a few words, applied to everything
Handoff exports, so a guide looks like the organisation's own document rather than Handoff's.
Brands are kept as **presets**: Handoff's own look (fixed), and as many of the organisation's as
it needs (one for each client, say), one of them used by default.

## What a brand holds

| Part | Default (today's look) | Notes |
|---|---|---|
| Name | "Handoff" | Shown in the preset list |
| Accent colour | `#1D4ED8` | Step numbers, links, the note box tint, the video's progress line |
| Text colour | `#1D1D1F` | Body text in the PDF, Word and HTML |
| Secondary text | `#6E6E73` | Dates, "Usually takes", captions' step label |
| Heading font | Noto Sans Bold | From a short list of bundled open fonts, or a font file the organisation imports |
| Body font | Noto Sans | As above |
| Logo | none | PNG or SVG; on the guide's first page, the HTML header, the Word header and the video's cards |
| Organisation name | none | "Recorded 3 Nov by Acme Ltd" instead of "with Handoff" |
| Footer line | none | Free text, shown above "Made with Handoff" |
| Click marker colour | red `#DC2626` | Kept bright: it must stand out on any screenshot |

Note box tint, rules and the HTML's dark-mode colours are worked out from these, so a brand
stays small and cannot be made inconsistent.

## Where it applies

| Export | Colours | Fonts | Logo | Words |
|---|---|---|---|---|
| `guide.html`, procedure and pack HTML | CSS variables | Embedded as `@font-face` (imported fonts) or named with fallbacks | Header | Credit line, footer |
| `guide.pdf`, `handover.pdf` | Headings, notes, rules | Embedded and subset (already how Noto Sans goes in) | First page | Credit line, footer, PDF creator field |
| `guide.docx`, `handover.docx` | Heading and note styles | Named in the styles; Word uses the font if installed, else its fallback (noted in Settings) | Page header | Credit line |
| `guide.md`, Notion zip | none (plain text) | none | An image line at the top | Credit line |
| Video overview | Progress line, caption band, cards | Rendered into the frames | Opening and closing cards | Closing card |
| Guide-check report | as the PDF | as the PDF | First page | Credit line |
| Screenshots | Click marker colour | none | none | none |
| `playbook.json` | none | none | none | `generator` stays "handoff" (it names the format, for agents) |

The app's main window keeps Handoff's look (the system's accent, dark mode and font): the people
recording do not need a client's colours, and colours chosen for documents on white often read
badly in dark mode or on buttons. The one exception is the **Follow window**, which is the guide
being used: it shows the followed guide's logo and accent colour (not its fonts), taken from the
export, so a guide exported in a client's brand is followed in it.

## How it is built

- **`export::brand::Brand`**, with a `Default` that is exactly today's constants. Every export
  takes a `&Brand` (in `ExportInput`, `ProcedureInput`, the pack and the video) instead of its
  own constants: `html::STYLE` becomes `html::style(&Brand)`, `pdf.rs`'s colour constants and
  fonts come from it, `docx.rs` writes its styles from it, `video::frames` takes its colours and
  fonts from it, `annotate::MARKER` becomes a parameter.
- **A test pins the default:** exporting the fixture guide with `Brand::default()` gives the same
  HTML, Markdown and Word XML as today, so nothing changes for anyone who does not set a brand.
- **Storage:** migration 11 adds a `brand` table (id, name, settings as JSON, created, updated)
  and the setting `brand` (the default preset). A brand's logo and imported fonts are copied
  into `brands/<id>/` in the data folder, so the export never depends on the original file still
  being there.
- **Fonts:** bundled choices, all under the SIL Open Font Licence: Noto Sans, Noto Serif, Inter
  and Source Serif 4 (about 1 MB more in the app). An imported `.ttf`/`.otf` is checked (it
  parses, has the Latin letters, allows embedding: its `fsType` bits) before it is accepted. The
  organisation is responsible for its licence; Settings says so.
- **Contrast:** Settings warns when the text or the accent on white falls below WCAG's 4.5:1, or
  the click marker below 3:1 against a white or a black screenshot. A warning, not a block.
- **Sharing:** **Export brand…** writes one `.handoff-brand` file (the settings, the logo and any
  imported fonts); **Import brand…** adds it as a preset. A shared library folder with a
  `.handoff-brand` file in it offers it in Settings, so a team uses one brand without copying.

## What the person sees

- **Settings → Branding:** the list of presets with the default ticked; **New**, **Duplicate**,
  **Rename**, **Delete** (not Handoff's own). Editing a preset: colour wells (the system colour
  picker), the two font menus with **Import a font…**, the logo (**Choose…**, a preview,
  **Remove**), organisation name, footer line, and the contrast warnings. A live preview beside it: a heading, a step with its number, a note box and the
  footer, drawn with the preset. **Export a sample PDF** shows the real thing.
- **Export** (all three export panels): a **Brand** menu under the button, set to the default,
  for the odd export in another client's colours. The choice is remembered per task.
- **Video overview:** uses the guide's brand; made again when the brand changes.
- **Follow window:** the guide's logo in its header and its accent on the progress line and
  buttons. An export records its brand's accent and logo in `brand.json` beside `playbook.json`,
  so a guide from another computer or the shared library is followed in its own brand.

## Tests

- **Unit:** the default brand reproduces today's exports exactly; each export carries a brand's
  colours, fonts, logo and words (HTML variables and `@font-face`, the PDF's embedded font names
  and image, the Word styles' font and colour, a video card's pixels); presets round-trip through
  the database and through a `.handoff-brand` file; a font without embedding rights or Latin
  letters is refused; contrast warnings.
- **End to end** (`scripts/mac-e2e-brand.sh`): create a preset in Settings (colours, an imported
  font, a logo, organisation name), export a recorded guide with it, then check `pdffonts` lists the
  imported font, the PDF's first page has the logo image, `guide.html` has the accent and the
  organisation's name, the Word file's styles name the font, and the video's opening card shows the logo
  and the band in the brand's colours. Then export with Handoff's own preset and check today's
  look is back.

## Milestones

| Part | What | Size |
|---|---|---|
| M11a | `Brand` with today's defaults threaded through every export; the pinning test | 1.5 days |
| M11b | Presets in the database, Settings → Branding with preview and contrast warnings, the Brand menu on Export | 1.5 days |
| M11c | Bundled fonts, importing a font (checks, embedding in PDF, HTML and video) and the logo everywhere | 1 day |
| M11d | `.handoff-brand` files and the shared library's brand; the end-to-end suite | 1 day |

About five days.

## Decisions proposed

1. **"Made with Handoff" stays** in every export for now (decided 3 November); a switch to
   leave it out (full white label) can come later.
2. **Exports, and the Follow window:** the main window keeps Handoff's look; the Follow window
   takes the followed guide's logo and accent (decided 3 November).
3. **Four bundled open fonts plus import**, rather than any installed font: an installed font may
   not be licensed for embedding and would not be on the reader's computer for the HTML.
4. **Word names the font rather than embedding it**, as embedding fonts in Word files is patchy
   across Word, Google Docs and LibreOffice; the PDF is the exact copy.
5. **One brand per export,** with a remembered default; no per-step styling.
