# The pages on likeclockwork.org

[likeclockwork.org](https://likeclockwork.org/) is LikeClockwork's home page: what LikeClockwork
does, a line on each of its free tools and how to get in touch. It has no pictures, by choice.
Behind it, and behind every other page here (Products, Handoff's page and its docs), is the moving
network of blue points the old home page had: particles.js there, `site/likeclockwork/net.js`
here. It is one canvas fixed behind the page, showing on the white ground and faintly through the
pale panels (their `--paper` colour is a little see-through on purpose); it is still with reduced
motion and while the tab is hidden, joins to the pointer, and moves a little with the scroll. [likeclockwork.org/products](https://likeclockwork.org/products/) shows the tools
themselves (Handoff, [pdffill](https://pdf.likeclockwork.org/) and
[Planning Poker](https://poker.likeclockwork.org/)), one row each with a screenshot, and ends with
"More on the way": a new tool is another `<article class="lc-product">` in it, and a line in the
home page's strip.

The home page has moved on since: its current source is `main-site/` in the `likeclockwork-games` repository, and the
copy here must not be put live over it.

Their source is `site/likeclockwork/`: `page.html` (the home page, the WordPress page `home`, set
as the front page), `products.html` (the page `products`), `home.css` and `home.js` for both, `net.js` for every page, and
`img/` with the screenshots (`CREDITS.md`). The Elementor page the home page replaced
(`homepage`, ID 5) is kept as a draft: to go back, `wp option update page_on_front 5` and publish
it again. pdffill and Planning Poker are their own apps on the media server (`/opt/apps/pdffill`,
`/opt/apps/planning-poker`); these pages only link to them, so what they say about each (the
1 to 21 votes, rooms closing after 24 hours, up to 50 people) is written in the pages: update it
when they change.

[likeclockwork.org/handoff](https://likeclockwork.org/handoff/) is Handoff's page: what it does,
how it works, privacy, what it exports, that it is free, questions, and the download for the
visitor's computer. The docs are pages under it, made from the Markdown in this folder, so the
repository and the site say the same thing:

| Page | From |
|---|---|
| [/handoff/getting-started/](https://likeclockwork.org/handoff/getting-started/) | [getting-started.md](getting-started.md) |
| [/handoff/guide/](https://likeclockwork.org/handoff/guide/) | [user-guide.md](user-guide.md) |
| [/handoff/privacy/](https://likeclockwork.org/handoff/privacy/) | [network.md](network.md) |
| [/handoff/handover-folder/](https://likeclockwork.org/handoff/handover-folder/) | [export-format.md](export-format.md) |
| [/handoff/mac-permissions/](https://likeclockwork.org/handoff/mac-permissions/) | [permissions-macos.md](permissions-macos.md), without its developer sections |

## How it fits together

- **The files.** `site/handoff/page.html` is the product page's content; `handoff.css` and
  `handoff.js` are its styles and script (the docs pages use the same styles); `img/` holds its
  pictures, all of them Handoff itself (`site/handoff/CREDITS.md`). `site/build.py` assembles the
  pages, the home and Products pages included: links between docs point at the site's pages, links to anything else in this
  repository become plain text.
- **WordPress.** The site runs in Docker on the media server (`ssh media`; WordPress in
  `wordpress-wordpress-1`, with WP-CLI as `wp`; files in `/opt/apps/wordpress`). The pages use
  Elementor's Canvas template, so they draw their own bar and footer. Their styles, script and
  pictures live in `/wp-content/uploads/handoff/` (the home and Products pages' in
  `/wp-content/uploads/likeclockwork/`), because WordPress turns
  `&&` in a page's own script into `&#038;&#038;`.
- **Downloads.** The page reads the releases repository, kept from when this one was private. Each published
  release is copied to the public repository
  [LikeClockworkOrg/handoff-releases](https://github.com/LikeClockworkOrg/handoff-releases)
  (installers, the what's-new video, update files once there are any, the notes; no code) by
  `scripts/mirror-release.sh`, which `.github/workflows/mirror.yml` runs when a release is
  published. The workflow needs the repository secret `RELEASES_TOKEN`: a fine-grained token with
  Contents read and write on `handoff-releases` only. Without it the job warns and the script can
  be run by hand: `scripts/mirror-release.sh v0.5.0`.
- **How it works.** On a screen at least 901 by 600 pixels, with the script, the section holds
  still while scrolling moves through its four stages (Record, Check, Write, Export), then lets
  the page move on; the slider under the words follows, and choosing a stage scrolls to it. On a
  phone, or without the script, the stages simply follow one another.
- **The download buttons** ask GitHub for the mirror's recent releases when the page opens, and
  take each file from the newest release that has one (a Mac-only 0.5.1 leaves Windows and Linux
  on 0.5.0, marked with their version in the list): the
  file for the visitor's computer (both Mac builds; only Chromium browsers can tell an Apple
  silicon Mac from an Intel one), every file with its size, and the SHA-256 checksums. Without
  JavaScript, or when GitHub cannot be reached or the visitor's address has used its 60 GitHub
  requests for the hour, they go to the mirror's latest release. A new release needs no change to
  the page.

## Changing the pages

1. Edit `site/likeclockwork/`, `site/handoff/` or the docs, then look at it locally:
   `target/site-venv/bin/python site/build.py preview target/site-preview` and open
   `target/site-preview/index.html`, or `target/site-preview/home/index.html` for the home page and
   `home/products/index.html` for Products, served over HTTP so the Products page finds its files
   (`python3 -m http.server -d target/site-preview`) (the venv is made by the deploy script, or
   `python3 -m venv target/site-venv && target/site-venv/bin/pip install markdown-it-py==3.0.0 mdit-py-plugins==0.4.2`).
2. `scripts/deploy-site.sh` publishes the home page (and sets it as the front page), Products, the Handoff
   page and the docs, creating any that are missing, and
   clears WP Fastest Cache including its combined stylesheets (otherwise it keeps serving an old
   copy after the new one).

What the page says about each platform ("Every download, and what you need") is written in the
page, not read from the release: update it when that changes, for example when Windows builds
are signed.

Database backups taken before changes are in `/opt/apps/wordpress/backups/` on the server.
