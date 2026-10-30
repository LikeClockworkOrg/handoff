import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { api } from "./lib/api";

// Errors in the window go into the app's log, so a problem report includes them.
window.addEventListener("error", (e) => {
  api.logUiError(`${e.message} at ${e.filename}:${e.lineno}`).catch(() => {});
});
window.addEventListener("unhandledrejection", (e) => {
  api.logUiError(`unhandled: ${String(e.reason)}`).catch(() => {});
});

const app = mount(App, { target: document.getElementById("app")! });

export default app;
