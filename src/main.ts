import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import NoteWindow from "./NoteWindow.svelte";
import FollowWindow from "./FollowWindow.svelte";
import { api } from "./lib/api";

// Errors in the window go into the app's log, so a problem report includes them.
window.addEventListener("error", (e) => {
  api.logUiError(`${e.message} at ${e.filename}:${e.lineno}`).catch(() => {});
});
window.addEventListener("unhandledrejection", (e) => {
  api.logUiError(`unhandled: ${String(e.reason)}`).catch(() => {});
});

// The menu bar's note window loads the same page with ?view=note, the follow window ?view=follow.
const view = new URLSearchParams(location.search).get("view");
// Every window shares one stylesheet, so page-level rules for one window go under
// html[data-view="…"] and cannot reach the others.
document.documentElement.dataset.view = view ?? "main";
const app = mount(view === "note" ? NoteWindow : view === "follow" ? FollowWindow : App, {
  target: document.getElementById("app")!,
});

export default app;
