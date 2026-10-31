import { api } from "./api";

/** Follow the system accent colour, so buttons match the native checkboxes and focus rings.
 * Every window calls it on opening and when it gains focus (the colour can change meanwhile). */
export async function useSystemAccent() {
  try {
    const hex = await api.systemAccent();
    if (hex) document.documentElement.style.setProperty("--accent", hex);
  } catch {
    // keep the stylesheet's accent
  }
}
