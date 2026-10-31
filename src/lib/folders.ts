import { open } from "@tauri-apps/plugin-dialog";
import { api } from "./api";

/** Ask where an export should go, starting in the shared library folder when there is one, so
 * publishing to the team is exporting there. */
export async function chooseExportFolder(title: string): Promise<string | null> {
  const shared = await api
    .getSettings()
    .then((s) => s.shared_library)
    .catch(() => null);
  const dest = await open({ directory: true, multiple: false, title, defaultPath: shared ?? undefined });
  return (dest as string | null) ?? null;
}
