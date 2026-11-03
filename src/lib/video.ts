import type { VideoLength } from "./api";

/** The video overview's lengths, as offered in the export panel and the video panel. */
export const LENGTHS: { id: VideoLength; label: string; hint: string }[] = [
  { id: "short", label: "Short", hint: "About 30 to 45 seconds: the steps always done, about two seconds each" },
  { id: "standard", label: "Standard", hint: "About a minute: every step at reading speed, at most 90 seconds" },
  { id: "full", label: "Full", hint: "Every step at reading speed, however long that is" },
];

/** "45 s", "1 min 20 s". */
export function videoSecs(secs: number): string {
  const s = Math.round(secs);
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  const r = s % 60;
  return r === 0 ? `${m} min` : `${m} min ${r} s`;
}
