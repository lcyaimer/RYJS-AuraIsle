import { reactive } from "vue";

// Shared with the main island so the HUD can align with the current panel
// direction. Kept intentionally small: future sub-island content can use the
// same window and payload channel.
export const subIslandUi = reactive({
  surface: "idle",
  panelExpandUp: false,
});
