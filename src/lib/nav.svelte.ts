export type Tab = "record" | "library" | "review" | "settings" | "report";

/** App-wide navigation state. Review needs a run id, the other tabs do not. */
export const nav = $state<{ tab: Tab; reviewRunId: number | null }>({
  tab: "record",
  reviewRunId: null,
});

export function openReview(runId: number) {
  nav.reviewRunId = runId;
  nav.tab = "review";
}

export function go(tab: Exclude<Tab, "review">) {
  nav.tab = tab;
}
