---
"glyph": patch
---

Fix notification audio and placement on Wayland.

- **Linux:** Play notification sounds through the native audio backend instead of WebKit media, fixing silent sounds and freezes when previewing a sound.
- **Wayland:** Anchor the notification window as a layer surface on Niri, Hyprland, and Sway so cards stay at the selected corner and leave tiling layouts alone.
- **Notifications:** Hide the overlay when the last card is dismissed and allow lifecycle progress updates from the notification window.
