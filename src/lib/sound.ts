import { isTauriRuntime, playSoundCueIpc } from "@/lib/tauri";

export type SoundCueKind = "completed" | "attention" | "failed";

async function loadBrowserCueUrl(kind: SoundCueKind): Promise<string> {
  if (kind === "attention") {
    return (await import("@/assets/sounds/waiting.wav")).default;
  }
  if (kind === "failed") {
    return (await import("@/assets/sounds/failed.wav")).default;
  }
  return (await import("@/assets/sounds/completed.wav")).default;
}

export function playAlertCue(kind: SoundCueKind, volume = 0.45): void {
  if (!Number.isFinite(volume) || volume <= 0) return;
  const clamped = Math.min(1, volume);

  if (isTauriRuntime()) {
    void playSoundCueIpc(kind, clamped).catch(() => {
      // Audio playback can be unavailable even when the visual alert is shown.
    });
    return;
  }

  if (typeof Audio === "undefined") return;
  void loadBrowserCueUrl(kind)
    .then((url) => {
      const cue = new Audio(url);
      cue.volume = clamped;
      return cue.play();
    })
    .catch(() => {
      // Audio playback can be unavailable even when the visual alert is shown.
    });
}
