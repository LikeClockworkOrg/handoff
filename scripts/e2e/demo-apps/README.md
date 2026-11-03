# Demo apps

The web pages the macOS end-to-end suites and the README screenshot scripts work in, opened in
Safari from a copy in each run's work folder. They belong to made-up companies (the Supplier
Portal, Finance approvals, Northwind Finance, Acme and the rest are not real products) but look
like the web apps people use at work, so the screenshots, guides and model output come from
something close to real use.

- **This folder:** the supplier-invoice task of `scripts/readme-shots.sh`,
  `scripts/whats-new-shots.sh` and `scripts/mac-e2e-procedure.sh`: `portal.html`,
  `approvals.html` (a kanban board), `email.html`, `ledger.html`, `news.html` (the detour) and
  `payslip.html` (the excluded window).
- **One folder per suite** (`e2e/`, `noisy/`, `blur/`, `clip/`, `follow/`, `brand/`, `video/`,
  `password/`, `scroll/`): the pages that suite needs, with the shape its checks depend on (a
  slider to drag, a button below the fold, a password field, an email address to blur).
- `demo.css` styles them all; it is copied beside the pages.

The suites find controls by their accessible names and windows by their titles, so keep those
when changing a page: the button labels, `aria-label`s and `<title>`s are what the scripts click
and raise. Some suites also check words in the guide (the brand suite, for one, expects
"Acme Ltd" only from the brand, never from its page).
