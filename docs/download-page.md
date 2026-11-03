# The download page

People download Handoff from a page on likeclockwork.org (WordPress). The page always offers the
latest release without being edited: it asks GitHub for it when it opens.

## How it fits together

- **This repository stays private.** A web page cannot read a private repository's releases
  without a token, and a token in a web page is a token for anyone. So each published release
  is copied to the public repository
  [LikeClockworkOrg/handoff-releases](https://github.com/LikeClockworkOrg/handoff-releases):
  the installers, the what's-new video, the update files once there are any
  ([plan-updates.md](plan-updates.md)) and the notes. No code, no history.
- **Copying is automatic.** `.github/workflows/mirror.yml` runs `scripts/mirror-release.sh` when a
  release is published here. It needs the repository secret `RELEASES_TOKEN` (below); without it
  the job warns and the script can be run by hand: `scripts/mirror-release.sh v0.5.0`. After
  changing a published release's files, run the workflow by hand (Actions → Mirror release) or
  the script again; files already in the mirror are replaced.
- **The page** is `site/download.html`, a block pasted into WordPress. When it opens it reads
  `api.github.com/repos/LikeClockworkOrg/handoff-releases/releases/latest`, shows the version
  and date, a download button for the visitor's computer (both Mac builds, the Apple silicon one
  first unless the browser says the Mac is Intel; only Chromium browsers can tell), every file
  with its size, and the SHA-256 checksums. Without JavaScript, or when GitHub cannot be reached
  or the visitor's address has used its 60 GitHub requests for the hour, it shows a link to the
  mirror's latest release instead.

## Setting it up (once)

1. **The mirror repository.** Create it public, with no code:
   `gh repo create LikeClockworkOrg/handoff-releases --public --description "Installers for Handoff"`.
2. **The token for the workflow.** GitHub → Settings → Developer settings → Fine-grained tokens →
   Generate: resource owner LikeClockworkOrg, only the repository `handoff-releases`,
   permission Contents: Read and write, the longest expiry allowed (note when it runs out).
   Add it to this repository as the Actions secret `RELEASES_TOKEN`.
3. **The page.** In WordPress: Pages → Add New, title "Download Handoff" and a short address
   such as `/handoff/`. Add a **Custom HTML** block (or, in Elementor, an **HTML** widget), paste
   all of `site/download.html`, preview, publish. Only administrators can save scripts in
   WordPress, so it must be pasted by an administrator. If the theme already shows the page
   title, delete the block's own `<h2>Download Handoff</h2>`.
4. **Optional, a short address.** For `handoff.likeclockwork.org`: in DigitalOcean's DNS add an
   A record `handoff` pointing at the same server as `likeclockwork.org`, and redirect it to the
   page (a redirect in the web server's configuration, or a plugin such as Redirection plus the
   domain added to the server's certificate).

## Changing the page

Edit `site/download.html` and check it with `scripts/preview-download-page.sh`, which renders it
with the latest release's real details as a Mac, an Apple silicon Mac, Windows, Linux and a
phone would see it, and with GitHub unreachable, and saves screenshots to
`target/download-preview/`. Then paste it into WordPress again. New releases need no change.

What the page says about each platform ("What you need") is written in the block, not read
from the release: update it when that changes, for example when Windows builds are signed.
