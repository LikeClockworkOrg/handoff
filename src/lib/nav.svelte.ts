export type Tab = "record" | "library" | "review" | "procedure" | "settings" | "report";

/** App-wide navigation state. Review needs a run id and Procedure a task, the others nothing. */
export const nav = $state<{ tab: Tab; reviewRunId: number | null; procedureTaskId: number | null }>({
  tab: "record",
  reviewRunId: null,
  procedureTaskId: null,
});

export function openProcedure(taskId: number) {
  nav.procedureTaskId = taskId;
  nav.tab = "procedure";
}

export function openReview(runId: number) {
  nav.reviewRunId = runId;
  nav.tab = "review";
}

export function go(tab: Exclude<Tab, "review" | "procedure">) {
  nav.tab = tab;
}
