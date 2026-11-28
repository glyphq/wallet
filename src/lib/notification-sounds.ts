import { invoke } from "@tauri-apps/api/core";
import { usePersistedStore } from "@/store/persisted";
import type { NotificationEventKind, NotificationSoundVolume } from "@/store/persisted";

export type NotificationSoundKey =
  | "sent"
  | "received"
  | "confirmed"
  | "expired"
  | "pair-request"
  | "interaction-request";

const VOLUMES: Record<NotificationSoundVolume, number> = {
  low: 0.35,
  medium: 0.65,
  high: 1,
};

/** Maps a notification kind to the corresponding terminal sound. */
export function notificationSoundForKind(kind: NotificationEventKind, body = ""): NotificationSoundKey | null {
  switch (kind) {
    case "sent":
      return "sent";
    case "received":
      return "received";
    case "confirmed":
      return "confirmed";
    case "failed":
    case "expired":
      return "expired";
    case "deep_link":
      return body.toLowerCase().includes("connect") ? "pair-request" : "interaction-request";
    case "system":
      return "pair-request";
    case "price_alert":
      return "confirmed";
    default:
      return null;
  }
}

export function notificationSoundGain(volume: NotificationSoundVolume): number {
  return VOLUMES[volume] ?? VOLUMES.medium;
}

/** Plays a sample sound from the notification settings screen. */
export function previewNotificationSound(): void {
  const settings = usePersistedStore.getState().settings;
  if (!settings.notificationSoundsEnabled) return;
  try {
    void invoke("play_notification_sound", {
      sound: "confirmed",
      volume: notificationSoundGain(settings.notificationSoundVolume),
    }).catch(() => {});
  } catch {
    // Best effort; the settings screen remains usable without audio output.
  }
}
