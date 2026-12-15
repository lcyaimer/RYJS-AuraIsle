import { createApp } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import ElementPlus from "element-plus";
import zhCn from "element-plus/es/locale/lang/zh-cn";
import "element-plus/dist/index.css";
import "element-plus/theme-chalk/dark/css-vars.css";
import App from "./App.vue";
import PanelApp from "./PanelApp.vue";
import SubIslandHud from "./components/SubIslandHud.vue";
import { isTauri } from "./lib/tauri";
import "./style.css";

const tauri = isTauri();
const windowLabel = tauri ? getCurrentWindow().label : "main";
const isSubIsland = tauri && windowLabel === "sub-island";
const isPanel = tauri
  ? windowLabel === "panel" || windowLabel === "messages" || windowLabel === "notes"
  : new URLSearchParams(window.location.search).has("panel") ||
    new URLSearchParams(window.location.search).has("notes");

if (tauri) {
  document.documentElement.classList.add("tauri-env");
  if (isSubIsland) {
    document.documentElement.classList.add("sub-island-env");
  }
  if (isPanel) {
    document.documentElement.classList.add("panel-env");
  }
} else {
  document.documentElement.classList.add("browser-preview");
}

if (isSubIsland) {
  createApp(SubIslandHud).mount("#app");
} else if (isPanel) {
  createApp(PanelApp).use(ElementPlus, { locale: zhCn }).mount("#app");
} else {
  createApp(App).use(ElementPlus, { locale: zhCn }).mount("#app");
}
