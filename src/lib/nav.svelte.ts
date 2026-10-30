export type Tab = "record" | "library" | "review" | "procedure" | "settings" | "report";

/** App-wide navigation state. Review needs a run id and Procedure a task, the others nothing. */
export const nav = $state<{
  tab: Tab;
  reviewRunId: number | null;
  procedureTaskId: number | null;
  /** Rebuild the procedure on opening it, to take in a new recording. */
  rebuildProcedure: boolean;
}>({
  tab: "record",
  reviewRunId: null,
  procedureTaskId: null,
  rebuildProcedure: false,
});

export function openProcedure(taskId: number, rebuild = false) {
  nav.procedureTaskId = taskId;
  nav.rebuildProcedure = rebuild;
  nav.tab = "procedure";
}

export function openReview(runId: number) {
  nav.reviewRunId = runId;
  nav.tab = "review";
}

export function go(tab: Exclude<Tab, "review" | "procedure">) {
  nav.tab = tab;
}
