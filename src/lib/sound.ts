import completedSound from "@/assets/sounds/completed.wav";
import failedSound from "@/assets/sounds/failed.wav";
import waitingSound from "@/assets/sounds/waiting.wav";

const cueUrls = {
  completed: completedSound,
  attention: waitingSound,
  failed: failedSound,
};

export function playAlertCue(kind: keyof typeof cueUrls, volume = 0.45): void {
  if (typeof Audio === "undefined" || !Number.isFinite(volume) || volume <= 0) return;

  const cue = new Audio(cueUrls[kind]);
  cue.volume = Math.min(1, volume);
  void cue.play().catch(() => {
    // Audio playback can be unavailable even when the visual alert is shown.
  });
}
